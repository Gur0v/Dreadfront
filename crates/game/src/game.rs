//! A match as one person plays it: the world, the camera, and what their input does.

use std::collections::{HashMap, HashSet, VecDeque};

use shaders::View;
use sim::{Difficulty, Event, Kind, Order, Role, Weapon, World};
use spirv_std::glam::{UVec2, Vec2};
use vello::kurbo::{Point, Rect};
use vello::peniko::Color;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::KeyCode;

use crate::look::{self, Label};
use crate::menu::{Do, Menu};
use crate::paint::{ALLIED, HOSTILE, Hits, INK, WARNING, short, troops};

pub const MAP: UVec2 = UVec2::new(2048, 1024);
pub const ME: u32 = 1;
const NATIONS: usize = 70;
const TRIBES: usize = 400;
const TICK: f64 = 1.0 / sim::TICKS_PER_SECOND as f64;
/// Pixels the mouse may move during a click before it counts as a drag.
const DRAG_START: f32 = 10.0;
const ZOOM: std::ops::RangeInclusive<f32> = 0.2..=20.0;
/// How far the keys move the view, in pixels a second.
const PAN: f32 = 1250.0;
pub const SPEEDS: [f64; 4] = [0.5, 1.0, 2.0, 4.0];

/// What the next click on the map places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Build(Kind),
    Warship,
    Nuke(Weapon),
}

impl Tool {
    /// In the order of the buttons and their number keys.
    pub const ALL: [Tool; 10] = [
        Tool::Build(Kind::City),
        Tool::Build(Kind::Factory),
        Tool::Build(Kind::Port),
        Tool::Build(Kind::Post),
        Tool::Build(Kind::Silo),
        Tool::Build(Kind::Sam),
        Tool::Warship,
        Tool::Nuke(Weapon::Atom),
        Tool::Nuke(Weapon::Hydrogen),
        Tool::Nuke(Weapon::Mirv),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Build(Kind::City) => "City",
            Tool::Build(Kind::Factory) => "Factory",
            Tool::Build(Kind::Port) => "Port",
            Tool::Build(Kind::Post) => "Defence post",
            Tool::Build(Kind::Silo) => "Missile silo",
            Tool::Build(Kind::Sam) => "SAM launcher",
            Tool::Warship => "Warship",
            Tool::Nuke(Weapon::Atom) => "Atom bomb",
            Tool::Nuke(Weapon::Hydrogen) => "Hydrogen bomb",
            Tool::Nuke(_) => "MIRV",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Tool::Build(Kind::City) => "Room for 25K more troops",
            Tool::Build(Kind::Factory) => "Lays rails and sends trains that earn gold",
            Tool::Build(Kind::Port) => "Sends trade ships that earn gold",
            Tool::Build(Kind::Post) => "Makes land around it hard to take",
            Tool::Build(Kind::Silo) => "Launches nukes",
            Tool::Build(Kind::Sam) => "Shoots down nukes in range",
            Tool::Warship => "Sinks boats and captures trade ships",
            Tool::Nuke(Weapon::Atom) => "Small blast",
            Tool::Nuke(Weapon::Hydrogen) => "Huge blast",
            Tool::Nuke(_) => "Splits over one player's land",
        }
    }

    pub fn price(self, world: &World) -> u64 {
        match self {
            Tool::Build(kind) => world.price(ME, kind),
            Tool::Warship => world.warship_price(ME),
            Tool::Nuke(weapon) => world.weapon_price(weapon),
        }
    }

    /// What has to be built before this can be used.
    pub fn needs(self) -> Option<Kind> {
        match self {
            Tool::Build(_) => None,
            Tool::Warship => Some(Kind::Port),
            Tool::Nuke(_) => Some(Kind::Silo),
        }
    }

    /// The order a click at the tile gives, and the tile it's about, or why there is none.
    /// `new` builds next to a building of the same kind instead of upgrading it.
    pub fn place(self, game: &Game, at: u32, new: bool) -> Result<(Order, u32), &'static str> {
        let world = &game.world;
        match self {
            Tool::Build(kind) => {
                let mine = world.buildings.iter().filter(|b| b.kind == kind && world.owner(b.at) == ME);
                let near = mine.filter(|b| kind != Kind::Post && world.distance(b.at, at) < 15 * 15);
                if let Some(b) = near.min_by_key(|b| world.distance(b.at, at)).filter(|_| !new) {
                    return world
                        .can_upgrade(ME, b.at)
                        .map(|()| (Order::Upgrade { player: ME, at: b.at }, b.at));
                }
                world.can_build(ME, kind, at).map(|site| (Order::Build { player: ME, kind, at: site }, site))
            }
            Tool::Warship => world.can_buy_warship(ME, at).map(|_| (Order::Warship { player: ME, at }, at)),
            Tool::Nuke(weapon) => world
                .can_nuke(ME, weapon, at)
                .map(|_| (Order::Nuke { player: ME, weapon, at, flip: game.flip }, at)),
        }
    }
}

/// What clicking a part of the screen does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Nothing,
    Slide,
    Pick(Tool),
    Order(Order),
    Go(Vec2),
    Strike(u32),
    /// Stops trade with everyone, or starts it again.
    TradeAll {
        stop: bool,
    },
    /// Says why something isn't possible.
    Say(&'static str),
    Unpin,
    Leaderboard,
    Pause,
    Speed,
    Difficulty(Difficulty),
    NewGame,
    Watch,
}

pub struct LogLine {
    pub text: String,
    pub color: Color,
    pub born: f64,
}

/// Text that rises from a place on the map and fades.
pub struct Float {
    pub at: Vec2,
    pub text: String,
    pub born: f64,
    /// A battle won, not income.
    pub battle: bool,
}

pub struct Blast {
    pub at: Vec2,
    pub weapon: Option<Weapon>,
    pub born: f64,
}

struct Press {
    at: Vec2,
    /// What was under the mouse.
    on: Option<Action>,
}

pub struct Game {
    pub world: World,
    pub orders: Vec<Order>,
    /// Seconds since the window opened.
    pub now: f64,
    /// Seconds of play not simulated yet.
    behind: f64,
    pub paused: bool,
    pub speed: usize,
    pub center: Vec2,
    pub zoom: f32,
    /// Where the camera is flying.
    fly: Option<Vec2>,
    pub mouse: Vec2,
    press: Option<Press>,
    moved: f32,
    /// The window's size and scale.
    pub screen: Vec2,
    pub scale: f64,
    pub held: HashSet<KeyCode>,
    /// What can be clicked, as drawn last.
    pub hits: Hits,
    pub menu: Option<Menu>,
    pub tool: Option<Tool>,
    /// The nuke's curve bows down.
    pub flip: bool,
    pub fleet: Vec<u32>,
    /// Whose panel stays open.
    pub pinned: Option<u32>,
    /// Share of the army each attack sends, in percent.
    pub share: u32,
    pub toast: Option<(&'static str, f64)>,
    pub log: VecDeque<LogLine>,
    pub floats: Vec<Float>,
    pub blasts: Vec<Blast>,
    /// A frame that blinks around the screen, since when.
    pub alarm: Option<(Color, f64)>,
    pub leaderboard: bool,
    /// The end screen was closed.
    pub watching: bool,
    /// When the end screen came up, if it's there.
    pub ended: Option<f64>,
    /// Whose land the mouse was on last, and when.
    pub pointed: Option<(u32, f64)>,
    /// Who the alliance cards are from, and since when it's these.
    pub cards: (Vec<u32>, f64),
    /// Who the info panel deals with and whether they're an ally, and since when.
    pub deal: (Option<(u32, bool)>, f64),
    /// When this match was set up.
    born: f64,
    pub labels: Vec<Label>,
    next_labels: f64,
    /// Where the troop counts on the fronts are, by attacker and target.
    pub fronts: HashMap<(u32, u32), Vec2>,
    /// Where each ship was in the last three ticks, the latest last.
    wakes: HashMap<u32, [Vec2; 3]>,
    /// The troop bar, gliding after the real number.
    pub shown_troops: f64,
    /// Someone new has to be uploaded to the GPU.
    pub fresh: bool,
}

impl Game {
    pub fn new(seed: u32, difficulty: Difficulty) -> Self {
        let roles = [vec![Role::Human], vec![Role::Nation; NATIONS], vec![Role::Tribe; TRIBES]].concat();
        Self::with(World::new(MAP.x, MAP.y, seed, difficulty, &roles))
    }

    pub fn with(world: World) -> Self {
        let mut game = Self {
            center: Vec2::new(world.width as f32, world.height as f32) / 2.0,
            world,
            orders: Vec::new(),
            now: 0.0,
            behind: 0.0,
            paused: false,
            speed: 1,
            zoom: 1.0,
            fly: None,
            mouse: Vec2::ZERO,
            press: None,
            moved: 0.0,
            screen: Vec2::new(1600.0, 900.0),
            scale: 1.0,
            held: HashSet::new(),
            hits: Vec::new(),
            menu: None,
            tool: None,
            flip: false,
            fleet: Vec::new(),
            pinned: None,
            share: 20,
            toast: None,
            log: VecDeque::new(),
            floats: Vec::new(),
            blasts: Vec::new(),
            alarm: None,
            leaderboard: false,
            watching: false,
            ended: None,
            pointed: None,
            cards: Default::default(),
            deal: Default::default(),
            born: f64::NEG_INFINITY,
            labels: Vec::new(),
            next_labels: 0.0,
            fronts: HashMap::new(),
            wakes: HashMap::new(),
            shown_troops: 0.0,
            fresh: true,
        };
        game.fit();
        game
    }

    /// Shows the whole map, between the panels at the top and the bottom.
    fn fit(&mut self) {
        let s = self.panel_scale() as f32;
        let (top, bottom) = (96.0 * s, (crate::hud::TITLE as f32 + 24.0) * s);
        let room = self.screen - Vec2::new(48.0 * s, top + bottom);
        self.zoom = (room / self.size()).min_element().clamp(*ZOOM.start(), *ZOOM.end());
        self.center = self.size() / 2.0 + Vec2::new(0.0, (bottom - top) / 2.0 / self.zoom);
    }

    /// Window pixels for each pixel of the panels. They shrink in small windows.
    pub fn panel_scale(&self) -> f64 {
        self.scale.min(self.screen.x as f64 / 768.0).min(self.screen.y as f64 / 560.0)
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(self.world.width as f32, self.world.height as f32)
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>, scale: f64) {
        self.screen = Vec2::new(size.width.max(1) as f32, size.height.max(1) as f32);
        self.scale = scale;
        if self.world.spawning() {
            self.fit();
        }
    }

    pub fn me(&self) -> &sim::Player {
        &self.world.players[ME as usize]
    }

    pub fn view(&self) -> View {
        View {
            center: self.center,
            screen: self.screen,
            map: UVec2::new(self.world.width, self.world.height),
            zoom: self.zoom,
            time: self.now as f32,
            hover: self.hover().map_or(0, |t| self.world.owner(t)),
            relations: self.held.contains(&KeyCode::Space) as u32,
            scale: self.panel_scale() as f32,
            pad: 0,
        }
    }

    pub fn world_at(&self, pixel: Vec2) -> Vec2 {
        self.center + (pixel - self.screen / 2.0) / self.zoom
    }

    pub fn pixel_of(&self, world: Vec2) -> Point {
        let p = (world - self.center) * self.zoom + self.screen / 2.0;
        Point::new(p.x as f64, p.y as f64)
    }

    pub fn middle_of(&self, tile: u32) -> Vec2 {
        Vec2::new((tile % self.world.width) as f32 + 0.5, (tile / self.world.width) as f32 + 0.5)
    }

    pub fn mouse_point(&self) -> Point {
        Point::new(self.mouse.x as f64, self.mouse.y as f64)
    }

    /// What's under the mouse on the screen itself.
    pub fn under_mouse(&self) -> Option<Action> {
        let at = self.mouse_point();
        self.hits.iter().rev().find(|(rect, _): &&(Rect, _)| rect.contains(at)).map(|h| h.1)
    }

    /// The tile under the mouse, unless a panel is.
    pub fn hover(&self) -> Option<u32> {
        let at = self.world_at(self.mouse).floor();
        // It's at -1 while outside the window.
        let on_map =
            self.mouse.cmpge(Vec2::ZERO).all() && at.cmpge(Vec2::ZERO).all() && at.cmplt(self.size()).all();
        (on_map && self.under_mouse().is_none() && self.menu.is_none())
            .then(|| at.y as u32 * self.world.width + at.x as u32)
    }

    /// The troops an attack sends.
    pub fn sends(&self) -> u64 {
        self.me().troops * self.share as u64 / 100
    }

    /// Where to draw a ship. It cuts the corners between the last tiles it was on, so that it glides
    /// instead of hopping from tile to tile.
    pub fn glide(&self, ship: u32, at: u32) -> Vec2 {
        let Some([a, b, c]) = self.wakes.get(&ship) else { return self.middle_of(at) };
        let t = self.partial() as f32;
        // A quadratic B-spline.
        a.midpoint(*b).lerp(*b, t).lerp(b.lerp(b.midpoint(*c), t), t)
    }

    /// Notes where the ships are after a tick.
    fn follow_ships(&mut self) {
        let world = &self.world;
        let boats = world.boats.iter().map(|b| (b.id, b.at()));
        let trade = world.trade.iter().map(|t| (t.id, t.at()));
        let ships = boats.chain(trade).chain(world.warships.iter().map(|s| (s.id, s.at)));
        let wake = |(id, at)| {
            let now = self.middle_of(at);
            let [_, a, b] = self.wakes.get(&id).copied().unwrap_or([now; 3]);
            (id, [a, b, now])
        };
        self.wakes = ships.map(wake).collect();
    }

    /// How far the time is into the next tick, 0 to 1.
    pub fn partial(&self) -> f64 {
        (self.behind / TICK).min(1.0)
    }

    /// Alliances to answer: with whom, whether it's a new one, and the ticks left.
    pub fn offers(&self) -> Vec<(u32, bool, u32)> {
        let world = &self.world;
        let asked = world.requests.iter().filter(|r| r.to == ME);
        let mut offers: Vec<_> = asked.map(|r| (r.from, true, r.expires - world.tick)).collect();
        for ally in world.allies(ME) {
            let alliance = world.alliance(ME, ally).expect("allied");
            let left = alliance.ends - world.tick;
            if left <= sim::RENEW_TICKS && !alliance.extend[(ME > ally) as usize] {
                offers.push((ally, false, left));
            }
        }
        offers
    }

    /// The mouse button went down on this and is still down.
    pub fn pressing(&self, action: Action) -> bool {
        self.press.as_ref().is_some_and(|p| p.on == Some(action))
    }

    fn say(&mut self, what: &'static str) {
        self.toast = Some((what, self.now));
    }

    // --- Time ---

    pub fn advance(&mut self, dt: f64) {
        self.now += dt;
        self.move_camera(dt as f32);
        if !self.paused {
            // After a long stall, slow down instead of racing to catch up.
            self.behind = (self.behind + dt * SPEEDS[self.speed]).min(3.0 * TICK);
            while self.behind >= TICK {
                self.behind -= TICK;
                self.tick();
            }
        } else if self.world.spawning() {
            self.paused = false;
        }
        let now = self.now;
        self.toast = self.toast.filter(|t| now < t.1 + 2.0);
        self.alarm = self.alarm.filter(|a| now < a.1 + 3.2);
        self.log.retain(|l| now < l.born + 8.0);
        self.floats.retain(|f| now < f.born + if f.battle { 2.5 } else { 1.5 });
        self.blasts.retain(|b| now < b.born + 1.5);

        if now >= self.next_labels {
            self.next_labels = now + 3.0;
            look::place(&self.world, &mut self.labels, ME);
        }
        self.labels.iter_mut().for_each(|l| l.glide(dt as f32));
        let real = self.me().troops as f64;
        self.shown_troops += (real - self.shown_troops) * (1.0 - (-dt * 15.0).exp());

        let over = !self.world.spawning() && (self.world.winner.is_some() || !self.me().alive());
        self.ended = (over && !self.watching).then(|| self.ended.unwrap_or(now));
        match self.hover().map(|t| self.world.owner(t)).filter(|&p| self.world.is_player(p)) {
            Some(who) => self.pointed = Some((who, now)),
            // The panel itself may lie over the country.
            None if self.under_mouse().is_some() => {}
            // Short gaps between countries don't make the panel blink.
            None => self.pointed = self.pointed.filter(|p| now < p.1 + 0.15),
        }
        let cards: Vec<u32> = self.offers().iter().map(|o| o.0).collect();
        if cards != self.cards.0 {
            self.cards = (cards, now);
        }
        let deal = self.pinned.map(|p| (p, self.world.allied(ME, p)));
        if deal != self.deal.0 {
            self.deal = (deal, now);
        }

        let mut fronts = HashMap::new();
        for a in self.world.attacks.iter().filter(|a| a.player == ME || a.target == ME) {
            let Some((x, y)) = a.middle(self.world.width) else { continue };
            let to = Vec2::new(x, y);
            let from = self.fronts.get(&(a.player, a.target)).copied().unwrap_or(to);
            fronts.insert((a.player, a.target), from.lerp(to, 1.0 - (-dt as f32 * 8.0).exp()));
        }
        self.fronts = fronts;
    }

    fn move_camera(&mut self, dt: f32) {
        let held = |keys: [KeyCode; 2]| keys.iter().any(|k| self.held.contains(k)) as u32 as f32;
        let x = held([KeyCode::KeyD, KeyCode::ArrowRight]) - held([KeyCode::KeyA, KeyCode::ArrowLeft]);
        let y = held([KeyCode::KeyS, KeyCode::ArrowDown]) - held([KeyCode::KeyW, KeyCode::ArrowUp]);
        let zoom = held([KeyCode::KeyE, KeyCode::Equal]) - held([KeyCode::KeyQ, KeyCode::Minus]);
        // Shift gives these keys other meanings.
        let pan = if self.shift() { Vec2::ZERO } else { Vec2::new(x, y) };
        if pan != Vec2::ZERO || zoom != 0.0 {
            (self.fly, self.menu) = (None, None);
            self.center += pan * PAN * dt / self.zoom;
            self.zoom_by((zoom * dt * 4.0).exp(), self.screen / 2.0);
        }
        if let Some(to) = self.fly {
            let step = (to - self.center) * (1.0 - (-3.5 * dt).exp());
            self.center += step.clamp_length_max(940.0 * dt);
            if self.center.distance(to) < 2.0 {
                self.fly = None;
            }
        }
        self.center = self.center.clamp(Vec2::ZERO, self.size());
    }

    fn shift(&self) -> bool {
        self.held.contains(&KeyCode::ShiftLeft) || self.held.contains(&KeyCode::ShiftRight)
    }

    fn zoom_by(&mut self, factor: f32, around: Vec2) {
        // Keep what's there where it is.
        let under = self.world_at(around);
        self.zoom = (self.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
        self.center = (self.center + under - self.world_at(around)).clamp(Vec2::ZERO, self.size());
    }

    fn tick(&mut self) {
        let spawning = self.world.spawning();
        let orders = std::mem::take(&mut self.orders);
        let undecided = self.world.winner.is_none();
        self.world.step(&orders);
        self.follow_ships();
        if undecided && self.world.winner.is_some() {
            self.watching = false;
        }
        if spawning && !self.world.spawning() {
            self.leaderboard = true;
            self.zoom = 8.0;
            self.fly = Some(self.middle_of(self.me().home));
            self.next_labels = 0.0;
        }
        if !self.me().alive() {
            (self.tool, self.menu) = (None, None);
        }
        let ships = &self.world.warships;
        self.fleet.retain(|id| ships.iter().any(|s| s.id == *id));
        for event in std::mem::take(&mut self.world.events) {
            self.notice(event);
        }
    }

    fn write(&mut self, color: Color, text: String) {
        self.log.push_front(LogLine { text, color, born: self.now });
        self.log.truncate(8);
    }

    fn notice(&mut self, event: Event) {
        let name = |p: u32| look::name(&self.world, p, ME);
        match event {
            Event::Attacked { by, target: ME, troops: sent } if self.world.role(by) != Role::Tribe => {
                let text = format!("{} attacks you with {}", name(by), troops(sent));
                let big = sent * 5 >= self.me().troops;
                self.write(HOSTILE, text);
                if big && self.alarm.is_none() {
                    self.alarm = Some((WARNING, self.now));
                }
            }
            Event::Conquered { winner: ME, loser, gold } => {
                let label = self.labels.get(loser as usize).copied().unwrap_or_default();
                let text = format!("You conquered {} and took {} gold", name(loser), short(gold));
                self.write(INK, text);
                let text = format!("+ {}", short(gold));
                self.floats.push(Float { at: label.at, text, born: self.now, battle: true });
            }
            Event::Income { player: ME, at, gold } => {
                let (at, text) = (self.middle_of(at), format!("+ {}", short(gold)));
                self.floats.push(Float { at, text, born: self.now, battle: false });
            }
            Event::Launched { by, weapon, at } if self.world.owner(at) == ME && by != ME => {
                let what = if weapon == Weapon::Atom { "an atom bomb" } else { "a huge nuke" };
                self.write(HOSTILE, format!("{} launched {what} at you", name(by)));
            }
            Event::Blast { weapon, at } => {
                self.blasts.push(Blast { at: self.middle_of(at), weapon: Some(weapon), born: self.now });
            }
            Event::Intercepted { at } | Event::ShipLost { at } | Event::BuildingLost { at } => {
                self.blasts.push(Blast { at: self.middle_of(at), weapon: None, born: self.now });
            }
            Event::Allied { a, b } if a == ME || b == ME => {
                self.write(ALLIED, format!("You and {} are now allies", name(if a == ME { b } else { a })));
            }
            Event::Refused { by, from: ME } => self.write(INK, format!("{} refused your alliance", name(by))),
            Event::Betrayed { by, ally: ME } => {
                self.write(HOSTILE, format!("{} betrayed you", name(by)));
                self.alarm = Some((HOSTILE, self.now));
            }
            Event::Betrayed { by: ME, ally } => {
                // Nobody minds betraying a traitor.
                let price = if self.world.is_traitor(ME) { " and are a traitor for 30s" } else { "" };
                self.write(WARNING, format!("You betrayed {}{price}", name(ally)));
            }
            Event::Expired { a, b } if a == ME || b == ME => {
                let other = name(if a == ME { b } else { a });
                self.write(INK, format!("Your alliance with {other} ended"));
            }
            Event::Gift { from, to: ME, troops: sent, gold } => {
                let what = if sent > 0 {
                    format!("{} troops", troops(sent))
                } else {
                    format!("{} gold", short(gold))
                };
                self.write(ALLIED, format!("{} sent you {what}", name(from)));
            }
            Event::Targeted { by, who } if self.world.allied(by, ME) => {
                self.write(INK, format!("{} wants help against {}", name(by), name(who)));
            }
            _ => {}
        }
    }

    // --- Input ---

    pub fn pointer(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let mouse = Vec2::new(position.x as f32, position.y as f32);
                let step = mouse - self.mouse;
                self.mouse = mouse;
                let Some(press) = &self.press else { return };
                self.moved = self.moved.max((mouse - press.at).abs().element_sum());
                match press.on {
                    Some(Action::Slide) => self.slide(),
                    None if self.menu.is_none() => {
                        self.fly = None;
                        self.center = (self.center - step / self.zoom).clamp(Vec2::ZERO, self.size());
                    }
                    _ => {}
                }
            }
            // Nothing stays lit up.
            WindowEvent::CursorLeft { .. } if self.press.is_none() => self.mouse = Vec2::splat(-1.0),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                self.press = Some(Press { at: self.mouse, on: self.under_mouse() });
                self.moved = 0.0;
                if self.under_mouse() == Some(Action::Slide) {
                    self.slide();
                }
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                let Some(press) = self.press.take() else { return };
                if self.moved < DRAG_START {
                    self.click(press.on);
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                if self.menu.take().is_some() {
                    return;
                }
                if self.tool.take().is_some() || !std::mem::take(&mut self.fleet).is_empty() {
                    return;
                }
                if let Some(tile) = self.hover().filter(|_| self.me().alive()) {
                    self.menu = Some(Menu::new(self.mouse_point(), tile, self.screen, self.panel_scale()));
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Middle, .. } => {
                self.upgrade_near_mouse();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let up = match delta {
                    // Some systems turn the wheel sideways while shift is down.
                    MouseScrollDelta::LineDelta(x, y) => {
                        (if y == 0.0 && self.shift() { x } else { y }) * 100.0
                    }
                    MouseScrollDelta::PixelDelta(d) => d.y as f32,
                };
                if self.shift() {
                    // Even the slowest turn counts.
                    self.change_share(((up / 10.0).abs().ceil() * up.signum()) as i32);
                } else if up.abs() >= 2.0 {
                    (self.fly, self.menu) = (None, None);
                    self.zoom_by(1.0 / (1.0 - up.clamp(-500.0, 500.0) / 600.0), self.mouse);
                }
            }
            _ => {}
        }
    }

    fn slide(&mut self) {
        let track = self.hits.iter().find(|h| h.1 == Action::Slide);
        let Some((track, _)) = track else { return };
        // The knob sticks out at both ends.
        let knob = crate::hud::KNOB * self.panel_scale();
        let share = (self.mouse.x as f64 - track.x0 - knob) / (track.width() - 2.0 * knob);
        self.share = (share * 100.0).round().clamp(1.0, 100.0) as u32;
    }

    fn change_share(&mut self, by: i32) {
        // From 1%, the first step up lands on 10%.
        let from = if self.share == 1 && by > 0 { 0 } else { self.share as i32 };
        self.share = (from + by).clamp(1, 100) as u32;
    }

    fn click(&mut self, on: Option<Action>) {
        if let Some(menu) = self.menu.take() {
            match menu.click(self) {
                Some(Do::Open(page)) => self.menu = Some(menu.open(page)),
                Some(Do::Order(order)) => self.orders.push(order),
                Some(Do::Info(who)) => self.pinned = Some(who),
                Some(Do::Ignore) => self.menu = Some(menu),
                None => {}
            }
            return;
        }
        if let Some(action) = on {
            return self.act(action);
        }
        self.pinned = None;
        let Some(at) = self.hover() else { return };
        if self.world.spawning() {
            // The second half of a double click on "New game" doesn't pick a start.
            if self.now - self.born > 0.4 {
                self.orders.push(Order::Spawn { player: ME, at });
            }
            return;
        }
        if !self.me().alive() {
            return;
        }
        if self.tool.is_some() {
            return self.place(at);
        }
        if !self.fleet.is_empty() {
            let ships = std::mem::take(&mut self.fleet);
            self.orders.extend(ships.into_iter().map(|ship| Order::MoveWarship { player: ME, ship, at }));
            return;
        }
        let near = |s: &&sim::Warship| s.player == ME && self.world.distance(s.at, at) <= 6 * 6;
        if let Some(ship) = self.world.warships.iter().find(near) {
            return self.fleet.push(ship.id);
        }
        let held = |k| self.held.contains(&k);
        if held(KeyCode::ControlLeft) || held(KeyCode::ControlRight) {
            let menu = Menu::new(self.mouse_point(), at, self.screen, self.panel_scale());
            return self.menu = Some(menu.open(crate::menu::Page::Build));
        }
        if tile::is_land(self.world.tiles[at as usize]) && self.world.owner(at) != ME {
            self.strike(at);
        }
    }

    /// Attacks the owner of the tile, over land if possible, else by boat.
    fn strike(&mut self, at: u32) {
        let target = self.world.owner(at);
        if let Err(why) = self.world.can_attack(ME, target) {
            return self.say(why);
        }
        if self.world.in_reach(ME, at) {
            self.orders.push(Order::Attack { player: ME, target, troops: self.sends() });
        } else {
            self.sail(at);
        }
    }

    fn sail(&mut self, to: u32) {
        match self.world.can_sail(ME, to) {
            Ok(()) => self.orders.push(Order::Boat { player: ME, to, troops: self.sends() }),
            Err(why) => self.say(why),
        }
    }

    fn place(&mut self, at: u32) {
        let Some(tool) = self.tool else { return };
        match tool.place(self, at, self.held.contains(&KeyCode::KeyH)) {
            Ok((order, _)) => {
                // Bombs stay picked for the next one.
                if !matches!(tool, Tool::Nuke(Weapon::Atom | Weapon::Hydrogen)) {
                    self.tool = None;
                }
                self.orders.push(order);
            }
            Err(why) => self.say(why),
        }
    }

    fn upgrade_near_mouse(&mut self) {
        let Some(at) = self.hover() else { return };
        let mine = self.world.buildings.iter().filter(|b| self.world.owner(b.at) == ME);
        let able = mine.filter(|b| self.world.can_upgrade(ME, b.at).is_ok());
        let near = able.min_by_key(|b| self.world.distance(b.at, at));
        if let Some(b) = near.filter(|b| self.world.distance(b.at, at) <= 15 * 15) {
            self.orders.push(Order::Upgrade { player: ME, at: b.at });
        }
    }

    pub fn act(&mut self, action: Action) {
        match action {
            Action::Nothing | Action::Slide => {}
            Action::Pick(tool) => self.pick(tool),
            Action::Order(order) => self.orders.push(order),
            Action::Go(to) => self.fly = Some(to),
            Action::Strike(target) => self.hit_back(target),
            Action::TradeAll { stop } => {
                let others = (1..self.world.players.len() as u32)
                    .filter(|&p| self.world.is_player(p) && p != ME)
                    // Bans after an attack end by themselves; these don't.
                    .filter(|&p| {
                        let ban = self.world.embargoes.get(&(ME, p));
                        if stop { ban != Some(&u32::MAX) } else { ban.is_some() }
                    });
                self.orders.extend(others.map(|on| Order::Embargo { player: ME, on, stop }));
            }
            Action::Say(why) => self.say(why),
            Action::Unpin => self.pinned = None,
            Action::Leaderboard => self.leaderboard ^= true,
            Action::Pause => self.paused ^= true,
            Action::Speed => self.speed = (self.speed + 1) % SPEEDS.len(),
            Action::Watch => (self.watching, self.ended) = (true, None),
            Action::NewGame => self.restart(self.world.difficulty),
            Action::Difficulty(difficulty) => self.restart(difficulty),
        }
    }

    fn restart(&mut self, difficulty: Difficulty) {
        let seed = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis() as u32);
        let (now, screen, scale, mouse, share) = (self.now, self.screen, self.scale, self.mouse, self.share);
        *self = Self { now, born: now, screen, scale, mouse, share, ..Self::new(seed, difficulty) };
        self.fit();
    }

    /// Picks what to place, or puts it back.
    fn pick(&mut self, tool: Tool) {
        let ready = self.me().alive() && self.tool != Some(tool);
        self.tool = ready.then_some(tool);
        self.menu = None;
    }

    fn hit_back(&mut self, target: u32) {
        if self.world.can_attack(ME, target).is_ok() {
            self.orders.push(Order::Attack { player: ME, target, troops: self.sends() });
        }
    }

    pub fn key(&mut self, key: KeyCode, pressed: bool) {
        if !pressed {
            self.held.remove(&key);
            return;
        }
        if !self.held.insert(key) {
            return;
        }
        let digits = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
            KeyCode::Digit0,
        ];
        if let Some(i) = digits.iter().position(|d| *d == key) {
            return self.pick(Tool::ALL[i]);
        }
        match key {
            KeyCode::KeyT => return self.change_share(-10),
            KeyCode::KeyY => return self.change_share(10),
            KeyCode::KeyU => return self.flip ^= true,
            KeyCode::KeyP => return self.paused ^= true,
            KeyCode::Comma => return self.speed = self.speed.saturating_sub(1),
            KeyCode::Period => return self.speed = (self.speed + 1).min(SPEEDS.len() - 1),
            KeyCode::KeyC if self.me().alive() => {
                let (x, y) = self.me().center().expect("alive");
                return self.fly = Some(Vec2::new(x as f32, y as f32));
            }
            KeyCode::KeyX => {
                let mine = self.world.warships.iter().filter(|s| s.player == ME);
                return self.fleet = mine.map(|s| s.id).collect();
            }
            KeyCode::KeyR if self.shift() => {
                let foe = self
                    .world
                    .attacks
                    .iter()
                    .rev()
                    .find(|a| a.target == ME && self.world.role(a.player) != Role::Tribe);
                if let Some(target) = foe.map(|a| a.player) {
                    self.hit_back(target);
                }
                return;
            }
            KeyCode::Escape => {
                // The topmost thing goes first.
                if self.tool.take().is_none() && self.menu.take().is_none() {
                    self.fleet.clear();
                    self.pinned = None;
                }
                return;
            }
            _ => {}
        }
        let Some(at) = self.hover().filter(|_| self.me().alive()) else { return };
        let who = self.world.owner(at);
        let someone = who != tile::NOBODY && who != ME;
        match key {
            KeyCode::KeyB if who != ME => self.sail(at),
            KeyCode::KeyG if who != ME => self.strike(at),
            KeyCode::Enter => self.place(at),
            KeyCode::KeyK if someone => match self.world.can_ally(ME, who) {
                Ok(()) => self.orders.push(Order::Ally { player: ME, with: who }),
                Err(why) => self.say(why),
            },
            KeyCode::KeyL if someone => self.orders.push(Order::Betray { player: ME, ally: who }),
            KeyCode::KeyN if someone => match self.world.can_target(ME, who) {
                Ok(()) => self.orders.push(Order::Target { player: ME, who }),
                Err(why) => self.say(why),
            },
            KeyCode::KeyJ | KeyCode::KeyO if someone => match self.world.can_give(ME, who) {
                Ok(()) => {
                    let (troops, gold) = if key == KeyCode::KeyJ {
                        (self.me().troops / 3, 0)
                    } else {
                        (0, self.me().gold / 3)
                    };
                    self.orders.push(Order::Give { player: ME, to: who, troops, gold });
                }
                Err(why) => self.say(why),
            },
            _ => {}
        }
    }
}
