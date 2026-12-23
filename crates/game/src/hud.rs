//! The panels around the map.

use sim::{Difficulty, Kind, Order, Role, TICKS_PER_SECOND, Weapon};
use vello::kurbo::{BezPath, Line, Point, Rect, RoundedRect};
use vello::peniko::Color;

use crate::game::{Action, Game, ME, SPEEDS, Tool};
use crate::look;
use crate::paint::{
    ALLIED, BLACK, CENTER, GOLD, HOSTILE, INK, Icon, LEFT, MUTED, OURS, OURS_AREA, PANEL, Painter, RAISED,
    RIGHT, SOFT, short, troops,
};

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
/// The width of the alliance offers and the events.
const EVENTS: f64 = 384.0;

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
    hud.leaderboard();
    if !spawning {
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

    /// Troops at home, then those away, in a bar. Ours ends in the teeth of a front line.
    fn troop_bar(&mut self, x: f64, y: f64, w: f64, home: f64, away: f64, ours: bool) {
        self.block(x, y, w, 24.0, BLACK.with_alpha(0.45));
        let (home, away) = (home.clamp(0.0, 1.0) * w, (home + away).clamp(0.0, 1.0) * w);
        self.block(x, y, away, 24.0, OURS.with_alpha(0.3));
        if !ours {
            return self.block(x, y, home, 24.0, INK.with_alpha(0.22));
        }
        self.block(x, y, home, 24.0, OURS_AREA);
        // The teeth need room before the end, and something to stand on.
        if home > RADIUS && home + 5.0 < w {
            let mut edge = BezPath::new();
            let point = |x: f64, y: f64| Point::new(x * self.s, y * self.s);
            edge.move_to(point(x + home - RADIUS, y));
            for tooth in 0..3 {
                let top = y + 8.0 * tooth as f64;
                edge.line_to(point(x + home, top));
                edge.line_to(point(x + home + 5.0, top + 4.0));
                edge.line_to(point(x + home, top + 8.0));
            }
            edge.line_to(point(x + home - RADIUS, y + 24.0));
            edge.close_path();
            self.p.fill(OURS_AREA, &edge);
        }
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

    /// The troop bar, the attack slider and the build buttons. Returns the top edge, and the
    /// button under the mouse with its place and middle.
    fn control(&mut self) -> (f64, Option<(Tool, usize, f64)>) {
        let (game, me) = (self.game, self.game.me());
        let (left, y) = ((self.w - WIDTH) / 2.0, self.h - 132.0 - GAP);
        self.panel(left, y, WIDTH, 132.0);
        let (x, right) = (left + GAP, left + WIDTH - GAP);
        let (max, id) = (game.world.max_troops(ME), ME as usize);

        let row = y + GAP;
        let rate = (game.world.grown(id) - me.troops.min(game.world.grown(id))) * TICKS_PER_SECOND as u64;
        let grows = me.troops * 100 < max * 42;
        let tint = if grows { INK } else { MUTED };
        // As wide as two buttons.
        const SIDE: f64 = 92.0;
        self.block(x, row, SIDE, 24.0, RAISED);
        self.text(&format!("+{}/s", troops(rate)), 13.0, x + SIDE / 2.0, row + 12.0, CENTER, tint);

        let (bar, wide) = (x + SIDE + 4.0, right - x - 2.0 * (SIDE + 4.0));
        let away = game.world.troops_away(ME) as f64;
        self.troop_bar(bar, row, wide, game.shown_troops / max as f64, away / max as f64, true);
        let count = format!("{} / {}", troops(me.troops), troops(max));
        self.strong(&count, 16.0, bar + wide / 2.0, row + 12.0, CENTER, INK);

        self.block(right - SIDE, row, SIDE, 24.0, RAISED);
        self.icon(Icon::Coin, right - SIDE + 14.0, row + 12.0, 6.0, GOLD);
        self.text(&short(me.gold), 13.0, right - 8.0, row + 12.0, RIGHT, GOLD);

        let row = y + 52.0;
        self.icon(Icon::Swords, x + 8.0, row, 8.0, SOFT);
        self.strong(&format!("{}%", game.share), 13.0, x + 24.0, row, LEFT, INK);
        self.text(&troops(game.sends()), 13.0, x + 64.0, row, LEFT, SOFT);
        let (track, long) = (x + 120.0, right - x - 128.0);
        let knob = track + long * game.share as f64 / 100.0;
        let line = |hud: &Self, to: f64| Line::new((track * hud.s, row * hud.s), (to * hud.s, row * hud.s));
        self.p.stroke(4.0 * self.s, INK.with_alpha(0.16), &line(self, track + long));
        self.p.stroke(4.0 * self.s, OURS, &line(self, knob));
        for quarter in 1..=4 {
            let tick = track + long * quarter as f64 / 4.0;
            self.p.fill(INK.with_alpha(0.35), &self.rect(tick - 0.5, row - 4.0, 1.0, 8.0));
        }
        let grip = (track - KNOB, row - 12.0, long + 2.0 * KNOB, 24.0);
        let held = self.over(grip.0, grip.1, grip.2, grip.3) || game.pressing(Action::Slide);
        self.p.disc(INK, (knob * self.s, row * self.s), if held { KNOB + 1.0 } else { KNOB } * self.s);
        self.p.hits.push((self.rect(grip.0, grip.1, grip.2, grip.3), Action::Slide));

        let mut hovered = None;
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            let (bx, by, size, tall) = (x + 48.0 * i as f64, y + 72.0, 44.0, 52.0);
            let locked = tool.needs().is_some_and(|k| me.finished[k as usize] == 0);
            let poor = me.gold < tool.price(&game.world);
            let fade = if locked {
                0.35
            } else if poor {
                0.55
            } else {
                1.0
            };
            let picked = game.tool == Some(tool);
            self.block(bx, by, size, tall, if picked { INK } else { RAISED });
            let shade = if picked { BLACK } else { INK };
            if self.press((bx, by, size, tall), shade, Action::Pick(tool)) {
                hovered = Some((tool, i, bx + size / 2.0));
            }
            let (ink, quiet) = if picked { (PANEL, PANEL) } else { (INK.with_alpha(fade), MUTED) };
            self.icon(tool_icon(tool), bx + 22.0, by + 26.0, 10.0, ink);
            self.text(&((i + 1) % 10).to_string(), 11.0, bx + 5.0, by + 9.0, LEFT, quiet);
            let owned = match tool {
                Tool::Build(kind) => me.levels[kind as usize],
                Tool::Warship => game.world.warships.iter().filter(|s| s.player == ME).count() as u32,
                Tool::Nuke(_) => 0,
            };
            if locked {
                self.icon(Icon::Lock, bx + 22.0, by + 43.0, 5.0, MUTED);
            } else {
                let price = short(tool.price(&game.world));
                let ink = if picked {
                    PANEL
                } else if poor {
                    MUTED
                } else {
                    SOFT
                };
                self.text(&price, 11.0, bx + 22.0, by + 43.0, CENTER, ink);
            }
            if owned > 0 {
                let owned = owned.to_string();
                let wide = self.p.width(&owned, 11.0) + 6.0;
                self.block(bx + size - wide - 2.0, by + 2.0, wide, 14.0, OURS_AREA);
                self.strong(&owned, 11.0, bx + size - wide / 2.0 - 2.0, by + 9.0, CENTER, INK);
            }
        }
        (y, hovered)
    }

    /// What a build button does and costs, above the bottom panel.
    fn tip(&mut self, tool: Tool, key: usize, x: f64, bottom: f64) {
        let needs = tool.needs().filter(|k| self.game.me().finished[*k as usize] == 0);
        let about = match needs {
            Some(Kind::Port) => "Needs a port first",
            Some(_) => "Needs a missile silo first",
            None => tool.about(),
        };
        let name = self.p.width(tool.name(), 14.0);
        let wide = self.p.width(about, 13.0).max(name + 28.0) + 24.0;
        let (x, top) = ((x - wide / 2.0).clamp(GAP, self.w - wide - GAP), bottom - 80.0 - GAP);
        self.panel(x, top, wide, 80.0);
        self.strong(tool.name(), 14.0, x + 12.0, top + 18.0, LEFT, INK);
        // The key to press, as a keycap.
        self.block(x + 20.0 + name, top + 8.0, 20.0, 20.0, RAISED);
        self.frame(x + 20.0 + name, top + 8.0, 20.0, 20.0, INK.with_alpha(0.16));
        self.text(&((key + 1) % 10).to_string(), 12.0, x + 30.0 + name, top + 18.0, CENTER, SOFT);
        self.text(about, 13.0, x + 12.0, top + 40.0, LEFT, SOFT);
        let price = tool.price(&self.game.world);
        let ink = if self.game.me().gold < price { HOSTILE } else { GOLD };
        self.icon(Icon::Coin, x + 18.0, top + 62.0, 6.0, ink);
        self.text(&short(price), 13.0, x + 30.0, top + 62.0, LEFT, ink);
    }

    /// Attacks and boats, two to a row above the control panel.
    /// Returns the top edge.
    fn attacks(&mut self, bottom: f64) -> f64 {
        let world = &self.game.world;
        let name = |p: u32| if p == tile::NOBODY { "Free land".into() } else { look::name(world, p, ME) };
        struct Row {
            count: String,
            text: String,
            color: Color,
            icon: Icon,
            go: Option<spirv_std::glam::Vec2>,
            button: Option<(Icon, Action)>,
            faded: bool,
        }
        let mut rows = Vec::new();
        for a in &world.attacks {
            let go = self.game.fronts.get(&(a.player, a.target)).copied();
            let count = troops(a.troops as u64);
            if a.target == ME {
                let button = Some((Icon::Swords, Action::Strike(a.player)));
                let text = format!("from {}", name(a.player));
                rows.push(Row { count, text, color: HOSTILE, icon: Icon::Swords, go, button, faded: false });
            } else if a.player == ME {
                let stop = Order::Retreat { player: ME, target: a.target };
                let button = a.home.is_none().then_some((Icon::Cross, Action::Order(stop)));
                let text = name(a.target);
                rows.push(Row {
                    count,
                    text,
                    color: OURS,
                    icon: Icon::Swords,
                    go,
                    button,
                    faded: a.home.is_some(),
                });
            }
        }
        for b in world.boats.iter().filter(|b| b.player == ME) {
            let back = Action::Order(Order::Recall { player: ME, boat: b.id });
            let count = troops(b.troops);
            let seconds = b.path.len() as u32 / TICKS_PER_SECOND;
            let text = if b.home { format!("back in {seconds}s") } else { format!("lands in {seconds}s") };
            let button = (!b.home).then_some((Icon::Cross, back));
            let go = Some(self.game.middle_of(b.at()));
            rows.push(Row { count, text, color: OURS, icon: Icon::Boat, go, button, faded: b.home });
        }
        // Whoever attacks you comes first.
        rows.sort_by_key(|r| r.color != HOSTILE);
        let most = if self.h < 700.0 { 4 } else { 8 };
        if rows.len() > most {
            let text = format!("and {} more", rows.len() - most + 1);
            rows.truncate(most - 1);
            let (count, icon) = (String::new(), Icon::Swords);
            rows.push(Row { count, text, color: SOFT, icon, go: None, button: None, faded: false });
        }
        let shown = rows.len();
        let top = bottom - if shown > 0 { GAP + 32.0 * shown.div_ceil(2) as f64 - 4.0 } else { 0.0 };
        let left = (self.w - WIDTH) / 2.0;
        for (i, row) in rows.into_iter().enumerate() {
            let wide = (WIDTH - 4.0) / 2.0;
            let x = left + (i % 2) as f64 * (wide + 4.0);
            // From the bottom up, so that a new one doesn't move the others.
            let y = bottom - GAP - 32.0 * (i / 2) as f64 - 28.0;
            self.p.panel(self.rect(x, y, wide, 28.0), RADIUS, self.s);
            let fade = if row.faded { 0.82 } else { 1.0 };
            if let Some(go) = row.go {
                self.press((x, y, wide - 28.0, 28.0), INK, Action::Go(go));
            }
            self.icon(row.icon, x + 16.0, y + 14.0, 7.0, row.color.with_alpha(fade));
            let count = self.p.width(&row.count, 13.0);
            self.strong(&row.count, 13.0, x + 32.0, y + 14.0, LEFT, row.color.with_alpha(fade));
            self.text(&row.text, 13.0, x + 40.0 + count, y + 14.0, LEFT, INK.with_alpha(fade));
            if let Some((icon, action)) = row.button {
                self.press((x + wide - 28.0, y, 28.0, 28.0), INK, action);
                self.icon(icon, x + wide - 14.0, y + 14.0, 6.0, SOFT);
            }
        }
        top
    }

    /// How wide the leaderboard is: narrow windows only have room for the land.
    fn board(&self) -> f64 {
        if self.w < 960.0 { 252.0 } else { 400.0 }
    }

    /// How wide the panel with the clock is. There's a button for a new game once this one is over.
    fn clock(&self) -> f64 {
        if self.game.watching { 296.0 } else { 176.0 }
    }

    /// The left and top of a panel at the top in the middle, or as near as the others let it.
    fn lane(&self) -> (f64, f64) {
        let left = 2.0 * GAP + if self.game.leaderboard { self.board() } else { 40.0 };
        let middle = ((self.w - WIDTH) / 2.0).max(left);
        // The clock is at the right.
        if middle + WIDTH <= self.w - self.clock() - 2.0 * GAP {
            (middle, GAP)
        } else {
            (middle.min(self.w - WIDTH - GAP), 2.0 * GAP + 40.0)
        }
    }

    fn leaderboard(&mut self) {
        let world = &self.game.world;
        self.panel(GAP, GAP, 40.0, 40.0);
        self.press((GAP + 4.0, GAP + 4.0, 32.0, 32.0), INK, Action::Leaderboard);
        self.icon(Icon::Crown, GAP + 20.0, GAP + 20.0, 9.0, if self.game.leaderboard { INK } else { MUTED });
        if !self.game.leaderboard {
            return;
        }
        let mut players: Vec<u32> =
            (1..world.players.len() as u32).filter(|&p| world.players[p as usize].alive()).collect();
        players.sort_by_key(|&p| std::cmp::Reverse((world.players[p as usize].tiles, std::cmp::Reverse(p))));
        let ranked = players.into_iter().enumerate().filter(|&(rank, p)| rank < 7 || p == ME);
        let rows: Vec<(usize, u32)> = ranked.collect();
        let (left, top, wide) = (GAP, 2.0 * GAP + 40.0, self.board());
        self.panel(left, top, wide, 28.0 * (rows.len() + 1) as f64 + 2.0 * GAP);
        let columns = [(left + 236.0, "Land"), (left + 308.0, "Gold"), (left + 384.0, "Max troops")];
        let columns = columns.into_iter().filter(|c| c.0 < left + wide);
        self.text("Player", 12.0, left + 64.0, top + 22.0, LEFT, MUTED);
        for (x, title) in columns.clone() {
            self.text(title, 12.0, x, top + 22.0, RIGHT, MUTED);
        }
        for (i, (rank, id)) in rows.into_iter().enumerate() {
            let (y, player) = (top + GAP + 28.0 * (i + 1) as f64, &world.players[id as usize]);
            if id == ME {
                self.block(left + GAP, y, wide - 2.0 * GAP, 28.0, RAISED);
            }
            if let Some(label) = self.game.labels.get(id as usize) {
                self.button(left + GAP, y, wide - 2.0 * GAP, 28.0, Action::Go(label.at));
            }
            let middle = y + 14.0;
            self.text(&(rank + 1).to_string(), 13.0, left + 36.0, middle, RIGHT, MUTED);
            self.block(left + 46.0, y + 9.0, 10.0, 10.0, look::color(world, id));
            let name = look::name(world, id, ME);
            if id == ME {
                self.strong(&name, 13.0, left + 64.0, middle, LEFT, INK);
            } else {
                self.text(&name, 13.0, left + 64.0, middle, LEFT, INK);
            }
            let share = player.tiles as f64 / (world.land - world.fallout).max(1) as f64 * 100.0;
            let share = if share < 10.0 { format!("{share:.2}%") } else { format!("{share:.1}%") };
            let values = [share, short(player.gold), troops(world.max_troops(id))];
            for (i, ((x, _), value)) in columns.clone().zip(values).enumerate() {
                // The ranking goes by land.
                self.text(&value, 13.0, x, middle, RIGHT, if i == 0 { INK } else { SOFT });
            }
        }
    }

    /// Who was picked to deal with, until a click elsewhere.
    fn pinned(&self) -> Option<u32> {
        self.game.pinned.filter(|&p| self.game.world.is_player(p))
    }

    fn info_height(&self) -> f64 {
        if self.pinned().is_some() { 112.0 } else { 72.0 }
    }

    /// Buttons for what can be done with a player.
    fn deeds(&mut self, id: u32, x: f64, y: f64) {
        let (game, world) = (self.game, &self.game.world);
        let able = |can: Result<(), &'static str>, action| can.map_or_else(Action::Say, |()| action);
        let mut deeds = Vec::new();
        if !game.me().alive() {
            // Only the way out is left.
        } else if id == ME {
            let others = || (1..world.players.len() as u32).filter(|&p| p != ME && world.is_player(p));
            let stop = others().any(|p| !world.has_embargo(ME, p));
            let start = others().any(|p| world.has_embargo(ME, p));
            let stop = stop.then_some(()).ok_or("You trade with nobody");
            let start = start.then_some(()).ok_or("You already trade with everyone");
            deeds.push(("Stop all trade", INK, able(stop, Action::TradeAll { stop: true })));
            deeds.push(("Trade with everyone", INK, able(start, Action::TradeAll { stop: false })));
        } else {
            let stop = !world.has_embargo(ME, id);
            let trade = Action::Order(Order::Embargo { player: ME, on: id, stop });
            deeds.push((if stop { "Stop trade" } else { "Resume trade" }, INK, trade));
            let ally = able(world.can_ally(ME, id), Action::Order(Order::Ally { player: ME, with: id }));
            if world.allied(ME, id) {
                let give = |troops, gold| {
                    let gift = Order::Give { player: ME, to: id, troops, gold };
                    able(world.can_give(ME, id), Action::Order(gift))
                };
                deeds.push(("Send troops", INK, give(game.sends(), 0)));
                deeds.push(("Send gold", INK, give(0, game.me().gold / 3)));
                deeds.push(("Extend", ALLIED, ally));
                deeds.push(("Break", HOSTILE, Action::Order(Order::Betray { player: ME, ally: id })));
            } else {
                deeds.push(("Ask for alliance", ALLIED, ally));
                let target = Action::Order(Order::Target { player: ME, who: id });
                deeds.push(("Mark as target", HOSTILE, able(world.can_target(ME, id), target)));
            }
        }
        // The words share the room that's left evenly.
        let close = WIDTH - 2.0 * GAP - 32.0;
        let words: f64 = deeds.iter().map(|d| self.p.width(d.0, 14.0)).sum();
        let spare = (close - words) / deeds.len().max(1) as f64 - 4.0;
        let mut at = x;
        // Right after they change, a click could hit the wrong one.
        let settled = game.now - game.deal.1 > 0.3;
        for (name, ink, action) in deeds {
            let wide = self.p.width(name, 14.0) + spare;
            self.block(at, y, wide, 32.0, RAISED);
            self.press((at, y, wide, 32.0), INK, if settled { action } else { Action::Nothing });
            let ink = if matches!(action, Action::Say(_)) { MUTED } else { ink };
            self.strong(name, 14.0, at + wide / 2.0, y + 16.0, CENTER, ink);
            at += wide + 4.0;
        }
        self.block(x + close, y, 32.0, 32.0, RAISED);
        self.press((x + close, y, 32.0, 32.0), INK, Action::Unpin);
        self.icon(Icon::Cross, x + close + 16.0, y + 16.0, 6.0, SOFT);
    }

    /// Whose land the mouse is on, or who was picked.
    fn info(&mut self) {
        let world = &self.game.world;
        let pointed = self.game.pointed.map(|p| p.0).filter(|&p| world.is_player(p));
        let Some(id) = self.pinned().or(pointed) else { return };
        let (player, (x, top)) = (&world.players[id as usize], self.lane());
        self.panel(x, top, WIDTH, self.info_height());
        if self.pinned().is_some() {
            self.deeds(id, x + GAP, top + 72.0);
        }
        let (row, right) = (top + 20.0, x + WIDTH - 16.0);
        self.block(x + 16.0, row - 6.0, 12.0, 12.0, look::color(world, id));
        let ink = if world.allied(id, ME) { ALLIED } else { INK };
        let name = look::name(world, id, ME);
        self.strong(&name, 16.0, x + 36.0, row, LEFT, ink);
        let role = match player.role {
            Role::Human => "Player",
            Role::Nation => "Nation",
            Role::Tribe => "Tribe",
        };
        let feeling = match world.opinion(id, ME) {
            _ if id == ME || player.role != Role::Nation => String::new(),
            _ if world.allied(id, ME) => {
                let left = world.alliance(id, ME).map_or(0, |a| a.ends - world.tick) / TICKS_PER_SECOND;
                format!(", ally for {}:{:02}", left / 60, left % 60)
            }
            o if o < -50.0 => ", hostile".into(),
            o if o < 0.0 => ", distrustful".into(),
            o if o < 50.0 => ", neutral".into(),
            _ => ", friendly".into(),
        };
        let mut traits = String::new();
        if world.is_traitor(id) {
            traits += ", traitor";
        }
        // Your own ban shows on the button.
        if world.has_embargo(id, ME) {
            traits += ", won't trade";
        }
        let after = x + 44.0 + self.p.width(&name, 16.0);
        self.text(&format!("{role}{feeling}{traits}"), 13.0, after, row + 1.0, LEFT, SOFT);
        let gold = short(player.gold);
        self.text(&gold, 13.0, right, row, RIGHT, GOLD);
        let coin = right - self.p.width(&gold, 13.0) - 12.0;
        self.icon(Icon::Coin, coin, row, 6.0, GOLD);
        let away = world.troops_away(id);
        if away > 0 {
            let (ink, away) = (if id == ME { OURS } else { HOSTILE }, troops(away));
            self.text(&away, 13.0, coin - 20.0, row, RIGHT, ink);
            let swords = coin - 32.0 - self.p.width(&away, 13.0);
            self.icon(Icon::Swords, swords, row, 6.0, ink);
        }
        let (row, max) = (top + 48.0, world.max_troops(id));
        self.troop_bar(x + 16.0, row - 12.0, 184.0, player.troops as f64 / max as f64, 0.0, id == ME);
        let count = format!("{} / {}", troops(player.troops), troops(max));
        self.text(&count, 13.0, x + 108.0, row, CENTER, INK);
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            let (bx, n) = (x + 214.0 + 44.0 * i as f64, player.levels[kind as usize]);
            let ink = INK.with_alpha(if n > 0 { 1.0 } else { 0.5 });
            self.icon(kind_icon(kind), bx + 8.0, row, 8.0, ink);
            self.text(&n.to_string(), 13.0, bx + 20.0, row, LEFT, ink);
        }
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

    /// Alliance offers and what happened lately, bottom right.
    fn events(&mut self, above: f64) {
        let world = &self.game.world;
        let (wide, x) = (EVENTS, self.w - EVENTS - GAP);
        let beside = self.w >= WIDTH + 2.0 * (EVENTS + 2.0 * GAP);
        let mut y = if beside { self.h } else { above } - GAP;
        let messages = self.game.toast.is_some() || self.headline().is_some();
        let highest = self.lane().1 + self.info_height() + if messages { 112.0 } else { GAP };
        // Right after one comes or goes, a click could hit the wrong one.
        let settled = self.game.now - self.game.cards.1 > 0.3;
        let offers = self.game.offers();
        let fit = (((y - highest) / (80.0 + GAP)) as usize).min(4);
        for &(who, new, left) in offers.iter().take(fit) {
            y -= 80.0;
            self.panel(x, y, wide, 80.0);
            let name = look::name(world, who, ME);
            let text = if new {
                format!("{name} wants an alliance")
            } else {
                format!("Extend alliance with {name}?")
            };
            self.strong(&text, 14.0, x + 16.0, y + 20.0, LEFT, INK);
            // How long the offer stands.
            let seconds = format!("{}s", left.div_ceil(TICKS_PER_SECOND));
            self.text(&seconds, 12.0, x + wide - 16.0, y + 20.0, RIGHT, MUTED);
            let act = |order| if settled { Action::Order(order) } else { Action::Nothing };
            let yes = act(Order::Ally { player: ME, with: who });
            self.choice((x + 16.0, y + 36.0, 96.0, 28.0), true, if new { "Accept" } else { "Extend" }, yes);
            if new {
                let no = act(Order::Refuse { player: ME, from: who });
                self.choice((x + 120.0, y + 36.0, 96.0, 28.0), false, "Refuse", no);
            }
            y -= GAP;
        }
        if offers.len() > fit {
            y -= 24.0;
            self.block(x, y, wide, 24.0, PANEL.with_alpha(0.95));
            let text = format!("{} more alliances to answer", offers.len() - fit);
            self.text(&text, 14.0, x + 16.0, y + 12.0, LEFT, INK);
            y -= 4.0;
        }
        // A new line pushes the others up.
        let push = self.game.log.front().map_or(1.0, |l| ((self.game.now - l.born) / 0.14).min(1.0));
        y += 28.0 * (1.0 - push);
        for line in self.game.log.iter().take(6) {
            let age = self.game.now - line.born;
            let fade = (age / 0.14).min(1.0).min((8.0 - age) / 0.2).max(0.0) as f32;
            if y - 24.0 < highest {
                break;
            }
            y -= 24.0;
            self.block(x, y, wide, 24.0, PANEL.with_alpha(0.95 * fade));
            self.text(&line.text, 14.0, x + 16.0, y + 12.0, LEFT, line.color.with_alpha(fade));
            y -= 4.0;
        }
    }

    /// What matters most right now.
    fn headline(&self) -> Option<&'static str> {
        if self.game.paused {
            Some("Paused")
        } else if self.game.world.immune() && self.game.me().alive() {
            Some("Nobody but tribes can be attacked yet")
        } else {
            None
        }
    }

    fn messages(&mut self) {
        // Under the panel of whoever the mouse is on.
        let (x, y) = self.lane();
        let (x, y) = (x + WIDTH / 2.0, y + self.info_height() + GAP + 20.0);
        if let Some(line) = self.headline() {
            let wide = self.p.width(line, 20.0) + 32.0;
            self.p.panel(self.rect(x - wide / 2.0, y - 20.0, wide, 40.0), RADIUS, self.s);
            self.strong(line, 20.0, x, y, CENTER, INK);
        }
        if let Some((toast, born)) = self.game.toast {
            let wide = self.p.width(toast, 14.0) + 32.0;
            let (y, age) = (y + 48.0, self.game.now - born);
            let area = self.rect(x - wide / 2.0, y - 16.0, wide, 32.0);
            self.p.fade((age / 0.14).min((2.0 - age) / 0.2).clamp(0.0, 1.0), area.inflate(16.0, 16.0));
            self.p.panel(area, RADIUS, self.s);
            self.text(toast, 14.0, x, y, CENTER, HOSTILE);
            self.p.end_fade();
        }
    }

    /// The title, as in the corner of a map sheet, and how strong the nations are. Returns the
    /// top edge.
    fn start(&mut self) -> f64 {
        let (x, y) = ((self.w - WIDTH) / 2.0, self.h - TITLE - GAP);
        self.panel(x, y, WIDTH, TITLE);
        let (left, right, s) = (x + 24.0, x + WIDTH - 24.0, self.s);
        self.strong("Dreadfront", 32.0, left, y + 36.0, LEFT, INK);
        self.strong("Click the map to start", 16.0, right, y + 42.0, RIGHT, INK);
        self.p.front(OURS, left * s..right * s, (y + 68.0) * s, s);
        self.text("How strong the nations are", 13.0, left, y + 96.0, LEFT, SOFT);
        let names = ["Easy", "Medium", "Hard", "Impossible"];
        let wide = (right - left - 3.0 * GAP) / 4.0;
        for (i, (difficulty, name)) in Difficulty::ALL.into_iter().zip(names).enumerate() {
            let picked = self.game.world.difficulty == difficulty;
            let bx = left + (wide + GAP) * i as f64;
            self.choice((bx, y + 112.0, wide, 40.0), picked, name, Action::Difficulty(difficulty));
        }
        y
    }

    fn alarm(&mut self) {
        let Some((color, since)) = self.game.alarm else { return };
        let t = (self.game.now - since) / 1.6;
        let bright = (0.5 - 0.5 * (t * std::f64::consts::TAU).cos()) as f32;
        let frame = self.rect(0.0, 0.0, self.w, self.h).inset(-4.0 * self.s);
        self.p.stroke(8.0 * self.s, color.with_alpha(bright * 0.8), &frame);
    }

    fn end(&mut self, age: f64) {
        let world = &self.game.world;
        let all = self.rect(0.0, 0.0, self.w, self.h);
        self.p.fade((age / 0.18).clamp(0.0, 1.0), all);
        self.p.fill(BLACK.with_alpha(0.55), &all);
        self.p.hits.push((all, Action::Nothing));
        let title = match world.winner {
            Some(ME) => "Victory".into(),
            Some(winner) => format!("{} won", look::name(world, winner, ME)),
            None => "You fell".into(),
        };
        let (wide, tall) = (480.0, 216.0);
        let (x, y) = ((self.w - wide) / 2.0, (self.h - tall) / 2.0);
        self.panel(x, y, wide, tall);
        let (left, right) = (x + 32.0, x + wide - 32.0);
        let size = (40.0 * (right - left) / self.p.width(&title, 40.0)).min(40.0);
        self.strong(&title, size, left, y + 48.0, LEFT, INK);
        // The front line, as far across as the land you hold.
        let share = self.game.me().tiles as f64 / (world.land - world.fallout).max(1) as f64;
        let (s, line) = (self.s, y + 88.0);
        self.p.fill(INK.with_alpha(0.16), &self.rect(left, line - 1.0, right - left, 2.0));
        if self.game.me().alive() {
            self.p.front(OURS, left * s..(left + (right - left) * share) * s, line * s, s);
            let percent = format!("{:.1}%", share * 100.0);
            let after = left + self.p.width(&percent, 14.0) + 8.0;
            self.strong(&percent, 14.0, left, y + 116.0, LEFT, OURS);
            self.text("of the land is yours", 14.0, after, y + 116.0, LEFT, SOFT);
        } else {
            self.text("You hold no land", 14.0, left, y + 116.0, LEFT, SOFT);
        }
        let seconds = world.tick / TICKS_PER_SECOND;
        self.text(&format!("{:02}:{:02}", seconds / 60, seconds % 60), 14.0, right, y + 116.0, RIGHT, SOFT);
        let watch = if self.game.me().alive() { "Keep playing" } else { "Watch" };
        let half = (right - left - GAP) / 2.0;
        // It can come up under a click that was meant for the map.
        let act = |action| if age > 0.4 { action } else { Action::Nothing };
        self.choice((left, y + 144.0, half, 40.0), true, "New game", act(Action::NewGame));
        self.choice((left + half + GAP, y + 144.0, half, 40.0), false, watch, act(Action::Watch));
        self.p.end_fade();
    }
}
