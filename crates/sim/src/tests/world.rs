use super::*;

#[test]
fn same_start_same_world() {
    assert_eq!(match_of_bots(1, 1500).checksum(), match_of_bots(1, 1500).checksum());
    assert_ne!(match_of_bots(1, 1500).checksum(), match_of_bots(2, 1500).checksum());
}

#[test]
fn time_waits_for_humans_to_spawn() {
    let mut w = World::new(Rules::base(), 512, 256, 1, Difficulty::Easy, &[Role::Human, Role::Nation]);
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
            Order::Build { player, kind: Kind::PORT, at },
            Order::Upgrade { player, at },
            Order::Demolish { player, at },
            Order::Nuke { player, weapon: Weapon::ATOM, at },
            Order::Warship { player, kind: Ship::WARSHIP, at },
            Order::MoveWarship { player, ship: other, at },
            Order::Ally { player, with: other },
            Order::Refuse { player, from: other },
            Order::Betray { player, ally: other },
            Order::Give { player, to: other, troops: 1, gold: 1 },
            Order::Embargo { player, on: other, stop: true },
            Order::Target { player, who: other },
            Order::Act { player, action: 0, at },
        ]);
    }
    orders.push(Order::Nuke { player: 1, weapon: Weapon::WARHEAD, at: at(200, 60) });
    orders.extend([
        Order::Build { player: 1, kind: Kind(6), at: at(50, 60) },
        Order::Nuke { player: 1, weapon: Weapon(4), at: at(200, 60) },
        Order::Warship { player: 1, kind: Ship(1), at: at(125, 60) },
    ]);
    w.step(&orders);
    same.step(&[]);
    assert_eq!(w.checksum(), same.checksum());
    assert!(w.embargoes.is_empty() && w.requests.is_empty() && w.targets.is_empty());
}
