//! The state of a match, and how it moves on by a tick.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::formula::Var;
use crate::rules::MOST;
use crate::{
    Alliance, Attack, Boat, Building, Difficulty, Event, Interceptor, Nuke, Order, Player, Rail, Request,
    Role, Rules, Shell, TICKS_PER_SECOND, TradeShip, Train, Warship, chart, map, navy, ticks, units,
};

pub struct World {
    pub rules: Rc<Rules>,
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
    /// How many of each kind of nuke have been fired.
    pub(crate) launched: Vec<u32>,
    pub(crate) ids: u32,
    pub(crate) lanes: navy::Lanes,
    pub(crate) search: units::Search,
    pub(crate) chart: chart::Chart,
}

impl World {
    /// Computer players start on the map; the match begins once every human has spawned.
    pub fn new(
        rules: Rc<Rules>,
        width: u32,
        height: u32,
        seed: u32,
        difficulty: Difficulty,
        roles: &[Role],
    ) -> Self {
        let mut world = Self::on(rules, width, map::generate(width, height, seed), roles);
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

    pub(crate) fn on(rules: Rc<Rules>, width: u32, mut tiles: Vec<u32>, roles: &[Role]) -> Self {
        assert!(roles.len() < 0xffff, "a tile holds a 16-bit owner");
        map::mark_ocean(&mut tiles, width);
        let players = std::iter::once(Role::Tribe).chain(roles.iter().copied()).map(|role| Player {
            role,
            levels: vec![0; rules.buildings.len()],
            finished: vec![0; rules.buildings.len()],
            bought: vec![0; rules.buildings.len()],
            acted: vec![(0, 0); rules.actions.len()],
            ..Default::default()
        });
        Self {
            width,
            height: tiles.len() as u32 / width,
            land: tiles.iter().filter(|&&t| tile::is_land(t)).count() as u64,
            search: units::Search::new(tiles.len()),
            chart: chart::Chart::new(&tiles, width),
            tiles,
            players: players.collect(),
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
            launched: vec![0; rules.nukes.len()],
            ids: 0,
            lanes: Default::default(),
            rules,
        }
    }

    /// Whether the players are still choosing where to start. Time stands still until then.
    pub fn spawning(&self) -> bool {
        self.players.iter().any(|p| p.role == Role::Human && !p.spawned)
    }

    /// Humans can't attack each other or nations just after the start, and nobody can nuke.
    pub fn immune(&self) -> bool {
        self.tick < ticks(self.rules.game.truce_seconds)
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
                let troops = self.grown(player);
                let pay = self.difficulty.pick(self.rules.role(self.players[player].role).gold_per_second);
                // What doesn't divide by ten is spread over the second.
                let paid = |ticks: u32| pay * ticks as u64 / TICKS_PER_SECOND as u64;
                let income = paid(self.tick) - paid(self.tick - 1);
                self.players[player].troops = troops;
                self.players[player].gain(income);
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
            Order::Nuke { player, weapon, at } => self.launch(player, weapon, at),
            Order::Warship { player, kind, at } => self.buy_warship(player, kind, at),
            Order::MoveWarship { player, ship, at } => self.order_warship(player, ship, at),
            Order::Ally { player, with } => self.ally(player, with),
            Order::Refuse { player, from } => self.refuse(player, from),
            Order::Betray { player, ally } => self.betray(player, ally),
            Order::Give { player, to, troops, gold } => self.give(player, to, troops, gold),
            Order::Embargo { player, on, stop } => self.embargo(player, on, stop),
            Order::Target { player, who } => self.target(player, who),
            Order::Act { player, action } => self.act(player, action),
        }
    }

    pub fn max_troops(&self, player: u32) -> u64 {
        let p = &self.players[player as usize];
        let rooms = self.rules.buildings.iter().zip(&p.finished);
        let max = rooms
            .fold(self.rules.troops.most.eval(&[(Var::Tiles, p.tiles as f64)]), |max, (b, &levels)| {
                max + b.holds_troops as f64 * levels as f64
            });
        let share = self.difficulty.pick(self.rules.role(p.role).most_troops);
        (max * share).clamp(1.0, MOST as f64) as u64
    }

    /// The player's troops a tick from now.
    pub fn grown(&self, player: usize) -> u64 {
        let p = &self.players[player];
        let (troops, max) = (p.troops as f64, self.max_troops(player as u32) as f64);
        let vars = [(Var::Tiles, p.tiles as f64), (Var::Troops, troops), (Var::Most, max)];
        let rate = self.rules.troops.growth.eval(&vars);
        let rate = rate * self.difficulty.pick(self.rules.role(p.role).growth);
        (troops + rate).min(max) as u64
    }

    pub fn action_price(&self, player: u32, action: u8) -> u64 {
        let used = self.players[player as usize].acted[action as usize].0;
        self.rules.actions[action as usize].price.whole(&[(Var::Used, used as f64)])
    }

    /// Ticks until the player can buy the action again.
    pub fn action_cooldown(&self, player: u32, action: u8) -> u32 {
        self.players[player as usize].acted[action as usize].1.saturating_sub(self.tick)
    }

    /// Why the player can't buy an action, if they can't.
    pub fn can_act(&self, player: u32, action: u8) -> Result<(), &'static str> {
        let Some(rules) = self.rules.actions.get(action as usize).filter(|_| self.is_player(player)) else {
            return Err("Not possible");
        };
        if self.action_cooldown(player, action) > 0 {
            return Err("Not ready yet");
        }
        let me = &self.players[player as usize];
        if me.gold < self.action_price(player, action) {
            return Err("Not enough gold");
        }
        if rules.gives.gold == 0 && me.troops >= self.max_troops(player) {
            return Err("You have no room for more troops");
        }
        Ok(())
    }

    pub(crate) fn act(&mut self, player: u32, action: u8) {
        if self.can_act(player, action).is_err() {
            return;
        }
        let (price, room) = (self.action_price(player, action), self.max_troops(player));
        let rules = &self.rules.actions[action as usize];
        let p = &mut self.players[player as usize];
        p.gold -= price;
        p.gain(rules.gives.gold);
        let troops = rules.gives.troops.whole(&[(Var::Most, room as f64)]);
        p.troops += troops.min(room.saturating_sub(p.troops));
        let used = p.acted[action as usize].0;
        p.acted[action as usize] = (used + 1, self.tick + rules.cooldown_ticks());
    }

    pub(crate) fn check_winner(&mut self) {
        let by_land = |&p: &u32| (self.players[p as usize].tiles, std::cmp::Reverse(p));
        let Some(first) = (1..self.players.len() as u32).max_by_key(by_land) else { return };
        let share = self.players[first as usize].tiles * 100;
        let game = &self.rules.game;
        let over = self.tick >= ticks(game.time_limit_minutes * 60.0);
        if share > game.win_share * (self.land - self.fallout) && share > 0 || over {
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
        let role = self.rules.role(self.players[player as usize].role);
        let troops = self.difficulty.pick(role.start_troops);
        let p = &mut self.players[player as usize];
        (p.troops, p.spawned, p.home) = (troops, true, at);
    }
}
