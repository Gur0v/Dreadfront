//! One map tile in a `u32`: the owner in the low 16 bits, the height in the next 8.
//! The simulation's array of these is uploaded to the GPU as it is.
#![no_std]

/// Owner of land nobody holds.
pub const NOBODY: u32 = 0;
/// Heights below this are water.
pub const SEA: u32 = 100;

pub const fn new(height: u32) -> u32 {
    height << 16
}

pub const fn owner(tile: u32) -> u32 {
    tile & 0xffff
}

pub const fn with_owner(tile: u32, owner: u32) -> u32 {
    (tile & !0xffff) | owner
}

pub const fn height(tile: u32) -> u32 {
    (tile >> 16) & 0xff
}

pub const fn is_land(tile: u32) -> bool {
    height(tile) >= SEA
}
