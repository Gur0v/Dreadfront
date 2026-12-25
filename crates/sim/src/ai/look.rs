//! What a nation sees before it decides: itself, and the moves it could make. This only lists and
//! describes moves. Which are good is up to the network. It gets no secrets, only what's on the map.

use std::collections::BTreeMap;

use crate::math::ln;
use crate::{Boat, Building, Kind, Order, Role, Ship, TradeShip, Weapon, World, map};

/// How many numbers describe the player,
pub const SELF: usize = 40;
/// and each move.
pub const MOVE: usize = WHO + KINDS + BUILDINGS + BOMBS + FACTS;
const WHO: usize = 28;
const KINDS: usize = 16;
const BUILDINGS: usize = 6;
const BOMBS: usize = 3;
const FACTS: usize = 9;

/// The kinds of moves, by their place among the numbers.
#[derive(Clone, Copy)]
enum Act {
    Nothing,
    Attack,
    Retreat,
    Boat,
    Build,
    Upgrade,
    Nuke,
    Warship,
    MoveWarship,
    MoveFleet,
    Accept,
    Refuse,
    Ask,
    Betray,
    Embargo,
    Mark,
}

/// Moves of which the player makes one.
#[derive(Clone, Default)]
pub struct Choice {
    pub moves: Vec<[f32; MOVE]>,
    /// What each would order.
    pub orders: Vec<Vec<Order>>,
}

/// The choices a nation has: war, money and diplomacy.
pub const CHOICES: usize = 3;
/// The most moves of each it makes at once.
pub const AT_ONCE: [usize; CHOICES] = [5, 1, 1];

#[derive(Default)]
struct Front {
    tiles: f64,
    /// Troops its tiles cost before the odds, all together.
    blood: f64,
}

/// From 0 to 1, and a half if both are the same.
fn versus(a: f64, b: f64) -> f32 {
    if a + b > 0.0 { (a / (a + b)) as f32 } else { 0.0 }
}

/// Grows ever slower: 0 for nothing, about 1 for `much`.
fn size(x: f64, much: f64) -> f32 {
    (ln(1.0 + x.max(0.0)) / ln(1.0 + much)) as f32
}

fn worth(b: &Building) -> f64 {
    let each = if b.kind == Kind::CITY {
        2.5
    } else if b.kind == Kind::POST {
        0.2
    } else {
        1.5
    };
    each * b.level as f64
}

fn flag(yes: bool) -> f32 {
    yes as u8 as f32
}

/// The world through one player's eyes.
pub struct Eyes<'a> {
    w: &'a World,
    player: u32,
    fronts: BTreeMap<u32, Front>,
    edge: Vec<u32>,
    coast: Vec<u32>,
    mine: Vec<&'a Building>,
    max: f64,
    troops: f64,
    gold: f64,
    salt: u32,
}

impl World {
    /// What a player sees and could do now.
    pub fn look(&self, player: u32) -> Eyes<'_> {
        let edge: Vec<u32> = self.edge(player).collect();
        let mut fronts = BTreeMap::<u32, Front>::new();
        for n in edge.iter().flat_map(|&t| self.neighbors(t)) {
            let t = self.tiles[n as usize];
            let owner = tile::owner(t);
            if !tile::is_land(t) || owner == player || owner == tile::NOBODY && t & tile::FALLOUT != 0 {
                continue;
            }
            let ground = match tile::terrain(t) {
                tile::Terrain::Highland => 100.0,
                tile::Terrain::Mountain => 120.0,
                _ => 80.0,
            };
            let front = fronts.entry(owner).or_default();
            front.tiles += 1.0;
            front.blood += ground * if t & tile::GUARDED != 0 { 5.0 } else { 1.0 };
        }
        let me = &self.players[player as usize];
        Eyes {
            w: self,
            player,
            fronts,
            coast: edge.iter().copied().filter(|&t| self.on_coast(t)).collect(),
            edge,
            mine: self.buildings.iter().filter(|b| self.owner(b.at) == player).collect(),
            max: self.max_troops(player) as f64,
            troops: me.troops as f64,
            gold: me.gold as f64,
            salt: map::hash(player, self.tick, 91),
        }
    }

    /// A tile of the player's, from a row picked with `salt`.
    pub(crate) fn any_tile(&self, player: u32, salt: u32) -> Option<u32> {
        let (top, bottom) = self.players[player as usize].rows?;
        let y = top + map::hash(salt, player, 14) % (bottom - top + 1);
        let row = y * self.width..(y + 1) * self.width;
        let mine: Vec<u32> = row.filter(|&t| self.owner(t) == player).collect();
        mine.get(map::hash(salt, player, 15) as usize % mine.len().max(1)).copied()
    }
}

impl Eyes<'_> {
    /// What the player could do, besides what it already `given` orders for. Doing nothing more is
    /// always the first move.
    pub fn choice(&self, which: usize, given: &[Order]) -> Choice {
        match which {
            0 => self.war(given),
            1 => self.money(),
            _ => self.diplomacy(),
        }
    }

    fn near(&self, a: u32, b: u32, reach: u32) -> bool {
        self.w.distance(a, b) <= reach * reach
    }

    fn foe(&self, p: u32) -> bool {
        p != tile::NOBODY && p != self.player && !self.w.allied(p, self.player)
    }

    fn marching(&self, from: impl Fn(u32) -> bool, on: u32) -> f64 {
        let on = self.w.attacks.iter().filter(|a| a.target == on && a.home.is_none() && from(a.player));
        on.map(|a| a.troops).sum()
    }

    /// Up to `count` of these, different ones each time.
    fn some<T: Copy>(&self, all: &[T], count: usize, salt: u32) -> Vec<T> {
        if all.len() <= count {
            return all.to_vec();
        }
        // One from each stretch, so that none comes twice.
        let stretch = |i: usize| i * all.len() / count;
        let pick = |i: usize| {
            let (from, to) = (stretch(i), stretch(i + 1));
            all[from + map::hash(self.salt, i as u32, salt) as usize % (to - from)]
        };
        (0..count).map(pick).collect()
    }

    /// The warships of others that can reach what the player has built.
    fn menace(&self) -> Vec<u32> {
        let ships = self.w.warships.iter().filter(|s| self.foe(s.player));
        ships.map(|s| s.at).filter(|&at| self.mine.iter().any(|b| self.near(b.at, at, 180))).collect()
    }

    /// How far someone's middle is from the player's, about 1 for across a large map.
    fn apart(&self, p: u32) -> f32 {
        let middle = |p: u32| self.w.players[p as usize].center().map(|(x, y)| y * self.w.width + x);
        match (middle(self.player), middle(p)) {
            (Some(a), Some(b)) => (self.w.distance(a, b) as f32).sqrt() / 1000.0,
            _ => 1.0,
        }
    }

    pub fn myself(&self) -> [f32; SELF] {
        let (w, me) = (self.w, &self.w.players[self.player as usize]);
        let land = w.land.max(1) as f64;
        let near = || self.fronts.keys().copied().filter(|&p| p != tile::NOBODY && w.role(p) != Role::Tribe);
        let strength = |p: u32| w.players[p as usize].troops as f64;
        let nations = || (1..w.players.len() as u32).filter(|&p| w.role(p) != Role::Tribe && w.is_player(p));
        let largest = nations().map(|p| w.players[p as usize].tiles).max().unwrap_or(0);
        let all: u64 = nations().map(|p| w.players[p as usize].tiles).sum();
        let out: f64 = w.attacks.iter().filter(|a| a.player == self.player).map(|a| a.troops).sum();
        let tubes = self.mine.iter().filter(|b| b.kind == Kind::SILO && b.done <= w.tick);
        let tubes = tubes.flat_map(|b| &b.tubes).filter(|&&t| t <= w.tick).count();
        let built: u32 = me.levels.iter().sum();
        let level = |k: Kind| size(me.levels[k.index()] as f64, 20.0);
        let free = self.fronts.get(&tile::NOBODY).map_or(0.0, |f| f.tiles);
        let armed = nations().any(|p| self.foe(p) && w.players[p as usize].levels[Kind::SILO.index()] > 0);
        [
            size(me.tiles as f64, 100_000.0),
            (me.tiles as f64 / land) as f32,
            (self.troops / self.max) as f32,
            size(self.max, 5_000_000.0),
            size(self.gold / 100_000.0, 200.0),
            level(Kind::CITY),
            level(Kind::PORT),
            level(Kind::FACTORY),
            level(Kind::POST),
            level(Kind::SILO),
            level(Kind::SAM),
            (built as f64 * 1500.0 / me.tiles.max(1) as f64).min(3.0) as f32,
            versus(self.marching(|_| true, self.player), self.troops),
            versus(out, self.troops),
            near().count() as f32 / 6.0,
            versus(near().map(strength).fold(0.0, f64::max), self.troops),
            versus(near().filter(|&p| self.foe(p)).map(strength).sum(), self.troops),
            versus(near().filter(|&p| self.foe(p)).map(strength).fold(f64::MAX, f64::min), self.troops),
            (w.tick as f32 / 9000.0).min(2.0),
            w.allies(self.player).count() as f32 / 4.0,
            flag(w.is_traitor(self.player)),
            size(free, 300.0),
            1.0 - all as f32 / land as f32,
            (largest as f64 / land) as f32,
            versus(largest as f64, me.tiles as f64),
            nations().count() as f32 / 20.0,
            size(w.warships.iter().filter(|s| s.player == self.player).count() as f64, 10.0),
            size(self.menace().len() as f64, 10.0),
            flag(armed),
            flag(w.immune()),
            flag(!self.coast.is_empty()),
            w.boats.iter().filter(|b| b.player == self.player).count() as f32 / 3.0,
            size(tubes as f64, 5.0),
            size(self.gold / w.price(self.player, Kind::CITY).max(1) as f64, 10.0),
            size(w.trade.iter().filter(|t| t.player == self.player).count() as f64, 20.0),
            size(near().filter(|&p| !self.foe(p)).count() as f64, 4.0),
            size(
                w.nukes.iter().filter(|n| n.player != self.player && w.owner(n.to) == self.player).count()
                    as f64,
                3.0,
            ),
            size(
                w.boats
                    .iter()
                    .filter(|b| self.foe(b.player) && !b.home && w.owner(b.path[0]) == self.player)
                    .count() as f64,
                3.0,
            ),
            (self.gold / w.price(self.player, Kind::SILO).max(1) as f64).min(3.0) as f32,
            nations().filter(|&p| self.foe(p) && w.players[p as usize].levels[Kind::SILO.index()] > 0).count()
                as f32
                / 6.0,
        ]
    }

    /// What there is to know about someone the move is about.
    fn who(&self, p: u32) -> [f32; WHO] {
        let mut all = [0.0; WHO];
        let front = self.fronts.get(&p);
        let border = size(front.map_or(0.0, |f| f.tiles), 300.0);
        let blood = front.map_or(0.0, |f| (f.blood / f.tiles / 200.0) as f32);
        if p == tile::NOBODY {
            (all[0], all[8], all[9]) = (1.0, border, blood);
            all[13] = versus(self.marching(|by| by == self.player, p), self.troops);
            return all;
        }
        let (w, them, me) = (self.w, &self.w.players[p as usize], &self.w.players[self.player as usize]);
        let troops = them.troops as f64;
        let tribe = them.role == Role::Tribe;
        [
            0.0,
            flag(tribe),
            flag(!tribe),
            versus(troops, self.troops),
            versus(them.tiles as f64, me.tiles as f64),
            (troops / w.max_troops(p) as f64) as f32,
            size(troops / them.tiles.max(1) as f64, 200.0),
            size(them.gold as f64 / 100_000.0, 200.0),
            border,
            blood,
            w.opinion(p, self.player) as f32 / 100.0,
            w.opinion(self.player, p) as f32 / 100.0,
            versus(self.marching(|by| by == p, self.player), self.troops),
            versus(self.marching(|by| by == self.player, p), troops),
            versus(self.marching(|by| by != self.player, p), troops),
            flag(w.is_traitor(p)),
            flag(w.allied(self.player, p)),
            size(them.levels.iter().sum::<u32>() as f64, 40.0),
            flag(them.levels[Kind::SILO.index()] > 0),
            flag(!w.trades(self.player, p)),
            self.apart(p),
            versus(
                w.attacks
                    .iter()
                    .filter(|a| a.player == p && a.home.is_none() && a.target != tile::NOBODY)
                    .map(|a| a.troops)
                    .sum(),
                troops,
            ),
            size(w.warships.iter().filter(|s| s.player == p).count() as f64, 10.0),
            size(them.finished[Kind::SAM.index()] as f64, 5.0),
            w.allies(p).count() as f32 / 4.0,
            flag(w.attacks.iter().any(|a| {
                a.player == p
                    && a.home.is_none()
                    && a.target != tile::NOBODY
                    && w.allied(self.player, a.target)
            })),
            (them.gold as f64 / w.weapon_price(Weapon::ATOM).max(1) as f64).min(3.0) as f32,
            flag(
                w.attacks
                    .iter()
                    .any(|a| a.target == p && a.home.is_none() && w.allied(self.player, a.player)),
            ),
        ]
    }

    /// Adds a move. The facts mean something else for each kind.
    fn offer(to: &mut Choice, act: Act, who: &[f32; WHO], facts: &[f32], orders: Vec<Order>) -> usize {
        let mut all = [0.0; MOVE];
        all[..WHO].copy_from_slice(who);
        all[WHO + act as usize] = 1.0;
        all[MOVE - FACTS..][..facts.len()].copy_from_slice(facts);
        to.moves.push(all);
        to.orders.push(orders);
        to.moves.len() - 1
    }

    fn nothing() -> Choice {
        let mut choice = Choice::default();
        Self::offer(&mut choice, Act::Nothing, &[0.0; WHO], &[], Vec::new());
        choice
    }

    /// Facts about sending an army: how large it is, what stays home, and what it meets.
    fn army(&self, target: u32, troops: f64, home: f64) -> [f32; FACTS] {
        let w = self.w;
        let sent = self.marching(|by| by == self.player, target);
        let (theirs, price, tiles) = if target == tile::NOBODY {
            (0.0, 16.0, self.fronts.get(&target).map_or(1.0, |f| f.tiles) * 60.0)
        } else {
            let (them, fight) = (&w.players[target as usize], w.fight(self.player, target));
            let blood = self.fronts.get(&target).map_or(85.0, |f| f.blood / f.tiles);
            let price = blood * (fight.0 + fight.1 * them.troops as f64 / them.tiles.max(1) as f64);
            (them.troops as f64, price, them.tiles as f64)
        };
        let odds = (theirs / (troops + sent).max(1.0)).clamp(0.6, 2.0);
        // The share of their land this would take.
        let taken = (troops + sent) / (price * odds * tiles).max(1.0);
        [
            (troops / self.max) as f32,
            ((home - troops) / self.max) as f32,
            versus(troops + sent, theirs),
            versus(home - troops, theirs),
            taken.min(2.0) as f32,
            size(taken.min(1.0) * tiles, 20_000.0),
            versus(taken.min(1.0) * tiles, w.players[self.player as usize].tiles as f64),
            // Whether it's enough to meet whoever marches here.
            versus(
                troops,
                if target == tile::NOBODY { 0.0 } else { self.marching(|by| by == target, self.player) },
            ),
            (troops / home.max(1.0)) as f32,
        ]
    }

    /// Troops for the whole of someone's land, and some to spare.
    fn enough(&self, target: u32) -> f64 {
        let w = self.w;
        let front = &self.fronts[&target];
        let sent = self.marching(|by| by == self.player, target);
        if target == tile::NOBODY {
            return front.tiles * 16.0 * 60.0 - sent;
        }
        let (them, fight) = (&w.players[target as usize], w.fight(self.player, target));
        let price =
            front.blood / front.tiles * (fight.0 + fight.1 * them.troops as f64 / them.tiles.max(1) as f64);
        1.2 * (price * 0.6 * them.tiles as f64).max(them.troops as f64 / 0.6) - sent
    }

    fn war(&self, given: &[Order]) -> Choice {
        let (w, player) = (self.w, self.player);
        let (mut home, mut busy, mut boats) = (self.troops, Vec::new(), 0);
        for order in given {
            match *order {
                Order::Attack { target, troops, .. } => {
                    home -= troops as f64;
                    busy.push(target);
                }
                Order::Retreat { target, .. } => busy.push(target),
                Order::Boat { troops, .. } => {
                    home -= troops as f64;
                    boats += 1;
                }
                _ => {}
            }
        }
        let mut choice = Self::nothing();
        for &target in self.fronts.keys().filter(|t| w.can_attack(player, **t).is_ok() && !busy.contains(t)) {
            let who = self.who(target);
            let coming = self.marching(|by| by == target, player);
            let meet = if target == tile::NOBODY { 0.0 } else { 1.2 * coming };
            let exact = [self.enough(target), meet].into_iter().filter(|t| *t < 0.9 * home);
            for troops in [0.03, 0.08, 0.2, 0.4, 0.65].map(|share| home * share).into_iter().chain(exact) {
                let order = Order::Attack { player, target, troops: troops as u64 };
                if troops >= 100.0 {
                    Self::offer(
                        &mut choice,
                        Act::Attack,
                        &who,
                        &self.army(target, troops, home),
                        vec![order],
                    );
                }
            }
        }
        for a in
            w.attacks.iter().filter(|a| a.player == player && a.home.is_none() && !busy.contains(&a.target))
        {
            let facts = [(a.troops / self.max) as f32, versus(a.troops, self.troops)];
            let order = Order::Retreat { player, target: a.target };
            Self::offer(&mut choice, Act::Retreat, &self.who(a.target), &facts, vec![order]);
        }
        let sailing = boats + w.boats.iter().filter(|b| b.player == player).count();
        if self.coast.is_empty() || sailing >= w.rules.game.boats {
            return choice;
        }
        let Some((x, y)) = w.players[player as usize].center() else { return choice };
        let middle = y * w.width + x;
        // Buildings on beaches, and land anywhere around.
        let open = |t: u32| tile::is_land(w.tiles[t as usize]) && w.can_attack(player, w.owner(t)).is_ok();
        let prizes = w.buildings.iter().filter(|b| w.owner(b.at) != player && self.near(b.at, middle, 500));
        let prizes: Vec<&Building> = prizes.filter(|b| w.on_coast(b.at) && open(b.at)).collect();
        let mut spots: Vec<(u32, f64)> =
            self.some(&prizes, 4, 41).into_iter().map(|b| (b.at, worth(b))).collect();
        let around = (0..40).filter_map(|i| {
            let reach = if i % 2 == 0 { 150 } else { 350 };
            let axis = |salt, m: u32| (m + map::hash(self.salt, i, salt) % (2 * reach)).checked_sub(reach);
            let (x, y) = (axis(31, x)?, axis(32, y)?);
            let at = y * w.width + x;
            (x < w.width && y < w.height && open(at) && w.tiles[at as usize] & tile::FALLOUT == 0)
                .then_some((at, 0.0))
        });
        spots.extend(around.take(6));
        for (to, prize) in spots {
            let target = w.owner(to);
            let who = self.who(target);
            let far = (w.distance(to, middle) as f64).sqrt() / 300.0;
            let guards = w.warships.iter().filter(|s| self.foe(s.player) && self.near(s.at, to, 130)).count();
            for share in [0.02, 0.15, 0.4] {
                let troops = home * share;
                let mut facts = self.army(target, troops, home);
                facts[5] = far as f32;
                facts[7] = size(prize, 10.0);
                facts[8] = size(guards as f64, 5.0);
                let order = Order::Boat { player, to, troops: troops as u64 };
                Self::offer(&mut choice, Act::Boat, &who, &facts, vec![order]);
            }
        }
        choice
    }

    fn money(&self) -> Choice {
        let mut choice = Self::nothing();
        self.construction(&mut choice);
        self.bombs(&mut choice);
        self.fleet(&mut choice);
        choice
    }

    fn construction(&self, choice: &mut Choice) {
        let (w, player) = (self.w, self.player);
        let across =
            self.edge.iter().copied().filter(|&t| {
                w.neighbors(t).any(|n| self.foe(w.owner(n)) && w.role(w.owner(n)) != Role::Tribe)
            });
        let border: Vec<u32> = across.collect();
        let danger = self.some(&border, 32, 42);
        for kind in [Kind::CITY, Kind::PORT, Kind::FACTORY, Kind::POST, Kind::SILO, Kind::SAM] {
            let price = w.price(player, kind) as f64;
            if price > self.gold {
                continue;
            }
            let cost = (price / self.gold.max(1.0)) as f32;
            let add = |choice: &mut Choice, act, at: u32, level: u32, order| {
                let far = danger.iter().map(|&d| w.distance(d, at)).min();
                let safety = far.map_or(1.0, |d| (d as f32).sqrt().min(60.0) / 60.0);
                let covered = self
                    .mine
                    .iter()
                    .any(|b| b.kind == Kind::SAM && self.near(b.at, at, w.rules[b.kind].range(b.level)));
                let close = |reach| self.mine.iter().filter(move |b| self.near(b.at, at, reach));
                let stops = close(100).filter(|b| matches!(b.kind, Kind::CITY | Kind::PORT)).count();
                let facts = [
                    cost,
                    size(price / 100_000.0, 50.0),
                    safety,
                    flag(covered),
                    flag(w.on_coast(at)),
                    size(stops as f64, 8.0),
                    size(close(80).map(|b| worth(b)).sum(), 40.0),
                    size(level as f64, 10.0),
                    size(border.iter().filter(|&&t| self.near(t, at, 30)).count() as f64, 60.0),
                ];
                let i = Self::offer(choice, act, &[0.0; WHO], &facts, vec![order]);
                choice.moves[i][WHO + KINDS + kind.index()] = 1.0;
            };
            let salt = self.salt.wrapping_add(kind.index() as u32 * 16);
            let spots: Vec<u32> = match kind {
                Kind::PORT => self.some(&self.coast, 3, salt),
                Kind::POST => self.some(&border, 3, salt),
                _ => (0..3).filter_map(|i| w.any_tile(player, salt + i)).collect(),
            };
            for at in spots.into_iter().filter_map(|at| w.place_for(player, kind, at).ok()) {
                add(choice, Act::Build, at, 0, Order::Build { player, kind, at });
            }
            let able = self.mine.iter().filter(|b| b.kind == kind && w.can_upgrade(player, b.at).is_ok());
            if let Some(b) = able.min_by_key(|b| (b.level, b.at)) {
                add(choice, Act::Upgrade, b.at, b.level, Order::Upgrade { player, at: b.at });
            }
        }
    }

    /// The tubes that would shoot at an atom bomb fired now.
    fn guards(&self, from: u32, to: u32) -> usize {
        let w = self.w;
        let sams = w.buildings.iter().filter(|b| b.kind == Kind::SAM && b.done <= w.tick);
        let path = w.flight(Weapon::ATOM, from, to);
        sams.filter(|b| self.foe(w.owner(b.at))).map(|b| w.shots(b, (from, to), &path, w.tick)).sum()
    }

    fn bombs(&self, choice: &mut Choice) {
        let (w, player) = (self.w, self.player);
        if w.immune() || w.weapon_price(Weapon::ATOM) as f64 > self.gold {
            return;
        }
        let ready = |b: &Building| b.tubes.iter().filter(|&&t| t <= w.tick).count();
        let silos = self.mine.iter().filter(|b| b.kind == Kind::SILO && b.done <= w.tick && ready(b) > 0);
        let silos: Vec<&&Building> = silos.collect();
        let tubes: usize = silos.iter().map(|b| ready(b)).sum();
        if tubes == 0 {
            return;
        }
        let nation = |p: u32| self.foe(p) && w.role(p) != Role::Tribe;
        let theirs: Vec<&Building> = w.buildings.iter().filter(|b| nation(w.owner(b.at))).collect();
        let ships = self.menace();
        let goals = self.some(&theirs, 8, 43).into_iter().map(|b| b.at);
        for at in goals.chain(self.some(&ships, 4, 44)) {
            let Some(silo) = silos.iter().map(|b| b.at).min_by_key(|&b| (w.distance(b, at), b)) else {
                continue;
            };
            let coming = w.nukes.iter().filter(|n| n.player == player && self.near(n.to, at, 60)).count();
            let (owner, shots) = (w.owner(at), self.guards(silo, at));
            let who = if owner == tile::NOBODY { [0.0; WHO] } else { self.who(owner) };
            for weapon in [Weapon::ATOM, Weapon::HYDROGEN, Weapon::MIRV] {
                let (price, blast) = (w.weapon_price(weapon) as f64, w.rules[weapon].blast);
                if price > self.gold || weapon == Weapon::MIRV && owner == tile::NOBODY {
                    continue;
                }
                let hit = |b: &&&Building| self.near(b.at, at, blast.half);
                // Those that would end an alliance or burn the player's own land aren't offered.
                if weapon != Weapon::MIRV {
                    let burnt = w.around(at, blast.half).filter(|&t| w.owner(t) == player).take(201);
                    if burnt.count() > 200
                        || self.mine.iter().any(|b| self.near(b.at, at, blast.half))
                        || !w.blast_betrays(player, at, blast).is_empty()
                    {
                        continue;
                    }
                }
                let harm = if weapon == Weapon::MIRV {
                    theirs.iter().filter(|b| w.owner(b.at) == owner).map(|b| worth(b)).sum::<f64>()
                } else {
                    theirs.iter().filter(hit).map(|b| worth(b)).sum()
                };
                let sunk = ships.iter().filter(|&&s| self.near(s, at, blast.half)).count();
                let own = w.warships.iter().filter(|s| s.player == player && self.near(s.at, at, blast.half));
                let own = own.count();
                let mut last = 0;
                for count in [1, shots + 1] {
                    if count == last || count > tubes || price * count as f64 > self.gold {
                        continue;
                    }
                    last = count;
                    let facts = [
                        (price * count as f64 / self.gold) as f32,
                        size(price * count as f64 / 100_000.0, 200.0),
                        size(harm, 50.0),
                        size(sunk as f64, 10.0),
                        size(own as f64, 10.0),
                        size(shots as f64, 5.0),
                        flag(count > shots),
                        size(coming as f64, 3.0),
                        size((harm + sunk as f64 * 1.5) * 500_000.0 / (price * count as f64), 20.0),
                    ];
                    let orders = vec![Order::Nuke { player, weapon, at }; count];
                    let i = Self::offer(choice, Act::Nuke, &who, &facts, orders);
                    choice.moves[i][WHO + KINDS + BUILDINGS + weapon.index()] = 1.0;
                }
            }
        }
    }

    fn fleet(&self, choice: &mut Choice) {
        let (w, player) = (self.w, self.player);
        let ports: Vec<u32> = self.mine.iter().filter(|b| b.kind == Kind::PORT).map(|b| b.at).collect();
        let fleet: Vec<_> = w.warships.iter().filter(|s| s.player == player).collect();
        let price = w.warship_price(player, Ship::WARSHIP) as f64;
        if ports.is_empty() || fleet.is_empty() && price > self.gold {
            return;
        }
        let traders = w.trade.iter().filter(|t| self.foe(t.player) && self.foe(w.owner(t.to)));
        let traders: Vec<u32> = traders.map(TradeShip::at).collect();
        let reached: Vec<u32> =
            traders.iter().copied().filter(|&t| ports.iter().any(|&p| self.near(p, t, 140))).collect();
        let mut spots: Vec<u32> = self.some(&ports, 2, 45).into_iter().filter_map(|p| w.dock(p)).collect();
        spots.extend(self.some(&reached, 3, 46));
        spots.extend(self.some(&self.menace(), 2, 47));
        let around = |at: u32| {
            let count = |ships: &mut dyn Iterator<Item = u32>, reach| {
                size(ships.filter(|&s| self.near(s, at, reach)).count() as f64, 10.0)
            };
            let home = ports.iter().map(|&p| w.distance(p, at)).min().unwrap_or(0);
            [
                count(&mut traders.iter().copied(), 100),
                count(&mut w.warships.iter().filter(|s| self.foe(s.player)).map(|s| s.at), 130),
                count(&mut fleet.iter().map(|s| s.post), 100),
                count(&mut w.boats.iter().filter(|b| self.foe(b.player)).map(Boat::at), 130),
                (home as f32).sqrt() / 150.0,
            ]
        };
        // The ship whose post has the least to do.
        let idle = fleet.iter().map(|s| (around(s.post), s.id));
        let idle = idle.min_by(|a, b| a.0[0].total_cmp(&b.0[0]).then(a.1.cmp(&b.1)));
        for at in spots {
            let [trade, foes, friends, boats, home] = around(at);
            let mut facts =
                [(price / self.gold.max(1.0)) as f32, trade, foes, friends, boats, home, 0.0, 0.0, 0.0];
            if w.can_buy_warship(player, Ship::WARSHIP, at).is_ok() {
                let order = Order::Warship { player, kind: Ship::WARSHIP, at };
                Self::offer(choice, Act::Warship, &[0.0; WHO], &facts, vec![order]);
            }
            if let Some((now, ship)) = idle {
                (facts[0], facts[6], facts[7]) = (0.0, now[0], now[1]);
                let order = Order::MoveWarship { player, ship, at };
                Self::offer(choice, Act::MoveWarship, &[0.0; WHO], &facts, vec![order]);
                if fleet.len() > 1 {
                    facts[8] = size(fleet.len() as f64, 10.0);
                    let orders = fleet.iter().map(|s| Order::MoveWarship { player, ship: s.id, at });
                    Self::offer(choice, Act::MoveFleet, &[0.0; WHO], &facts, orders.collect());
                }
            }
        }
    }

    fn diplomacy(&self) -> Choice {
        let (w, player) = (self.w, self.player);
        let mut choice = Self::nothing();
        // Who else there is to take land from: with nobody, an alliance only stalls.
        let prey = self.fronts.keys().filter(|&&p| p == tile::NOBODY || self.foe(p)).count();
        for from in w.requests.iter().filter(|r| r.to == player).map(|r| r.from) {
            let (who, facts) = (self.who(from), [size(prey as f64, 8.0)]);
            Self::offer(&mut choice, Act::Accept, &who, &facts, vec![Order::Ally { player, with: from }]);
            Self::offer(&mut choice, Act::Refuse, &who, &facts, vec![Order::Refuse { player, from }]);
        }
        let mut known: Vec<u32> = self.fronts.keys().copied().filter(|&p| p != tile::NOBODY).collect();
        known.retain(|&p| w.role(p) != Role::Tribe);
        known.extend(w.allies(player).filter(|p| !self.fronts.contains_key(p)));
        for p in known {
            let (who, allied) = (self.who(p), !self.foe(p));
            let facts = [size(prey as f64, 8.0), flag(self.fronts.contains_key(&p))];
            let asked = w.requests.iter().any(|r| r.from == p && r.to == player);
            if !asked && w.can_ally(player, p).is_ok() {
                Self::offer(&mut choice, Act::Ask, &who, &facts, vec![Order::Ally { player, with: p }]);
            }
            if allied {
                let order = Order::Betray { player, ally: p };
                Self::offer(&mut choice, Act::Betray, &who, &facts, vec![order]);
                continue;
            }
            let stop = !w.has_embargo(player, p);
            let order = Order::Embargo { player, on: p, stop };
            let facts = [facts[0], facts[1], flag(stop)];
            Self::offer(&mut choice, Act::Embargo, &who, &facts, vec![order]);
            if w.allies(player).next().is_some() && w.can_target(player, p).is_ok() {
                Self::offer(&mut choice, Act::Mark, &who, &facts, vec![Order::Target { player, who: p }]);
            }
        }
        choice
    }
}
