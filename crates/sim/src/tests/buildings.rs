use super::*;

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
