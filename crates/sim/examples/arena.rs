//! Lets two kinds of nations fight over the same maps, with the same bonuses for both:
//! `cargo run --release -p sim --example arena -- impossible easy`.
//! Easy is the simple AI, thinking as fast as Impossible does. Pass the number of maps and the
//! minutes to play as well, 20 and 15 by default. Every map is played twice, with sides swapped.
#![expect(clippy::disallowed_methods, reason = "it measures time")]
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use sim::{Difficulty, Role, Rules, TICKS_PER_SECOND, World};

const NATIONS: usize = 12;

/// The first side's share of all nations' land, whether it has the largest nation, its survivors
/// and the other side's.
fn play(seed: u32, sides: [Difficulty; 2], swap: u32, minutes: u32) -> [f64; 4] {
    let roles = [vec![Role::Nation; NATIONS], vec![Role::Tribe; 60]].concat();
    let mut world = World::new(Rules::base(), 1024, 512, seed, Difficulty::Impossible, &roles);
    let side = |id: usize| (id as u32 + swap) as usize % 2;
    for id in 1..=NATIONS {
        world.players[id].skill = sides[side(id)];
    }
    while world.winner.is_none() && world.tick < minutes * 60 * TICKS_PER_SECOND {
        world.step(&[]);
        world.changed.clear();
        world.events.clear();
    }
    let (mut land, mut alive) = ([0.0; 2], [0.0; 2]);
    for id in 1..=NATIONS {
        land[side(id)] += world.players[id].tiles as f64;
        alive[side(id)] += world.players[id].alive() as u32 as f64;
    }
    let first = (1..=NATIONS).max_by_key(|&id| world.players[id].tiles).expect("nations");
    [land[0] / (land[0] + land[1]), (side(first) == 0) as u32 as f64, alive[0], alive[1]]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let skill = |i: usize, or| {
        let named =
            |n: &String| Difficulty::ALL.into_iter().find(|d| format!("{d:?}").eq_ignore_ascii_case(n));
        args.get(i).map_or(or, |n| named(n).expect("easy, medium, hard or impossible"))
    };
    let number = |i: usize, or| args.get(i).map_or(or, |n| n.parse().expect("a whole number"));
    let sides = [skill(0, Difficulty::Impossible), skill(1, Difficulty::Easy)];
    let (maps, minutes): (u32, u32) = (number(2, 20), number(3, 15));
    let (start, next) = (Instant::now(), AtomicU32::new(0));
    let work = || {
        let games =
            std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|&n| n < 2 * maps));
        games.map(|n| play(100 + n / 2, sides, n % 2, minutes)).collect::<Vec<_>>()
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2).max(1));
    let games: Vec<[f64; 4]> = std::thread::scope(|s| {
        let all: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        all.into_iter().flat_map(|t| t.join().expect("a match")).collect()
    });
    let count = games.len() as f64;
    let mean = |i: usize| games.iter().map(|g| g[i]).sum::<f64>() / count;
    let spread = (games.iter().map(|g| (g[0] - mean(0)).powi(2)).sum::<f64>() / count / (count - 1.0)).sqrt();
    println!(
        "{:?} against {:?}: {:.1}% of the land (give or take {:.1}), largest in {:.0}% of {count} matches, \
         {:.1} against {:.1} of {} alive, {:.0?}",
        sides[0],
        sides[1],
        mean(0) * 100.0,
        spread * 100.0,
        mean(1) * 100.0,
        mean(2),
        mean(3),
        NATIONS / 2,
        start.elapsed()
    );
}
