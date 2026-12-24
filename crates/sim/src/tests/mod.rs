//! Small worlds to try the rules on.

mod ai;
mod buildings;
mod diplomacy;
mod effects;
mod land;
mod nukes;
mod rules;
mod sea;
mod world;

use crate::*;

const W: u32 = 256;
/// Ticks before anyone can be attacked.
const TRUCE: u32 = 50;

fn at(x: u32, y: u32) -> u32 {
    y * W + x
}

/// Two islands of plains, x 10..100 and x 150..240, with player 1 on the first and player 2
/// on the second.
fn islands(roles: [Role; 2]) -> World {
    let land = |x, y| (10..118).contains(&y) && ((10..100).contains(&x) || (150..240).contains(&x));
    let tiles = (0..W * 128).map(|t| tile::new(if land(t % W, t / W) { 110 } else { 50 })).collect();
    let mut w = World::on(Rules::base(), W, tiles, &roles);
    w.spawn(1, at(90, 60));
    w.spawn(2, at(160, 60));
    w.tick = TRUCE;
    w
}

fn humans() -> World {
    islands([Role::Human; 2])
}

fn run(w: &mut World, ticks: u32) {
    (0..ticks).for_each(|_| w.step(&[]));
}

fn fill(w: &mut World, player: u32, xs: std::ops::Range<u32>, ys: std::ops::Range<u32>) {
    for y in ys {
        xs.clone().for_each(|x| w.take(at(x, y), player));
    }
}

fn match_of_bots(seed: u32, ticks: u32) -> World {
    let roles = [vec![Role::Nation; 6], vec![Role::Tribe; 12]].concat();
    let mut w = World::new(Rules::base(), 512, 256, seed, Difficulty::Medium, &roles);
    run(&mut w, ticks);
    w
}

/// Both islands full, both players rich, a port and a silo each.
fn cold_war() -> World {
    let mut w = humans();
    fill(&mut w, 1, 10..100, 10..118);
    fill(&mut w, 2, 150..240, 10..118);
    for (player, x) in [(1, 95), (2, 155)] {
        w.players[player as usize].gold = 100_000_000;
        w.build(player, Kind::PORT, at(x, 60));
        w.build(player, Kind::SILO, at(x, 90));
    }
    run(&mut w, 110);
    w
}
