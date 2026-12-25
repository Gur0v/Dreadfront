//! The rules of Dreadfront. The same orders must give the same world on every machine: no clocks,
//! no randomness from outside, and only the float operations that round the same everywhere (see
//! `math`).

#![warn(clippy::iter_over_hash_type)]

mod ai;
mod chart;
mod combat;
mod diplomacy;
mod effects;
mod formula;
mod land;
mod map;
mod math;
mod navy;
mod nukes;
mod order;
mod player;
mod rail;
mod rules;
mod script;
mod units;
mod world;

pub use ai::{AT_ONCE, Brain, CHOICES, Choice, Eyes, MOVE, Net, SELF};
pub use combat::Attack;
pub use diplomacy::{ALLIANCE_TICKS, Alliance, RENEW_TICKS, Request};
pub use effects::{
    Aim, Boost, BoostRules, Effect, EventRules, Happened, Line, MOST_LINES, MarkRules, Marker, Message,
    Panel, Stat, When, Whom,
};
pub use map::paint as paint_map;
pub use navy::{Boat, Shell, TradeShip, Warship};
pub use nukes::{Interceptor, Nuke, arc};
pub use order::{Event, Order};
pub use player::{Difficulty, Player, Role};
pub use rail::{Rail, TRAIN_SPEED, Train};
pub use rules::{
    ActionRules, Badge, Blast, BuildingRules, Ids, Kind, MOST_TILES, MapRules, NukeRules, Rules, Ship,
    ShipRules, Stack, Weapon, ticks,
};
pub use script::{Guarded, Script};
pub use units::Building;
pub use world::World;

pub const TICKS_PER_SECOND: u32 = 10;

/// Which build this is; see `build.rs`.
pub const BUILD: &std::ffi::CStr =
    match std::ffi::CStr::from_bytes_with_nul(concat!(env!("SIM_BUILD"), "\0").as_bytes()) {
        Ok(build) => build,
        Err(_) => panic!("a build is one line of text"),
    };

#[cfg(test)]
mod tests;
