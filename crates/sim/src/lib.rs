//! The rules of Dreadfront. Every machine in a match runs this on the same orders and must
//! end up with the same world: no clocks, no randomness from outside, and only the float
//! operations that round the same everywhere (see `math`).

#![warn(clippy::iter_over_hash_type)]

mod ai;
mod chart;
mod combat;
mod diplomacy;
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
mod units;
mod world;

pub use combat::Attack;
pub use diplomacy::{ALLIANCE_TICKS, Alliance, RENEW_TICKS, Request};
pub use navy::{Boat, Shell, TradeShip, Warship};
pub use nukes::{Interceptor, Nuke, arc};
pub use order::{Event, Order};
pub use player::{Difficulty, Player, Role};
pub use rail::{Rail, Train};
pub use rules::{
    ActionRules, Badge, Blast, BuildingRules, Kind, NukeRules, Rules, Ship, ShipRules, Stack, Weapon, ticks,
};
pub use units::Building;
pub use world::World;

pub const TICKS_PER_SECOND: u32 = 10;

#[cfg(test)]
mod tests;
