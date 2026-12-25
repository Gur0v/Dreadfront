use super::*;

#[test]
fn bots_use_everything() {
    let mut w = match_of_bots(5, 300);
    w.players.iter_mut().filter(|p| p.role == Role::Nation).for_each(|p| {
        p.gold += 20_000_000;
        p.skill = Difficulty::Hard;
    });
    let (mut seen, mut boats, mut warships) = (Vec::new(), 0, 0);
    for _ in 0..6000 {
        w.step(&[]);
        boats += w.boats.len();
        warships += w.warships.len();
        for b in &w.buildings {
            if !seen.contains(&b.kind) {
                seen.push(b.kind);
            }
        }
    }
    seen.sort();
    assert_eq!(seen, [0, 1, 2, 3, 4, 5].map(Kind));
    assert!(boats > 0 && warships > 0);
    let has = |f: fn(&Event) -> bool| w.events.iter().any(f);
    assert!(has(|e| matches!(e, Event::Launched { .. })), "no nukes");
    assert!(has(|e| matches!(e, Event::Allied { .. })), "no alliances");
    assert!(has(|e| matches!(e, Event::Conquered { .. })), "nobody lost");
}

/// The same maps and bonuses for both: planning nations end up with most of the land.
#[test]
fn nations_that_plan_beat_simple_ones() {
    let mut land = [0, 0];
    for seed in 0..4 {
        let roles = [vec![Role::Nation; 6], vec![Role::Tribe; 12]].concat();
        let mut w = World::new(Rules::base(), 512, 256, seed, Difficulty::Hard, &roles);
        let plans = |id: u32| (id + seed).is_multiple_of(2);
        for id in 1..=6 {
            w.players[id as usize].skill = if plans(id) { Difficulty::Impossible } else { Difficulty::Easy };
        }
        run(&mut w, 5000);
        (1..=6).for_each(|id| land[plans(id) as usize] += w.players[id as usize].tiles);
    }
    assert!(land[1] > 2 * land[0], "{land:?}");
}

#[test]
fn only_impossible_nations_betray_weak_friends() {
    for (skill, betrays) in [(Difficulty::Hard, false), (Difficulty::Impossible, true)] {
        let mut w = islands([Role::Nation; 2]);
        fill(&mut w, 1, 10..80, 10..118);
        fill(&mut w, 2, 80..100, 10..118);
        w.ally(1, 2);
        w.ally(2, 1);
        assert!(w.allied(1, 2));
        w.players[1].skill = skill;
        (w.players[1].troops, w.players[2].troops) = (w.max_troops(1), 5_000);
        let scene = w.scene(1);
        let mut orders = Vec::new();
        w.court(1, &scene, &mut orders);
        assert_eq!(orders.contains(&Order::Betray { player: 1, ally: 2 }), betrays, "{skill:?}");
    }
}

#[test]
fn planners_fire_enough_nukes_to_get_past_sams() {
    let mut w = cold_war();
    w.players[1].skill = Difficulty::Hard;
    w.build(2, Kind::CITY, at(200, 60));
    w.build(2, Kind::SAM, at(200, 80));
    for _ in 0..3 {
        w.upgrade(2, at(200, 60));
        run(&mut w, 25);
        w.upgrade(1, at(95, 90));
    }
    run(&mut w, 400);
    let bombard = |w: &World| w.bombard(1, &w.scene(1));
    // Too little for bigger bombs.
    w.players[1].gold = 3_000_000;
    let (nukes, _) = bombard(&w);
    assert_eq!(nukes.len(), 2, "one for the SAM and one for the city");
    w.players[1].gold = 1_000_000;
    assert_eq!(bombard(&w), (vec![], true), "one alone would be wasted, so it saves up");

    // A hydrogen bomb would be shot down first. Atom bombs draw the fire, then it flies.
    w.players[1].gold = 50_000_000;
    let guarded = |w: &World| w.buildings.iter().any(|b| b.kind == Kind::SAM && b.tubes[0] <= w.tick);
    assert!(guarded(&w));
    let (nukes, _) = bombard(&w);
    assert!(!nukes.iter().any(|o| matches!(o, Order::Nuke { weapon: Weapon::HYDROGEN, .. })), "{nukes:?}");
}

#[test]
fn planners_post_warships_where_others_trade() {
    let mut w = cold_war();
    w.players[1].skill = Difficulty::Hard;
    w.upgrade(1, at(99, 60));
    run(&mut w, 1);
    w.trade.clear();
    let hunt = |w: &mut World| {
        (0..200).find_map(|_| {
            w.tick += 1;
            w.hunt(1)
        })
    };
    assert_eq!(hunt(&mut w), None, "nothing to steal");
    // On their way to someone else.
    for id in 0..8 {
        let path = vec![at(125, 40 + id); 50].into();
        let to = at(130, 5);
        w.trade.push(TradeShip { id, player: 2, to, path, step: 0, sailed: 30, captured: false });
    }
    let order = hunt(&mut w);
    assert!(matches!(order, Some(Order::Warship { at: to, .. }) if to % W == 125), "{order:?}");
    // One far from any trade moves there.
    w.buy_warship(1, Ship::WARSHIP, at(125, 125));
    w.warships[0].post = at(5, 5);
    w.players[1].gold = 0;
    let order = hunt(&mut w);
    assert!(matches!(order, Some(Order::MoveWarship { at: to, .. }) if to % W == 125), "{order:?}");
}

#[test]
fn planners_block_trade_with_those_they_hate() {
    let roles = [vec![Role::Nation; 8], vec![Role::Tribe; 2]].concat();
    let mut w = World::new(Rules::base(), 512, 256, 3, Difficulty::Hard, &roles);
    w.players.iter_mut().for_each(|p| p.levels[Kind::PORT.index()] = 1);
    let blockade = |w: &World| w.blockade(1, &w.scene(1));
    assert_eq!(blockade(&w), None);
    w.players[1].opinions.insert(4, (-90.0, w.tick));
    let ban = blockade(&w);
    assert_eq!(ban, Some(Order::Embargo { player: 1, on: 4, stop: true }));
    w.apply(ban.unwrap());
    assert_eq!(blockade(&w), None, "once is enough");
    w.players[1].opinions.clear();
    assert_eq!(blockade(&w), Some(Order::Embargo { player: 1, on: 4, stop: false }), "feelings fade");
}

#[test]
fn only_impossible_nations_call_off_hopeless_attacks() {
    for (skill, stops) in [(Difficulty::Hard, false), (Difficulty::Impossible, true)] {
        let mut w = humans();
        fill(&mut w, 1, 10..60, 10..118);
        fill(&mut w, 2, 60..100, 10..118);
        w.players[1].skill = skill;
        (w.players[1].troops, w.players[2].troops) = (20_000, 90_000);
        w.attack(1, 2, 15_000);
        let scene = w.scene(1);
        let mut orders = Vec::new();
        w.wage(1, &scene, &mut orders);
        assert_eq!(orders.contains(&Order::Retreat { player: 1, target: 2 }), stops, "{skill:?}");
    }
}

#[test]
fn a_short_coast_does_not_stop_nations_from_building() {
    // A human, so that it only does what's ordered here.
    let mut w = islands([Role::Human, Role::Human]);
    // All of the island but its shore, of which only ten tiles.
    fill(&mut w, 1, 11..99, 11..117);
    fill(&mut w, 1, 10..11, 50..60);
    assert!(w.scene(1).coastal);
    w.players[1].skill = Difficulty::Hard;
    w.players[1].gold = 50_000_000;
    for _ in 0..12 {
        let order = w.develop(1, &w.scene(1)).expect("there's gold and land");
        w.step(&[order]);
        run(&mut w, 60);
        w.players[1].gold = 50_000_000;
    }
}

/// A war and a landing in the same decision share the troops that may leave.
#[test]
fn planners_keep_a_reserve_at_home() {
    let mut w = cold_war();
    fill(&mut w, 2, 80..100, 10..50);
    w.players[1].skill = Difficulty::Impossible;
    w.players[2].troops = 20_000;
    let mut sent = 0;
    for tick in 0..3000 {
        w.tick = 10_000 + tick;
        w.players[1].troops = w.max_troops(1);
        let troops = w.plan(1).iter().fold(0, |sum, o| match o {
            Order::Attack { troops, .. } | Order::Boat { troops, .. } => sum + troops,
            _ => sum,
        });
        assert!(troops <= w.max_troops(1) * 3 / 4, "{troops} of {}", w.max_troops(1));
        sent = sent.max(troops);
    }
    assert!(sent > 0);
}

#[test]
fn friends_over_the_sea_extend_too() {
    let mut w = islands([Role::Human, Role::Nation]);
    w.players[2].skill = Difficulty::Hard;
    w.ally(1, 2);
    w.ally(2, 1);
    let ends = w.alliance(1, 2).unwrap().ends;
    w.tick = ends - 100;
    w.ally(1, 2);
    run(&mut w, 60);
    assert!(w.alliance(1, 2).is_some_and(|a| a.ends > ends));
}

#[test]
fn small_landings_take_ports() {
    let mut w = cold_war();
    let port = w.buildings.iter().find(|b| b.kind == Kind::PORT && w.owner(b.at) == 2).map(|b| b.at);
    let port = port.unwrap_or_else(|| {
        let beach = w.edge(2).find(|&t| w.on_coast(t)).expect("a beach");
        w.build(2, Kind::PORT, beach);
        w.buildings.last().expect("a port").at
    });
    let Some(Order::Boat { player: 1, to, troops }) = w.seize(1) else { panic!("no landing") };
    assert_eq!((to, troops), (port, w.max_troops(1) / 100));
    w.sail(1, to, troops);
    run(&mut w, 300);
    assert_eq!(w.owner(port), 1);
}

/// Gives player 1 the orders a nation would, at the moment nations get theirs.
struct Stand;

impl Script for Stand {
    fn name(&self) -> &'static str {
        "Stand"
    }

    fn orders(&mut self, world: &mut World, orders: &mut Vec<Order>) -> Result<(), String> {
        orders.extend(world.think(1));
        Ok(())
    }
}

/// A human who plays like a nation gets the very match that nation would.
#[test]
fn nobody_can_tell_humans_from_nations() {
    let roles = [vec![Role::Nation; 6], vec![Role::Tribe; 12]].concat();
    // A truce long enough for neighbors to meet.
    let mut rules = Rules::base();
    std::rc::Rc::make_mut(&mut rules).game.truce_seconds = 60.0;
    for seed in 0..4 {
        let [nation, human] = [Role::Nation, Role::Human].map(|role| {
            let mut w = World::new(rules.clone(), 512, 256, seed, Difficulty::Impossible, &roles);
            w.players[1].role = role;
            if role == Role::Human {
                w.scripts = vec![Some(Box::new(Stand))];
            }
            run(&mut w, 3000);
            (w.checksum(), w.players.swap_remove(1).opinions)
        });
        assert_eq!(human, nation, "seed {seed}");
    }
}

/// Player 1 has a silo, and player 2 keeps this many warships between the islands.
fn fleet(ships: u32) -> World {
    let mut w = cold_war();
    for i in 0..ships {
        w.give_warship(2, Ship::WARSHIP, at(118 + i % 5 * 3, 40 + i / 5 * 3));
    }
    w.players[1].gold = 20_000_000;
    w
}

#[test]
fn nations_bomb_fleets_off_their_coast() {
    let sink = |w: &World| w.sink(1).0;
    assert!(sink(&fleet(1)).is_empty(), "a bomb costs more");
    let mut w = fleet(8);
    let nukes = sink(&w);
    assert!(matches!(nukes[..], [Order::Nuke { player: 1, weapon: Weapon::ATOM, .. }]), "{nukes:?}");
    nukes.into_iter().for_each(|n| w.apply(n));
    assert!(sink(&w).is_empty(), "one is on its way");
    let mut lost = 0;
    for _ in 0..60 {
        w.step(&[]);
        lost = lost.max(8 - w.warships.iter().filter(|s| s.player == 2).count());
    }
    assert!(lost >= 3, "it only sank {lost}");

    let mut w = fleet(8);
    w.players[1].gold = 500_000;
    assert_eq!(w.sink(1), (vec![], true), "it saves up");
    w.set_allied(1, 2, true);
    assert_eq!(w.sink(1), (vec![], false), "not on friends");

    let mut w = fleet(8);
    (0..8).for_each(|i| _ = w.give_warship(1, Ship::WARSHIP, at(118 + i, 42)));
    assert!(sink(&w).is_empty(), "not on its own ships");
}

#[test]
fn a_fleet_makes_nations_want_a_silo() {
    for (ships, wants) in [(0, false), (6, true)] {
        let mut w = fleet(ships);
        w.players[1].skill = Difficulty::Impossible;
        w.raze(|b| b.kind == Kind::SILO);
        (0..3).for_each(|i| _ = w.give_building(1, Kind::CITY, at(30 + 20 * i, 30)));
        w.count_buildings();
        let order = w.develop(1, &w.scene(1));
        let silo = matches!(order, Some(Order::Build { kind: Kind::SILO, .. }));
        assert_eq!(silo, wants, "{order:?}");
    }
}

/// Someone puts all their gold into warships, against nations that earn half as much.
#[test]
fn endless_warships_do_not_pay() {
    for skill in Difficulty::ALL {
        let mut w = islands([Role::Nation, Role::Human]);
        fill(&mut w, 1, 10..100, 10..118);
        fill(&mut w, 2, 150..240, 10..118);
        w.players[1].skill = skill;
        w.players[1].gold = 10_000_000;
        w.give_building(1, Kind::SILO, at(40, 60));
        w.give_building(1, Kind::CITY, at(60, 60));
        w.give_building(1, Kind::PORT, at(99, 60));
        let mut bought = 0;
        for i in 0..1500 {
            w.players[1].troops = w.max_troops(1);
            w.players[2].troops = w.max_troops(2);
            // A warship costs a million.
            w.give_gold(1, 10_000);
            if i % 50 == 0 {
                bought += w.give_warship(2, Ship::WARSHIP, at(125, 60)) as usize;
            }
            w.step(&[]);
        }
        let left = w.warships.iter().filter(|s| s.player == 2).count();
        assert!(left * 2 < bought, "{skill:?}: {left} of {bought} are left");
    }
}
