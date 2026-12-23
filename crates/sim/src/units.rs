//! Buildings, and the searches that find ways over the map.

use crate::{Event, Role, TICKS_PER_SECOND, World};

/// Tiles between any two buildings.
const SPACING: u32 = 15;
pub const POST_RADIUS: u32 = 30;
/// How far a factory's railway reaches.
pub const RAIL_RADIUS: u32 = 110;
/// Long enough for an attacker to save the building by capturing it.
pub const DEMOLITION_TICKS: u32 = 10 * TICKS_PER_SECOND;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Room for more troops.
    City,
    /// Sends out trade ships.
    Port,
    /// Sends out trains.
    Factory,
    /// Makes the land around it hard to take.
    Post,
    /// Launches nukes.
    Silo,
    /// Shoots nukes down.
    Sam,
}

impl Kind {
    pub const ALL: [Self; 6] = [Self::City, Self::Port, Self::Factory, Self::Post, Self::Silo, Self::Sam];

    pub fn of(tile: u32) -> Option<Self> {
        Self::ALL.get((tile::building(tile) as usize).wrapping_sub(1)).copied()
    }

    /// Whether trains stop at it.
    pub(crate) fn is_station(self) -> bool {
        matches!(self, Self::City | Self::Port | Self::Factory)
    }

    pub const fn build_ticks(self) -> u32 {
        TICKS_PER_SECOND
            * match self {
                Self::City | Self::Factory => 2,
                Self::Port | Self::Post => 5,
                Self::Silo => 10,
                Self::Sam => 30,
            }
    }
}

/// Belongs to whoever owns the tile.
#[derive(Clone, Debug)]
pub struct Building {
    pub at: u32,
    pub kind: Kind,
    pub level: u32,
    /// The tick it's finished.
    pub done: u32,
    /// The ticks a silo's or SAM's tubes are loaded, one for each level.
    pub tubes: Vec<u32>,
    /// The tick it's torn down.
    pub gone: Option<u32>,
    /// Trade ships a port has failed to send in a row.
    pub(crate) failures: u32,
    /// The tick a factory can send the next train.
    pub(crate) next_train: u32,
}

/// Memory for searches, kept so each one doesn't allocate a map's worth.
#[derive(Default)]
pub struct Search {
    /// The search that last reached each tile, and the tile it came from.
    seen: Vec<(u32, u32)>,
    id: u32,
    queue: Vec<u32>,
}

impl Search {
    pub fn new(tiles: usize) -> Self {
        Self { seen: vec![(0, 0); tiles], id: 0, queue: Vec::new() }
    }

    /// Searches breadth-first from `start` until `done`, moving to the tiles `next` gives.
    /// Returns the way back, from the end to `start`.
    pub fn run<I: Iterator<Item = u32>>(
        &mut self,
        start: u32,
        next: impl Fn(u32) -> I,
        done: impl Fn(u32) -> bool,
    ) -> Option<Vec<u32>> {
        self.id += 1;
        self.queue.clear();
        self.queue.push(start);
        self.seen[start as usize] = (self.id, start);
        let mut head = 0;
        while let Some(&at) = self.queue.get(head) {
            head += 1;
            if done(at) {
                let from = |t: &u32| Some(self.seen[*t as usize].1).filter(|f| f != t);
                return Some(std::iter::successors(Some(at), from).collect());
            }
            for n in next(at) {
                if self.seen[n as usize].0 != self.id {
                    self.seen[n as usize] = (self.id, at);
                    self.queue.push(n);
                }
            }
        }
        None
    }

    /// Every tile reached from `start`.
    pub fn flood<I: Iterator<Item = u32>>(&mut self, start: u32, next: impl Fn(u32) -> I) -> &[u32] {
        self.run(start, next, |_| false);
        &self.queue
    }

    /// Marks the tiles, for [`Search::unmark`] with the id this returns.
    pub fn mark(&mut self, tiles: &[u32]) -> u32 {
        self.id += 1;
        tiles.iter().for_each(|&t| self.seen[t as usize].0 = self.id);
        self.id
    }

    /// Whether the tile was still marked.
    pub fn unmark(&mut self, tile: u32, id: u32) -> bool {
        let marked = self.seen[tile as usize].0 == id;
        if marked {
            self.seen[tile as usize].0 = 0;
        }
        marked
    }
}

impl World {
    pub fn price(&self, player: u32, kind: Kind) -> u64 {
        let p = &self.players[player as usize];
        let owned = |k: Kind| p.levels[k as usize].min(p.bought[k as usize]) as u64;
        let doubling = |n: u64| 125_000 << n.min(3);
        match kind {
            Kind::City => doubling(owned(Kind::City)),
            Kind::Port | Kind::Factory => doubling(owned(Kind::Port) + owned(Kind::Factory)),
            Kind::Post => (50_000 * (owned(kind) + 1)).min(250_000),
            Kind::Silo => 1_000_000,
            Kind::Sam => (1_500_000 * (owned(kind) + 1)).min(3_000_000),
        }
    }

    pub fn building(&self, at: u32) -> Option<&Building> {
        self.buildings.iter().find(|b| b.at == at)
    }

    /// Where the building would go, or why it can't.
    pub fn can_build(&self, player: u32, kind: Kind, at: u32) -> Result<u32, &'static str> {
        if !self.is_player(player) || at as usize >= self.tiles.len() {
            return Err("Not possible");
        }
        if self.players[player as usize].gold < self.price(player, kind) {
            return Err("Not enough gold");
        }
        let reach = (2 * SPACING).pow(2);
        let near: Vec<u32> =
            self.buildings.iter().map(|b| b.at).filter(|&b| self.distance(b, at) <= reach).collect();
        let clear = |t: u32| near.iter().all(|&b| self.distance(b, t) >= SPACING * SPACING);
        let fits =
            |t: &u32| self.owner(*t) == player && (kind != Kind::Port || self.on_coast(*t)) && clear(*t);
        let closest = self.around(at, SPACING).filter(fits).min_by_key(|&t| self.distance(t, at));
        closest.ok_or_else(|| {
            if !self.around(at, SPACING).any(|t| self.owner(t) == player) {
                "Not your land"
            } else if kind == Kind::Port && !self.around(at, SPACING).any(|t| self.on_coast(t)) {
                "Needs a coast"
            } else {
                "Too close to a building"
            }
        })
    }

    pub(crate) fn build(&mut self, player: u32, kind: Kind, at: u32) {
        let Ok(at) = self.can_build(player, kind, at) else { return };
        let price = self.price(player, kind);
        let p = &mut self.players[player as usize];
        p.gold -= price;
        p.levels[kind as usize] += 1;
        p.bought[kind as usize] += 1;
        self.tiles[at as usize] = tile::with_building(self.tiles[at as usize], kind as u32 + 1);
        self.changed.push(at);
        let done = self.tick + kind.build_ticks();
        let tubes = if matches!(kind, Kind::Silo | Kind::Sam) { vec![done] } else { Vec::new() };
        self.buildings.push(Building {
            at,
            kind,
            level: 1,
            done,
            tubes,
            gone: None,
            failures: 0,
            next_train: done,
        });
        if kind == Kind::Post {
            for t in self.around(at, POST_RADIUS) {
                let mine = if self.owner(t) == player { tile::GUARDED } else { 0 };
                self.tiles[t as usize] |= tile::NEAR_POST | mine;
                self.changed.push(t);
            }
        }
    }

    /// Why the player can't add a level to the building on the tile, if they can't.
    pub fn can_upgrade(&self, player: u32, at: u32) -> Result<(), &'static str> {
        let Some(b) = self.building(at).filter(|b| self.owner(b.at) == player) else {
            return Err("Not your building");
        };
        if b.kind == Kind::Post {
            return Err("Defence posts have one level");
        }
        if b.done > self.tick || b.gone.is_some() {
            return Err("Not finished");
        }
        if self.players[player as usize].gold < self.price(player, b.kind) {
            return Err("Not enough gold");
        }
        Ok(())
    }

    pub(crate) fn upgrade(&mut self, player: u32, at: u32) {
        if player == tile::NOBODY || self.can_upgrade(player, at).is_err() {
            return;
        }
        let i = self.buildings.iter().position(|b| b.at == at).expect("just found");
        let kind = self.buildings[i].kind;
        let price = self.price(player, kind);
        let p = &mut self.players[player as usize];
        p.gold -= price;
        p.levels[kind as usize] += 1;
        p.bought[kind as usize] += 1;
        self.buildings[i].level += 1;
        if matches!(kind, Kind::Silo | Kind::Sam) {
            self.buildings[i].tubes.push(self.tick + crate::SILO_RELOAD);
        }
    }

    pub(crate) fn demolish(&mut self, player: u32, at: u32) {
        let mine =
            player != tile::NOBODY && self.tiles.get(at as usize).is_some_and(|&t| tile::owner(t) == player);
        if !mine || !self.players[player as usize].can_demolish(self.tick) {
            return;
        }
        if let Some(b) = self.buildings.iter_mut().find(|b| b.at == at && b.gone.is_none()) {
            b.gone = Some(self.tick + DEMOLITION_TICKS);
            self.players[player as usize].next_demolition = self.tick + DEMOLITION_TICKS;
        }
    }

    /// Finishes demolitions and counts everyone's levels.
    pub(crate) fn count_buildings(&mut self) {
        let mut posts = Vec::new();
        let (tick, tiles, changed) = (self.tick, &mut self.tiles, &mut self.changed);
        self.buildings.retain(|b| {
            let stays = b.gone.is_none_or(|gone| tick < gone);
            if !stays {
                tiles[b.at as usize] = tile::with_building(tiles[b.at as usize], 0);
                changed.push(b.at);
                posts.extend((b.kind == Kind::Post).then_some(b.at));
            }
            stays
        });
        posts.into_iter().for_each(|p| self.unguard(p));
        for p in &mut self.players {
            (p.levels, p.finished) = Default::default();
        }
        for b in &self.buildings {
            let p = &mut self.players[tile::owner(self.tiles[b.at as usize]) as usize];
            p.levels[b.kind as usize] += b.level;
            if b.done <= tick {
                p.finished[b.kind as usize] += b.level;
            }
        }
    }

    /// The flags for a tile near posts, if it belonged to `owner`.
    pub(crate) fn post_flags(&self, at: u32, owner: u32) -> u32 {
        let near =
            |b: &&Building| b.kind == Kind::Post && self.distance(b.at, at) <= POST_RADIUS * POST_RADIUS;
        let mut flags = 0;
        for b in self.buildings.iter().filter(near) {
            flags |= tile::NEAR_POST | if self.owner(b.at) == owner { tile::GUARDED } else { 0 };
        }
        flags
    }

    /// Updates the tiles around a post that's gone.
    pub(crate) fn unguard(&mut self, at: u32) {
        for t in self.around(at, POST_RADIUS) {
            let flags = self.post_flags(t, self.owner(t));
            let tile = &mut self.tiles[t as usize];
            *tile = *tile & !(tile::NEAR_POST | tile::GUARDED) | flags;
            self.changed.push(t);
        }
    }

    /// Whether a defence post of the owner's covers the tile.
    pub(crate) fn guarded(&self, at: u32, owner: u32) -> bool {
        self.tiles[at as usize] & tile::NEAR_POST != 0
            && self.buildings.iter().any(|b| {
                b.kind == Kind::Post
                    && b.done <= self.tick
                    && self.distance(b.at, at) <= POST_RADIUS * POST_RADIUS
                    && self.owner(b.at) == owner
            })
    }

    /// Whether ships can reach the land tile.
    pub(crate) fn on_coast(&self, at: u32) -> bool {
        tile::is_land(self.tiles[at as usize])
            && self.neighbors(at).any(|n| self.tiles[n as usize] & tile::OCEAN != 0)
    }

    pub(crate) fn earn(&mut self, player: u32, at: u32, gold: u64) {
        self.players[player as usize].gold += gold;
        if self.players[player as usize].role == Role::Human {
            self.events.push(Event::Income { player, at, gold });
        }
    }

    /// The chance bonus for owning few levels of something: 1.5 for the first, 1 from six on.
    pub(crate) fn start_up_bonus(levels: u32) -> f64 {
        1.0 + 0.5 * ((6.0 - levels as f64) / 5.0).clamp(0.0, 1.0) / levels.max(1) as f64
    }
}
