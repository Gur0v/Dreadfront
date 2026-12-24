use super::*;

#[test]
fn counts_match_the_map() {
    let mut w = match_of_bots(3, 3000);
    // Everyone gets posts at their borders; some are lost to the fights that follow.
    for player in 1..w.players.len() as u32 {
        w.players[player as usize].gold += 10_000_000;
        for at in w.edge(player).step_by(40).take(5).collect::<Vec<_>>() {
            w.step(&[Order::Build { player, kind: Kind::POST, at }]);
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
    let posts: Vec<u32> = w.buildings.iter().filter(|b| b.kind == Kind::POST).map(|b| b.at).collect();
    assert!(!posts.is_empty());
    for t in 0..w.tiles.len() as u32 {
        let near = || posts.iter().filter(|&&p| w.distance(p, t) <= 30 * 30);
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

/// Fights and growth go as fast as measured in `OpenFront`: (tick, tiles, attacking, at home).
#[test]
fn pace() {
    let field = |size: u32, roles: &[Role]| {
        let rim = |v: u32| v < 4 || v >= size - 4;
        let height = |t: u32| if rim(t % size) || rim(t / size) { 50 } else { 110 };
        let mut w =
            World::on(Rules::base(), size, (0..size * size).map(|t| tile::new(height(t))).collect(), roles);
        w.tick = TRUCE;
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
