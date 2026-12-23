//! The panels around the map.

mod control;
mod info;
mod leaderboard;
mod messages;
mod screens;
use sim::{Kind, TICKS_PER_SECOND, Weapon};
use vello::kurbo::{Point, Rect, RoundedRect};
use vello::peniko::Color;

use crate::game::{Action, Game, SPEEDS, Tool};
use crate::ui::paint::{BLACK, CENTER, INK, Icon, LEFT, PANEL, Painter, RAISED, SOFT};

pub fn kind_icon(kind: Kind) -> Icon {
    match kind {
        Kind::City => Icon::City,
        Kind::Port => Icon::Port,
        Kind::Factory => Icon::Factory,
        Kind::Post => Icon::Post,
        Kind::Silo => Icon::Silo,
        Kind::Sam => Icon::Sam,
    }
}

pub fn tool_icon(tool: Tool) -> Icon {
    match tool {
        Tool::Build(kind) => kind_icon(kind),
        Tool::Warship => Icon::Warship,
        Tool::Nuke(Weapon::Atom) => Icon::Atom,
        Tool::Nuke(Weapon::Hydrogen) => Icon::Hydrogen,
        Tool::Nuke(_) => Icon::Mirv,
    }
}

/// Between panels and the edges of the window, and inside panels.
const GAP: f64 = 8.0;
/// The corners of everything: panels, buttons and bars.
pub const RADIUS: f64 = 4.0;
/// The bottom panel: ten 44 pixel buttons, 4 apart.
const WIDTH: f64 = 492.0;
/// The height of the panel on the start screen.
pub const TITLE: f64 = 176.0;
/// The radius of the attack slider's knob.
pub const KNOB: f64 = 8.0;

struct Hud<'a> {
    p: &'a mut Painter,
    game: &'a Game,
    /// Window pixels for each pixel of the layout.
    s: f64,
    w: f64,
    h: f64,
    mouse: Point,
}

pub fn draw(p: &mut Painter, game: &Game) {
    let s = game.panel_scale();
    let (w, h) = (game.screen.x as f64 / s, game.screen.y as f64 / s);
    let mouse = Point::new(game.mouse.x as f64 / s, game.mouse.y as f64 / s);
    let mut hud = Hud { p, game, s, w, h, mouse };
    hud.alarm();
    let mut tip = None;
    let spawning = game.world.spawning();
    // The top of what's in the middle at the bottom.
    let mut top = h;
    if spawning {
        top = hud.start();
    } else if game.me().alive() {
        let (control, hovered) = hud.control();
        top = hud.attacks(control);
        tip = hovered.map(|(tool, key, x)| (tool, key, x, top));
    }
    if !spawning {
        hud.leaderboard();
        hud.corner();
    }
    if let Some(since) = game.ended {
        return hud.end(game.now - since);
    }
    hud.info();
    hud.events(top);
    hud.messages();
    if let Some((tool, key, x, top)) = tip {
        hud.tip(tool, key, x, top);
    }
}

impl Hud<'_> {
    fn rect(&self, x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::new(x * self.s, y * self.s, (x + w) * self.s, (y + h) * self.s)
    }

    fn panel(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.p.panel(self.rect(x, y, w, h), RADIUS, self.s);
    }

    fn block(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color) {
        self.p.fill(color, &RoundedRect::from_rect(self.rect(x, y, w, h), RADIUS * self.s));
    }

    fn frame(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color) {
        let line = self.rect(x, y, w, h).inset(-0.75 * self.s);
        self.p.stroke(1.5 * self.s, color, &RoundedRect::from_rect(line, (RADIUS - 0.75) * self.s));
    }

    fn text(&mut self, text: &str, size: f64, x: f64, y: f64, align: f64, color: Color) {
        self.p.text(text, size * self.s, (x * self.s, y * self.s), align, color);
    }

    fn strong(&mut self, text: &str, size: f64, x: f64, y: f64, align: f64, color: Color) {
        self.p.strong(text, size * self.s, (x * self.s, y * self.s), align, color);
    }

    /// A button with words on it. The main one of a group is light.
    fn choice(&mut self, (x, y, w, h): (f64, f64, f64, f64), main: bool, name: &str, action: Action) {
        let (area, ink) = if main { (INK, PANEL) } else { (RAISED, INK) };
        self.block(x, y, w, h, area);
        if !main {
            self.frame(x, y, w, h, INK.with_alpha(0.08));
        }
        self.press((x, y, w, h), if main { BLACK } else { INK }, action);
        self.strong(name, 14.0, x + w / 2.0, y + h / 2.0, CENTER, ink);
    }

    fn icon(&mut self, icon: Icon, x: f64, y: f64, size: f64, color: Color) {
        self.p.icon(icon, (x * self.s, y * self.s), size * self.s, color);
    }

    fn over(&self, x: f64, y: f64, w: f64, h: f64) -> bool {
        self.game.menu.is_none() && Rect::new(x, y, x + w, y + h).contains(self.mouse)
    }

    /// A clickable area; tells whether the mouse is on it.
    fn button(&mut self, x: f64, y: f64, w: f64, h: f64, action: Action) -> bool {
        self.press((x, y, w, h), INK, action)
    }

    /// The same, with the color that shows on it.
    fn press(&mut self, (x, y, w, h): (f64, f64, f64, f64), shade: Color, action: Action) -> bool {
        let area = self.rect(x, y, w, h);
        self.p.hits.push((area, action));
        let over = self.over(x, y, w, h);
        if over {
            let much = if self.game.pressing(action) { 0.22 } else { 0.1 };
            self.p.fill(shade.with_alpha(much), &RoundedRect::from_rect(area, RADIUS * self.s));
        }
        over
    }

    /// How wide the panel with the clock is. There's a button for a new game once this one is over.
    fn clock(&self) -> f64 {
        if self.game.watching { 296.0 } else { 176.0 }
    }

    /// The clock and the speed, top right.
    fn corner(&mut self) {
        let x = self.w - 176.0 - GAP;
        self.panel(self.w - self.clock() - GAP, GAP, self.clock(), 40.0);
        if self.game.watching {
            self.choice((x - 112.0, GAP + 6.0, 112.0, 28.0), true, "New game", Action::NewGame);
        }
        let seconds = self.game.world.tick / TICKS_PER_SECOND;
        let clock = format!("{:02}:{:02}", seconds / 60, seconds % 60);
        let middle = GAP + 20.0;
        self.strong(&clock, 16.0, x + 16.0, middle, LEFT, INK);
        self.press((x + 88.0, GAP + 4.0, 40.0, 32.0), INK, Action::Speed);
        self.text(&format!("{}x", SPEEDS[self.game.speed]), 14.0, x + 108.0, middle, CENTER, SOFT);
        self.press((x + 132.0, GAP + 4.0, 40.0, 32.0), INK, Action::Pause);
        let icon = if self.game.paused { Icon::Play } else { Icon::Pause };
        self.icon(icon, x + 152.0, middle, 8.0, INK);
    }
}
