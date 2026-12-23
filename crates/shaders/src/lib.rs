//! Everything that runs on the GPU. Built twice: to SPIR-V by the game's build script, and
//! as a normal crate so the game can use the same types and constants.
#![no_std]

use bytemuck::{Pod, Zeroable};
use spirv_std::glam::{UVec2, UVec3, Vec2, Vec3, Vec4, vec3};
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::spirv;

/// Jumps of the flood passes, in order. Their sum is how far border glow reaches, in tiles.
pub const JUMPS: [u32; 5] = [16, 8, 4, 2, 1];
pub const WORKGROUP: u32 = 8;

const NO_SEED: u32 = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct View {
    /// The world position in the middle of the screen, in tiles.
    pub center: Vec2,
    /// In pixels.
    pub screen: Vec2,
    pub map: UVec2,
    /// Pixels per tile.
    pub zoom: f32,
    pub time: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Flood {
    pub map: UVec2,
    pub jump: u32,
    pub pad: u32,
}

/// Marks the tiles on a border between owners, where the flood starts.
#[spirv(compute(threads(8, 8)))]
pub fn seed(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] flood: &Flood,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] tiles: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] seeds: &mut [u32],
) {
    let (w, h) = (flood.map.x, flood.map.y);
    if id.x >= w || id.y >= h {
        return;
    }
    let at = id.y * w + id.x;
    let me = tile::owner(tiles[at as usize]);
    let mut border = false;
    if me != tile::NOBODY {
        border |= id.x > 0 && tile::owner(tiles[(at - 1) as usize]) != me;
        border |= id.x + 1 < w && tile::owner(tiles[(at + 1) as usize]) != me;
        border |= id.y > 0 && tile::owner(tiles[(at - w) as usize]) != me;
        border |= id.y + 1 < h && tile::owner(tiles[(at + w) as usize]) != me;
    }
    seeds[at as usize] = if border { at } else { NO_SEED };
}

/// One jump-flood pass: each tile keeps the nearest border tile its far neighbors know of.
#[spirv(compute(threads(8, 8)))]
pub fn flood(
    #[spirv(global_invocation_id)] id: UVec3,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] flood: &Flood,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] from: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] to: &mut [u32],
) {
    let (w, h) = (flood.map.x, flood.map.y);
    if id.x >= w || id.y >= h {
        return;
    }
    let mut best = NO_SEED;
    let mut best_dist = i32::MAX;
    let mut i = 0;
    while i < 9 {
        let x = id.x as i32 + (i % 3 - 1) * flood.jump as i32;
        let y = id.y as i32 + (i / 3 - 1) * flood.jump as i32;
        if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
            let seed = from[(y as u32 * w + x as u32) as usize];
            if seed != NO_SEED {
                let dx = (seed % w) as i32 - id.x as i32;
                let dy = (seed / w) as i32 - id.y as i32;
                let dist = dx * dx + dy * dy;
                if dist < best_dist {
                    best = seed;
                    best_dist = dist;
                }
            }
        }
        i += 1;
    }
    to[(id.y * w + id.x) as usize] = best;
}

/// One triangle that covers the screen.
#[spirv(vertex)]
pub fn screen_vs(#[spirv(vertex_index)] i: u32, #[spirv(position)] out: &mut Vec4) {
    let x = ((i << 1) & 2) as f32;
    let y = (i & 2) as f32;
    *out = Vec4::new(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

fn player_color(owner: u32) -> Vec3 {
    // Hues a golden angle apart stay distinct however many players there are.
    let hue = owner as f32 * 0.618_034 - 0.6;
    let wave = |shift: f32| 0.5 + 0.5 * ((hue + shift) * core::f32::consts::TAU).cos();
    vec3(wave(0.0), wave(0.667), wave(0.333))
}

#[spirv(fragment)]
pub fn map_fs(
    #[spirv(frag_coord)] pixel: Vec4,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] view: &View,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] tiles: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] seeds: &[u32],
    out: &mut Vec4,
) {
    let px = Vec2::new(pixel.x, pixel.y);
    let world = view.center + (px - view.screen * 0.5) / view.zoom;
    let (w, h) = (view.map.x, view.map.y);
    if world.x < 0.0 || world.y < 0.0 || world.x >= w as f32 || world.y >= h as f32 {
        *out = Vec4::new(0.002, 0.003, 0.006, 1.0);
        return;
    }
    let (x, y) = (world.x as u32, world.y as u32);
    let at = y * w + x;
    let here = tiles[at as usize];
    let height = tile::height(here) as f32;

    let color = if tile::is_land(here) {
        // Light from the top left.
        let right = tile::height(tiles[(y * w + (x + 1).min(w - 1)) as usize]) as f32;
        let below = tile::height(tiles[((y + 1).min(h - 1) * w + x) as usize]) as f32;
        let slope = (height - right + height - below) * 0.06;
        let rise = (height - tile::SEA as f32) / 110.0;
        let ground = vec3(0.035, 0.036, 0.042).lerp(vec3(0.16, 0.15, 0.15), rise.clamp(0.0, 1.0));
        let light = (1.0 + slope).clamp(0.55, 1.6);

        let owner = tile::owner(here);
        if owner == tile::NOBODY {
            ground * light
        } else {
            let paint = player_color(owner);
            let mut glow = 0.0;
            let seed = seeds[at as usize];
            if seed != NO_SEED {
                let border = Vec2::new((seed % w) as f32 + 0.5, (seed / w) as f32 + 0.5);
                let dist = (world - border).length();
                let pulse = 0.85 + 0.15 * (view.time * 2.0 - dist * 0.5).sin();
                glow = (-dist * 0.22).exp() * pulse;
            }
            (ground * 0.6 + paint * 0.10) * light + paint * glow * 0.75
        }
    } else {
        let depth = (height / tile::SEA as f32).clamp(0.0, 1.0);
        let swell = (world.x * 0.21 + view.time * 0.7).sin() * (world.y * 0.17 - view.time * 0.5).sin();
        vec3(0.002, 0.005, 0.012).lerp(vec3(0.006, 0.026, 0.042), depth * depth) * (1.0 + 0.12 * swell)
    };
    *out = color.extend(1.0);
}
