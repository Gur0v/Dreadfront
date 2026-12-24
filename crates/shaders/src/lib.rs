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
    /// Screen pixels for each pixel of the layout.
    pub scale: f32,
    pub pad: u32,
    pub water: Vec4,
    pub shore: Vec4,
    pub plains: Vec4,
    pub highland: Vec4,
    pub mountain: Vec4,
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

/// Pale lowlands, sandy hills, white mountains, blue water. `open` is 0 at the edge of the map,
/// where the sea hides how the land was sunk.
fn terrain(t: u32, shore: bool, open: f32, view: &View) -> Vec3 {
    let height = tile::height(t);
    if !tile::is_land(t) {
        let shallow = (1.0 - (tile::SEA - height) as f32 / 48.0).max(0.0) * open;
        let ocean = view.water.truncate() + vec3(0.130, 0.135, 0.105) * shallow * shallow;
        return if shore { ocean.lerp(Vec3::ONE, 0.3) } else { ocean };
    }
    if shore {
        view.shore.truncate()
    } else if height < tile::HIGHLAND {
        let up = (height - tile::SEA) as f32 / 255.0;
        view.plains.truncate() - vec3(0.0, up, 0.0)
    } else if height < tile::MOUNTAIN {
        view.highland.truncate() + 2.0 * (height - tile::HIGHLAND) as f32 * 0.5 / 255.0
    } else {
        view.mountain.truncate() + ((height - tile::MOUNTAIN) as f32 / 4.0).min(15.0) / 255.0
    }
}

/// The table around the map, and the scale along the map's edge.
fn table(world: Vec2, view: &View) -> Vec3 {
    let (w, h) = (view.map.x as f32, view.map.y as f32);
    let beside = (-world.x).max(world.x - w);
    let above = (-world.y).max(world.y - h);
    let away = beside.max(above) * view.zoom / view.scale;
    let light = vec3(0.55, 0.55, 0.57);
    if away < 1.0 {
        return light;
    }
    if !(4.0..8.0).contains(&away) {
        return vec3(0.059, 0.059, 0.063);
    }
    if beside > 0.0 && above > 0.0 {
        return light;
    }
    let along = if beside > above { world.y } else { world.x };
    let long = match view.zoom / view.scale {
        z if z < 1.5 => 64.0,
        z if z < 3.0 => 32.0,
        z if z < 6.0 => 16.0,
        _ => 8.0,
    };
    if (along / long).floor() as i32 & 1 == 0 { light } else { vec3(0.30, 0.30, 0.32) }
}

/// The sea is flat.
fn ground_height(t: u32) -> f32 {
    tile::height(t).max(tile::SEA) as f32
}

/// How much light falls on the slope, from the top left as on printed maps.
fn relief(x: u32, y: u32, view: &View, tiles: &[u32]) -> f32 {
    let (w, h) = (view.map.x, view.map.y);
    let reach = 2;
    let (left, right) = (x.max(reach) - reach, (x + reach).min(w - 1));
    let (up, down) = (y.max(reach) - reach, (y + reach).min(h - 1));
    let rise = ground_height(tiles[(y * w + right) as usize]) - ground_height(tiles[(y * w + left) as usize])
        + ground_height(tiles[(down * w + x) as usize])
        - ground_height(tiles[(up * w + x) as usize]);
    (rise * 0.007).clamp(-0.10, 0.07)
}

fn color(world: Vec2, view: &View, tiles: &[u32], paints: &[Paint]) -> Vec3 {
    let (w, h) = (view.map.x, view.map.y);
    if world.x < 0.0 || world.y < 0.0 || world.x >= w as f32 || world.y >= h as f32 {
        return table(world, view);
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
    let rim = x.min(y).min(w - 1 - x).min(h - 1 - y) as f32;
    let mut ground = terrain(here, shore, ((rim - 48.0) / 64.0).clamp(0.0, 1.0), view);
    if land {
        ground *= 1.0 + relief(x, y, view, tiles);
    }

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
        return ground.lerp(relation, if border { 1.0 } else { 0.45 });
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
