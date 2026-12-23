//! The rules of Dreadfront. Every machine in a match runs this on the same orders and must
//! end up with the same world: no clocks, no randomness from outside, and only the float
//! operations that round the same everywhere (see `math`).

mod bots;
mod chart;
mod combat;
mod diplomacy;
mod map;
mod math;
mod mind;
mod navy;
mod nukes;
mod rail;
mod units;

use std::collections::BTreeMap;

use wide::u32x8;

pub use combat::Attack;
pub use diplomacy::{ALLIANCE_TICKS, Alliance, RENEW_TICKS, Request};
pub use navy::{Boat, MAX_BOATS, Shell, TradeShip, WARSHIP_HEALTH, Warship};
pub use nukes::{Interceptor, Nuke, SILO_RELOAD, Weapon, arc, sam_range};
pub use rail::{Rail, Train};
pub use units::{Building, DEMOLITION_TICKS, Kind, POST_RADIUS, RAIL_RADIUS};

pub const TICKS_PER_SECOND: u32 = 10;
const IMMUNE_TICKS: u32 = 5 * TICKS_PER_SECOND;
const TIME_LIMIT: u32 = 170 * 60 * TICKS_PER_SECOND;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    Human,
    /// A computer player that builds, trades, makes friends and fires nukes.
    Nation,
    /// A weak computer player that only fights over land.
    #[default]
    Tribe,
}

/// How strong nations are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difficulty {
    #[default]
    Easy,
    Medium,
    Hard,
    Impossible,
}

impl Difficulty {
    pub const ALL: [Self; 4] = [Self::Easy, Self::Medium, Self::Hard, Self::Impossible];

    pub(crate) fn pick<T: Copy>(self, by_difficulty: [T; 4]) -> T {
        by_difficulty[self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// Start on the free land around `at`.
    Spawn {
        player: u32,
        at: u32,
    },
    /// Send troops into land owned by `target`, or free land for [`tile::NOBODY`].
    Attack {
        player: u32,
        target: u32,
        troops: u64,
    },
    /// Call an attack off.
    Retreat {
        player: u32,
        target: u32,
    },
    /// Ship troops to the coast nearest `to`, and attack from there.
    Boat {
        player: u32,
        to: u32,
        troops: u64,
    },
    /// Turn a boat around.
    Recall {
        player: u32,
        boat: u32,
    },
    Build {
        player: u32,
        kind: Kind,
        at: u32,
    },
    /// Add a level to the building on the tile.
    Upgrade {
        player: u32,
        at: u32,
    },
    Demolish {
        player: u32,
        at: u32,
    },
    Nuke {
        player: u32,
        weapon: Weapon,
        at: u32,
        flip: bool,
    },
    /// Buy a warship to patrol around `at`.
    Warship {
        player: u32,
        at: u32,
    },
    MoveWarship {
        player: u32,
        ship: u32,
        at: u32,
    },
    /// Ask for an alliance, accept one, or ask to extend it.
    Ally {
        player: u32,
        with: u32,
    },
    Refuse {
        player: u32,
        from: u32,
    },
    Betray {
        player: u32,
        ally: u32,
    },
    Give {
        player: u32,
        to: u32,
        troops: u64,
        gold: u64,
    },
    Embargo {
        player: u32,
        on: u32,
        stop: bool,
    },
    /// Point an enemy out to allies.
    Target {
        player: u32,
        who: u32,
    },
}

/// Something the players should see or hear about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Attacked { by: u32, target: u32, troops: u64 },
    Conquered { winner: u32, loser: u32, gold: u64 },
    Income { player: u32, at: u32, gold: u64 },
    Launched { by: u32, weapon: Weapon, at: u32 },
    Blast { weapon: Weapon, at: u32 },
    Intercepted { at: u32 },
    BuildingLost { at: u32 },
    ShipLost { at: u32 },
    Asked { from: u32, to: u32 },
    Allied { a: u32, b: u32 },
    Refused { by: u32, from: u32 },
    Betrayed { by: u32, ally: u32 },
    Expired { a: u32, b: u32 },
    Gift { from: u32, to: u32, troops: u64, gold: u64 },
    Targeted { by: u32, who: u32 },
    Won { player: u32 },
}

#[derive(Clone, Debug, Default)]
pub struct Player {
    pub role: Role,
    pub troops: u64,
    pub tiles: u64,
    pub gold: u64,
    /// How well a nation thinks. Easy ones follow simple habits, the others plan.
    pub skill: Difficulty,
    /// Has had land, so can't start over.
    pub spawned: bool,
    /// Where they started.
    pub home: u32,
    /// Has ever attacked anyone.
    attacked: bool,
    /// Lost or gained land since the last check for enclosed land.
    moved: bool,
    /// Levels the player has of each [`Kind`], building sites included.
    pub levels: [u32; Kind::ALL.len()],
    /// The same without building sites.
    pub finished: [u32; Kind::ALL.len()],
    /// Levels ever paid for. Captured buildings don't raise prices.
    bought: [u32; Kind::ALL.len()],
    /// The tick being a traitor ends.
    pub traitor_until: u32,
    /// The tick a donation, target or demolition is next possible.
    next_gift: u32,
    next_target: u32,
    next_demolition: u32,
    /// What a nation thinks of others, -100 to 100, as of a tick.
    opinions: BTreeMap<u32, (f64, u32)>,
    /// The coordinates of the player's tiles, summed.
    sum: (u64, u64),
    /// The map rows and columns the player has ever held land in.
    rows: Option<(u32, u32)>,
    columns: Option<(u32, u32)>,
}

impl Player {
    /// The middle of the player's land.
    pub fn center(&self) -> Option<(u32, u32)> {
        let mean = |sum: u64| sum.checked_div(self.tiles).map(|v| v as u32);
        Some((mean(self.sum.0)?, mean(self.sum.1)?))
    }

    pub fn alive(&self) -> bool {
        self.tiles > 0
    }

    /// Whether the last demolition is over, so that another can start.
    pub fn can_demolish(&self, tick: u32) -> bool {
        tick >= self.next_demolition
    }

    /// Gold per tick, before trade.
    pub fn income(&self) -> u64 {
        if self.role == Role::Tribe { 50 } else { 100 }
    }
}

pub struct World {
    pub width: u32,
    pub height: u32,
    /// Packed as in the `tile` crate.
    pub tiles: Vec<u32>,
    /// Indexed by player id; the first is [`tile::NOBODY`] and stays empty.
    pub players: Vec<Player>,
    pub difficulty: Difficulty,
    /// Tiles that changed since the renderer last cleared this.
    pub changed: Vec<u32>,
    /// What happened since the renderer last cleared this.
    pub events: Vec<Event>,
    pub attacks: Vec<Attack>,
    pub buildings: Vec<Building>,
    pub boats: Vec<Boat>,
    pub trade: Vec<TradeShip>,
    pub warships: Vec<Warship>,
    pub shells: Vec<Shell>,
    pub nukes: Vec<Nuke>,
    pub interceptors: Vec<Interceptor>,
    pub rails: Vec<Rail>,
    pub trains: Vec<Train>,
    /// By the pair of players, the lower id first.
    pub alliances: BTreeMap<(u32, u32), Alliance>,
    pub requests: Vec<Request>,
    /// Who refuses to trade with whom, until when.
    pub embargoes: BTreeMap<(u32, u32), u32>,
    /// Who pointed out whom, until when.
    pub targets: BTreeMap<u32, (u32, u32)>,
    pub tick: u32,
    pub winner: Option<u32>,
    /// How many tiles are land, and how many of those lie in fallout.
    pub land: u64,
    pub fallout: u64,
    /// When each pair last asked for an alliance.
    asked: BTreeMap<(u32, u32), u32>,
    mirvs: u32,
    ids: u32,
    lanes: navy::Lanes,
    search: units::Search,
    chart: chart::Chart,
}

/// The number of tiles that [`owned`] looks at.
const LANES: usize = 16;

/// Which of the tiles from here on are the player's, one bit for each.
#[inline(always)]
fn owned(tiles: &[u32], from: usize, player: u32) -> u32 {
    let tiles: &[u32; LANES] = tiles[from..].first_chunk().expect("inside the map");
    let half = |i: usize| {
        let tiles = u32x8::from_array(*tiles[i..].first_chunk().expect("16 tiles"));
        (tiles & u32x8::splat(0xffff)).simd_eq(u32x8::splat(player)).to_bitmask()
    };
    half(0) | half(8) << 8
}

impl World {
    /// Computer players start on the map; the match begins once every human has spawned.
    pub fn new(width: u32, height: u32, seed: u32, difficulty: Difficulty, roles: &[Role]) -> Self {
        let mut world = Self::on(width, map::generate(width, height, seed), roles);
        world.difficulty = difficulty;
        world.players.iter_mut().for_each(|p| p.skill = difficulty);
        for (role, gap) in [(Role::Nation, 60), (Role::Tribe, 30)] {
            for player in 1..=roles.len() as u32 {
                if world.players[player as usize].role == role {
                    world.settle(player, gap, seed);
                }
            }
        }
        world
    }

    fn on(width: u32, mut tiles: Vec<u32>, roles: &[Role]) -> Self {
        assert!(roles.len() < 0xffff, "a tile holds a 16-bit owner");
        map::mark_ocean(&mut tiles, width);
        let players = std::iter::once(Role::Tribe).chain(roles.iter().copied());
        Self {
            width,
            height: tiles.len() as u32 / width,
            land: tiles.iter().filter(|&&t| tile::is_land(t)).count() as u64,
            search: units::Search::new(tiles.len()),
            chart: chart::Chart::new(&tiles, width),
            tiles,
            players: players.map(|role| Player { role, ..Default::default() }).collect(),
            difficulty: Difficulty::Easy,
            changed: Vec::new(),
            events: Vec::new(),
            attacks: Vec::new(),
            buildings: Vec::new(),
            boats: Vec::new(),
            trade: Vec::new(),
            warships: Vec::new(),
            shells: Vec::new(),
            nukes: Vec::new(),
            interceptors: Vec::new(),
            rails: Vec::new(),
            trains: Vec::new(),
            alliances: BTreeMap::new(),
            requests: Vec::new(),
            embargoes: BTreeMap::new(),
            targets: BTreeMap::new(),
            tick: 0,
            winner: None,
            fallout: 0,
            asked: BTreeMap::new(),
            mirvs: 0,
            ids: 0,
            lanes: Default::default(),
        }
    }

    /// Whether the players are still choosing where to start. Time stands still until then.
    pub fn spawning(&self) -> bool {
        self.players.iter().any(|p| p.role == Role::Human && !p.spawned)
    }

    /// Humans can't attack each other or nations just after the start, and nobody can nuke.
    pub fn immune(&self) -> bool {
        self.tick < IMMUNE_TICKS
    }

    /// Applies the orders, then advances the world one tick. Invalid orders are ignored:
    /// they come from other machines.
    pub fn step(&mut self, orders: &[Order]) {
        for &order in orders {
            if let Order::Spawn { player, at } = order {
                self.spawn(player, at);
            }
        }
        if self.spawning() {
            return;
        }
        self.tick += 1;
        self.count_buildings();
        self.expire();
        for &order in orders {
            self.apply(order);
        }
        for player in 1..self.players.len() as u32 {
            for order in self.think(player) {
                self.apply(order);
            }
        }
        for player in 1..self.players.len() {
            if self.players[player].alive() {
                let (troops, income) = (self.grown(player), self.players[player].income());
                self.players[player].troops = troops;
                self.players[player].gold += income;
            }
        }
        self.move_attacks();
        self.annex_enclosed();
        self.move_boats();
        self.move_trade();
        self.move_warships();
        self.move_trains();
        self.move_nukes();
        if self.tick.is_multiple_of(TICKS_PER_SECOND) && self.winner.is_none() {
            self.check_winner();
        }
    }

    fn apply(&mut self, order: Order) {
        match order {
            Order::Spawn { .. } => {}
            Order::Attack { player, target, troops } => self.attack(player, target, troops),
            Order::Retreat { player, target } => self.retreat(player, target),
            Order::Boat { player, to, troops } => self.sail(player, to, troops),
            Order::Recall { player, boat } => self.recall(player, boat),
            Order::Build { player, kind, at } => self.build(player, kind, at),
            Order::Upgrade { player, at } => self.upgrade(player, at),
            Order::Demolish { player, at } => self.demolish(player, at),
            Order::Nuke { player, weapon, at, flip } => self.launch(player, weapon, at, flip),
            Order::Warship { player, at } => self.buy_warship(player, at),
            Order::MoveWarship { player, ship, at } => self.order_warship(player, ship, at),
            Order::Ally { player, with } => self.ally(player, with),
            Order::Refuse { player, from } => self.refuse(player, from),
            Order::Betray { player, ally } => self.betray(player, ally),
            Order::Give { player, to, troops, gold } => self.give(player, to, troops, gold),
            Order::Embargo { player, on, stop } => self.embargo(player, on, stop),
            Order::Target { player, who } => self.target(player, who),
        }
    }

    pub fn max_troops(&self, player: u32) -> u64 {
        let p = &self.players[player as usize];
        let land = 2.0 * (1000.0 * math::pow(p.tiles as f64, 0.6) + 50_000.0);
        let max = land + 250_000.0 * p.finished[Kind::City as usize] as f64;
        (max * match p.role {
            Role::Human => 1.0,
            Role::Nation => self.difficulty.pick([0.5, 0.75, 1.0, 1.0]),
            Role::Tribe => 1.0 / 3.0,
        }) as u64
    }

    /// The player's troops a tick from now: fastest at two fifths full.
    pub fn grown(&self, player: usize) -> u64 {
        let p = &self.players[player];
        let (troops, max) = (p.troops as f64, self.max_troops(player as u32) as f64);
        let rate = (10.0 + math::pow(troops, 0.73) / 4.0) * (1.0 - troops / max);
        let rate = rate
            * match p.role {
                Role::Human => 1.0,
                Role::Nation => self.difficulty.pick([0.9, 0.95, 1.0, 1.0]),
                Role::Tribe => 0.5,
            };
        (troops + rate).min(max) as u64
    }

    fn check_winner(&mut self) {
        let by_land = |&p: &u32| (self.players[p as usize].tiles, std::cmp::Reverse(p));
        let Some(first) = (1..self.players.len() as u32).max_by_key(by_land) else { return };
        let share = self.players[first as usize].tiles * 100;
        if share > 80 * (self.land - self.fallout) && share > 0 || self.tick >= TIME_LIMIT {
            self.winner = Some(first);
            self.events.push(Event::Won { player: first });
        }
    }

    /// Fingerprint of the world, to check that machines agree.
    pub fn checksum(&self) -> u64 {
        let players = self.players.iter().flat_map(|p| [p.troops, p.tiles, p.gold]);
        let attacks =
            self.attacks.iter().flat_map(|a| [a.player as u64, a.target as u64, a.troops.to_bits()]);
        let boats = self.boats.iter().flat_map(|b| [b.player as u64, b.troops, b.at() as u64]);
        let trade = self.trade.iter().flat_map(|t| [t.player as u64, t.at() as u64]);
        let warships = self.warships.iter().flat_map(|s| [s.at as u64, s.health as u64]);
        let buildings = self.buildings.iter().flat_map(|b| [b.at as u64, b.level as u64]);
        let nukes = self.nukes.iter().flat_map(|n| [n.to as u64, n.lands() as u64]);
        let trains = self.trains.iter().map(|t| t.at() as u64);
        self.tiles
            .iter()
            .map(|&t| t as u64)
            .chain(players)
            .chain(attacks)
            .chain(boats)
            .chain(trade)
            .chain(warships)
            .chain(buildings)
            .chain(nukes)
            .chain(trains)
            .fold(0xcbf2_9ce4_8422_2325, |h, v| (h ^ v).wrapping_mul(0x0100_0000_01b3))
    }

    fn id(&mut self) -> u32 {
        self.ids += 1;
        self.ids
    }

    /// A die with `sides` faces, different for each player, tick and `salt`.
    fn roll(&self, player: u32, salt: u32, sides: u32) -> u32 {
        map::hash(player, self.tick, 0x5bd1 ^ salt.wrapping_mul(0x9e37)) % sides.max(1)
    }

    /// Whether the order can name this player.
    pub fn is_player(&self, player: u32) -> bool {
        player != tile::NOBODY && self.players.get(player as usize).is_some_and(|p| p.alive())
    }

    fn tiles_of(&self, player: u32) -> impl Iterator<Item = u32> {
        let (top, bottom) = self.players[player as usize].rows.unwrap_or((1, 0));
        (top * self.width..(bottom + 1) * self.width).filter(move |&t| self.owner(t) == player)
    }

    fn manhattan(&self, a: u32, b: u32) -> u32 {
        let w = self.width;
        (a % w).abs_diff(b % w) + (a / w).abs_diff(b / w)
    }

    /// Squared, in tiles.
    pub fn distance(&self, a: u32, b: u32) -> u32 {
        let w = self.width;
        (a % w).abs_diff(b % w).pow(2) + (a / w).abs_diff(b / w).pow(2)
    }

    /// The tiles up to `radius` from `at`.
    fn around(&self, at: u32, radius: u32) -> impl Iterator<Item = u32> + use<> {
        let (w, x, y) = (self.width, at % self.width, at / self.width);
        let rows = y.saturating_sub(radius)..=(y + radius).min(self.height - 1);
        rows.flat_map(move |ty| {
            let columns = x.saturating_sub(radius)..=(x + radius).min(w - 1);
            columns
                .filter(move |tx| tx.abs_diff(x).pow(2) + ty.abs_diff(y).pow(2) <= radius * radius)
                .map(move |tx| ty * w + tx)
        })
    }

    pub fn owner(&self, at: u32) -> u32 {
        tile::owner(self.tiles[at as usize])
    }

    /// Whether the player can attack `target` over land.
    pub fn touches(&self, player: u32, target: u32) -> bool {
        self.border(player).any(|(_, owner)| owner == target)
    }

    pub fn neighbors(&self, at: u32) -> impl Iterator<Item = u32> + use<> {
        let (w, x, y) = (self.width, at % self.width, at / self.width);
        [
            (x > 0).then(|| at - 1),
            (x + 1 < w).then_some(at + 1),
            (y > 0).then(|| at - w),
            (y + 1 < self.height).then_some(at + w),
        ]
        .into_iter()
        .flatten()
    }

    /// Land next to the player's that isn't theirs, with its owner. Tiles can repeat.
    fn border(&self, player: u32) -> impl Iterator<Item = (u32, u32)> {
        self.edge(player)
            .flat_map(|t| self.neighbors(t))
            .map(|n| (n, self.tiles[n as usize]))
            .filter(move |&(_, t)| tile::is_land(t) && tile::owner(t) != player)
            .map(|(n, t)| (n, tile::owner(t)))
    }

    /// The player's tiles with a neighbor that isn't theirs, 16 at a time. The first and last
    /// rows and the end of the one before are left out: maps end in water.
    fn edge(&self, player: u32) -> impl Iterator<Item = u32> {
        let w = self.width as usize;
        let last = self.tiles.len() - w - LANES;
        let p = &self.players[player as usize];
        let (top, bottom) = p.rows.map_or((1, 0), |r| (r.0.max(1) as usize, r.1 as usize));
        let (left, right) = p.columns.map_or((0, 0), |c| (c.0 as usize, c.1 as usize));
        (top..=bottom).flat_map(move |y| {
            let end = (y * w + right + 1).min(last);
            (y * w + left..end).step_by(LANES).flat_map(move |at| {
                let mine = |from| owned(&self.tiles, from, player);
                let mut edge = mine(at);
                if edge != 0 {
                    edge &= !(mine(at - 1) & mine(at + 1) & mine(at - w) & mine(at + w));
                }
                std::iter::from_fn(move || {
                    let lane = (edge != 0).then(|| edge.trailing_zeros())?;
                    edge &= edge - 1;
                    Some(at as u32 + lane)
                })
                .filter(move |&t| (t as usize) < end)
            })
        })
    }

    /// The tiles around the corner above and left of `at`.
    fn spawn_disc(&self, at: u32) -> Vec<u32> {
        let twice = |t: u32, c: u32| (2 * t + 1).abs_diff(2 * c).pow(2);
        let (w, x, y) = (self.width, at % self.width, at / self.width);
        self.around(at, 5).filter(|t| twice(t % w, x) + twice(t / w, y) <= 64).collect()
    }

    fn free(&self, at: u32) -> bool {
        self.tiles.get(at as usize).is_some_and(|&t| tile::is_land(t) && tile::owner(t) == tile::NOBODY)
    }

    /// Finds a computer player a start at least `gap` from the others.
    fn settle(&mut self, player: u32, gap: u32, seed: u32) {
        for attempt in 0..1000 {
            let at = map::hash(player, attempt, seed ^ 7) % self.tiles.len() as u32;
            let crowded = |w: &Self| w.players.iter().any(|p| p.spawned && w.manhattan(p.home, at) < gap);
            let mountain = tile::terrain(self.tiles[at as usize]) == tile::Terrain::Mountain;
            if !self.free(at) || mountain || attempt < 750 && crowded(self) {
                continue;
            }
            if self.spawn_disc(at).into_iter().all(|t| self.free(t)) {
                return self.spawn(player, at);
            }
        }
    }

    fn spawn(&mut self, player: u32, at: u32) {
        let new = self.players.get(player as usize).is_some_and(|p| !p.spawned);
        if player == tile::NOBODY || !new || !self.free(at) {
            return;
        }
        for t in self.spawn_disc(at) {
            if self.free(t) {
                self.take(t, player);
            }
        }
        // The clicked tile itself can only be missed on a map this small.
        self.take(at, player);
        let troops = match self.players[player as usize].role {
            Role::Human => 25_000,
            Role::Nation => self.difficulty.pick([12_500, 18_750, 25_000, 25_000]),
            Role::Tribe => 10_000,
        };
        let p = &mut self.players[player as usize];
        (p.troops, p.spawned, p.home) = (troops, true, at);
    }

    /// Hands a tile to the player with the building on it, or to nobody, which razes it.
    fn take(&mut self, at: u32, player: u32) {
        let (x, y) = (at % self.width, at / self.width);
        let old = self.tiles[at as usize];
        let loser = tile::owner(old);
        if loser == player {
            return;
        }
        let mut new = tile::with_owner(old, player);
        if player != tile::NOBODY && old & tile::FALLOUT != 0 {
            new &= !tile::FALLOUT;
            self.fallout -= 1;
        }
        // Defence posts don't change sides.
        let razed = player == tile::NOBODY || tile::building(old) == Kind::Post as u32 + 1;
        if tile::building(old) != 0 && razed {
            new = tile::with_building(new, 0);
            self.buildings.retain(|b| b.at != at);
            self.events.push(Event::BuildingLost { at });
        } else if tile::building(old) != 0 {
            // Whoever captures a building saves it from being torn down.
            self.buildings.iter_mut().filter(|b| b.at == at).for_each(|b| b.gone = None);
        }
        new &= !tile::GUARDED;
        if player != tile::NOBODY && old & tile::NEAR_POST != 0 {
            new |= self.post_flags(at, player) & tile::GUARDED;
        }
        self.tiles[at as usize] = new;
        self.changed.push(at);
        if razed && tile::building(old) == Kind::Post as u32 + 1 {
            self.unguard(at);
        }
        if player != tile::NOBODY {
            let p = &mut self.players[player as usize];
            p.tiles += 1;
            p.moved = true;
            p.sum = (p.sum.0 + x as u64, p.sum.1 + y as u64);
            let grown = |span: Option<(u32, u32)>, v: u32| span.map_or((v, v), |(a, b)| (a.min(v), b.max(v)));
            (p.rows, p.columns) = (Some(grown(p.rows, y)), Some(grown(p.columns, x)));
        }
        if loser != tile::NOBODY {
            let p = &mut self.players[loser as usize];
            p.tiles -= 1;
            p.moved = true;
            p.sum = (p.sum.0 - x as u64, p.sum.1 - y as u64);
            if p.tiles == 0 {
                self.fall(loser, player);
            }
        }
    }

    /// Clears up after a player who lost their last tile.
    fn fall(&mut self, loser: u32, winner: u32) {
        let p = &mut self.players[loser as usize];
        let gold = std::mem::take(&mut p.gold);
        p.troops = 0;
        let loot = match p.role {
            _ if winner == tile::NOBODY => 0,
            Role::Human if p.attacked => gold / 2,
            Role::Human => 0,
            _ => gold,
        };
        self.players[winner as usize].gold += loot;
        self.boats.retain(|b| b.player != loser);
        self.warships.retain(|s| s.player != loser);
        self.trade.retain(|t| t.player != loser);
        self.trains.retain(|t| t.player != loser);
        self.events.push(Event::Conquered { winner, loser, gold: loot });
    }
}

#[cfg(test)]
mod tests;
