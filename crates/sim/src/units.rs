//! Buildings, and the searches that find ways over the map.

use crate::formula::Var;
use crate::{BuildingRules, Event, Kind, Role, Stat, World, ticks};

/// Belongs to whoever owns the tile.
#[derive(Clone, Debug)]
pub struct Building {
    pub at: u32,
    pub kind: Kind,
    pub level: u32,
    /// The tick it's finished.
    pub done: u32,
    /// The ticks its tubes are loaded, one for each level, if it launches or intercepts nukes.
    pub tubes: Vec<u32>,
    /// The tick it's torn down.
    pub gone: Option<u32>,
    /// Trade ships a harbor has failed to send in a row.
    pub(crate) failures: u32,
    /// The tick it can send the next train.
    pub(crate) next_train: u32,
}

/// Memory for searches, kept so each one doesn't allocate a map's worth.
#[derive(Default)]
pub struct Search {
    /// The search that last reached each tile, and the tile it came from.
    seen: Vec<(u32, u32)>,
    id: u32,
    queue: Vec<u32>,
    /// For [`Search::aim`]: what to try next, and where it was reached from.
    ahead: [Vec<(u32, u32)>; 3],
}

impl Search {
    pub fn new(tiles: usize) -> Self {
        Self { seen: vec![(0, 0); tiles], id: 0, queue: Vec::new(), ahead: Default::default() }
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
                return Some(self.back(at));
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

    /// Like [`Search::run`] to a known place, but trying what's closer to it first. `left` is how
    /// many steps are left at least, and may change by no more than one per step.
    pub fn aim<I: Iterator<Item = u32>>(
        &mut self,
        start: u32,
        next: impl Fn(u32) -> I,
        left: impl Fn(u32) -> u32,
        done: impl Fn(u32) -> bool,
    ) -> Option<Vec<u32>> {
        self.id += 1;
        self.ahead.iter_mut().for_each(Vec::clear);
        // Steps taken plus steps left, of what's being tried now. The rest is one or two more.
        let mut length = left(start);
        self.ahead[0].push((start, start));
        loop {
            let Some((at, from)) = self.ahead[0].pop() else {
                if self.ahead.iter().all(Vec::is_empty) {
                    return None;
                }
                self.ahead.rotate_left(1);
                length += 1;
                continue;
            };
            if self.seen[at as usize].0 == self.id {
                continue;
            }
            self.seen[at as usize] = (self.id, from);
            if done(at) {
                return Some(self.back(at));
            }
            let taken = length - left(at) + 1;
            for n in next(at) {
                if self.seen[n as usize].0 != self.id {
                    self.ahead[(taken + left(n) - length) as usize].push((n, at));
                }
            }
        }
    }

    /// The way from `at` back to where the search began.
    fn back(&self, at: u32) -> Vec<u32> {
        let from = |t: &u32| Some(self.seen[*t as usize].1).filter(|f| f != t);
        std::iter::successors(Some(at), from).collect()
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
        let rules = &self.rules[kind];
        let owned = |k: &Kind| p.levels[k.index()].min(p.bought[k.index()]) as u64;
        rules.price.whole(&[(Var::Owned, rules.priced.iter().map(owned).sum::<u64>() as f64)])
    }

    /// The player's levels of all buildings with an ability, building sites included.
    pub(crate) fn levels(&self, player: u32, able: impl Fn(&BuildingRules) -> bool) -> u32 {
        let levels = self.rules.buildings.iter().zip(&self.players[player as usize].levels);
        levels.filter(|(b, _)| able(b)).map(|(_, n)| n).sum()
    }

    /// Whether the player has a finished building with an ability.
    pub fn has(&self, player: u32, able: impl Fn(&BuildingRules) -> bool) -> bool {
        self.rules
            .buildings
            .iter()
            .zip(&self.players[player as usize].finished)
            .any(|(b, &n)| n > 0 && able(b))
    }

    pub fn building(&self, at: u32) -> Option<&Building> {
        self.buildings.iter().find(|b| b.at == at)
    }

    /// Where the building would go, or why it can't.
    pub fn can_build(&self, player: u32, kind: Kind, at: u32) -> Result<u32, &'static str> {
        let known = kind.index() < self.rules.buildings.len();
        if !known || !self.is_player(player) || at as usize >= self.tiles.len() {
            return Err("Not possible");
        }
        if self.players[player as usize].gold < self.price(player, kind) {
            return Err("Not enough gold");
        }
        self.place_for(player, kind, at)
    }

    /// The same whatever it costs.
    pub(crate) fn place_for(&self, player: u32, kind: Kind, at: u32) -> Result<u32, &'static str> {
        let (gap, harbor) = (self.rules.game.building_gap, self.rules[kind].harbor);
        let reach = (2 * gap).pow(2);
        let near: Vec<u32> =
            self.buildings.iter().map(|b| b.at).filter(|&b| self.distance(b, at) <= reach).collect();
        let clear = |t: u32| near.iter().all(|&b| self.distance(b, t) >= gap * gap);
        let fits = |t: &u32| self.owner(*t) == player && (!harbor || self.on_coast(*t)) && clear(*t);
        let closest = self.around(at, gap).filter(fits).min_by_key(|&t| self.distance(t, at));
        closest.ok_or_else(|| {
            if !self.around(at, gap).any(|t| self.owner(t) == player) {
                "Not your land"
            } else if harbor && !self.around(at, gap).any(|t| self.on_coast(t)) {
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
        p.bought[kind.index()] += 1;
        self.found(player, kind, at);
    }

    /// Starts a building on a tile that has room for it.
    pub(crate) fn found(&mut self, player: u32, kind: Kind, at: u32) {
        self.players[player as usize].levels[kind.index()] += 1;
        self.events.push(Event::BuildingStarted { by: player, kind, at });
        self.tiles[at as usize] = tile::with_building(self.tiles[at as usize], kind.on_tile());
        self.changed.push(at);
        let rules = &self.rules[kind];
        let done = self.tick + rules.build_ticks();
        let tubes = if rules.has_tubes() { vec![done] } else { Vec::new() };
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
        if let Some(guards) = self.rules[kind].guards {
            for t in self.around(at, guards.radius) {
                let mine = if self.owner(t) == player { tile::GUARDED } else { 0 };
                self.tiles[t as usize] |= tile::NEAR_POST | mine;
                self.changed.push(t);
            }
        }
    }

    /// Why the player can't add a level to the building on the tile, if they can't.
    pub fn can_upgrade(&self, player: u32, at: u32) -> Result<(), &'static str> {
        // The tile answers for most without a search.
        let mine = self.tiles.get(at as usize).is_some_and(|&t| tile::owner(t) == player);
        let Some(b) = mine.then(|| self.building(at)).flatten() else {
            return Err("Not your building");
        };
        if self.rules[b.kind].highest_level.is_some_and(|most| b.level >= most) {
            return Err("No more levels");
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
        p.levels[kind.index()] += 1;
        p.bought[kind.index()] += 1;
        self.buildings[i].level += 1;
        if self.rules[kind].has_tubes() {
            self.buildings[i].tubes.push(self.tick + self.rules[kind].reload_ticks());
        }
    }

    pub(crate) fn demolish(&mut self, player: u32, at: u32) {
        let mine =
            player != tile::NOBODY && self.tiles.get(at as usize).is_some_and(|&t| tile::owner(t) == player);
        if !mine || !self.players[player as usize].can_demolish(self.tick) {
            return;
        }
        if let Some(b) = self.buildings.iter_mut().find(|b| b.at == at && b.gone.is_none()) {
            // Long enough for an attacker to save the building by capturing it.
            let gone = self.tick + ticks(self.rules.game.demolition_seconds);
            b.gone = Some(gone);
            self.players[player as usize].next_demolition = gone;
        }
    }

    /// Takes buildings off the map and returns them.
    pub(crate) fn raze(&mut self, gone: impl Fn(&Building) -> bool) -> Vec<Building> {
        let razed: Vec<Building> = self.buildings.extract_if(.., |b| gone(b)).collect();
        for b in &razed {
            let tile = &mut self.tiles[b.at as usize];
            *tile = tile::with_building(*tile, 0);
            self.changed.push(b.at);
        }
        for b in &razed {
            if let Some(guards) = self.rules[b.kind].guards {
                self.guard_again(b.at, guards.radius);
            }
        }
        razed
    }

    /// Finishes demolitions and counts everyone's levels.
    pub(crate) fn count_buildings(&mut self) {
        let tick = self.tick;
        self.raze(|b| b.gone.is_some_and(|gone| tick >= gone));
        for p in &mut self.players {
            p.levels.fill(0);
            p.finished.fill(0);
        }
        for b in &self.buildings {
            let p = &mut self.players[tile::owner(self.tiles[b.at as usize]) as usize];
            p.levels[b.kind.index()] += b.level;
            if b.done <= tick {
                p.finished[b.kind.index()] += b.level;
            }
        }
    }

    /// The flags for a tile that defence posts may be near, if it belonged to `owner`.
    pub(crate) fn post_flags(&self, at: u32, owner: u32) -> u32 {
        self.flags_from(&self.buildings, at, owner)
    }

    fn flags_from<'a>(&self, buildings: impl IntoIterator<Item = &'a Building>, at: u32, owner: u32) -> u32 {
        let mut flags = 0;
        for b in buildings {
            if self.rules[b.kind].guards.is_some_and(|g| self.distance(b.at, at) <= g.radius * g.radius) {
                flags |= tile::NEAR_POST | if self.owner(b.at) == owner { tile::GUARDED } else { 0 };
            }
        }
        flags
    }

    /// Updates the tiles around a defence post that's gone or has changed sides.
    pub(crate) fn guard_again(&mut self, at: u32, radius: u32) {
        let near = |b: &&Building| {
            let reach = self.rules[b.kind].guards.map(|g| g.radius + radius);
            reach.is_some_and(|reach| self.distance(b.at, at) <= reach * reach)
        };
        let near: Vec<Building> = self.buildings.iter().filter(near).cloned().collect();
        for t in self.around(at, radius) {
            let flags = self.flags_from(&near, t, self.owner(t));
            let tile = &mut self.tiles[t as usize];
            *tile = *tile & !(tile::NEAR_POST | tile::GUARDED) | flags;
            self.changed.push(t);
        }
    }

    /// How many times the troops and time the tile costs, if the owner's defence posts cover it. Of
    /// several, the strongest counts.
    pub(crate) fn guard(&self, at: u32, owner: u32) -> Option<(f64, f64)> {
        if self.tiles[at as usize] & tile::NEAR_POST == 0 {
            return None;
        }
        let guards = self.buildings.iter().filter_map(|b| {
            let g = self.rules[b.kind].guards?;
            let covers = b.done <= self.tick
                && self.distance(b.at, at) <= g.radius * g.radius
                && self.owner(b.at) == owner;
            covers.then_some((g.losses, g.time))
        });
        guards.reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
    }

    /// Whether ships can reach the land tile.
    pub(crate) fn on_coast(&self, at: u32) -> bool {
        tile::is_land(self.tiles[at as usize]) && self.dock(at).is_some()
    }

    pub(crate) fn earn(&mut self, player: u32, at: u32, gold: u64) {
        let gold = (gold as f64 * self.boosted(player, Stat::Income)) as u64;
        self.players[player as usize].gain(gold);
        if self.players[player as usize].role == Role::Human {
            self.events.push(Event::Income { player, at, gold });
        }
    }

    /// The chance bonus for owning few levels of something: 1.5 for the first, 1 from six on.
    pub(crate) fn start_up_bonus(levels: u32) -> f64 {
        1.0 + 0.5 * ((6.0 - levels as f64) / 5.0).clamp(0.0, 1.0) / levels.max(1) as f64
    }
}
