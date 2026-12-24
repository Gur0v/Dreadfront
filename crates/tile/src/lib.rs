//! One map tile in a `u32`: the owner in the low 16 bits, the height in the next 8, the
//! building in the next 3, then the flags below. The simulation's array of these is uploaded
//! to the GPU as it is.
#![no_std]

/// Owner of land nobody holds.
pub const NOBODY: u32 = 0;
/// Heights below this are water.
pub const SEA: u32 = 100;
/// Water that boats can reach, not a lake.
pub const OCEAN: u32 = 1 << 27;
/// Land hit by a nuke and not taken since.
pub const FALLOUT: u32 = 1 << 28;
/// Somebody's defence post is in range.
pub const NEAR_POST: u32 = 1 << 29;
/// One of the posts in range is the tile owner's.
pub const GUARDED: u32 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Water,
    Plains,
    Highland,
    Mountain,
}

/// Where highland and mountain start.
pub const HIGHLAND: u32 = 120;
pub const MOUNTAIN: u32 = 138;

pub const fn terrain(tile: u32) -> Terrain {
    let h = height(tile);
    if h < SEA {
        Terrain::Water
    } else if h < HIGHLAND {
        Terrain::Plains
    } else if h < MOUNTAIN {
        Terrain::Highland
    } else {
        Terrain::Mountain
    }
}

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

/// The building on the tile, 0 for none and 7 for any that mods added.
pub const fn building(tile: u32) -> u32 {
    (tile >> 24) & 7
}

pub const fn with_building(tile: u32, building: u32) -> u32 {
    (tile & !(7 << 24)) | building << 24
}
