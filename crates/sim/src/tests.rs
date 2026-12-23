use super::*;

const W: u32 = 256;

fn at(x: u32, y: u32) -> u32 {
    y * W + x
}

/// Two islands of plains, x 10..100 and x 150..240, with player 1 on the first and player 2
/// on the second.
fn islands(roles: [Role; 2]) -> World {
    let land = |x, y| (10..118).contains(&y) && ((10..100).contains(&x) || (150..240).contains(&x));
    let tiles = (0..W * 128).map(|t| tile::new(if land(t % W, t / W) { 110 } else { 50 })).collect();
    let mut w = World::on(W, tiles, &roles);
    w.spawn(1, at(90, 60));
    w.spawn(2, at(160, 60));
    w.tick = IMMUNE_TICKS;
    w
}

fn humans() -> World {
    islands([Role::Human; 2])
}

fn run(w: &mut World, ticks: u32) {
    (0..ticks).for_each(|_| w.step(&[]));
}

fn fill(w: &mut World, player: u32, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) {
    for y in ys {
        xs.clone().for_each(|x| w.take(at(x, y), player));
    }
}

fn match_of_bots(seed: u32, ticks: u32) -> World {
    let roles = [vec![Role::Nation; 6], vec![Role::Tribe; 12]].concat();
    let mut w = World::new(512, 256, seed, Difficulty::Medium, &roles);
    run(&mut w, ticks);
    w
}

#[test]
fn same_start_same_world() {
    assert_eq!(match_of_bots(1, 1500).checksum(), match_of_bots(1, 1500).checksum());
    assert_ne!(match_of_bots(1, 1500).checksum(), match_of_bots(2, 1500).checksum());
}

#[test]
fn counts_match_the_map() {
    let mut w = match_of_bots(3, 3000);
    // Everyone gets posts at their borders; some are lost to the fights that follow.
    for player in 1..w.players.len() as u32 {
        w.players[player as usize].gold += 10_000_000;
        for at in w.edge(player).step_by(40).take(5).collect::<Vec<_>>() {
            w.step(&[Order::Build { player, kind: Kind::Post, at }]);
        }
    }
    run(&mut w, 200);
    w.count_buildings();
    for (id, p) in w.players.iter().enumerate().skip(1) {
        let owned = w.tiles.iter().filter(|&&t| tile::owner(t) == id as u32).count();
        assert_eq!(p.tiles, owned as u64, "player {id}");
        assert!(p.troops <= w.max_troops(id as u32).max(p.troops.min(1)) || p.alive(), "player {id}");
    }
    let fallout = w.tiles.iter().filter(|&&t| t & tile::FALLOUT != 0).count();
    assert_eq!(w.fallout, fallout as u64);
    assert!(w.tiles.iter().all(|&t| tile::is_land(t) || tile::owner(t) == tile::NOBODY));
    let on_map = w.tiles.iter().filter(|&&t| tile::building(t) != 0).count();
    assert_eq!(on_map, w.buildings.len());
    let posts: Vec<u32> = w.buildings.iter().filter(|b| b.kind == Kind::Post).map(|b| b.at).collect();
    assert!(!posts.is_empty());
    for t in 0..w.tiles.len() as u32 {
        let near = || posts.iter().filter(|&&p| w.distance(p, t) <= POST_RADIUS * POST_RADIUS);
        let has = |flag| w.tiles[t as usize] & flag != 0;
        assert_eq!(has(tile::NEAR_POST), near().count() > 0, "tile {t}");
        let own = w.owner(t) != tile::NOBODY && near().any(|&p| w.owner(p) == w.owner(t));
        assert_eq!(has(tile::GUARDED), own, "tile {t}");
    }
}

#[test]
fn edge_finds_every_border_tile() {
    let w = match_of_bots(3, 1500);
    for player in 1..=18 {
        let slow: Vec<u32> = (0..w.tiles.len() as u32)
            .filter(|&t| w.owner(t) == player)
            .filter(|&t| w.neighbors(t).any(|n| w.owner(n) != player))
            .collect();
        assert!(w.edge(player).eq(slow), "player {player}");
    }
}

#[test]
fn time_waits_for_humans_to_spawn() {
    let mut w = World::new(512, 256, 1, Difficulty::Easy, &[Role::Human, Role::Nation]);
    run(&mut w, 10);
    assert_eq!(w.tick, 0);
    let free = (0..w.tiles.len() as u32).find(|&t| w.free(t)).unwrap();
    w.step(&[Order::Spawn { player: 1, at: free }]);
    assert_eq!((w.tick, w.players[1].alive()), (1, true));
}

#[test]
fn a_new_player_has_the_right_size_and_growth() {
    let mut w = humans();
    let p = &w.players[1];
    assert_eq!((p.tiles, p.troops), (52, 25_000));
    assert_eq!(w.max_troops(1), 121_410);
    // (10 + 25000^0.73 / 4) * (1 - 25000 / 121410)
    assert_eq!(w.grown(1), 25_000 + 330);
    w.players[1].troops = 1_000_000;
    run(&mut w, 1);
    assert_eq!(w.players[1].troops, w.max_troops(1));
}

#[test]
fn free_land_falls_at_a_set_price() {
    let mut w = humans();
    w.step(&[Order::Attack { player: 1, target: 0, troops: 5_000 }]);
    let (tiles, left) = (w.players[1].tiles - 52, w.attacks[0].troops);
    // 16 troops a tile on plains.
    assert_eq!(5_000.0 - left, tiles as f64 * 16.0);
    run(&mut w, 600);
    assert_eq!(w.players[1].tiles - 52, 5_000 / 16 + 1, "the attack ran until it was spent");
    assert!(w.attacks.is_empty());
}

#[test]
fn armies_that_meet_cancel_out() {
    let mut w = humans();
    fill(&mut w, 1, 10..50, 10..118);
    fill(&mut w, 2, 50..100, 10..118);
    (w.players[1].troops, w.players[2].troops) = (100_000, 100_000);
    w.attack(1, 2, 30_000);
    w.attack(2, 1, 50_000);
    assert_eq!(w.attacks.len(), 1);
    assert_eq!((w.attacks[0].player, w.attacks[0].troops), (2, 20_000.0));
    // Calling it off costs a quarter.
    w.retreat(2, 1);
    let home = w.players[2].troops;
    for _ in 0..25 {
        w.tick += 1;
        w.move_attacks();
    }
    assert_eq!(w.players[2].troops, home + 15_000);
}

#[test]
fn defence_posts_slow_attackers_down() {
    let conquered = |post: bool| {
        let mut w = humans();
        fill(&mut w, 1, 10..50, 10..118);
        fill(&mut w, 2, 50..100, 10..118);
        (w.players[1].troops, w.players[2].troops) = (300_000, 100_000);
        w.players[2].gold = 1_000_000;
        if post {
            w.build(2, Kind::Post, at(60, 60));
        }
        run(&mut w, 60);
        let before = w.players[1].tiles;
        w.attack(1, 2, 50_000);
        run(&mut w, 10);
        w.players[1].tiles - before
    };
    let (open, guarded) = (conquered(false), conquered(true));
    assert!(open > guarded + guarded / 4, "{open} tiles without a post, {guarded} with one");
}

#[test]
fn small_players_collapse_and_leave_gold() {
    let mut w = humans();
    fill(&mut w, 2, 150..240, 10..118);
    fill(&mut w, 1, 155..160, 60..70);
    fill(&mut w, 2, 10..100, 10..118);
    // Player 1 has 50 tiles left, all inside player 2's land.
    (w.players[1].gold, w.players[1].attacked) = (1_000, true);
    w.players[2].troops = 200_000;
    let gold = w.players[2].gold;
    w.attack(2, 1, 50_000);
    run(&mut w, 1);
    assert!(!w.players[1].alive());
    assert_eq!(w.players[2].gold, gold + 100 + 550, "half of a human's gold, last income included");
}

#[test]
fn enclosed_land_is_annexed() {
    let mut w = humans();
    fill(&mut w, 1, 10..60, 10..118);
    fill(&mut w, 2, 60..100, 10..118);
    // An exclave of player 1 inside player 2's land, and one on the coast.
    fill(&mut w, 1, 75..90, 40..55);
    fill(&mut w, 1, 90..100, 90..105);
    let before = w.players[1].tiles;
    run(&mut w, ANNEX_WAIT);
    assert_eq!(w.owner(at(80, 45)), 2);
    assert_eq!(w.owner(at(95, 95)), 1, "the coast is a way out");
    assert_eq!(w.players[1].tiles, before - 15 * 15);
}

const ANNEX_WAIT: u32 = 21;

#[test]
fn boats_cross_the_sea_and_can_turn_back() {
    let mut w = humans();
    fill(&mut w, 1, 92..100, 55..65);
    let away = Order::Boat { player: 1, to: at(170, 60), troops: 10_000 };
    w.step(&[away]);
    assert_eq!(w.boats.len(), 1);
    run(&mut w, 10);
    let boat = w.boats[0].id;
    let there = w.boats[0].at();
    w.step(&[Order::Recall { player: 1, boat }]);
    assert!(w.boats[0].home && w.distance(w.boats[0].at(), there) <= 2);
    run(&mut w, 30);
    assert!(w.boats.is_empty());
    assert!(w.tiles_of(1).all(|t| t % W < 100));

    w.step(&[away]);
    run(&mut w, 80);
    assert!(w.boats.is_empty());
    assert!(w.tiles_of(1).filter(|t| t % W >= 150).count() > 100, "the boat landed and attacked");
}

#[test]
fn buildings_cost_more_each_time_and_change_hands() {
    let mut w = humans();
    fill(&mut w, 1, 10..100, 10..118);
    w.players[1].gold = 125_000 + 250_000;
    let max = w.max_troops(1);
    w.step(&[Order::Build { player: 1, kind: Kind::City, at: at(50, 50) }]);
    w.step(&[Order::Build { player: 1, kind: Kind::City, at: at(55, 50) }]);
    // Too close, so it moved over.
    assert_eq!(w.buildings.len(), 2);
    assert!(w.distance(w.buildings[0].at, w.buildings[1].at) >= 15 * 15);
    assert_eq!(w.players[1].gold, 200);
    assert_eq!(w.price(1, Kind::City), 500_000);
    run(&mut w, 25);
    assert_eq!(w.max_troops(1), max + 500_000);

    w.players[1].gold = 10_000_000;
    w.step(&[
        Order::Upgrade { player: 1, at: at(50, 50) },
        Order::Build { player: 1, kind: Kind::Post, at: at(20, 20) },
    ]);
    run(&mut w, 1);
    assert_eq!(w.players[1].finished[0], 3);
    w.take(at(50, 50), 2);
    w.take(at(20, 20), 2);
    w.count_buildings();
    assert_eq!((w.players[1].levels[0], w.players[2].levels), (1, [2, 0, 0, 0, 0, 0]));
    assert_eq!(w.price(2, Kind::City), 125_000, "captured cities don't raise prices");
}

/// Both islands full, both players rich, a port and a silo each.
fn cold_war() -> World {
    let mut w = humans();
    fill(&mut w, 1, 10..100, 10..118);
    fill(&mut w, 2, 150..240, 10..118);
    for (player, x) in [(1, 95), (2, 155)] {
        w.players[player as usize].gold = 100_000_000;
        w.build(player, Kind::Port, at(x, 60));
        w.build(player, Kind::Silo, at(x, 90));
    }
    run(&mut w, 110);
    w
}

#[test]
fn ports_trade_and_warships_steal() {
    let mut w = cold_war();
    let mut income = [0, 0];
    for _ in 0..1000 {
        w.step(&[]);
        assert!(w.trade.iter().all(|t| w.ship_owner(t.id) == Some(t.player)));
        for e in w.events.drain(..) {
            if let Event::Income { player, gold, .. } = e {
                income[player as usize - 1] += gold;
            }
        }
    }
    assert!(income[0] > 0 && income[0] == income[1], "both sides earn the same: {income:?}");

    w.step(&[Order::Embargo { player: 1, on: 2, stop: true }]);
    run(&mut w, 1);
    assert!(w.trade.is_empty(), "an embargo stops ships at sea");
    run(&mut w, 300);
    assert!(w.trade.is_empty());

    w.step(&[
        Order::Warship { player: 1, at: at(125, 60) },
        Order::Boat { player: 2, to: at(95, 30), troops: 5_000 },
    ]);
    let mut hunted = None;
    for _ in 0..60 {
        run(&mut w, 1);
        hunted = hunted.or_else(|| w.ship_owner(w.warships.first()?.prey?));
    }
    assert_eq!(hunted, Some(2), "the warship goes after the other side's boat");
    assert_eq!(w.ship_owner(w.warships[0].id), Some(1));
    assert!(w.boats.is_empty() && w.tiles_of(2).all(|t| t % W >= 150), "the warship sank the boat");
}

#[test]
fn a_damaged_warship_patrols_on_once_its_last_port_is_gone() {
    let mut w = cold_war();
    w.step(&[Order::Warship { player: 1, at: at(125, 60) }]);
    w.warships[0].health = 100.0;
    run(&mut w, 1);
    assert!(w.warships[0].docking);
    let ports: Vec<u32> =
        w.buildings.iter().filter(|b| b.kind == Kind::Port && w.owner(b.at) == 1).map(|b| b.at).collect();
    ports.into_iter().for_each(|p| w.take(p, 2));
    run(&mut w, 1);
    assert!(!w.warships[0].docking);
}

#[test]
fn nukes_scorch_and_sams_stop_them() {
    let mut w = cold_war();
    w.players[2].troops = w.max_troops(2);
    let (tiles, troops) = (w.players[2].tiles, w.players[2].troops);
    let atom = Order::Nuke { player: 1, weapon: Weapon::Atom, at: at(200, 60), flip: false };
    w.step(&[atom, atom]);
    assert_eq!(w.nukes.len(), 1, "one tube fires once until it reloads");
    run(&mut w, 60);
    assert!(w.nukes.is_empty());
    let lost = tiles - w.players[2].tiles;
    assert!((500..2200).contains(&lost), "{lost} tiles lost");
    assert_eq!(w.fallout, lost);
    assert!(w.players[2].troops < troops);

    w.build(2, Kind::Sam, at(220, 60));
    run(&mut w, 310);
    let tiles = w.players[2].tiles;
    w.step(&[Order::Nuke { player: 1, weapon: Weapon::Hydrogen, at: at(200, 60), flip: false }]);
    run(&mut w, 60);
    assert!(w.nukes.is_empty() && w.players[2].tiles == tiles, "shot down");
    assert!(w.events.iter().any(|e| matches!(e, Event::Intercepted { .. })));

    // Fallout goes once someone takes the land.
    let crater = w.tiles.iter().position(|t| t & tile::FALLOUT != 0).unwrap();
    let before = w.fallout;
    w.take(crater as u32, 2);
    assert_eq!(w.fallout, before - 1);
}

#[test]
fn mirvs_split() {
    let mut w = cold_war();
    w.step(&[Order::Nuke { player: 1, weapon: Weapon::Mirv, at: at(200, 60), flip: false }]);
    run(&mut w, 100);
    assert!(w.players[2].tiles < 8_000, "{} tiles left", w.players[2].tiles);
    assert!(w.weapon_price(Weapon::Mirv) == 40_000_000);
}

#[test]
fn trains_pay_at_stations() {
    let mut w = humans();
    fill(&mut w, 1, 10..100, 10..118);
    w.players[1].gold = 10_000_000;
    w.build(1, Kind::Factory, at(30, 60));
    w.build(1, Kind::City, at(60, 60));
    w.build(1, Kind::City, at(90, 60));
    run(&mut w, 100);
    assert!(w.rails.len() >= 2, "{} rails", w.rails.len());
    w.events.clear();
    run(&mut w, 1500);
    assert!(w.events.iter().any(|e| matches!(e, Event::Income { gold: 10_000, .. })));
}

#[test]
fn alliances_hold_until_broken() {
    let mut w = humans();
    fill(&mut w, 1, 10..50, 10..118);
    fill(&mut w, 2, 50..100, 10..118);
    w.step(&[Order::Ally { player: 1, with: 2 }]);
    assert!(!w.allied(1, 2));
    w.step(&[Order::Ally { player: 2, with: 1 }]);
    assert!(w.allied(1, 2));
    w.step(&[Order::Attack { player: 1, target: 2, troops: 1_000 }]);
    assert!(w.attacks.is_empty(), "allies can't attack each other");
    w.players[1].gold = 1_000;
    let gold = w.players[1].gold;
    w.step(&[Order::Give { player: 1, to: 2, troops: 0, gold: 500 }]);
    assert_eq!(w.players[1].gold, gold - 500 + 100);
    w.step(&[Order::Betray { player: 1, ally: 2 }]);
    assert!(!w.allied(1, 2) && w.is_traitor(1));

    w.asked.clear();
    w.step(&[Order::Ally { player: 1, with: 2 }, Order::Ally { player: 2, with: 1 }]);
    run(&mut w, ALLIANCE_TICKS - RENEW_TICKS + 1);
    let ends = w.alliance(1, 2).unwrap().ends;
    w.step(&[Order::Ally { player: 1, with: 2 }, Order::Ally { player: 2, with: 1 }]);
    assert!(w.alliance(1, 2).unwrap().ends > ends, "both agreed to extend");
    run(&mut w, ALLIANCE_TICKS + 1);
    assert!(!w.allied(1, 2));
}

#[test]
fn most_of_the_land_wins() {
    let mut w = humans();
    fill(&mut w, 1, 10..100, 10..118);
    fill(&mut w, 1, 150..200, 10..118);
    run(&mut w, 10);
    assert_eq!(w.winner, None);
    fill(&mut w, 1, 200..220, 10..118);
    run(&mut w, 10);
    assert_eq!(w.winner, Some(1));
}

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
    assert_eq!(seen, Kind::ALL);
    assert!(boats > 0 && warships > 0);
    let has = |f: fn(&Event) -> bool| w.events.iter().any(f);
    assert!(has(|e| matches!(e, Event::Launched { .. })), "no nukes");
    assert!(has(|e| matches!(e, Event::Allied { .. })), "no alliances");
    assert!(has(|e| matches!(e, Event::Conquered { .. })), "nobody lost");
}

#[test]
fn capturing_a_building_stops_its_demolition() {
    let mut w = humans();
    fill(&mut w, 1, 10..100, 10..118);
    w.players[1].gold = 10_000_000;
    let (kept, lost) = (at(30, 50), at(70, 50));
    for at in [kept, lost] {
        w.step(&[Order::Build { player: 1, kind: Kind::City, at }]);
    }
    run(&mut w, 30);
    for (city, captured) in [(kept, true), (lost, false)] {
        w.step(&[Order::Demolish { player: 1, at: city }]);
        run(&mut w, DEMOLITION_TICKS - 2);
        assert!(w.building(city).is_some_and(|b| b.gone.is_some()), "it isn't instant");
        if captured {
            w.take(city, 2);
            assert_eq!(w.owner(city), 2);
        }
        run(&mut w, 2);
        assert_eq!(w.building(city).is_some(), captured);
    }
    run(&mut w, DEMOLITION_TICKS);
    assert!(w.building(kept).is_some_and(|b| b.gone.is_none()), "it stays for good");
}

#[test]
fn bad_orders_change_nothing() {
    let mut w = cold_war();
    let mut same = cold_war();
    let (far, who) = (u32::MAX, 99);
    let mut orders = Vec::new();
    for (player, other, at) in [(0, 1, 0), (who, 1, 0), (1, who, far), (1, 1, far), (far, far, far)] {
        orders.extend([
            Order::Spawn { player, at },
            Order::Attack { player, target: other, troops: 50 },
            Order::Retreat { player, target: other },
            Order::Boat { player, to: at, troops: 50 },
            Order::Recall { player, boat: other },
            Order::Build { player, kind: Kind::Port, at },
            Order::Upgrade { player, at },
            Order::Demolish { player, at },
            Order::Nuke { player, weapon: Weapon::Atom, at, flip: true },
            Order::Warship { player, at },
            Order::MoveWarship { player, ship: other, at },
            Order::Ally { player, with: other },
            Order::Refuse { player, from: other },
            Order::Betray { player, ally: other },
            Order::Give { player, to: other, troops: 1, gold: 1 },
            Order::Embargo { player, on: other, stop: true },
            Order::Target { player, who: other },
        ]);
    }
    orders.push(Order::Nuke { player: 1, weapon: Weapon::Warhead, at: at(200, 60), flip: false });
    w.step(&orders);
    same.step(&[]);
    assert_eq!(w.checksum(), same.checksum());
    assert!(w.embargoes.is_empty() && w.requests.is_empty() && w.targets.is_empty());
}

#[test]
fn ships_find_the_way_the_slow_search_does() {
    let mut w = World::new(512, 256, 3, Difficulty::Easy, &[]);
    let ocean: Vec<u32> = (0..512 * 256).filter(|&t| w.tiles[t as usize] & tile::OCEAN != 0).collect();
    for i in 0..60 {
        let spot = |salt| ocean[map::hash(i, salt, 0) as usize % ocean.len()];
        let (from, to) = (spot(1), spot(2));
        let way = w.sea_way(from, to).expect("all ocean connects");
        assert_eq!((way[0], way[way.len() - 1]), (to, from));
        assert!(
            way.windows(2).all(|s| w.distance(s[0], s[1]) <= 2 && w.tiles[s[0] as usize] & tile::OCEAN != 0)
        );
        let slow = units::Search::new(w.tiles.len()).run(from, |t| w.sea_steps(t), |t| t == to).unwrap();
        assert!(way.len() * 10 <= slow.len() * 13 + 40, "{} steps, {} at best", way.len(), slow.len());
    }
}

/// Fights and growth go as fast as measured in OpenFront: (tick, tiles, attacking, at home).
#[test]
fn pace() {
    let field = |size: u32, roles: &[Role]| {
        let rim = |v: u32| v < 4 || v >= size - 4;
        let height = |t: u32| if rim(t % size) || rim(t / size) { 50 } else { 110 };
        let mut w = World::on(size, (0..size * size).map(|t| tile::new(height(t))).collect(), roles);
        w.tick = IMMUNE_TICKS;
        w
    };
    // The random numbers differ, and either may start counting a tick earlier.
    let close = |got: f64, want: f64, slack: f64| (got - want).abs() <= want * 0.05 + slack;
    let check = |w: &mut World, defender: usize, expected: &[(u32, u64, f64, u64)]| {
        for tick in 1..=expected.last().expect("rows").0 {
            w.step(&[]);
            let Some(&(_, tiles, attacking, home)) = expected.iter().find(|e| e.0 == tick) else { continue };
            let left = w.attacks.first().map_or(0.0, |a| a.troops);
            let (owned, troops) = (w.players[1].tiles, w.players[defender].troops);
            assert!(close(owned as f64, tiles as f64, 5.0), "tick {tick}: {owned} tiles, not {tiles}");
            assert!(close(left, attacking, 200.0), "tick {tick}: {left} attacking, not {attacking}");
            assert!(close(troops as f64, home as f64, 700.0), "tick {tick}: {troops} at home, not {home}");
        }
    };
    let free_land: [(u64, &[_]); 3] = [
        (5_000, &[(5, 99, 4248., 21_854), (20, 244, 1928., 26_905), (100, 365, 0., 62_802)]),
        (20_000, &[(5, 125, 18_832., 6027), (20, 531, 12_336., 8487), (100, 1302, 0., 33_081)]),
        (0, &[(100, 52, 0., 63_295), (300, 52, 0., 111_325), (600, 52, 0., 120_938)]),
    ];
    for (sent, expected) in free_land {
        let mut w = field(308, &[Role::Human]);
        w.spawn(1, 154 * 308 + 154);
        w.attack(1, 0, sent);
        check(&mut w, 1, expected);
    }
    let mut w = field(208, &[Role::Human; 2]);
    for t in 0..208 * 208 {
        if tile::is_land(w.tiles[t as usize]) {
            w.take(t, 1 + (t % 208 >= 104) as u32);
        }
    }
    for p in &mut w.players[1..] {
        (p.troops, p.spawned) = (200_000, true);
    }
    w.attack(1, 2, 100_000);
    check(
        &mut w,
        2,
        &[(5, 20_236, 81_023., 206_260), (20, 20_692, 44_159., 223_442), (100, 21_230, 0., 342_168)],
    );
}

/// The same maps and bonuses for both: planning nations end up with most of the land.
#[test]
fn nations_that_plan_beat_simple_ones() {
    let mut land = [0, 0];
    for seed in 0..4 {
        let roles = [vec![Role::Nation; 6], vec![Role::Tribe; 12]].concat();
        let mut w = World::new(512, 256, seed, Difficulty::Hard, &roles);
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
    w.build(2, Kind::City, at(200, 60));
    w.build(2, Kind::Sam, at(200, 80));
    for _ in 0..3 {
        w.upgrade(2, at(200, 60));
        run(&mut w, 25);
        w.upgrade(1, at(95, 90));
    }
    run(&mut w, 400);
    // Too little for bigger bombs.
    w.players[1].gold = 3_000_000;
    assert_eq!(w.bombard(1, &w.scene(1)).len(), 2, "one for the SAM and one for the city");
    w.players[1].gold = 1_000_000;
    assert!(w.bombard(1, &w.scene(1)).is_empty(), "one alone would be wasted");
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
