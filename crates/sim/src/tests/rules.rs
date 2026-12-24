use super::*;

/// The base game with a mod on top.
fn modded(file: &str) -> Result<Rules, String> {
    let mut stack = Stack::default();
    stack.add(file)?;
    stack.rules()
}

/// Player 1 has the first island, player 2 the second, and both are rich.
pub fn match_with(file: &str) -> World {
    let mut w = humans();
    w.rules = modded(file).expect("a valid mod").into();
    let rules = w.rules.clone();
    for p in &mut w.players {
        let none = vec![0; rules.buildings.len()];
        (p.levels, p.finished, p.bought) = (none.clone(), none.clone(), none);
        p.acted = vec![(0, 0); rules.actions.len()];
        p.gold = 100_000_000;
    }
    w.launched = vec![0; rules.nukes.len()];
    fill(&mut w, 1, 10..100, 10..118);
    fill(&mut w, 2, 150..240, 10..118);
    w
}

#[test]
fn mods_merge_into_the_base_game() {
    let mut stack = Stack::default();
    let replaced = stack.add(
        "[buildings]
        city = { holds_troops = 300_000, price = 'x0.5' }
        silo = { price = '+50' }
        sam.intercepts = false
        post.highest_level = false
        [players.nation]
        start_troops = 'x2'
        growth = '-0.1'",
    );
    let replaced = replaced.unwrap();
    assert_eq!(
        replaced,
        ["buildings.city.holds_troops", "buildings.sam.intercepts", "buildings.post.highest_level"],
        "what's only scaled isn't among them"
    );
    stack.add("buildings.city.holds_troops = 'x2'").unwrap();
    let rules = stack.rules().unwrap();
    assert_eq!(rules[Kind::CITY].holds_troops, 600_000);
    assert!(!rules[Kind::SAM].has_tubes() && rules[Kind::POST].highest_level.is_none());
    assert_eq!(rules.players.nation.start_troops, [25_000, 37_500, 44_000, 50_000]);
    assert_eq!(rules.players.nation.growth[0], 0.8);

    let mut w = humans();
    w.rules = rules.into();
    assert_eq!((w.price(1, Kind::CITY), w.price(1, Kind::SILO)), (62_500, 1_000_050));
}

#[test]
fn one_mod_can_take_out_what_another_added() {
    let mut stack = Stack::default();
    stack.add("actions.a = { name = 'A', about = 'A', icon = 'a', does = [{ gold = 1 }] }").unwrap();
    assert_eq!(stack.rules().unwrap().actions.len(), 1);
    stack.add("actions.a = false").unwrap();
    assert!(stack.rules().unwrap().actions.is_empty());
}

#[test]
fn bad_mods_say_what_is_wrong() {
    let nested = format!("a{} = 1", ".a".repeat(100_000));
    let action = "actions.x = { name = 'X', about = 'x', icon = 'x'";
    for (file, why) in [
        ("a = = 1", "line 1"),
        (&*nested, "recursion"),
        ("weather = 1", "unknown table `weather`"),
        ("buildings = 3", "`buildings` has to be a table"),
        ("buildings.city = false", "can be changed, but not removed"),
        ("buildings.city.colour = 1", "buildings.city: unknown setting `colour`"),
        ("buildings.city.holds_troops = 1.5", "`1.5`, expected a whole number, 0 or more in `holds_troops`"),
        ("buildings.city.pays_trains = 3", "expected true or false in `pays_trains`"),
        ("buildings.city.build_seconds = 'soon'", "\"soon\", expected a number in `build_seconds`"),
        ("buildings.city.build_seconds = nan", "build_seconds is NaN"),
        ("buildings.city.price = 'level'", "price can't use `level`"),
        ("buildings.city.price = '2 +'", "missing at the end in the formula `2 +`"),
        ("buildings.city.guards = 3", "expected a table in `guards`"),
        ("buildings.city.guards.radius = 5", "missing setting `losses`"),
        ("buildings.post.guards.radius = 'x100'", "guards.radius is 3000, but has to be from 1 to 100"),
        ("buildings.city.shares_price_with = ['tower']", "there is no building `tower`"),
        ("buildings.tower.name = 'Tower'", "buildings.tower: missing setting `about`"),
        ("nukes.mirv.splits.into = 'mirv'", "names a nuke that also splits"),
        ("nukes.warhead.blast.half = 200", "splits.count is 350"),
        ("players.human.start_troops = [1, 2]", "or four: for Easy"),
        ("ships.warship.speed = 50", "ships.warship: speed is 50"),
        ("ships.warship.name = ''", "ships.warship: name has to be"),
        (&format!("{action} }}"), "actions.x: missing setting `does`"),
        (&format!("{action}, does = [{{}}] }}"), "an effect that does nothing"),
        (&format!("{action}, does = [{{ troops = 'owned' }}] }}"), "does.troops can't use `owned`"),
    ] {
        let error = modded(file).unwrap_err();
        assert!(error.contains(why), "{}: {error}", &file[..file.len().min(80)]);
    }
}

/// Holds troops, makes land hard to take, launches and intercepts nukes, trades, and both sends
/// trains and gets paid by them.
const CITADEL: &str = "
    [buildings.citadel]
    name = 'Citadel'
    about = 'Does everything'
    icon = 'city'
    badge = { corners = 0, size = 1 }
    price = '1000 * (owned + 1)'
    build_seconds = 1
    highest_level = 2
    holds_troops = 100_000
    harbor = true
    sends_trains = { radius = 60 }
    pays_trains = true
    guards = { radius = 10, losses = 2, time = 7 }
    launches = true
    intercepts = { range = 20 }
    reload_seconds = 3
    [buildings.annex]
    name = 'Annex'
    about = 'Trains stop here'
    icon = 'city'
    badge = { corners = 0, size = 1 }
    price = 0
    build_seconds = 0
    pays_trains = true";

#[test]
fn a_building_can_mix_any_abilities() {
    let mut w = match_with(CITADEL);
    let (citadel, annex) = (Kind(6), Kind(7));
    let max = w.max_troops(1);
    assert_eq!(w.can_build(1, citadel, at(50, 60)), Err("Needs a coast"));
    w.build(1, citadel, at(99, 60));
    w.build(2, citadel, at(150, 60));
    w.build(1, annex, at(60, 60));
    assert_eq!(tile::building(w.tiles[at(99, 60) as usize]), 7);
    assert_eq!(
        [(99, 60), (60, 60), (80, 60)].map(|(x, y)| w.kind_at(at(x, y))),
        [Some(citadel), Some(annex), None]
    );
    assert_eq!(w.price(1, citadel), 2000);
    run(&mut w, 15);
    assert_eq!(w.max_troops(1), max + 100_000);
    w.upgrade(1, at(99, 60));
    assert_eq!(w.can_upgrade(1, at(99, 60)), Err("No more levels"));

    // Where posts of different strength overlap, the stronger one counts for each.
    assert_eq!(w.guard(at(95, 60), 1), Some((2.0, 7.0)));
    w.build(1, Kind::POST, at(80, 60));
    run(&mut w, 50);
    assert_eq!(w.guard(at(95, 60), 1), Some((5.0, 7.0)));
    assert_eq!(w.guard(at(60, 60), 1), Some((5.0, 3.0)));

    // It launches, and the other side's one intercepts.
    let atom = |w: &mut World, x| {
        w.events.clear();
        w.step(&[Order::Nuke { player: 1, weapon: Weapon::ATOM, at: at(x, 60) }]);
        assert_eq!(w.nukes.len(), 1);
        run(w, 40);
        w.events.iter().any(|e| matches!(e, Event::Intercepted { .. }))
    };
    assert!(atom(&mut w, 165));
    assert!(!atom(&mut w, 235), "out of its range");

    // Trade ships and trains come and go.
    w.events.clear();
    run(&mut w, 3000);
    let paid = |x| w.events.iter().any(|e| matches!(e, Event::Income { at: a, .. } if *a == at(x, 60)));
    assert!(paid(150), "no trade");
    assert!(paid(60), "no trains");

    // Whoever takes it gets its cover, too.
    w.take(at(99, 60), 2);
    assert_eq!(w.kind_at(at(99, 60)), Some(citadel));
    fill(&mut w, 2, 98..99, 60..61);
    let guarded = |w: &World, x| w.tiles[at(x, 60) as usize] & tile::GUARDED != 0;
    assert!(guarded(&w, 98) && w.guard(at(98, 60), 2) == Some((2.0, 7.0)));
    w.take(at(80, 60), 2);
    assert_eq!(w.kind_at(at(80, 60)), None, "defence posts are razed");
    assert!(!guarded(&w, 97), "the first player's land has no cover left");
}

#[test]
fn each_kind_of_ship_keeps_its_own_numbers() {
    let mut w = match_with(
        "[ships.gunboat]
        name = 'Gunboat'
        about = 'Small and fast'
        icon = 'warship'
        price = '1000 * (owned + 1)'
        health = 100
        damage = 10
        reload_seconds = 1
        sight = 20
        patrol = 10
        speed = 3",
    );
    let gunboat = Ship(1);
    let sea = at(125, 60);
    w.build(1, Kind::PORT, at(99, 60));
    run(&mut w, 60);
    let order = |kind| Order::Warship { player: 1, kind, at: sea };
    w.step(&[order(gunboat), order(Ship::WARSHIP), order(gunboat), order(Ship(2))]);
    assert_eq!(w.warships.iter().map(|s| s.kind.0).collect::<Vec<_>>(), [1, 0, 1]);
    assert_eq!((w.warship_price(1, gunboat), w.warship_price(1, Ship::WARSHIP)), (3000, 500_000));
    assert_eq!(w.warships.iter().map(|s| w.max_health(s)).collect::<Vec<_>>(), [100.0, 1000.0, 100.0]);

    // Within a warship's sight, but not a gunboat's.
    let path = vec![at(125, 100); 90];
    w.boats.push(Boat { id: 900, path, player: 2, troops: 5_000, home: false });
    w.warships.iter_mut().for_each(|s| s.at = sea);
    w.move_warships();
    assert_eq!(w.warships.iter().map(|s| s.prey).collect::<Vec<_>>(), [None, Some(900), None]);
}

#[test]
fn actions_cost_gold_and_take_time() {
    let mut w = match_with(
        "[actions.draft]
        name = 'Draft'
        about = '10K more troops'
        icon = 'city'
        price = '1000 * (used + 1)'
        cooldown_seconds = 2
        does = [{ troops = 100_000 }]
        [actions.loan]
        name = 'Loan'
        about = 'Some gold'
        icon = 'city'
        does = [{ gold = 500 }]",
    );
    let (gold, draft) = (w.players[1].gold, Order::Act { player: 1, action: 0, at: 0 });
    w.players[1].troops = 50_000;
    w.apply(draft);
    assert_eq!((w.players[1].troops, w.players[1].gold), (150_000, gold - 1000));
    assert_eq!((w.can_act(1, 0), w.action_cooldown(1, 0)), (Err("Not ready yet"), 20));
    assert_eq!(w.action_price(1, 0), 2000);
    w.apply(draft);
    assert_eq!(w.players[1].troops, 150_000, "too early");
    w.tick += 20;
    // Only up to the maximum, and what's above that stays.
    let max = w.max_troops(1);
    w.players[1].troops = max - 5;
    w.apply(draft);
    assert_eq!(w.players[1].troops, max);
    w.tick += 20;
    w.players[1].troops = max + 5;
    assert_eq!(w.can_act(1, 0), Err("You have no room for more troops"));
    w.apply(Order::Act { player: 1, action: 1, at: 0 });
    assert_eq!((w.players[1].troops, w.players[1].gold), (max + 5, gold - 3000 + 500));

    (w.players[1].troops, w.players[1].gold) = (0, 2999);
    assert_eq!(w.can_act(1, 0), Err("Not enough gold"));
    w.apply(draft);
    assert_eq!((w.players[1].troops, w.players[1].gold), (0, 2999));
    assert_eq!(w.can_act(1, 2), Err("Not possible"));
    assert_eq!(w.can_act(0, 0), Err("Not possible"));
}

#[test]
fn the_example_gives_a_tenth_of_the_maximum() {
    let mut w = match_with(include_str!("../../../../mods/reinforcements/rules.toml"));
    (w.players[1].troops, w.players[1].gold) = (0, 100_000);
    w.apply(Order::Act { player: 1, action: 0, at: 0 });
    assert_eq!((w.players[1].troops, w.players[1].gold), (w.max_troops(1) / 10, 0));
    assert_eq!(w.action_cooldown(1, 0), 600);
}

#[test]
fn half_of_a_time_is_half() {
    let mut stack = Stack::default();
    stack.add("buildings.silo.reload_seconds = 'x0.5'\nmatch.truce_seconds = '+0.4'").expect("valid");
    let rules = stack.rules().expect("valid");
    assert_eq!((rules[Kind::SILO].reload_ticks(), crate::ticks(rules.game.truce_seconds)), (45, 54));
}
