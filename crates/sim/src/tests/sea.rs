use super::*;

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
        Order::Warship { player: 1, kind: Ship::WARSHIP, at: at(125, 60) },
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
fn warships_fire_one_shell_at_each_boat() {
    let mut w = cold_war();
    w.buy_warship(1, Ship::WARSHIP, at(125, 60));
    w.warships[0].at = at(125, 60);
    for id in 900..902 {
        let path = vec![at(145, id - 840); 60];
        w.boats.push(Boat { id, path, player: 2, troops: 5_000, home: false });
    }
    let mut fired = Vec::new();
    for _ in 0..50 {
        w.tick += 1;
        w.move_warships();
        for s in &w.shells {
            if !fired.contains(&(s.fired, s.ship)) {
                fired.push((s.fired, s.ship));
            }
        }
    }
    assert!(w.boats.is_empty(), "both sank");
    assert_eq!(fired.len(), 2, "{fired:?}");
    assert!(fired[1].0 - fired[0].0 >= 20, "it reloads: {fired:?}");
}

#[test]
fn warships_split_up_to_chase_trade_ships() {
    let mut w = cold_war();
    for y in [60, 62] {
        w.buy_warship(1, Ship::WARSHIP, at(125, y));
    }
    w.warships[0].at = at(110, 60);
    w.warships[1].at = at(118, 60);
    let trader = |id, x| TradeShip {
        id,
        player: 2,
        to: at(130, 5),
        path: vec![at(x, 60); 50].into(),
        step: 0,
        sailed: 30,
        captured: false,
    };
    // The second ship is nearer to both.
    w.trade = vec![trader(900, 130), trader(901, 140)];
    let prey = |w: &World| [w.warships[0].prey, w.warships[1].prey];
    w.move_warships();
    w.move_warships();
    assert_eq!(prey(&w), [Some(901), Some(900)], "one each");
    w.trade.pop();
    w.move_warships();
    assert_eq!(prey(&w), [None, Some(900)], "the other one keeps watch");
    w.warships[1].docking = true;
    w.warships[1].health = 100.0;
    w.move_warships();
    assert_eq!(prey(&w)[0], Some(900), "it takes over when the first goes for repairs");
}

/// Warships that have arrived at their posts, which is where they are.
fn station(w: &mut World, player: u32, spots: &[(u32, u32)]) {
    for &(x, y) in spots {
        w.buy_warship(player, Ship::WARSHIP, at(x, y));
        w.warships.last_mut().unwrap().at = at(x, y);
    }
}

#[test]
fn a_fleet_shoots_at_the_weakest_and_wastes_no_shells() {
    let mut w = cold_war();
    station(&mut w, 1, &[(110, 40), (110, 60), (110, 80)]);
    station(&mut w, 2, &[(112, 60), (140, 60)]);
    w.warships[4].health = 300.0;
    w.tick += 1;
    w.move_warships();
    let (near, weak) = (w.warships[3].id, w.warships[4].id);
    let shots = |ship| w.shells.iter().filter(|s| s.player == 1 && s.ship == ship).count();
    // A shell does 200 to 300.
    assert!((1..=2).contains(&shots(weak)), "no more than it takes");
    assert_eq!(shots(weak) + shots(near), 3, "the others shoot at the next one");
}

#[test]
fn warships_help_each_other_unless_they_would_lose() {
    let help = |foes: &[(u32, u32)]| {
        let mut w = cold_war();
        // The second is too far off to see the fight, but guards the same water.
        station(&mut w, 1, &[(125, 20), (60, 122)]);
        station(&mut w, 2, foes);
        for _ in 0..2 {
            w.tick += 1;
            w.move_warships();
        }
        let prey = w.warships[1].prey;
        w.warships[2..].iter().any(|s| Some(s.id) == prey)
    };
    assert!(help(&[(145, 5)]), "two against one");
    assert!(!help(&[(145, 5), (143, 5), (141, 5), (139, 5)]), "two against four");
}

#[test]
fn a_new_order_comes_before_a_fight() {
    let mut w = cold_war();
    station(&mut w, 1, &[(125, 20)]);
    station(&mut w, 2, &[(125, 5)]);
    w.order_warship(1, w.warships[0].id, at(125, 122));
    for _ in 0..40 {
        w.tick += 1;
        w.warships.iter_mut().for_each(|s| s.health = 1000.0);
        w.move_warships();
    }
    assert!(w.warships[0].at / W >= 55, "it sails on");
    assert!(w.warships[0].prey.is_some(), "and shoots on the way");
}

#[test]
fn warships_cut_trade_ships_off() {
    let mut w = cold_war();
    station(&mut w, 1, &[(125, 60)]);
    // It passes by from north to south, faster to meet than to follow.
    let path: Vec<u32> = (5..120).map(|y| at(140, y)).collect();
    let trader = |step| TradeShip {
        id: 900,
        player: 2,
        to: at(130, 5),
        path: path.clone().into(),
        step,
        sailed: 30,
        captured: false,
    };
    w.trade = vec![trader(0)];
    let (_, catch) = w.meet_trader(&w.warships[0], &w.trade[0]).expect("it gets there in time");
    assert!(catch / W > 5, "ahead of the trade ship");
    w.trade = vec![trader(path.len() - 1)];
    w.tick += 1;
    w.move_warships();
    assert_eq!(w.warships[0].prey, None, "it's in port before anyone gets there");
}

/// A boat of player 2 on its way to player 1's coast at the given height.
fn landing(w: &mut World, y: u32, from: u32) -> u32 {
    let id = w.id();
    let path = (99..=from).map(|x| at(x, y)).collect();
    w.boats.push(Boat { id, player: 2, troops: 5_000, home: false, path });
    id
}

#[test]
fn warships_catch_trade_ships_while_they_reload() {
    let mut w = cold_war();
    station(&mut w, 1, &[(110, 60)]);
    let path: Vec<u32> = (100..149).rev().map(|x| at(x, 20)).collect();
    w.trade = vec![TradeShip {
        id: 900,
        player: 2,
        to: at(130, 5),
        path: path.into(),
        step: 0,
        sailed: 30,
        captured: false,
    }];
    let boat = landing(&mut w, 100, 148);
    w.warships[0].loaded = w.tick + 5;
    w.tick += 1;
    w.move_warships();
    assert_eq!((w.warships[0].prey, w.warships[0].errand), (Some(boat), Some(900)));
}

#[test]
fn a_fight_comes_before_boats_headed_elsewhere() {
    let mut w = cold_war();
    station(&mut w, 1, &[(110, 60)]);
    station(&mut w, 2, &[(140, 60)]);
    let boat = landing(&mut w, 100, 148);
    let target = |w: &mut World| {
        w.shells.clear();
        w.warships[0].loaded = w.tick;
        w.tick += 1;
        w.move_warships();
        w.warships[0].prey
    };
    assert_eq!(target(&mut w), Some(boat), "it's headed for the player's own land");
    w.boats[0].home = true;
    assert_eq!(target(&mut w), Some(w.warships[1].id));
}

#[test]
fn warships_defend_the_coast_but_stay_near_their_post() {
    // One island on the left, and far more sea to the right than a warship watches.
    let wide = 700;
    let land = |x, y| (10..60).contains(&x) && (10..190).contains(&y);
    let tiles = (0..wide * 200).map(|t| tile::new(if land(t % wide, t / wide) { 110 } else { 50 }));
    let mut w = World::on(Rules::base(), wide, tiles.collect(), &[Role::Human; 2]);
    let spot = |x, y| y * wide + x;
    (10..190).for_each(|y| (10..60).for_each(|x| w.take(spot(x, y), 1)));
    w.players[1].gold = 100_000_000;
    w.build(1, Kind::PORT, spot(59, 100));
    w.buildings[0].done = 0;
    w.tick = 100;
    let goes = |w: &mut World, post: u32, health: f64| {
        w.warships.clear();
        w.buy_warship(1, Ship::WARSHIP, post);
        (w.warships[0].at, w.warships[0].health) = (post, health);
        let path = (59..=360).map(|x| spot(x, 20)).collect();
        w.boats = vec![Boat { id: 900, player: 2, troops: 5_000, home: false, path }];
        w.tick += 1;
        w.move_warships();
        w.warships[0].errand == Some(900)
    };
    assert!(goes(&mut w, spot(250, 190), 1000.0));
    assert!(goes(&mut w, spot(250, 190), 500.0), "before it goes for repairs");
    assert!(!goes(&mut w, spot(650, 190), 1000.0), "that would take it too far from its post");
}

#[test]
fn a_damaged_warship_patrols_on_once_its_last_port_is_gone() {
    let mut w = cold_war();
    w.step(&[Order::Warship { player: 1, kind: Ship::WARSHIP, at: at(125, 60) }]);
    w.warships[0].health = 100.0;
    run(&mut w, 1);
    assert!(w.warships[0].docking);
    let ports: Vec<u32> =
        w.buildings.iter().filter(|b| b.kind == Kind::PORT && w.owner(b.at) == 1).map(|b| b.at).collect();
    ports.into_iter().for_each(|p| w.take(p, 2));
    run(&mut w, 1);
    assert!(!w.warships[0].docking);
}

#[test]
fn ships_find_the_way_the_slow_search_does() {
    let mut w = World::new(Rules::base(), 512, 256, 3, Difficulty::Easy, &[]);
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

#[test]
fn mods_set_what_a_recalled_boat_loses() {
    let mut w = humans();
    std::rc::Rc::make_mut(&mut w.rules).troops.lost_in_retreat = 0.0;
    fill(&mut w, 1, 92..100, 55..65);
    w.sail(1, at(170, 60), 10_000);
    let (boat, home) = (w.boats[0].id, w.players[1].troops);
    (0..10).for_each(|_| w.move_boats());
    w.recall(1, boat);
    (0..30).for_each(|_| w.move_boats());
    assert_eq!((w.boats.len(), w.players[1].troops), (0, home + 10_000));
}

#[test]
fn ships_go_straight_over_open_water() {
    let mut w = humans();
    let way = w.sea_way(at(110, 60), at(140, 75)).expect("open water");
    assert_eq!((way.len(), way[0], way[30]), (31, at(140, 75), at(110, 60)));
    assert!(way.windows(2).all(|s| w.distance(s[0], s[1]) <= 2));
}
