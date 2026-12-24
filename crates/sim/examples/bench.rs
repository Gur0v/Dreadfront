//! Times a full match with only computer players: `cargo run --release -p sim --example bench`.
//! Pass the minutes to play, the map's seed and the difficulty from 0 to 3; 10, 1 and 3 by default.
#![expect(clippy::disallowed_methods, reason = "it measures time")]
use std::time::Instant;

use sim::{Difficulty, Role, Rules, TICKS_PER_SECOND, World};

fn main() {
    let number = |i, or| std::env::args().nth(i).map_or(or, |n| n.parse().expect("a whole number"));
    let (minutes, seed): (u32, u32) = (number(1, 10), number(2, 1));
    let difficulty = Difficulty::ALL[number(3, 3) as usize];
    let roles: Vec<Role> = [vec![Role::Nation; 70], vec![Role::Tribe; 400]].concat();
    let start = Instant::now();
    let mut world = World::new(Rules::base(), 2048, 1024, seed, difficulty, &roles);
    println!("start in {:?}: {} of {} tiles are land", start.elapsed(), world.land, world.tiles.len());
    let mut times = Vec::new();
    for tick in 1..=minutes * 60 * TICKS_PER_SECOND {
        let start = Instant::now();
        world.step(&[]);
        world.changed.clear();
        world.events.clear();
        times.push(start.elapsed());
        if tick.is_multiple_of(60 * TICKS_PER_SECOND) {
            let alive = |role| world.players.iter().filter(|p| p.role == role && p.alive()).count();
            let best = world.players.iter().max_by_key(|p| p.tiles).expect("players");
            let owned: u64 = world.players.iter().map(|p| p.tiles).sum();
            println!(
                "{:>3} min: {:>2} nations, {:>3} tribes, {:>3}% owned, best {:>4.1}% with {}K troops and {}K gold, \
                 {} buildings, {} traders, {} trains, {} warships, {} nukes",
                tick / 600,
                alive(Role::Nation),
                alive(Role::Tribe),
                owned * 100 / world.land,
                best.tiles as f64 / world.land as f64 * 100.0,
                best.troops / 10_000,
                best.gold / 1000,
                world.buildings.len(),
                world.trade.len(),
                world.trains.len(),
                world.warships.len(),
                world.nukes.len(),
            );
        }
    }
    times.sort();
    let at = |percent: usize| times[(times.len() - 1) * percent / 100];
    println!("tick median {:?}, p99 {:?}, worst {:?}", at(50), at(99), at(100));
    let share = |kind| {
        let count = world.tiles.iter().filter(|t| tile::terrain(**t) == kind).count();
        count * 100 / world.land as usize
    };
    println!("{}% highland, {}% mountain", share(tile::Terrain::Highland), share(tile::Terrain::Mountain));
    println!("checksum {:016x}", world.checksum());
}
