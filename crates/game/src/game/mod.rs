//! A match as one person plays it: the world, the camera, and what their input does.

mod camera;
mod input;
mod log;
mod tool;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use sim::{Difficulty, Order, Role, World};
use spirv_std::glam::Vec2;
use vello::peniko::Color;
use winit::keyboard::KeyCode;

use crate::content::Cue;
use crate::mods::Mods;
use crate::ui::look::{self, Label, Looks};
use crate::ui::menu::Menu;
use crate::ui::paint::{Hits, INK};

pub use input::Action;
use input::Press;
use log::{Blast, Float, LogLine};
pub use tool::Tool;

pub const ME: u32 = 1;
const TICK: f64 = 1.0 / sim::TICKS_PER_SECOND as f64;
pub const SPEEDS: [f64; 4] = [0.5, 1.0, 2.0, 4.0];

/// How a shell flies, in the middle of the map's tiles.
pub struct Flight {
    /// Where it is at the start of this tick.
    pub at: Vec2,
    /// How far it flew in the last tick and flies in this one.
    pub steps: [Vec2; 2],
    /// How far its target moves in a tick, evened out.
    drift: Vec2,
}

pub struct Game {
    pub world: World,
    /// What the map was made from.
    seed: u32,
    pub mods: Mods,
    pub looks: Rc<Looks>,
    /// The mod in the list that the player has to say they trust.
    pub asking: Option<usize>,
    /// The names of sounds to play.
    pub heard: Vec<String>,
    pub muted: bool,
    /// The page of the list of mods that's open.
    pub mod_page: Option<usize>,
    /// Which of the buttons that mods add show, if not all fit.
    pub shelf: usize,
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
    /// The window's size and scale.
    pub screen: Vec2,
    pub scale: f64,
    pub held: HashSet<KeyCode>,
    /// What can be clicked, as drawn last.
    pub hits: Hits,
    pub menu: Option<Menu>,
    pub tool: Option<Tool>,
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
    /// The shells in the air, by who fired them and when.
    pub flights: HashMap<(u32, u32), Flight>,
    /// The tiles each boat with troops has been on.
    pub trails: HashMap<u32, Vec<u32>>,
    /// The troop bar, gliding after the real number.
    pub shown_troops: f64,
    /// Someone new has to be uploaded to the GPU.
    pub fresh: bool,
}

impl Game {
    pub fn new(mods: Mods, seed: u32, difficulty: Difficulty) -> Self {
        let rules = mods.rules();
        let map = rules.map;
        let roles =
            [vec![Role::Human], vec![Role::Nation; map.nations], vec![Role::Tribe; map.tribes]].concat();
        let laid = map.seed.unwrap_or(seed);
        let mut world = match mods.map() {
            Some((width, tiles)) => World::on_map(rules, *width, tiles.to_vec(), laid, difficulty, &roles),
            None => World::new(rules, map.width, map.height, laid, difficulty, &roles),
        };
        world.scripts = mods.scripts();
        Self { seed, looks: mods.looks(), mods, ..Self::with(world) }
    }

    pub fn with(world: World) -> Self {
        let mut game = Self {
            center: Vec2::new(world.width as f32, world.height as f32) / 2.0,
            world,
            seed: 0,
            mods: Mods::open(None),
            looks: Rc::default(),
            asking: None,
            heard: Vec::new(),
            muted: false,
            mod_page: None,
            shelf: 0,
            orders: Vec::new(),
            now: 0.0,
            behind: 0.0,
            paused: false,
            speed: 1,
            zoom: 1.0,
            fly: None,
            mouse: Vec2::ZERO,
            press: None,
            screen: Vec2::new(1600.0, 900.0),
            scale: 1.0,
            held: HashSet::new(),
            hits: Vec::new(),
            menu: None,
            tool: None,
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
            flights: HashMap::new(),
            trails: HashMap::new(),
            shown_troops: 0.0,
            fresh: true,
        };
        game.fit();
        game
    }

    pub fn me(&self) -> &sim::Player {
        &self.world.players[ME as usize]
    }

    /// The troops an attack sends.
    pub fn sends(&self) -> u64 {
        self.me().troops * self.share as u64 / 100
    }

    /// How far the time is into the next tick, 0 to 1.
    pub fn partial(&self) -> f64 {
        (self.behind / TICK).min(1.0)
    }

    /// Whether a warship is shooting at someone and one of the two is mine. Other people's fights
    /// are only noise, and nobody shoots at trade ships.
    pub fn in_my_fight(&self, ship: &sim::Warship) -> bool {
        ship.prey.is_some_and(|prey| {
            let ours = ship.player == ME || self.world.ship_owner(prey) == Some(ME);
            ours && self.world.trade.iter().all(|t| t.id != prey)
        })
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

    pub fn advance(&mut self, dt: f64) {
        self.now += dt;
        self.move_camera(dt as f32);
        // The match also waits while its result is up.
        if !self.paused && self.ended.is_none() {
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
            look::place_names(&self.looks, &self.world, &mut self.labels, ME);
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

    fn tick(&mut self) {
        let spawning = self.world.spawning();
        let orders = std::mem::take(&mut self.orders);
        let undecided = self.world.winner.is_none();
        self.world.step(&orders);
        self.follow_ships();
        self.follow_shells();
        if undecided && self.world.winner.is_some() {
            self.watching = false;
        }
        if spawning && !self.world.spawning() {
            self.mod_page = None;
            self.leaderboard = true;
            self.zoom = 8.0;
            self.fly = Some(self.middle_of(self.me().home));
            self.next_labels = 0.0;
            self.cue(Cue::Start);
        }
        if !self.me().alive() {
            (self.tool, self.menu) = (None, None);
        }
        let ships = &self.world.warships;
        self.fleet.retain(|id| ships.iter().any(|s| s.id == *id));
        for event in std::mem::take(&mut self.world.events) {
            self.hear(&event);
            self.notice(event);
        }
        let mine = |to: u32| [tile::NOBODY, ME].contains(&to);
        for message in std::mem::take(&mut self.world.messages) {
            if mine(message.to) {
                self.write(INK, self.looks.named(&message.text, &self.world, ME));
            }
        }
        let sounds = std::mem::take(&mut self.world.sounds);
        self.heard.extend(sounds.into_iter().filter(|s| mine(s.0)).map(|s| s.1));
    }

    fn restart(&mut self, difficulty: Difficulty) {
        let seed = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis() as u32);
        self.mods.refresh();
        self.set_up(seed, difficulty);
    }

    /// Makes the match anew with the mods as they are now.
    fn set_up(&mut self, seed: u32, difficulty: Difficulty) {
        let mods = std::mem::replace(&mut self.mods, Mods::open(None));
        let (now, screen, scale, mouse, share) = (self.now, self.screen, self.scale, self.mouse, self.share);
        let (mod_page, muted) = (self.mod_page, self.muted);
        let new = Self::new(mods, seed, difficulty);
        *self = Self { now, born: now, screen, scale, mouse, share, mod_page, muted, ..new };
        self.fit();
    }

    /// The window is back in front. Whoever writes a mod sees what they changed.
    pub fn focus(&mut self) {
        if self.world.spawning() && self.mods.refresh() {
            self.set_up(self.seed, self.world.difficulty);
        }
    }
}
