use super::rules::match_with;
use super::*;

/// The war of `rules::match_with`, with a mod's file.
fn war(file: &str) -> World {
    let mut w = match_with(file);
    w.events.clear();
    w
}

fn act(w: &mut World, action: u8, at: u32) {
    w.apply(Order::Act { player: 1, action, at });
}

#[test]
fn actions_boost_build_and_strike() {
    let mut w = war("
        [actions.draft]
        name = 'Draft'
        about = 'A'
        icon = 'a'
        price = 1000
        does = [{ boost = { what = 'growth', times = 3, seconds = 2 } }, { gold = '-gold / 2' }]
        [actions.gift]
        name = 'Gift'
        about = 'A'
        icon = 'a'
        aim = 'own'
        does = [{ build = 'city' }]
        [actions.bolt]
        name = 'Bolt'
        about = 'A'
        icon = 'a'
        aim = 'enemy'
        does = [{ blast = 'atom', mark = { icon = 'x', text = 'by {self}', seconds = 1 } }, { to = 'target', troops = '-troops', say = '{self} hit {target}' }]");
    w.players[1].troops = 50_000;
    let slow = w.grown(1) - 50_000;
    let gold = w.players[1].gold;
    act(&mut w, 0, 0);
    let fast = w.grown(1) - 50_000;
    assert!((3 * slow..=3 * slow + 3).contains(&fast), "{fast} next to {slow}");
    assert_eq!(w.players[1].gold, (gold - 1000).div_ceil(2));
    run(&mut w, 21);
    assert_eq!(w.boosted(1, Stat::Growth), 1.0);

    let (cities, gold) = (w.buildings.len(), w.players[1].gold);
    assert_eq!(w.can_aim(1, 1, at(200, 30)), Err("Not your land"));
    act(&mut w, 1, at(200, 30));
    assert_eq!(w.buildings.len(), cities);
    act(&mut w, 1, at(30, 30));
    assert_eq!((w.buildings.len(), w.players[1].gold), (cities + 1, gold));

    assert_eq!(w.can_aim(1, 2, at(30, 30)), Err("Needs someone's land"));
    assert_eq!(w.can_aim(1, 2, u32::MAX), Err("Not possible"));
    let land = w.players[2].tiles;
    act(&mut w, 2, at(200, 30));
    assert!(w.players[2].tiles < land && w.players[2].troops == 0);
    assert_eq!(w.markers[0].text, "by {1}");
    assert_eq!(w.messages, [Message { to: 2, text: "{1} hit {2}".into() }]);
    run(&mut w, 11);
    assert!(w.markers.is_empty());
}

#[test]
fn rules_follow_what_happens() {
    let mut w = war("
        events.bounty = { when = 'ship_sunk', does = [{ gold = 5000 }, { to = 'target', gold = '-gold' }] }
        events.pay = { when = 'timer', seconds = 2, does = [{ gold = 70 }] }
        # Sets itself off, but only once.
        events.echo = { when = 'blast', does = [{ blast = 'atom' }] }
        players.human.gold_per_second = 0");
    let before = [w.players[1].gold, w.players[2].gold];
    w.events.push(Event::ShipLost { at: 0, by: 1, of: 2 });
    let happened = std::mem::take(&mut w.events);
    w.follow_events(&happened);
    assert_eq!([w.players[1].gold, w.players[2].gold], [before[0] + 5000, 0]);
    let before = w.players[2].gold;
    run(&mut w, 40);
    assert_eq!(w.players[2].gold, before + 140);
    w.follow_events(&[Event::Blast { by: 1, of: 2, weapon: Weapon::ATOM, at: at(200, 60) }]);
    assert_eq!(w.events.iter().filter(|e| matches!(e, Event::Blast { .. })).count(), 1);
}

#[test]
fn effects_that_cannot_work_are_refused() {
    let refused = |file: &str| {
        let mut stack = Stack::default();
        stack.add(file).unwrap();
        stack.rules().expect_err(file)
    };
    for (file, why) in [
        ("events.x = { when = 'gift', does = [{ blast = 'atom' }] }", "no place"),
        ("events.x = { when = 'timer', seconds = 5, does = [{ to = 'target', gold = 5 }] }", "no one"),
        ("events.x = { when = 'timer', does = [{ gold = 5 }] }", "seconds is 0"),
        ("events.x = { when = 'blast', does = [{ build = 'castle' }] }", "no building `castle`"),
        ("events.x = { when = 'never', does = [{ gold = 5 }] }", "never"),
        (
            "events.x = { when = 'gift', does = [{ boost = { what = 'income', times = nan, seconds = 1 } }] }",
            "NaN",
        ),
        ("events.x = { when = 'gift', of = 'city', does = [{ gold = 5 }] }", "of is only for"),
        ("events.x = { when = 'blast', of = 'city', does = [{ gold = 5 }] }", "there is no `city`"),
        ("events.x = { when = 'gift', does = [] }", "no effects"),
        ("events.x = { when = 'gift', does = [{ gold = 5, chance = 2 }] }", "does.chance is 2"),
        ("events.x = { when = 'gift', does = [{ gold = 5, if = 'owned' }] }", "does.if can't use `owned`"),
        ("events.x = { when = 'start', does = [{ to = 'others', gold = 5 }] }", "for each player anyway"),
        (
            "events.x = { when = 'blast', does = [{ to = 'allies', build = 'city' }] }",
            "several players at once",
        ),
        ("map.width = 100_000", "map.width"),
        ("map = { width = 4096, height = 4096 }", "map.width times map.height"),
    ] {
        let said = refused(file);
        assert!(said.contains(why), "{file}: {said}");
    }
}

/// Tells tribe 2 what to do, pays for buttons, and fails when told to.
struct Puppet;

impl Script for Puppet {
    fn name(&self) -> &'static str {
        "Puppet"
    }

    fn orders(&mut self, _: &mut World, orders: &mut Vec<Order>) -> Result<(), String> {
        orders.retain(|o| !matches!(o, Order::Build { .. }));
        Ok(())
    }

    fn think(&mut self, _: &World, player: u32) -> Option<Vec<Order>> {
        (player == 2).then(|| vec![Order::Build { player: 2, kind: Kind::CITY, at: at(200, 30) }])
    }

    fn press(&mut self, world: &mut World, player: u32, button: u32) -> Result<(), String> {
        world.give_gold(player, button as i64);
        if button == 13 { Err("bad luck".into()) } else { Ok(()) }
    }

    fn tick(&mut self, world: &mut World, _: &[Event]) -> Result<(), String> {
        world.show_panel(1, "Puppet", &[Line::Button(7, "Pay".into())]);
        Ok(())
    }
}

#[test]
fn scripts_think_press_and_get_turned_off() {
    let mut w = war("players.human.gold_per_second = 0\nplayers.nation.gold_per_second = 0");
    w.players[2].role = Role::Nation;
    w.scripts = vec![Some(Box::new(Puppet))];
    let (cities, gold) = (w.buildings.len(), w.players[1].gold);
    w.step(&[Order::Build { player: 1, kind: Kind::CITY, at: at(30, 30) }]);
    assert_eq!(w.buildings.len(), cities + 1, "only the nation's");
    assert_eq!((w.panels.len(), w.panels[0].player), (1, 1));
    let press = |button| Order::Press { player: 1, script: 0, button };
    w.step(&[press(7)]);
    assert_eq!(w.players[1].gold, gold + 7);
    w.step(&[press(13)]);
    assert!(w.scripts[0].is_none() && w.panels.is_empty());
    assert_eq!(w.messages[0].text, "Puppet was turned off: bad luck");
}

#[test]
fn nukes_tell_whom_they_hit() {
    let mut w = war("
        [events.hit]
        when = 'blast'
        does = [{ to = 'target', gold = 5000 }]
        [events.razed]
        when = 'building_lost'
        does = [{ gold = 700 }]");
    w.players[2].gold = 1_000_000;
    w.give_building(2, Kind::CITY, at(200, 60));
    w.players[2].gold = 0;
    w.players[1].gold = 0;
    w.events.clear();
    let city = w.buildings.last().expect("a city").at;
    w.detonate(1, Weapon::ATOM, city);
    let events = std::mem::take(&mut w.events);
    w.follow_events(&events);
    assert_eq!((w.players[1].gold, w.players[2].gold), (700, 5000));
    assert!(!w.strike(999, Weapon::ATOM, city), "there's no such player");
}

#[test]
fn the_loser_of_a_conquest_hears_of_it() {
    let mut w = war("events.out = { when = 'conquest', does = [{ to = 'target', say = 'out' }] }");
    w.follow_events(&[Event::Conquered { winner: 1, loser: 3, gold: 0 }]);
    let left: Vec<u32> = w.tiles_of(2).collect();
    left.into_iter().for_each(|t| w.take(t, 1));
    let events = std::mem::take(&mut w.events);
    w.messages.clear();
    w.follow_events(&events);
    assert_eq!(w.messages, [Message { to: 2, text: "out".into() }]);
}

#[test]
fn a_timer_renews_a_boost_without_a_gap() {
    let mut w = war(
        "events.big = { when = 'timer', seconds = 1, does = [{ boost = { what = 'most_troops', times = 2, seconds = 1 } }] }",
    );
    run(&mut w, 10);
    for _ in 0..25 {
        w.players[1].troops = w.max_troops(1);
        let full = w.players[1].troops;
        w.step(&[]);
        assert!(w.players[1].troops * 10 > full * 9, "{} of {full} at {}", w.players[1].troops, w.tick);
    }
}

#[test]
fn every_map_has_land() {
    let rules = match_with("map.land = -40").rules;
    for seed in 0..8 {
        let w = World::new(rules.clone(), 128, 128, seed, Difficulty::Easy, &[]);
        assert!(w.land >= 1000, "{} with seed {seed}", w.land);
    }
}

/// Whatever orders and calls a mod's code comes up with, nothing panics.
#[test]
fn no_call_from_a_mod_breaks_the_match() {
    for seed in 0..6 {
        let mut w = match_of_bots(seed, 300);
        w.players.iter_mut().for_each(|p| p.gold = 1_000_000_000);
        let (tiles, players) = (w.tiles.len() as u32, w.players.len() as u32);
        let mut n = 0;
        let mut any = |sides: u32| {
            n += 1;
            map::hash(n, seed, 77) % sides
        };
        for _ in 0..200 {
            for _ in 0..40 {
                let mut who =
                    || if any(20) == 0 { [0, players, u32::MAX][any(3) as usize] } else { any(players) };
                let (player, other) = (who(), who());
                let at =
                    if any(20) == 0 { [tiles, u32::MAX, 0, tiles - 1][any(4) as usize] } else { any(tiles) };
                let id = any(w.ids + 2);
                let much = [0, 1, 5000, u64::MAX][any(4) as usize];
                match any(27) {
                    0 | 1 => w.apply(Order::Attack { player, target: other, troops: much }),
                    2 => w.apply(Order::Retreat { player, target: other }),
                    3 => w.apply(Order::Boat { player, to: at, troops: much }),
                    4 => w.apply(Order::Recall { player, boat: id }),
                    5 => w.apply(Order::Build { player, kind: Kind(any(8) as u8), at }),
                    6 => w.apply(Order::Upgrade { player, at }),
                    7 => w.apply(Order::Demolish { player, at }),
                    8 => w.apply(Order::Nuke { player, weapon: Weapon(any(6) as u8), at }),
                    9 => w.apply(Order::Warship { player, kind: Ship(any(3) as u8), at }),
                    10 => w.apply(Order::MoveWarship { player, ship: id, at }),
                    11 => w.apply(Order::Ally { player, with: other }),
                    12 => w.apply(Order::Refuse { player, from: other }),
                    13 => w.apply(Order::Betray { player, ally: other }),
                    14 => w.apply(Order::Give { player, to: other, troops: much, gold: much }),
                    15 => w.apply(Order::Embargo { player, on: other, stop: any(2) == 0 }),
                    16 => w.apply(Order::Target { player, who: other }),
                    17 => w.apply(Order::Act { player, action: any(9) as u8, at }),
                    18 => w.give_troops(player, [i64::MIN, i64::MAX, -5, 5000][any(4) as usize]),
                    19 => w.give_gold(player, [i64::MIN, i64::MAX, -5, 5000][any(4) as usize]),
                    20 => _ = w.give_building(player, Kind(any(8) as u8), at),
                    21 => _ = w.strike(player, Weapon(any(6) as u8), at),
                    23 => _ = w.give_warship(player, Ship(any(3) as u8), at),
                    24 => _ = w.set_allied(player, other, any(2) == 0),
                    25 => {
                        _ = w
                            .buildings
                            .get(id as usize)
                            .map(|b| b.at)
                            .is_some_and(|at| w.remove_building(at));
                    }
                    22 => (0..200).for_each(|i| {
                        w.hand_over(at.saturating_add(i), player);
                    }),
                    _ => w.boost(
                        player,
                        Stat::ALL[any(6) as usize],
                        [0.0, f64::INFINITY, 1.5][any(3) as usize],
                        much as u32,
                    ),
                }
            }
            w.step(&[]);
        }
        for (i, p) in w.players.iter().enumerate().skip(1) {
            let held = w.tiles.iter().filter(|&&t| tile::owner(t) == i as u32).count() as u64;
            assert_eq!(
                (held, p.troops <= 1_000_000_000_000, p.gold <= 1_000_000_000_000),
                (p.tiles, true, true)
            );
        }
    }
}

#[test]
fn effects_reach_groups_and_can_depend_on_things() {
    let mut w = war("
        [events.a]
        when = 'betrayal'
        does = [
            { to = 'everyone', gold = 1 },
            { to = 'others', gold = 10 },
            { to = 'allies', gold = 100 },
            { gold = 1000, if = 'troops >= 500' },
            { to = 'target', gold = 1000, if = '(tiles > land) + (time < 0)' },
            { gold = 10_000, chance = 0 },
            { gold = 100_000, chance = 1 },
        ]");
    w.players.iter_mut().for_each(|p| (p.gold, p.troops) = (0, 500));
    let betrayal = [Event::Betrayed { by: 1, ally: 2 }];
    w.follow_events(&betrayal);
    assert_eq!([w.players[1].gold, w.players[2].gold], [101_001, 11]);
    assert!(w.set_allied(1, 2, true) && !w.set_allied(2, 1, true) && w.allied(1, 2));
    w.follow_events(&betrayal);
    assert_eq!([w.players[1].gold, w.players[2].gold], [202_002, 122]);
    assert!(w.set_allied(1, 2, false) && !w.allied(1, 2) && !w.is_traitor(1));
}

#[test]
fn chance_is_about_right_and_always_the_same() {
    let hits = || {
        let mut w = war("events.a = { when = 'betrayal', does = [{ gold = 1, chance = 0.3 }] }");
        w.players[1].gold = 0;
        w.follow_events(&vec![Event::Betrayed { by: 1, ally: 2 }; 2000]);
        w.players[1].gold
    };
    assert!((500..700).contains(&hits()) && hits() == hits(), "{}", hits());
}

#[test]
fn events_can_be_for_one_kind_and_actions_are_events() {
    let mut w = war("
        [actions.call]
        name = 'Call'
        about = 'For code'
        icon = 'a'
        aim = 'enemy'
        does = []
        [actions.other]
        name = 'Other'
        about = 'For code'
        icon = 'a'
        does = []
        [events.called]
        when = 'action'
        of = 'call'
        does = [{ gold = 7 }, { to = 'target', gold = 9 }]
        [events.hit]
        when = 'blast'
        of = 'hydrogen'
        does = [{ gold = 50 }]");
    w.players.iter_mut().for_each(|p| p.gold = 0);
    // A full army has no room for more troops, but these give none.
    w.players[1].troops = w.max_troops(1);
    act(&mut w, 0, at(200, 30));
    act(&mut w, 1, 0);
    w.events.extend([Weapon::ATOM, Weapon::HYDROGEN].map(|weapon| Event::Blast {
        by: 1,
        of: 2,
        weapon,
        at: 0,
    }));
    let events = std::mem::take(&mut w.events);
    w.follow_events(&events);
    assert_eq!([w.players[1].gold, w.players[2].gold], [57, 9]);
    let heard: Vec<_> =
        events.iter().filter_map(|e| w.happened(e)).map(|h| (h.when, h.target, h.what)).collect();
    assert_eq!(heard[..2], [(When::Action, 2, 0), (When::Action, tile::NOBODY, 1)]);
}

#[test]
fn buildings_earn_gold_even_far_too_much() {
    let mut w = war("buildings.city.gold_per_second = 70\nplayers.human.gold_per_second = 3");
    w.give_building(1, Kind::CITY, at(30, 30));
    w.buildings[0].done = 0;
    let before = w.players[1].gold;
    run(&mut w, 20);
    assert_eq!(w.players[1].gold - before, 146);

    let most = 1_000_000_000_000;
    let mut w = war(&format!("players.human.gold_per_second = {most}"));
    w.tick = 5_000_000;
    w.boost(1, Stat::Income, 100.0, 1000);
    w.players[1].gold = 0;
    run(&mut w, 1);
    assert_eq!(w.players[1].gold, most / 10);
}

#[test]
fn code_can_add_ships_and_remove_buildings() {
    let mut w = war("");
    assert!(!w.give_warship(1, Ship::WARSHIP, at(30, 30)), "that's land");
    assert!(w.give_warship(1, Ship::WARSHIP, at(125, 60)) && w.warships.len() == 1);
    assert!(w.give_building(1, Kind::POST, at(30, 30)));
    let post = w.buildings[0].at;
    assert!(w.remove_building(post) && !w.remove_building(post));
    assert!(w.kind_at(post).is_none() && w.guard(post, 1).is_none());
}

/// With the most players and rules, and all of them at once.
#[test]
fn effects_for_everyone_have_a_limit() {
    let rules: Vec<_> = (0..50)
        .map(|i| format!("events.a{i} = {{ when = 'betrayal', does = [{{ to = 'everyone', gold = 1 }}] }}"))
        .collect();
    let mut w = war(&rules.join("\n"));
    w.players.iter_mut().for_each(|p| p.gold = 0);
    w.follow_events(&vec![Event::Betrayed { by: 1, ally: 2 }; 5000]);
    assert_eq!(w.players[1].gold + w.players[2].gold, 20_000);
}
