//! The state of a match, and how it moves on by a tick.

use std::collections::BTreeMap;

use crate::{
    Alliance, Attack, Boat, Building, Difficulty, Event, IMMUNE_TICKS, Interceptor, Kind, Nuke, Order,
    Player, Rail, Request, Role, Shell, TICKS_PER_SECOND, TIME_LIMIT, TradeShip, Train, Warship, chart, map,
    math, navy, units,
};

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
    pub(crate) asked: BTreeMap<(u32, u32), u32>,
    pub(crate) mirvs: u32,
    pub(crate) ids: u32,
    pub(crate) lanes: navy::Lanes,
    pub(crate) search: units::Search,
    pub(crate) chart: chart::Chart,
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

    pub(crate) fn on(width: u32, mut tiles: Vec<u32>, roles: &[Role]) -> Self {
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

    pub(crate) fn apply(&mut self, order: Order) {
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
            Role::Nation => self.difficulty.pick([0.5, 0.75, 0.85, 1.0]),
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
                Role::Nation => self.difficulty.pick([0.9, 0.95, 0.97, 1.0]),
                Role::Tribe => 0.5,
            };
        (troops + rate).min(max) as u64
    }

    pub(crate) fn check_winner(&mut self) {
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

    pub(crate) fn id(&mut self) -> u32 {
        self.ids += 1;
        self.ids
    }

    /// A die with `sides` faces, different for each player, tick and `salt`.
    pub(crate) fn roll(&self, player: u32, salt: u32, sides: u32) -> u32 {
        map::hash(player, self.tick, 0x5bd1 ^ salt.wrapping_mul(0x9e37)) % sides.max(1)
    }

    /// Whether the order can name this player.
    pub fn is_player(&self, player: u32) -> bool {
        player != tile::NOBODY && self.players.get(player as usize).is_some_and(super::player::Player::alive)
    }

    /// The tiles around the corner above and left of `at`.
    pub(crate) fn spawn_disc(&self, at: u32) -> Vec<u32> {
        let twice = |t: u32, c: u32| (2 * t + 1).abs_diff(2 * c).pow(2);
        let (w, x, y) = (self.width, at % self.width, at / self.width);
        self.around(at, 5).filter(|t| twice(t % w, x) + twice(t / w, y) <= 64).collect()
    }

    pub(crate) fn free(&self, at: u32) -> bool {
        self.tiles.get(at as usize).is_some_and(|&t| tile::is_land(t) && tile::owner(t) == tile::NOBODY)
    }

    /// Finds a computer player a start at least `gap` from the others.
    pub(crate) fn settle(&mut self, player: u32, gap: u32, seed: u32) {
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

    pub(crate) fn spawn(&mut self, player: u32, at: u32) {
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
            Role::Nation => self.difficulty.pick([12_500, 18_750, 22_000, 25_000]),
            Role::Tribe => 10_000,
        };
        let p = &mut self.players[player as usize];
        (p.troops, p.spawned, p.home) = (troops, true, at);
    }
}
