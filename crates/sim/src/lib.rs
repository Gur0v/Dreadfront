//! The rules of Dreadfront. Every machine in a match runs this on the same orders and must
//! end up with the same world: no clocks, no randomness from outside, and only the float
//! operations that round the same everywhere (see `math`).

#![warn(clippy::iter_over_hash_type)]

mod ai;
mod chart;
mod combat;
mod diplomacy;
mod land;
mod map;
mod math;
mod navy;
mod nukes;
mod order;
mod player;
mod rail;
mod units;
mod world;

pub use combat::Attack;
pub use diplomacy::{ALLIANCE_TICKS, Alliance, RENEW_TICKS, Request};
pub use navy::{Boat, MAX_BOATS, Shell, TradeShip, WARSHIP_HEALTH, Warship};
pub use nukes::{Interceptor, Nuke, SILO_RELOAD, Weapon, arc, sam_range};
pub use order::{Event, Order};
pub use player::{Difficulty, Player, Role};
pub use rail::{Rail, Train};
pub use units::{Building, DEMOLITION_TICKS, Kind, POST_RADIUS, RAIL_RADIUS};
pub use world::World;

pub const TICKS_PER_SECOND: u32 = 10;
const IMMUNE_TICKS: u32 = 5 * TICKS_PER_SECOND;
const TIME_LIMIT: u32 = 170 * 60 * TICKS_PER_SECOND;

#[cfg(test)]
mod tests;
