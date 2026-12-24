//! What everything looks like: names, colors, and where names go on the map.

use std::collections::{BTreeMap, HashMap};

use rodio::buffer::SamplesBuffer;
use shaders::Paint;
use sim::{Role, World};
use spirv_std::glam::{Vec2, Vec3, Vec4, vec3};
use vello::peniko::Color;

use crate::content::{Colors, Content, Cue, LooksFile, Names, Shape};
use crate::ui::paint::{ALLIED, HOSTILE, Icon, MUTED, OURS, WHITE};

/// OKLCH to sRGB, clipped to what screens show.
fn oklch(l: f32, c: f32, hue: f32) -> Vec3 {
    let (a, b) = (c * hue.cos(), c * hue.sin());
    let cube = |x: f32| x * x * x;
    let l_ = cube(l + 0.396_337_78 * a + 0.215_803_76 * b);
    let m = cube(l - 0.105_561_346 * a - 0.063_854_17 * b);
    let s = cube(l - 0.089_484_18 * a - 1.291_485_5 * b);
    let linear = vec3(
        4.076_741_7 * l_ - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l_ + 2.609_757_4 * m - 0.341_319_4 * s,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m + 1.707_614_7 * s,
    );
    let gamma = |x: f32| if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    vec3(gamma(linear.x.max(0.0)), gamma(linear.y.max(0.0)), gamma(linear.z.max(0.0))).min(Vec3::ONE)
}

/// The names, colors, icons and sounds of a match: the game's own, and what mods put on top.
#[derive(Default)]
pub struct Looks {
    names: Names,
    colors: Colors,
    pub icons: HashMap<Icon, Shape>,
    pub sounds: HashMap<String, SamplesBuffer>,
    pub cues: BTreeMap<Cue, String>,
}

/// How many of the same role come before the player.
fn place(world: &World, player: u32) -> usize {
    let role = world.role(player);
    (1..player).filter(|&p| world.role(p) == role).count()
}

impl Looks {
    pub fn add(&mut self, content: &Content) {
        fn take<T: Clone>(old: &mut Vec<T>, new: &[T]) {
            if !new.is_empty() {
                *old = new.to_vec();
            }
        }
        let LooksFile { names, colors, sounds } = &content.looks;
        take(&mut self.names.nations, &names.nations);
        take(&mut self.names.tribes, &names.tribes);
        take(&mut self.colors.humans, &colors.humans);
        take(&mut self.colors.nations, &colors.nations);
        take(&mut self.colors.tribes, &colors.tribes);
        let mine = &mut self.colors;
        mine.water = colors.water.or(mine.water);
        mine.shore = colors.shore.or(mine.shore);
        mine.plains = colors.plains.or(mine.plains);
        mine.highland = colors.highland.or(mine.highland);
        mine.mountain = colors.mountain.or(mine.mountain);
        self.icons.extend(content.icons.iter().map(|(name, shape)| (Icon::named(name), shape.clone())));
        self.sounds.extend(content.sounds.iter().cloned());
        self.cues.extend(sounds.iter().map(|(cue, name)| (*cue, name.clone())));
    }

    /// Water, shores, plains, highland and mountains.
    pub fn ground(&self) -> [Vec4; 5] {
        let c = &self.colors;
        [
            (c.water, vec3(0.235, 0.475, 0.660)),
            (c.shore, vec3(0.800, 0.796, 0.620)),
            (c.plains, vec3(0.745, 0.863, 0.541)),
            (c.highland, vec3(0.863, 0.796, 0.620)),
            (c.mountain, vec3(0.871, 0.871, 0.871)),
        ]
        .map(|(given, own)| given.map_or(own, |g| g.0).extend(1.0))
    }

    /// The next of the names a mod gives, with a number once they have all been used.
    fn given(names: &[String], world: &World, player: u32) -> String {
        let i = place(world, player);
        let name = &names[i % names.len()];
        if i < names.len() { name.clone() } else { format!("{name} {}", i / names.len() + 1) }
    }

    /// Puts names where mods write a player's number in braces.
    pub fn named(&self, text: &str, world: &World, me: u32) -> String {
        let mut parts = text.split('{');
        let mut named = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let player = part.split_once('}').and_then(|(id, rest)| Some((id.parse::<u32>().ok()?, rest)));
            match player.filter(|p| (p.0 as usize) < world.players.len()) {
                Some((tile::NOBODY, rest)) => named = named + "nobody" + rest,
                Some((id, rest)) => named = named + &self.name(world, id, me) + rest,
                None => named = named + "{" + part,
            }
        }
        named
    }

    pub fn name(&self, world: &World, player: u32, me: u32) -> String {
        const FIRST: [&str; 13] = [
            "Ash", "Grim", "Hollow", "Iron", "Mourn", "Raven", "Thorn", "Wither", "Bleak", "Ember", "Frost",
            "Gloom", "Salt",
        ];
        const LAST: [&str; 9] = ["mark", "hold", "reach", "fell", "moor", "watch", "gate", "haven", "wick"];
        const HIDE: [&str; 21] = [
            "Grey", "Red", "Pale", "Lost", "Bone", "Mud", "Night", "Wild", "Stone", "Rust", "Moss", "Dusk",
            "Cold", "Burnt", "Deep", "Old", "Storm", "Dust", "Black", "Reed", "Sunken",
        ];
        const BEAST: [&str; 20] = [
            "Wolves", "Crows", "Boars", "Foxes", "Elk", "Bears", "Owls", "Vipers", "Hounds", "Rats", "Stags",
            "Hawks", "Moths", "Toads", "Lynxes", "Herons", "Goats", "Otters", "Bats", "Adders",
        ];
        let i = player as usize;
        match world.role(player) {
            _ if player == me => "You".into(),
            Role::Human => format!("Player {player}"),
            // The lengths share no factor, so names only repeat after all pairs are used.
            Role::Nation if !self.names.nations.is_empty() => Self::given(&self.names.nations, world, player),
            Role::Tribe if !self.names.tribes.is_empty() => Self::given(&self.names.tribes, world, player),
            Role::Nation => format!("{}{}", FIRST[i % FIRST.len()], LAST[i % LAST.len()]),
            Role::Tribe => format!("{} {}", HIDE[i % HIDE.len()], BEAST[i % BEAST.len()]),
        }
    }

    /// The fill and border color.
    pub fn colors(&self, world: &World, player: u32) -> (Vec3, Vec3) {
        let given = match world.role(player) {
            Role::Human => &self.colors.humans,
            Role::Nation => &self.colors.nations,
            Role::Tribe => &self.colors.tribes,
        };
        if !given.is_empty() {
            let fill = given[place(world, player) % given.len()].0;
            return (fill, fill * 0.72);
        }
        // Hues a golden angle apart stay distinct; lightness tells the rest apart.
        let hue = player as f32 * 2.399_963 + 3.9;
        let shade = [0.70, 0.56, 0.82, 0.63][player as usize % 4];
        let (l, c, hue) = match world.role(player) {
            Role::Human => (0.66, 0.21, hue),
            Role::Nation => (shade, 0.14, hue),
            Role::Tribe => (0.85, 0.01, 1.2),
        };
        let fill = oklch(l, c, hue);
        let grey = Vec3::splat(fill.dot(vec3(0.3, 0.59, 0.11)));
        (grey.lerp(fill, 0.85), oklch((l - 0.14).min(0.64), c, hue))
    }

    pub fn color(&self, world: &World, player: u32) -> Color {
        let c = self.colors(world, player).0;
        Color::new([c.x, c.y, c.z, 1.0])
    }

    pub fn dark(&self, world: &World, player: u32) -> Color {
        let c = self.colors(world, player).1;
        Color::new([c.x, c.y, c.z, 1.0])
    }

    /// Around the letters of a name, so that they stand out from the land.
    pub fn halo(&self, world: &World, player: u32) -> Color {
        let c = self.colors(world, player).0.lerp(Vec3::ONE, 0.6);
        Color::new([c.x, c.y, c.z, 1.0])
    }

    /// How the map shader paints everyone, seen by `me`.
    pub fn paints(&self, world: &World, me: u32) -> Vec<Paint> {
        (0..world.players.len() as u32)
            .map(|p| {
                let (fill, border) = self.colors(world, p);
                let ally = world.allied(p, me);
                let plain = |c: Color| vec3(c.components[0], c.components[1], c.components[2]);
                // The same meanings as in the panels.
                let (tint, much, relation) = match () {
                    () if p == me => (WHITE, 0.85, OURS),
                    () if ally => (ALLIED, 0.7, ALLIED),
                    () if !world.trades(p, me) => (HOSTILE, 0.7, HOSTILE),
                    () => (MUTED, 0.0, MUTED),
                };
                let (border, relation) = (border.lerp(plain(tint), much), plain(relation));
                Paint { fill: fill.extend(1.0), border: border.extend(1.0), relation: relation.extend(1.0) }
            })
            .collect()
    }
}

/// Where a player's name is and how big its letters are, in tiles.
#[derive(Clone, Copy, Default)]
pub struct Label {
    pub at: Vec2,
    pub size: f32,
    to: Vec2,
    to_size: f32,
}

impl Label {
    pub fn glide(&mut self, dt: f32) {
        let ease = 1.0 - (-10.0 * dt).exp();
        self.at = self.at.lerp(self.to, ease);
        self.size += (self.to_size - self.size) * ease;
    }
}

/// Centers each name in the largest rectangle inside the player's land.
pub fn place_names(looks: &Looks, world: &World, labels: &mut Vec<Label>, me: u32) {
    // Every other tile is close enough.
    const STEP: u32 = 2;
    let (w, h) = ((world.width / STEP) as usize, world.height / STEP);
    // The area, left, top, width and height of the best rectangle for each player.
    let mut best = vec![(0u32, 0u32, 0u32, 0u32, 0u32); world.players.len()];
    let mut above = vec![(0u32, 0u32); w];
    let mut open: Vec<(u32, u32)> = Vec::new();
    for y in 0..h {
        let row = (y * STEP * world.width) as usize;
        for (x, cell) in above.iter_mut().enumerate() {
            if tile::owner(world.tiles[row + x * STEP as usize]) != cell.0 {
                *cell = (0, 0);
            }
        }
        let mut last = 0;
        for x in 0..=w {
            let owner = if x < w { tile::owner(world.tiles[row + x * STEP as usize]) } else { 0 };
            // Rectangles end where the owner changes or the land above gets lower.
            let height = match owner {
                _ if owner != last || x == w => 0,
                _ => above[x].1 + 1,
            };
            let mut start = x as u32;
            while let Some((from, tall)) = open.pop_if(|o| o.1 >= height.max(1) || height == 0) {
                let wide = x as u32 - from;
                if wide * tall > best[last as usize].0 {
                    best[last as usize] = (wide * tall, from, y + 1 - tall, wide, tall);
                }
                start = from;
            }
            last = owner;
            if x == w || owner == 0 {
                continue;
            }
            if height == 0 {
                start = x as u32;
            }
            above[x] = (owner, above[x].1 + 1);
            open.push((start, above[x].1));
        }
        open.clear();
    }
    let first = labels.is_empty();
    labels.resize(world.players.len(), Label::default());
    for (id, (label, b)) in labels.iter_mut().zip(best).enumerate() {
        if b.0 == 0 {
            label.to_size = 0.0;
            continue;
        }
        let letters = looks.name(world, id as u32, me).len() as f32;
        let (wide, tall) = ((b.3 * STEP) as f32, (b.4 * STEP) as f32);
        let room = (2.0 * wide / letters).min(tall / 3.0);
        let middle = Vec2::new((b.1 * STEP) as f32 + wide / 2.0, (b.2 * STEP) as f32 + tall / 2.0);
        label.to = middle - Vec2::new(0.0, room / 3.0);
        let size = (0.4 * room).floor().max(4.0) * (room / 4.0).min(3.0);
        label.to_size = size.min(1.6 * wide / letters);
        if first || label.size == 0.0 {
            (label.at, label.size) = (label.to, label.to_size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::Difficulty;

    #[test]
    fn names_differ_and_sit_on_their_land() {
        let roles = [vec![Role::Nation; 70], vec![Role::Tribe; 400]].concat();
        let mut world = World::new(sim::Rules::base(), 1024, 512, 4, Difficulty::Easy, &roles);
        (0..400).for_each(|_| world.step(&[]));
        let mut names: Vec<_> = (1..=470).map(|p| Looks::default().name(&world, p, 0)).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 470);
        let mut labels = Vec::new();
        place_names(&Looks::default(), &world, &mut labels, 0);
        let mut checked = 0;
        for (id, label) in labels.iter().enumerate().skip(1).filter(|l| l.1.size > 0.0) {
            // Undo the nudge: the middle of the rectangle must be the player's.
            let (x, y) = (label.at.x as u32, label.at.y as u32);
            let near = (0..12).any(|d| world.owner((y + d) * world.width + x) == id as u32);
            assert!(near, "the name of player {id} is off their land");
            checked += 1;
        }
        assert!(checked > 50, "only {checked} names");
    }
}
