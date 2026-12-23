//! Generates an island map from integer value noise.

pub fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ seed;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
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

pub fn generate(width: u32, height: u32, seed: u32) -> Vec<u32> {
    let mut tiles = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let sum = noise(x, y, 128, seed) * 8
                + noise(x, y, 48, seed ^ 1) * 5
                + noise(x, y, 16, seed ^ 2) * 2
                + noise(x, y, 6, seed ^ 3);
            // Sink the rim so the map ends in water.
            let rim = x.min(y).min(width - 1 - x).min(height - 1 - y);
            let sink = 48u32.saturating_sub(rim) * 4;
            tiles.push(tile::new((sum / 16).saturating_sub(sink)));
        }
    }
    tiles
}
