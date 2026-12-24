use super::*;

#[test]
fn nukes_scorch_and_sams_stop_them() {
    let mut w = cold_war();
    w.players[2].troops = w.max_troops(2);
    let (tiles, troops) = (w.players[2].tiles, w.players[2].troops);
    let atom = Order::Nuke { player: 1, weapon: Weapon::ATOM, at: at(200, 60) };
    w.step(&[atom, atom]);
    assert_eq!(w.nukes.len(), 1, "one tube fires once until it reloads");
    run(&mut w, 60);
    assert!(w.nukes.is_empty());
    let lost = tiles - w.players[2].tiles;
    assert!((500..2200).contains(&lost), "{lost} tiles lost");
    assert_eq!(w.fallout, lost);
    assert!(w.players[2].troops < troops);

    w.build(2, Kind::SAM, at(220, 60));
    run(&mut w, 310);
    let tiles = w.players[2].tiles;
    w.step(&[Order::Nuke { player: 1, weapon: Weapon::HYDROGEN, at: at(200, 60) }]);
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
    w.step(&[Order::Nuke { player: 1, weapon: Weapon::MIRV, at: at(200, 60) }]);
    run(&mut w, 100);
    assert!(w.players[2].tiles < 8_000, "{} tiles left", w.players[2].tiles);
    assert_eq!(w.weapon_price(Weapon::MIRV), 40_000_000);
}

#[test]
fn nukes_arch_up_the_map() {
    for (from, to) in [((20.0, 200.0), (300.0, 200.0)), ((300.0, 180.0), (20.0, 240.0))] {
        let path = arc(from, to, 10.0);
        let line = |x: f64| from.1 + (to.1 - from.1) * (x - from.0) / (to.0 - from.0);
        assert!(path.iter().all(|&(x, y)| y as f64 <= line(x as f64)), "{path:?}");
    }
}
