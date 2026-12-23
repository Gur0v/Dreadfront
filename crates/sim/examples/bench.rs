//! Times the simulation on a huge map: `cargo run --release -p sim --example bench`.
use std::time::{Duration, Instant};

fn main() {
    let start = Instant::now();
    let mut world = sim::World::new(4096, 2048, 64, 1);
    println!("generate 8M tiles: {:?}", start.elapsed());
    let mut times: Vec<Duration> = (0..3000)
        .map(|_| {
            let start = Instant::now();
            let orders = world.bot_orders(1..=64);
            world.step(&orders);
            world.changed.clear();
            start.elapsed()
        })
        .collect();
    times.sort();
    let owned: u64 = world.players.iter().map(|p| p.tiles).sum();
    println!("tick median {:?}, p99 {:?}, worst {:?}", times[1500], times[2970], times[2999]);
    println!("{owned} tiles owned, checksum {:016x}", world.checksum());
}
