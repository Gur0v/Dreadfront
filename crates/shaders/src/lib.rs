//! Everything that runs on the GPU. Built twice: to SPIR-V by the game's build script, and
//! as a normal crate so the game can use the same types.
#![no_std]

use bytemuck::{Pod, Zeroable};
use spirv_std::glam::{UVec2, Vec2, Vec3, Vec4, vec3};
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;
use spirv_std::spirv;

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
    /// The player under the mouse, drawn brighter.
    pub hover: u32,
    /// Not 0: paint players by what they are to the person playing.
    pub relations: u32,
    pub pad: UVec2,
}

/// How to draw a player. Colors are sRGB, like everything here.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Paint {
    pub fill: Vec4,
    pub border: Vec4,
    /// For the relations view.
    pub relation: Vec4,
}

/// One triangle that covers the screen.
#[spirv(vertex)]
pub fn screen_vs(#[spirv(vertex_index)] i: u32, #[spirv(position)] out: &mut Vec4) {
    let x = ((i << 1) & 2) as f32;
    let y = (i & 2) as f32;
    *out = Vec4::new(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

fn hash(x: u32, y: u32) -> f32 {
    let h = (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77)).wrapping_mul(0x2c1b_3c6d);
    ((h >> 16) & 0xff) as f32 / 255.0
}

/// Pale lowlands, sandy hills, white mountains, blue water.
fn terrain(t: u32, shore: bool) -> Vec3 {
    let height = tile::height(t);
    if !tile::is_land(t) {
        let ocean = vec3(0.278, 0.522, 0.710) - ((tile::SEA - height) / 6).min(10) as f32 / 255.0;
        return if shore { ocean.lerp(Vec3::ONE, 0.3) } else { ocean };
    }
    if shore {
        vec3(0.800, 0.796, 0.620)
    } else if height < tile::HIGHLAND {
        let up = (height - tile::SEA) as f32 / 255.0;
        vec3(0.745, 0.863 - up, 0.541)
    } else if height < tile::MOUNTAIN {
        vec3(0.863, 0.796, 0.620) + 2.0 * (height - tile::HIGHLAND) as f32 * 0.5 / 255.0
    } else {
        vec3(0.902, 0.902, 0.902) + ((height - tile::MOUNTAIN) as f32 / 4.0).min(15.0) / 255.0
    }
}

fn color(world: Vec2, view: &View, tiles: &[u32], paints: &[Paint]) -> Vec3 {
    let (w, h) = (view.map.x, view.map.y);
    if world.x < 0.0 || world.y < 0.0 || world.x >= w as f32 || world.y >= h as f32 {
        return vec3(0.235, 0.235, 0.235);
    }
    let (x, y) = (world.x as u32, world.y as u32);
    let at = y * w + x;
    let here = tiles[at as usize];
    let (left, right) = (tiles[(at - (x > 0) as u32) as usize], tiles[(at + (x + 1 < w) as u32) as usize]);
    let up = tiles[(at - (y > 0) as u32 * w) as usize];
    let down = tiles[(at + (y + 1 < h) as u32 * w) as usize];
    let land = tile::is_land(here);
    let shore = tile::is_land(left) != land
        || tile::is_land(right) != land
        || tile::is_land(up) != land
        || tile::is_land(down) != land;
    let ground = terrain(here, shore);

    if here & tile::FALLOUT != 0 {
        let drift = (world.x * 0.35 + view.time * 0.9).sin() * (world.y * 0.31 - view.time * 0.7).sin();
        let spark = if hash(at, (view.time * 6.0) as u32) > 0.985 { 0.35 } else { 0.0 };
        return vec3(0.09, 0.17, 0.07) + vec3(0.055, 0.82, 0.035) * (0.22 + 0.12 * drift + spark);
    }
    let owner = tile::owner(here);
    if owner == tile::NOBODY {
        return ground;
    }
    let paint = paints[owner as usize];
    let border = tile::owner(left) != owner
        || tile::owner(right) != owner
        || tile::owner(up) != owner
        || tile::owner(down) != owner;
    let hovered = view.hover == owner;
    let guarded = here & tile::GUARDED != 0;
    if view.relations != 0 {
        let relation = paint.relation.truncate();
        return ground.lerp(relation, if border { 1.0 } else { 0.15 });
    }
    if border {
        let line = paint.border.truncate();
        let line = if guarded && (x + y) & 1 == 1 { line * 0.7 } else { line };
        return if hovered { line.lerp(Vec3::ONE, 0.25) } else { line };
    }
    let fill = ground.lerp(paint.fill.truncate(), if hovered { 0.70 } else { 0.588 });
    if guarded { fill * 0.85 } else { fill }
}

#[spirv(fragment)]
pub fn map_fs(
    #[spirv(frag_coord)] pixel: Vec4,
    #[spirv(uniform, descriptor_set = 0, binding = 0)] view: &View,
    #[spirv(storage_buffer, descriptor_set = 0, binding = 1)] tiles: &[u32],
    #[spirv(storage_buffer, descriptor_set = 0, binding = 2)] paints: &[Paint],
    out: &mut Vec4,
) {
    let world = view.center + (Vec2::new(pixel.x, pixel.y) - view.screen * 0.5) / view.zoom;
    // Zoomed out, a pixel covers several tiles: average four of them.
    let spread = if view.zoom < 1.0 { 0.25 / view.zoom } else { 0.0 };
    let mut sum = color(world + Vec2::new(-spread, -spread), view, tiles, paints);
    if spread > 0.0 {
        sum += color(world + Vec2::new(spread, -spread), view, tiles, paints);
        sum += color(world + Vec2::new(-spread, spread), view, tiles, paints);
        sum += color(world + Vec2::new(spread, spread), view, tiles, paints);
        sum *= 0.25;
    }
    *out = sum.extend(1.0);
}
