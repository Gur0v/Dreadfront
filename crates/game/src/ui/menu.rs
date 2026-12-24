//! The round menu on the right mouse button. Entries keep their places, so hands learn them.

use std::f64::consts::{PI, TAU};

use sim::Order;
use spirv_std::glam::Vec2;
use vello::kurbo::{Circle, Point, Shape};
use vello::peniko::Color;

use crate::game::{Game, ME, Tool};
use crate::ui::paint::{
    ALLIED, GOLD, HOSTILE, INK, Icon, LEFT, MUTED, PANEL, Painter, RAISED, RIGHT, WARNING, rgb, short,
};

/// What a ring has room for.
// shortcut: mods can add more, and the rest are only on the buttons at the bottom. Add pages if
// people miss them here.
const MOST: usize = 14;
const CORE: f64 = 30.0;
const INNER: f64 = 40.0;
const OUTER: f64 = 95.0;
/// What it all lies on.
const PLATE: f64 = OUTER + 5.0;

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

/// Where an entry is on the menu.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Core,
    Ring(usize),
}

impl Menu {
    pub fn new(at: Point, tile: u32, screen: Vec2, scale: f64) -> Self {
        let room = (PLATE + 8.0) * scale;
        let keep = |v: f64, max: f32| v.clamp(room, (max as f64 - room).max(room));
        Self { at: Point::new(keep(at.x, screen.x), keep(at.y, screen.y)), tile, page: Page::Main, scale }
    }

    pub fn open(self, page: Page) -> Self {
        Self { page, ..self }
    }

    fn entry(icon: Icon, color: Color, name: &str, does: Option<Do>) -> Entry {
        Entry { icon, color, name: name.into(), price: None, does }
    }

    /// The middle of the menu.
    fn core(&self, game: &Game) -> Entry {
        if self.page != Page::Main {
            return Self::entry(Icon::Back, INK, "Back", Some(Do::Open(Page::Main)));
        }
        let (world, target) = (&game.world, game.world.owner(self.tile));
        if target != ME && world.allied(ME, target) {
            let can_give = world.can_give(ME, target).is_ok();
            let give = Order::Give { player: ME, to: target, troops: game.sends(), gold: 0 };
            return Self::entry(Icon::Swords, ALLIED, "Send troops", can_give.then_some(Do::Order(give)));
        }
        let land = tile::is_land(world.tiles[self.tile as usize]);
        let can = land && world.can_attack(ME, target).is_ok() && world.in_reach(ME, self.tile);
        let order = Order::Attack { player: ME, target, troops: game.sends() };
        Self::entry(Icon::Swords, INK, "Attack", can.then_some(Do::Order(order)))
    }

    /// The ring: from the top, clockwise.
    fn ring(&self, game: &Game) -> Vec<Entry> {
        let (world, at) = (&game.world, self.tile);
        let tools = |wanted: fn(&Tool) -> bool| {
            let entry = |tool: Tool| {
                let (name, _, icon) = tool.words(&world.rules);
                Entry {
                    icon,
                    color: INK,
                    name: name.into(),
                    price: Some(tool.price(world)),
                    does: tool.place(game, at, false).ok().map(|(order, _)| Do::Order(order)),
                }
            };
            let all = Tool::ALL.into_iter().chain(Tool::added(&world.rules));
            all.filter(wanted).take(MOST).map(entry).collect()
        };
        match self.page {
            Page::Build => return tools(|t| matches!(t, Tool::Build(_))),
            Page::Strike => return tools(|t| matches!(t, Tool::Warship(_) | Tool::Nuke(_))),
            Page::Main => {}
        }
        let who = world.owner(at);
        let info = Self::entry(Icon::Info, INK, "Info", world.is_player(who).then_some(Do::Info(who)));
        if who == ME {
            let near = world.buildings.iter().filter(|b| world.owner(b.at) == ME && b.gone.is_none());
            let near =
                near.filter(|b| world.distance(b.at, at) <= 5 * 5).min_by_key(|b| world.distance(b.at, at));
            let demolish = near
                .filter(|_| game.me().can_demolish(world.tick))
                .map(|b| Do::Order(Order::Demolish { player: ME, at: b.at }));
            return vec![
                info,
                Self::entry(Icon::Trash, HOSTILE, "Demolish", demolish),
                Self::entry(Icon::Ally, ALLIED, "Alliance", None),
                Self::entry(Icon::Build, INK, "Build", Some(Do::Open(Page::Build))),
            ];
        }
        let ask = world.can_ally(ME, who).ok().map(|()| Do::Order(Order::Ally { player: ME, with: who }));
        if world.allied(ME, who) {
            let gold = Order::Give { player: ME, to: who, troops: 0, gold: game.me().gold / 3 };
            let color = if world.is_traitor(who) { WARNING } else { HOSTILE };
            let leave = Do::Order(Order::Betray { player: ME, ally: who });
            return vec![
                info,
                Self::entry(Icon::Broken, color, "Break alliance", Some(leave)),
                Self::entry(Icon::Ally, ALLIED, "Extend alliance", ask),
                Self::entry(
                    Icon::Coin,
                    GOLD,
                    "Send gold",
                    world.can_give(ME, who).is_ok().then_some(Do::Order(gold)),
                ),
            ];
        }
        let sail = Order::Boat { player: ME, to: at, troops: game.sends() };
        let sail = world.can_sail(ME, at).ok().map(|()| Do::Order(sail));
        vec![
            info,
            Self::entry(Icon::Boat, INK, "Send a boat", sail),
            Self::entry(Icon::Ally, ALLIED, "Ask for an alliance", ask),
            Self::entry(Icon::Atom, HOSTILE, "Strike", Some(Do::Open(Page::Strike))),
        ]
    }

    /// The entry at a point.
    fn pick(&self, at: Point, count: usize) -> Option<Spot> {
        let away = (at - self.at) / self.scale;
        if away.hypot() < INNER {
            return Some(Spot::Core);
        }
        let turn = (away.x.atan2(-away.y) + TAU + PI / count as f64) % TAU;
        let i = (turn / TAU * count as f64) as usize;
        (INNER..=PLATE).contains(&away.hypot()).then_some(Spot::Ring(i.min(count - 1)))
    }

    /// What a click at the mouse does. Nothing closes the menu.
    pub fn click(&self, game: &Game) -> Option<Do> {
        let mut ring = self.ring(game);
        let entry = match self.pick(game.mouse_point(), ring.len())? {
            Spot::Core => self.core(game),
            Spot::Ring(i) => ring.swap_remove(i),
        };
        Some(entry.does.unwrap_or(Do::Ignore))
    }

    pub fn draw(&self, painter: &mut Painter, game: &Game) {
        let s = self.scale;
        let ring = self.ring(game);
        let picked = self.pick(game.mouse_point(), ring.len());
        let step = TAU / ring.len() as f64;
        let paint = |e: &Entry, hover: bool| match e.does {
            None => PANEL,
            Some(_) if hover => rgb(0x48484d),
            Some(_) => RAISED,
        };
        let plate = vello::kurbo::Rect::from_center_size(self.at, (2.0 * PLATE * s, 2.0 * PLATE * s));
        painter.panel(plate, PLATE, s);
        for (i, entry) in ring.iter().enumerate() {
            let hover = picked == Some(Spot::Ring(i));
            let middle = i as f64 * step - PI / 2.0;
            let start = middle - step / 2.0 + 0.015;
            let slice = Circle::new(self.at, OUTER * s).segment(INNER * s, start, step - 0.03);
            painter.fill(paint(entry, hover), &slice.to_path(0.1));
            let r = f64::midpoint(INNER, OUTER) * s;
            let at = self.at + vello::kurbo::Vec2::new(middle.cos(), middle.sin()) * r;
            let ink = if entry.does.is_some() { entry.color } else { INK.with_alpha(0.25) };
            painter.icon(entry.icon, at, 14.0 * s, ink);
        }
        let core = self.core(game);
        let hover = picked == Some(Spot::Core);
        // Attacking is what the menu is mostly for.
        let main = core.does.is_some() && self.page == Page::Main;
        let (color, ink) = match core.does {
            _ if main => (if hover { rgb(0xc8c8cc) } else { INK }, PANEL),
            None => (RAISED.with_alpha(0.5), INK.with_alpha(0.25)),
            Some(_) => (paint(&core, hover), core.color),
        };
        painter.disc(color, self.at, if hover { 32.0 } else { CORE } * s);
        painter.icon(core.icon, self.at, 15.0 * s, ink);

        let named = match picked {
            Some(Spot::Ring(i)) => &ring[i],
            Some(Spot::Core) => &core,
            None => return,
        };
        // Next to the menu, where it hides none of it.
        let price = named.price.map(short);
        let mut wide = painter.width(&named.name, 14.0 * s) + 24.0 * s;
        if let Some(price) = &price {
            wide += painter.width(price, 13.0 * s) + 28.0 * s;
        }
        let below = self.at.y + (PLATE + 8.0) * s;
        let fits = below + 40.0 * s <= game.screen.y as f64;
        let top = if fits { below } else { self.at.y - (PLATE + 40.0) * s };
        let tip = vello::kurbo::Rect::from_origin_size((self.at.x - wide / 2.0, top), (wide, 32.0 * s));
        painter.panel(tip, crate::ui::hud::RADIUS, s);
        let ink = if named.does.is_some() { INK } else { MUTED };
        painter.strong(&named.name, 14.0 * s, (tip.x0 + 12.0 * s, top + 16.0 * s), LEFT, ink);
        if let Some(price) = price {
            let ink = match named.does {
                _ if game.me().gold < named.price.unwrap_or(0) => HOSTILE,
                Some(_) => GOLD,
                None => MUTED,
            };
            let right = tip.x1 - 12.0 * s;
            let coin = right - painter.width(&price, 13.0 * s) - 12.0 * s;
            painter.icon(Icon::Coin, (coin, top + 16.0 * s), 6.0 * s, ink);
            painter.text(&price, 13.0 * s, (right, top + 16.0 * s), RIGHT, ink);
        }
    }
}
