use super::*;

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
