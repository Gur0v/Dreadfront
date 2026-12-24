//! The bottom panel: troops, gold, the attack slider and what to build.

use sim::{Order, TICKS_PER_SECOND};
use vello::kurbo::{BezPath, Line, Point};
use vello::peniko::Color;

use crate::game::{Action, ME, Tool};
use crate::ui::paint::{
    BLACK, CENTER, GOLD, HOSTILE, INK, Icon, LEFT, MUTED, OURS, OURS_AREA, PANEL, RAISED, RIGHT, SOFT, short,
    troops,
};

use super::{GAP, Hud, KNOB, RADIUS, WIDTH};

/// Buttons that have a number key: those of the base game.
const KEYS: usize = 10;

impl Hud<'_> {
    /// Troops at home, then those away, in a bar. Ours ends in the teeth of a front line.
    pub(super) fn troop_bar(&mut self, x: f64, y: f64, w: f64, home: f64, away: f64, ours: bool) {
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

    /// How many buttons the window has room for.
    fn room(&self) -> usize {
        ((self.w - 4.0 * GAP + 4.0) / 48.0) as usize
    }

    /// The width of the bottom panel, which grows with what mods add.
    pub(super) fn width(&self) -> f64 {
        let buttons = KEYS + Tool::added(&self.game.world.rules).len();
        WIDTH + 48.0 * (buttons.min(self.room()) - KEYS) as f64
    }

    /// The troop bar, the attack slider and the build buttons. Returns the top edge, and the
    /// button under the mouse with its place and middle.
    pub(super) fn control(&mut self) -> (f64, Option<(Tool, usize, f64)>) {
        let (game, me) = (self.game, self.game.me());
        let added = Tool::added(&game.world.rules);
        let width = self.width();
        let (left, y) = ((self.w - width) / 2.0, self.h - 132.0 - GAP);
        self.panel(left, y, width, 132.0);
        let (x, right) = (left + GAP, left + width - GAP);
        let (max, id) = (game.world.max_troops(ME), ME as usize);

        let row = y + GAP;
        let rate = game.world.grown(id).saturating_sub(me.troops) * TICKS_PER_SECOND as u64;
        // shortcut: growth is fastest at 42% with the base game's formula. Work it out if mods
        // change that a lot.
        let below_peak = me.troops * 100 < max * 42;
        let tint = if below_peak { INK } else { MUTED };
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
        let mut shown = Tool::ALL.to_vec();
        let room = self.room() - KEYS;
        if added.len() <= room {
            shown.extend(added);
        } else {
            // The last button shows the next ones.
            let pages: Vec<_> = added.chunks(room - 1).collect();
            shown.extend(pages[game.shelf % pages.len()]);
            let (bx, by) = (right - 44.0, y + 72.0);
            self.block(bx, by, 44.0, 52.0, RAISED);
            self.press((bx, by, 44.0, 52.0), INK, Action::MoreTools);
            self.icon(Icon::Play, bx + 22.0, by + 26.0, 7.0, SOFT);
        }
        for (i, tool) in shown.into_iter().enumerate() {
            let (bx, by, size, tall) = (x + 48.0 * i as f64, y + 72.0, 44.0, 52.0);
            let locked = tool.needs(&game.world).is_some();
            let wait = match tool {
                Tool::Act(action) => game.world.action_cooldown(ME, action).div_ceil(TICKS_PER_SECOND),
                _ => 0,
            };
            let poor = me.gold < tool.price(&game.world);
            let fade = if locked {
                0.35
            } else if poor || wait > 0 {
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
            self.icon(tool.words(&game.world.rules).2, bx + 22.0, by + 26.0, 10.0, ink);
            if i < KEYS {
                self.text(&((i + 1) % 10).to_string(), 11.0, bx + 5.0, by + 9.0, LEFT, quiet);
            }
            let owned = match tool {
                Tool::Build(kind) => me.levels[kind.index()],
                Tool::Warship(kind) => {
                    let ships = game.world.warships.iter();
                    ships.filter(|s| s.player == ME && s.kind == kind).count() as u32
                }
                Tool::Nuke(_) | Tool::Act(_) => 0,
            };
            if locked {
                self.icon(Icon::Lock, bx + 22.0, by + 43.0, 5.0, MUTED);
            } else {
                // Until it can be bought again, how long that takes.
                let price = if wait > 0 { format!("{wait}s") } else { short(tool.price(&game.world)) };
                let ink = if picked {
                    PANEL
                } else if poor || wait > 0 {
                    MUTED
                } else {
                    SOFT
                };
                self.text(&price, 11.0, bx + 22.0, by + 43.0, CENTER, ink);
            }
            if owned > 0 {
                let ink = if picked { PANEL } else { INK };
                self.strong(&owned.to_string(), 11.0, bx + size - 5.0, by + 9.0, RIGHT, ink);
            }
        }
        (y, hovered)
    }

    /// What a build button does and costs, above the bottom panel.
    pub(super) fn tip(&mut self, tool: Tool, key: usize, x: f64, bottom: f64) {
        let world = &self.game.world;
        let (title, about, _) = tool.words(&world.rules);
        let about = tool.needs(world).unwrap_or(about);
        let about = &self.cut(about, 13.0, self.w - 24.0 - 2.0 * GAP);
        let name = self.p.width(title, 14.0);
        let wide = self.p.width(about, 13.0).max(name + 28.0) + 24.0;
        let (x, top) = ((x - wide / 2.0).min(self.w - wide - GAP).max(GAP), bottom - 80.0 - GAP);
        self.panel(x, top, wide, 80.0);
        self.strong(title, 14.0, x + 12.0, top + 18.0, LEFT, INK);
        // The key to press, as a keycap.
        if key < KEYS {
            self.block(x + 20.0 + name, top + 8.0, 20.0, 20.0, RAISED);
            self.frame(x + 20.0 + name, top + 8.0, 20.0, 20.0, INK.with_alpha(0.16));
            self.text(&((key + 1) % 10).to_string(), 12.0, x + 30.0 + name, top + 18.0, CENTER, SOFT);
        }
        self.text(about, 13.0, x + 12.0, top + 40.0, LEFT, SOFT);
        let price = tool.price(&self.game.world);
        let ink = if self.game.me().gold < price { HOSTILE } else { GOLD };
        self.icon(Icon::Coin, x + 18.0, top + 62.0, 6.0, ink);
        self.text(&short(price), 13.0, x + 30.0, top + 62.0, LEFT, ink);
    }

    /// Attacks and boats, two to a row above the control panel.
    /// Returns the top edge.
    pub(super) fn attacks(&mut self, bottom: f64) -> f64 {
        let world = &self.game.world;
        let name =
            |p: u32| if p == tile::NOBODY { "Free land".into() } else { self.game.looks.name(world, p, ME) };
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
                let button = Some((Icon::Swords, Action::HitBack(a.player)));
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
        let width = self.width();
        let left = (self.w - width) / 2.0;
        for (i, row) in rows.into_iter().enumerate() {
            let wide = (width - 4.0) / 2.0;
            let x = left + (i % 2) as f64 * (wide + 4.0);
            // From the bottom up, so that a new one doesn't move the others.
            let y = bottom - GAP - 32.0 * (i / 2) as f64 - 28.0;
            self.panel(x, y, wide, 28.0);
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
}
