//! Maps: islands from integer value noise, or whatever a picture shows.

use crate::MapRules;

pub fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ seed;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// The tiles left, right, above and below, as far as the map goes.
pub fn neighbors(at: u32, width: u32, size: u32) -> impl Iterator<Item = u32> {
    let x = at % width;
    [
        (x > 0).then(|| at - 1),
        (x + 1 < width).then_some(at + 1),
        (at >= width).then(|| at - width),
        (at + width < size).then_some(at + width),
    ]
    .into_iter()
    .flatten()
}

/// Smooth noise in 0..=255 with one lattice point every `cell` tiles.
fn noise(x: u32, y: u32, cell: u32, seed: u32) -> u32 {
    let ease = |v: u32| {
        let t = v * 256 / cell;
        t * t * (768 - 2 * t) / 65536
    };
    let at = |dx, dy| hash(x / cell + dx, y / cell + dy, seed) & 0xff;
    let mix = |a, b, t| (a * (256 - t) + b * t) / 256;
    let (tx, ty) = (ease(x % cell), ease(y % cell));
    mix(mix(at(0, 0), at(1, 0), tx), mix(at(0, 1), at(1, 1), tx), ty)
}

/// Continents, with hills on them. About a third of a big map is land.
pub fn generate(width: u32, height: u32, seed: u32, rules: &MapRules) -> Vec<u32> {
    // Small maps get small continents.
    let scale = (width.min(height) / 4).clamp(48, 256) * rules.continents / 100;
    let mut tiles = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let sum = noise(x, y, scale, seed) * 7
                + noise(x, y, scale / 3, seed ^ 1) * 5
                + noise(x, y, scale / 9, seed ^ 2) * 3
                + noise(x, y, 6, seed ^ 3);
            // Sink the rim so the map ends in water.
            let rim = x.min(y).min(width - 1 - x).min(height - 1 - y);
            let sink = 48u32.saturating_sub(rim) * 4;
            // The coast sits at 146: that's where a third of the noise is higher.
            let h = (sum / 16) as i32 - (sink + 46) as i32 + rules.land;
            tiles.push(tile::new(h.clamp(0, 255) as u32));
        }
    }
    tiles
}

/// A map from a picture's pixels, as red, green, blue and alpha. Whatever is bluish, see-through or
/// darker than a quarter is water; from there to white, land gets higher.
pub fn paint(width: u32, pixels: &[[u8; 4]]) -> Vec<u32> {
    let height = pixels.len() as u32 / width;
    (0..width * height)
        .map(|at| {
            let (x, y) = (at % width, at / width);
            // Maps end in water.
            let rim = x.min(y).min(width - 1 - x).min(height - 1 - y) < 2;
            let [r, g, b, a] = pixels[at as usize].map(u32::from);
            let light = (r * 3 + g * 6 + b) / 10;
            let water = rim || a < 128 || light < 64 || b > r + 10 && b > g + 10;
            // Plains for the darkest third of the land, mountains for the lightest.
            tile::new(match light {
                _ if water => tile::SEA - 25 - (255 - light.max(64)) / 8,
                64..128 => tile::SEA + (light - 64) * (tile::HIGHLAND - tile::SEA) / 64,
                128..192 => tile::HIGHLAND + (light - 128) * (tile::MOUNTAIN - tile::HIGHLAND) / 64,
                _ => tile::MOUNTAIN + (light - 192),
            })
        })
        .collect()
}

/// Flags the water connected to the map's corner as ocean; the rest is lakes.
pub fn mark_ocean(tiles: &mut [u32], width: u32) {
    let size = tiles.len() as u32;
    let mut reached = vec![0u32];
    while let Some(at) = reached.pop() {
        let t = &mut tiles[at as usize];
        if tile::is_land(*t) || *t & tile::OCEAN != 0 {
            continue;
        }
        *t |= tile::OCEAN;
        reached.extend(neighbors(at, width, size));
    }
}
