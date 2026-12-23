//! The panels around the map.

use sim::{Difficulty, Kind, Order, RENEW_TICKS, Role, TICKS_PER_SECOND, Weapon};
use vello::kurbo::{Line, Point, Rect, RoundedRect};
use vello::peniko::Color;

use crate::game::{Action, Game, ME, SPEEDS, Tool};
use crate::look;
use crate::paint::{
    ACCENT, BLACK, CENTER, DIM, GOLD, GREEN, Icon, LEFT, LIGHT, NAVY, ORANGE, Painter, RED, RIGHT, WHITE,
    rgb, short, troops,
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

const WIDTH: f64 = 500.0;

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
    // Small windows get small panels.
    let s = game.scale.min(game.screen.x as f64 / (WIDTH + 20.0));
    let (w, h) = (game.screen.x as f64 / s, game.screen.y as f64 / s);
    let mouse = Point::new(game.mouse.x as f64 / s, game.mouse.y as f64 / s);
    let mut hud = Hud { p, game, s, w, h, mouse };
    hud.alarm();
    let spawning = game.world.spawning();
    if spawning {
        hud.start();
    } else if game.me().alive() {
        let top = hud.control();
        hud.attacks(top);
    }
    hud.leaderboard();
    hud.info();
    hud.corner();
    hud.events();
    hud.messages();
    if !spawning && !game.watching && (game.world.winner.is_some() || !game.me().alive()) {
        hud.end();
    }
}

impl Hud<'_> {
    fn rect(&self, x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::new(x * self.s, y * self.s, (x + w) * self.s, (y + h) * self.s)
    }

    fn panel(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.p.panel(self.rect(x, y, w, h), self.s);
    }

    fn block(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color) {
        self.p.fill(color, &RoundedRect::from_rect(self.rect(x, y, w, h), 4.0 * self.s));
    }

    fn frame(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color) {
        self.p.stroke(1.5 * self.s, color, &RoundedRect::from_rect(self.rect(x, y, w, h), 4.0 * self.s));
    }

    fn text(&mut self, text: &str, size: f64, x: f64, y: f64, align: f64, color: Color) {
        self.p.text(text, size * self.s, (x * self.s, y * self.s), align, color);
    }

    fn icon(&mut self, icon: Icon, x: f64, y: f64, size: f64, color: Color) {
        self.p.icon(icon, (x * self.s, y * self.s), size * self.s, color);
    }

    fn over(&self, x: f64, y: f64, w: f64, h: f64) -> bool {
        self.game.menu.is_none() && Rect::new(x, y, x + w, y + h).contains(self.mouse)
    }

    /// A clickable area; tells whether the mouse is on it.
    fn button(&mut self, x: f64, y: f64, w: f64, h: f64, action: Action) -> bool {
        self.p.hits.push((self.rect(x, y, w, h), action));
        let over = self.over(x, y, w, h);
        if over {
            self.block(x, y, w, h, WHITE.with_alpha(0.1));
        }
        over
    }

    /// The troop bar, the attack slider and the build buttons. Returns the top edge.
    fn control(&mut self) -> f64 {
        let (game, me) = (self.game, self.game.me());
        let (x, y) = ((self.w - WIDTH) / 2.0, self.h - 116.0);
        self.panel(x, y, WIDTH, 124.0);
        let (max, id) = (game.world.max_troops(ME), ME as usize);

        let rate = (game.world.grown(id) - me.troops.min(game.world.grown(id))) * TICKS_PER_SECOND as u64;
        let grows = me.troops * 100 < max * 42;
        let tint = if grows { GREEN } else { ORANGE };
        self.block(x + 8.0, y + 8.0, 104.0, 24.0, tint.with_alpha(0.15));
        self.text(&format!("+{}/s", troops(rate)), 14.0, x + 60.0, y + 20.0, CENTER, tint);

        let (bar, wide) = (x + 118.0, 276.0);
        self.block(bar, y + 8.0, wide, 24.0, BLACK.with_alpha(0.4));
        let full = |n: f64| (n / max as f64).clamp(0.0, 1.0) * wide;
        let away = game.world.troops_away(ME) as f64;
        let home = full(game.shown_troops);
        self.block(bar, y + 8.0, full(game.shown_troops + away), 24.0, rgb(0xbae6fd).with_alpha(0.5));
        self.block(bar, y + 8.0, home, 24.0, ACCENT);
        let count = format!("{} / {}", troops(me.troops), troops(max));
        self.text(&count, 16.0, bar + wide / 2.0, y + 20.0, CENTER, WHITE);

        self.block(x + 400.0, y + 8.0, 92.0, 24.0, GOLD.with_alpha(0.12));
        self.icon(Icon::Coin, x + 413.0, y + 20.0, 7.0, GOLD);
        self.text(&short(me.gold), 14.0, x + 484.0, y + 20.0, RIGHT, GOLD);

        self.icon(Icon::Swords, x + 18.0, y + 49.0, 8.0, WHITE);
        let sends = format!("{}% ({})", game.share, troops(game.sends()));
        self.text(&sends, 13.0, x + 32.0, y + 49.0, LEFT, WHITE);
        let (track, long) = (x + 140.0, 345.0);
        let knob = track + long * game.share as f64 / 100.0;
        let line = |hud: &Self, to: f64| {
            let y = (y + 49.0) * hud.s;
            Line::new((track * hud.s, y), (to * hud.s, y))
        };
        self.p.stroke(4.0 * self.s, WHITE.with_alpha(0.2), &line(self, track + long));
        self.p.stroke(4.0 * self.s, ACCENT, &line(self, knob));
        for quarter in 1..=4 {
            let tick = track + long * quarter as f64 / 4.0;
            self.block(tick - 0.5, y + 45.0, 1.0, 8.0, WHITE.with_alpha(0.4));
        }
        self.p.disc(WHITE, (knob * self.s, (y + 49.0) * self.s), 8.0 * self.s);
        self.p.hits.push((self.rect(track, y + 38.0, long, 22.0), Action::Slide));

        let mut hovered = None;
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            let (bx, by, bw, bh) = (x + 8.0 + i as f64 * 48.8, y + 66.0, 44.8, 42.0);
            let locked = tool.needs().is_some_and(|k| me.finished[k as usize] == 0);
            let poor = me.gold < tool.price(&game.world);
            let fade = if locked {
                0.3
            } else if poor {
                0.5
            } else {
                1.0
            };
            let picked = game.tool == Some(tool);
            self.block(bx, by, bw, bh, if picked { ACCENT.with_alpha(0.25) } else { WHITE.with_alpha(0.05) });
            if picked {
                self.frame(bx, by, bw, bh, LIGHT);
            }
            if self.button(bx, by, bw, bh, Action::Pick(tool)) {
                hovered = Some((tool, i, bx + bw / 2.0, by));
            }
            self.icon(tool_icon(tool), bx + 22.0, by + 19.0, 10.0, WHITE.with_alpha(fade));
            let key = ((i + 1) % 10).to_string();
            self.text(&key, 10.0, bx + 4.0, by + 8.0, LEFT, DIM);
            let owned = match tool {
                Tool::Build(kind) => Some(me.levels[kind as usize]),
                Tool::Warship => Some(game.world.warships.iter().filter(|s| s.player == ME).count() as u32),
                Tool::Nuke(_) => None,
            };
            if let Some(owned) = owned {
                self.text(&owned.to_string(), 11.0, bx + 22.0, by + 36.0, CENTER, WHITE.with_alpha(fade));
            }
            if locked {
                self.icon(Icon::Lock, bx + 37.0, by + 34.0, 5.0, DIM);
            }
        }
        if let Some((tool, i, tx, ty)) = hovered {
            self.tip(tool, i, tx, ty);
        }
        y
    }

    /// What a build button does and costs.
    fn tip(&mut self, tool: Tool, key: usize, x: f64, y: f64) {
        let title = format!("{} [{}]", tool.name(), (key + 1) % 10);
        let needs = tool.needs().filter(|k| self.game.me().finished[*k as usize] == 0);
        let about = match needs {
            Some(Kind::Port) => "Needs a port first",
            Some(_) => "Needs a missile silo first",
            None => tool.about(),
        };
        let wide = self.p.width(about, 12.0).max(self.p.width(&title, 14.0)) + 24.0;
        let (x, top) = ((x - wide / 2.0).min(self.w - wide - 4.0).max(4.0), y - 72.0);
        self.panel(x, top, wide, 66.0);
        self.text(&title, 14.0, x + 12.0, top + 15.0, LEFT, WHITE);
        self.text(about, 12.0, x + 12.0, top + 33.0, LEFT, DIM);
        let price = tool.price(&self.game.world);
        let ink = if self.game.me().gold < price { RED } else { GOLD };
        self.text(&format!("{} gold", short(price)), 12.0, x + 12.0, top + 51.0, LEFT, ink);
    }

    /// Attacks and boats, two to a row above the control panel.
    fn attacks(&mut self, bottom: f64) {
        let world = &self.game.world;
        let name = |p: u32| if p == tile::NOBODY { "Free land".into() } else { look::name(world, p, ME) };
        struct Row {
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
                let text = format!("{count} {}", name(a.player));
                rows.push(Row { text, color: RED, icon: Icon::Swords, go, button, faded: false });
            } else if a.player == ME {
                let stop = Order::Retreat { player: ME, target: a.target };
                let button = a.home.is_none().then_some((Icon::Cross, Action::Order(stop)));
                let text = format!("{count} {}", name(a.target));
                rows.push(Row {
                    text,
                    color: LIGHT,
                    icon: Icon::Swords,
                    go,
                    button,
                    faded: a.home.is_some(),
                });
            }
        }
        for b in world.boats.iter().filter(|b| b.player == ME) {
            let back = Action::Order(Order::Recall { player: ME, boat: b.id });
            let text = format!("{} lands in {}s", troops(b.troops), b.path.len() as u32 / TICKS_PER_SECOND);
            let button = (!b.home).then_some((Icon::Cross, back));
            let go = Some(self.game.middle_of(b.at()));
            rows.push(Row { text, color: LIGHT, icon: Icon::Boat, go, button, faded: b.home });
        }
        let shown = rows.len().min(8);
        let left = (self.w - WIDTH) / 2.0;
        for (i, row) in rows.into_iter().take(shown).enumerate() {
            let wide = (WIDTH - 4.0) / 2.0;
            let x = left + (i % 2) as f64 * (wide + 4.0);
            let y = bottom - 30.0 * ((shown - 1) / 2 - i / 2 + 1) as f64;
            self.panel(x, y, wide, 26.0);
            self.block(x, y, wide, 26.0, row.color.with_alpha(0.12));
            let fade = if row.faded { 0.55 } else { 1.0 };
            if let Some(go) = row.go {
                self.button(x, y, wide - 28.0, 26.0, Action::Go(go));
            }
            self.icon(row.icon, x + 14.0, y + 13.0, 7.0, row.color.with_alpha(fade));
            self.text(&row.text, 13.0, x + 28.0, y + 13.0, LEFT, row.color.with_alpha(fade));
            if let Some((icon, action)) = row.button {
                self.button(x + wide - 26.0, y + 1.0, 24.0, 24.0, action);
                self.icon(icon, x + wide - 14.0, y + 13.0, 6.0, WHITE);
            }
        }
    }

    fn leaderboard(&mut self) {
        let world = &self.game.world;
        self.panel(-8.0, -8.0, 48.0, 48.0);
        self.button(4.0, 4.0, 32.0, 32.0, Action::Leaderboard);
        self.icon(Icon::Crown, 20.0, 20.0, 10.0, if self.game.leaderboard { GOLD } else { WHITE });
        if !self.game.leaderboard {
            return;
        }
        let mut players: Vec<u32> =
            (1..world.players.len() as u32).filter(|&p| world.players[p as usize].alive()).collect();
        players.sort_by_key(|&p| std::cmp::Reverse((world.players[p as usize].tiles, std::cmp::Reverse(p))));
        let ranked = players.into_iter().enumerate().filter(|&(rank, p)| rank < 7 || p == ME);
        let rows: Vec<(usize, u32)> = ranked.collect();
        let wide = 400.0;
        self.panel(0.0, 44.0, wide, 28.0 * (rows.len() + 1) as f64 + 4.0);
        let columns = [(240.0, "Land"), (310.0, "Gold"), (388.0, "Max troops")];
        self.text("Player", 12.0, 52.0, 59.0, LEFT, DIM);
        for (x, title) in columns {
            self.text(title, 12.0, x, 59.0, RIGHT, DIM);
        }
        for (i, (rank, id)) in rows.into_iter().enumerate() {
            let (y, player) = (74.0 + 28.0 * i as f64, &world.players[id as usize]);
            if id == ME {
                self.block(4.0, y, wide - 8.0, 26.0, ACCENT.with_alpha(0.3));
            }
            if let Some(label) = self.game.labels.get(id as usize) {
                self.button(4.0, y, wide - 8.0, 26.0, Action::Go(label.at));
            }
            let middle = y + 13.0;
            self.text(&(rank + 1).to_string(), 13.0, 26.0, middle, RIGHT, DIM);
            self.block(34.0, y + 8.0, 10.0, 10.0, look::color(world, id));
            self.text(&look::name(world, id, ME), 13.0, 52.0, middle, LEFT, WHITE);
            let share = player.tiles as f64 / (world.land - world.fallout).max(1) as f64 * 100.0;
            let share = if share < 10.0 { format!("{share:.2}%") } else { format!("{share:.1}%") };
            let values = [share, short(player.gold), troops(world.max_troops(id))];
            for ((x, _), value) in columns.into_iter().zip(values) {
                self.text(&value, 13.0, x, middle, RIGHT, WHITE);
            }
        }
    }

    /// Whose land the mouse is on.
    fn info(&mut self) {
        let world = &self.game.world;
        let hovered = self.game.hover().map(|t| world.owner(t)).filter(|&p| p != tile::NOBODY);
        let Some(id) = hovered.or(self.game.pinned).filter(|&p| world.is_player(p)) else { return };
        let (player, x) = (&world.players[id as usize], (self.w - 598.0) / 2.0);
        self.panel(x, -8.0, 598.0, 78.0);
        let friend = id == ME || world.allied(id, ME);
        self.block(x + 12.0, 10.0, 14.0, 14.0, look::color(world, id));
        let ink = if friend { GREEN } else { WHITE };
        self.text(&look::name(world, id, ME), 18.0, x + 34.0, 17.0, LEFT, ink);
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
        let traitor = if world.is_traitor(id) { ", traitor" } else { "" };
        self.text(&format!("{role}{feeling}{traitor}"), 12.0, x + 34.0, 37.0, LEFT, DIM);
        self.icon(Icon::Coin, x + 40.0, 56.0, 6.0, GOLD);
        self.text(&short(player.gold), 13.0, x + 52.0, 56.0, LEFT, GOLD);
        let away = world.troops_away(id);
        if away > 0 {
            self.icon(Icon::Swords, x + 110.0, 56.0, 6.0, RED);
            self.text(&troops(away), 13.0, x + 122.0, 56.0, LEFT, RED);
        }
        let max = world.max_troops(id);
        self.block(x + 200.0, 24.0, 144.0, 24.0, BLACK.with_alpha(0.4));
        let full = (player.troops as f64 / max as f64).min(1.0) * 144.0;
        self.block(x + 200.0, 24.0, full, 24.0, ACCENT);
        let count = format!("{} / {}", troops(player.troops), troops(max));
        self.text(&count, 13.0, x + 272.0, 36.0, CENTER, WHITE);
        for (i, kind) in Kind::ALL.into_iter().enumerate() {
            let (bx, n) = (x + 354.0 + 39.5 * i as f64, player.levels[kind as usize]);
            let fade = if n > 0 { 1.0 } else { 0.35 };
            self.block(bx, 22.0, 36.0, 28.0, WHITE.with_alpha(0.06));
            self.icon(kind_icon(kind), bx + 11.0, 36.0, 7.0, WHITE.with_alpha(fade));
            self.text(&n.to_string(), 12.0, bx + 31.0, 36.0, RIGHT, WHITE.with_alpha(fade));
        }
    }

    /// The clock and the speed, top right.
    fn corner(&mut self) {
        let x = self.w - 168.0;
        self.panel(x, -8.0, 176.0, 44.0);
        let seconds = self.game.world.tick / TICKS_PER_SECOND;
        let clock = format!("{:02}:{:02}", seconds / 60, seconds % 60);
        self.text(&clock, 16.0, x + 14.0, 18.0, LEFT, WHITE);
        self.button(x + 72.0, 3.0, 44.0, 30.0, Action::Speed);
        self.text(&format!("{}x", SPEEDS[self.game.speed]), 14.0, x + 94.0, 18.0, CENTER, WHITE);
        self.button(x + 122.0, 3.0, 36.0, 30.0, Action::Pause);
        let icon = if self.game.paused { Icon::Play } else { Icon::Pause };
        self.icon(icon, x + 140.0, 18.0, 8.0, WHITE);
    }

    /// Alliance offers and what happened lately, bottom right.
    fn events(&mut self) {
        let world = &self.game.world;
        let (wide, x) = (384.0, self.w - 384.0);
        let mut y = self.h;
        let mut cards = Vec::new();
        for r in world.requests.iter().filter(|r| r.to == ME) {
            let text = format!("{} wants an alliance", look::name(world, r.from, ME));
            let no = Some(Order::Refuse { player: ME, from: r.from });
            cards.push((text, r.from, no, (r.expires - world.tick) as f64 / 200.0));
        }
        for ally in world.allies(ME) {
            let alliance = world.alliance(ME, ally).expect("allied");
            let left = alliance.ends - world.tick;
            if left <= RENEW_TICKS && !alliance.extend[(ME > ally) as usize] {
                let text = format!("Extend alliance with {}?", look::name(world, ally, ME));
                cards.push((text, ally, None, left as f64 / RENEW_TICKS as f64));
            }
        }
        for (text, who, no, left) in cards.into_iter().take(4) {
            y -= 64.0;
            self.panel(x, y, wide, 60.0);
            self.text(&text, 14.0, x + 12.0, y + 16.0, LEFT, WHITE);
            let yes = Action::Order(Order::Ally { player: ME, with: who });
            self.block(x + 12.0, y + 30.0, 90.0, 22.0, rgb(0x15803d));
            self.button(x + 12.0, y + 30.0, 90.0, 22.0, yes);
            self.text(
                if no.is_some() { "Accept" } else { "Extend" },
                13.0,
                x + 57.0,
                y + 41.0,
                CENTER,
                WHITE,
            );
            if let Some(no) = no {
                self.block(x + 110.0, y + 30.0, 90.0, 22.0, rgb(0xb91c1c));
                self.button(x + 110.0, y + 30.0, 90.0, 22.0, Action::Order(no));
                self.text("Refuse", 13.0, x + 155.0, y + 41.0, CENTER, WHITE);
            }
            self.block(x, y + 57.0, wide * left.clamp(0.0, 1.0), 3.0, LIGHT);
        }
        for line in self.game.log.iter().take(6) {
            let age = self.game.now - line.born;
            let fade = (age / 0.14).min(1.0).min((8.0 - age) / 0.2).max(0.0) as f32;
            y -= 26.0;
            self.block(x, y, wide, 24.0, NAVY.with_alpha(0.8 * fade));
            let rise = 8.0 * (1.0 - fade as f64);
            self.text(&line.text, 14.0, x + 10.0, y + 12.0 + rise, LEFT, line.color.with_alpha(fade));
        }
    }

    fn messages(&mut self) {
        let world = &self.game.world;
        let (x, y) = (self.w / 2.0, self.h * 0.15);
        let line = if world.spawning() {
            Some("Choose where to start")
        } else if self.game.paused {
            Some("Paused")
        } else if world.immune() && self.game.me().alive() {
            Some("Nobody but tribes can be attacked yet")
        } else {
            None
        };
        if let Some(line) = line {
            let wide = self.p.width(line, 20.0) + 32.0;
            self.block(x - wide / 2.0, y - 18.0, wide, 36.0, NAVY.with_alpha(0.85));
            self.text(line, 20.0, x, y, CENTER, WHITE);
        }
        if let Some((toast, _)) = self.game.toast {
            let wide = self.p.width(toast, 14.0) + 32.0;
            let y = y + 44.0;
            self.block(x - wide / 2.0, y - 15.0, wide, 30.0, NAVY.with_alpha(0.95));
            self.frame(x - wide / 2.0, y - 15.0, wide, 30.0, RED.with_alpha(0.6));
            self.text(toast, 14.0, x, y, CENTER, WHITE);
        }
    }

    /// How strong the nations are, chosen before the start.
    fn start(&mut self) {
        let (x, y) = ((self.w - WIDTH) / 2.0, self.h - 74.0);
        self.panel(x, y, WIDTH, 82.0);
        self.text("Nations", 13.0, x + 14.0, y + 14.0, LEFT, DIM);
        let names = ["Easy", "Medium", "Hard", "Impossible"];
        for (i, (difficulty, name)) in Difficulty::ALL.into_iter().zip(names).enumerate() {
            let (bx, wide) = (x + 12.0 + 120.0 * i as f64, 116.0);
            let picked = self.game.world.difficulty == difficulty;
            self.block(bx, y + 28.0, wide, 34.0, if picked { ACCENT } else { WHITE.with_alpha(0.08) });
            self.button(bx, y + 28.0, wide, 34.0, Action::Difficulty(difficulty));
            self.text(name, 14.0, bx + wide / 2.0, y + 45.0, CENTER, WHITE);
        }
    }

    fn alarm(&mut self) {
        let Some((color, since)) = self.game.alarm else { return };
        let t = (self.game.now - since) / 1.6;
        let bright = (0.5 - 0.5 * (t * std::f64::consts::TAU).cos()) as f32;
        let frame = self.rect(0.0, 0.0, self.w, self.h).inset(-8.5 * self.s);
        self.p.stroke(17.0 * self.s, color.with_alpha(bright * 0.8), &frame);
    }

    fn end(&mut self) {
        let world = &self.game.world;
        let won = world.winner == Some(ME);
        let title = match world.winner {
            _ if won => "VICTORY".into(),
            Some(winner) => format!("{} WON", look::name(world, winner, ME).to_uppercase()),
            None => "YOU FELL".into(),
        };
        let (wide, tall) = (560.0, 190.0);
        let (x, y) = ((self.w - wide) / 2.0, (self.h - tall) / 2.0);
        self.panel(x, y, wide, tall);
        let size = (56.0 * 500.0 / self.p.width(&title, 56.0)).min(48.0);
        self.text(
            &title,
            size,
            self.w / 2.0,
            y + 48.0,
            CENTER,
            if won { GOLD } else { WHITE.with_alpha(0.9) },
        );
        let seconds = world.tick / TICKS_PER_SECOND;
        let share = self.game.me().tiles as f64 / world.land.max(1) as f64 * 100.0;
        let summary = format!("{:02}:{:02}   {share:.1}% of the land", seconds / 60, seconds % 60);
        self.text(&summary, 15.0, self.w / 2.0, y + 98.0, CENTER, DIM);
        let watch = if self.game.me().alive() { "Keep playing" } else { "Watch" };
        for (bx, color, name, action) in [
            (x + 90.0, WHITE.with_alpha(0.1), "New game", Action::NewGame),
            (x + 290.0, ACCENT, watch, Action::Watch),
        ] {
            self.block(bx, y + 130.0, 180.0, 38.0, color);
            self.button(bx, y + 130.0, 180.0, 38.0, action);
            self.text(name, 15.0, bx + 90.0, y + 149.0, CENTER, WHITE);
        }
    }
}
