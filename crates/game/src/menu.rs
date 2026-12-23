//! The round menu on the right mouse button. Entries keep their places, so hands learn them.

use std::f64::consts::{PI, TAU};

use sim::Order;
use spirv_std::glam::Vec2;
use vello::kurbo::{Circle, Point, Shape};
use vello::peniko::Color;

use crate::game::{Game, ME, Tool};
use crate::hud::tool_icon;
use crate::paint::{DIM, GOLD, Icon, LEFT, NAVY, Painter, RED, WHITE, rgb, short};

const CORE: f64 = 30.0;
const INNER: f64 = 40.0;
const OUTER: f64 = 95.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Main,
    Build,
    Strike,
}

/// What a click in the menu leads to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Open(Page),
    Order(Order),
    /// Keep the player's panel open.
    Info(u32),
    Ignore,
}

pub struct Entry {
    icon: Icon,
    color: Color,
    name: String,
    price: Option<u64>,
    /// Nothing if it can't be used now.
    does: Option<Do>,
}

pub struct Menu {
    pub at: Point,
    pub tile: u32,
    page: Page,
    scale: f64,
}

impl Menu {
    pub fn new(at: Point, tile: u32, screen: Vec2, scale: f64) -> Self {
        let room = (OUTER + 10.0) * scale;
        let keep = |v: f64, max: f32| v.clamp(room, (max as f64 - room).max(room));
        Self { at: Point::new(keep(at.x, screen.x), keep(at.y, screen.y)), tile, page: Page::Main, scale }
    }

    pub fn open(self, page: Page) -> Self {
        Self { page, ..self }
    }

    fn entry(icon: Icon, color: u32, name: &str, does: Option<Do>) -> Entry {
        Entry { icon, color: rgb(color), name: name.into(), price: None, does }
    }

    /// The middle of the menu.
    fn core(&self, game: &Game) -> Entry {
        if self.page != Page::Main {
            return Self::entry(Icon::Back, 0x475569, "Back", Some(Do::Open(Page::Main)));
        }
        let (world, target) = (&game.world, game.world.owner(self.tile));
        if target != ME && world.allied(ME, target) {
            let give = Order::Give { player: ME, to: target, troops: game.sends(), gold: 0 };
            return Self::entry(Icon::Swords, 0x22d3ee, "Send troops", Some(Do::Order(give)));
        }
        let land = tile::is_land(world.tiles[self.tile as usize]);
        let can = land && world.can_attack(ME, target).is_ok() && world.in_reach(ME, self.tile);
        let order = Order::Attack { player: ME, target, troops: game.sends() };
        Self::entry(Icon::Swords, 0x0f2744, "Attack", can.then_some(Do::Order(order)))
    }

    /// The ring: from the top, clockwise.
    fn ring(&self, game: &Game) -> Vec<Entry> {
        let (world, at) = (&game.world, self.tile);
        let tools = |tools: &[Tool]| {
            let entry = |&tool: &Tool| Entry {
                icon: tool_icon(tool),
                color: rgb(0x1e3a5f),
                name: tool.name().into(),
                price: Some(tool.price(world)),
                does: tool.place(world, at, false).ok().map(|(order, _)| Do::Order(order)),
            };
            tools.iter().map(entry).collect()
        };
        match self.page {
            Page::Build => return tools(&Tool::ALL[..6]),
            Page::Strike => return tools(&Tool::ALL[6..]),
            Page::Main => {}
        }
        let who = world.owner(at);
        let info = Self::entry(Icon::Info, 0x475569, "Info", world.is_player(who).then_some(Do::Info(who)));
        if who == ME {
            let near = world.buildings.iter().filter(|b| world.owner(b.at) == ME && b.gone.is_none());
            let near =
                near.filter(|b| world.distance(b.at, at) <= 5 * 5).min_by_key(|b| world.distance(b.at, at));
            let demolish = near.map(|b| Do::Order(Order::Demolish { player: ME, at: b.at }));
            return vec![
                info,
                Self::entry(Icon::Trash, 0xef4444, "Demolish", demolish),
                Self::entry(Icon::Ally, 0x4ade80, "Alliance", None),
                Self::entry(Icon::Build, 0xe6c74a, "Build", Some(Do::Open(Page::Build))),
            ];
        }
        let ask = world.can_ally(ME, who).ok().map(|()| Do::Order(Order::Ally { player: ME, with: who }));
        if world.allied(ME, who) {
            let gold = Order::Give { player: ME, to: who, troops: 0, gold: game.me().gold / 3 };
            let color = if world.is_traitor(who) { 0xd97706 } else { 0xdc2626 };
            let leave = Do::Order(Order::Betray { player: ME, ally: who });
            return vec![
                info,
                Self::entry(Icon::Broken, color, "Break alliance", Some(leave)),
                Self::entry(Icon::Ally, 0x4ade80, "Extend alliance", ask),
                Self::entry(Icon::Coin, 0xf59e0b, "Send gold", Some(Do::Order(gold))),
            ];
        }
        let sail = Order::Boat { player: ME, to: at, troops: game.sends() };
        let sail = world.can_sail(ME, at).ok().map(|()| Do::Order(sail));
        vec![
            info,
            Self::entry(Icon::Boat, 0x2a82c9, "Send a boat", sail),
            Self::entry(Icon::Ally, 0x4ade80, "Ask for an alliance", ask),
            Self::entry(Icon::Atom, 0xef4444, "Strike", Some(Do::Open(Page::Strike))),
        ]
    }

    /// The entry at a point: none for the middle, or its place in the ring.
    fn pick(&self, at: Point, count: usize) -> Option<Option<usize>> {
        let away = (at - self.at) / self.scale;
        if away.hypot() <= CORE + 5.0 {
            return Some(None);
        }
        let turn = (away.x.atan2(-away.y) + TAU + PI / count as f64) % TAU;
        let i = (turn / TAU * count as f64) as usize;
        (INNER..=OUTER).contains(&away.hypot()).then_some(Some(i.min(count - 1)))
    }

    /// What a click at the mouse does. Nothing closes the menu.
    pub fn click(&self, game: &Game) -> Option<Do> {
        let mut ring = self.ring(game);
        let entry = match self.pick(game.mouse_point(), ring.len())? {
            None => self.core(game),
            Some(i) => ring.swap_remove(i),
        };
        Some(entry.does.unwrap_or(Do::Ignore))
    }

    pub fn draw(&self, painter: &mut Painter, game: &Game) {
        let s = self.scale;
        let ring = self.ring(game);
        let picked = self.pick(game.mouse_point(), ring.len());
        let step = TAU / ring.len() as f64;
        let bright = |c: Color| {
            let [r, g, b, a] = c.components;
            Color::new([(r * 1.5).min(1.0), (g * 1.5).min(1.0), (b * 1.5).min(1.0), a])
        };
        let paint = |e: &Entry, hover: bool| match e.does {
            None => rgb(0x6b7280).with_alpha(0.4),
            Some(_) if hover => bright(e.color).with_alpha(0.82),
            Some(_) => e.color.with_alpha(0.82),
        };
        for (i, entry) in ring.iter().enumerate() {
            let hover = picked == Some(Some(i));
            let middle = i as f64 * step - PI / 2.0;
            let start = middle - step / 2.0 + 0.015;
            let slice = Circle::new(self.at, OUTER * s).segment(INNER * s, start, step - 0.03);
            painter.fill(paint(entry, hover), &slice.to_path(0.1));
            let r = (INNER + OUTER) / 2.0 * s;
            let at = self.at + vello::kurbo::Vec2::new(middle.cos(), middle.sin()) * r;
            let ink = if entry.does.is_some() { WHITE } else { WHITE.with_alpha(0.35) };
            painter.icon(entry.icon, at, 14.0 * s, ink);
        }
        let core = self.core(game);
        let hover = picked == Some(None);
        let color = paint(&core, hover).with_alpha(0.95);
        painter.disc(color, self.at, if hover { 36.0 } else { CORE } * s);
        painter.icon(core.icon, self.at, 15.0 * s, if core.does.is_some() { WHITE } else { DIM });

        let named = match picked {
            Some(Some(i)) => &ring[i],
            Some(None) => &core,
            None => return,
        };
        let at = game.mouse_point();
        let price = named.price.map(|p| format!("{} gold", short(p)));
        let name_width = painter.width(&named.name, 14.0 * s);
        let wide = name_width.max(price.as_ref().map_or(0.0, |p| painter.width(p, 12.0 * s)));
        let tall = if price.is_some() { 44.0 } else { 28.0 } * s;
        let corner = Point::new(at.x + 10.0 * s, at.y + 10.0 * s);
        let tip = vello::kurbo::Rect::from_origin_size(corner, (wide + 20.0 * s, tall));
        painter.fill(NAVY.with_alpha(0.88), &tip.to_rounded_rect(4.0 * s));
        painter.text(&named.name, 14.0 * s, (corner.x + 10.0 * s, corner.y + 14.0 * s), LEFT, WHITE);
        if let Some(price) = price {
            let ink = if game.me().gold < named.price.unwrap_or(0) { RED } else { GOLD };
            painter.text(&price, 12.0 * s, (corner.x + 10.0 * s, corner.y + 32.0 * s), LEFT, ink);
        }
    }
}
