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
    assert_eq!(seen, Kind::ALL);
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
