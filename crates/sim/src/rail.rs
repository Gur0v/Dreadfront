//! Railways between buildings near factories, and the trains on them.

use std::rc::Rc;

use crate::math::sigmoid;
use crate::{TICKS_PER_SECOND, World};

const MIN_RAIL: u32 = 15;
/// Stations this many stops apart don't need another rail.
const CLOSE_STOPS: usize = 4;
/// In tiles for each tick.
const SPEED: usize = 2;
pub const TRAIN_SPEED: f64 = SPEED as f64;
/// The engine and its cars, which slow new trains down when there are many.
const CARS: usize = 7;

pub struct Rail {
    /// The tiles of the two stations.
    pub a: u32,
    pub b: u32,
    /// From `a` to `b`.
    pub track: Rc<[u32]>,
}

pub struct Train {
    pub player: u32,
    /// The whole way.
    pub path: Rc<[u32]>,
    pub step: usize,
    /// Which tiles of it are stops.
    stops: Vec<u32>,
    stopped: u32,
}

impl Train {
    pub fn at(&self) -> u32 {
        self.path[self.step]
    }
}

impl World {
    fn links(&self, at: u32) -> impl Iterator<Item = (u32, &Rail)> {
        self.rails.iter().filter_map(
            move |r| {
                if r.a == at { Some((r.b, r)) } else { (r.b == at).then_some((r.a, r)) }
            },
        )
    }

    /// The stations reachable from `at` within `stops`, each with the one before it.
    fn network(&self, at: u32, stops: usize) -> Vec<(u32, u32)> {
        let mut found = vec![(at, at)];
        let mut ring = 0..1;
        for _ in 0..stops {
            for i in ring.clone() {
                for (next, _) in self.links(found[i].0) {
                    if !found.iter().any(|f| f.0 == next) {
                        found.push((next, found[i].0));
                    }
                }
            }
            if ring.end == found.len() {
                break;
            }
            ring = ring.end..found.len();
        }
        found
    }

    fn is_station(&self, at: u32) -> bool {
        self.kind_at(at).is_some_and(|k| self.rules[k].is_station())
    }

    /// Lays rails to one building near a factory that has none, and drops dead ones.
    fn lay_rails(&mut self) {
        let mut rails = std::mem::take(&mut self.rails);
        rails.retain(|r| self.is_station(r.a) && self.is_station(r.b));
        self.rails = rails;
        // Where they are and how far they reach, squared.
        let factories: Vec<(u32, u32)> = self
            .buildings
            .iter()
            .filter(|b| b.done <= self.tick)
            .filter_map(|b| self.rules[b.kind].sends_trains.map(|r| (b.at, r.radius * r.radius)))
            .collect();
        let stations: Vec<u32> = self
            .buildings
            .iter()
            .filter(|b| self.rules[b.kind].is_station() && b.done <= self.tick)
            .map(|b| b.at)
            .filter(|&b| factories.iter().any(|&(f, reach)| self.distance(f, b) <= reach))
            .collect();
        if stations.is_empty() {
            return;
        }
        // One station a second is enough: tracks take time to find.
        let from = stations[(self.tick / TICKS_PER_SECOND) as usize % stations.len()];
        let covering = factories.iter().filter(|&&(f, reach)| self.distance(f, from) <= reach);
        let reach = covering.map(|f| f.1).max().expect("it's in reach of one");
        // Room for a corner on the way.
        let longest = (2 * reach).isqrt() as usize + 1;
        let mut near: Vec<(u32, u32)> = stations
            .iter()
            .map(|&s| (self.distance(from, s), s))
            .filter(|s| (MIN_RAIL * MIN_RAIL..=reach).contains(&s.0))
            .collect();
        near.sort_unstable();
        for (_, to) in near.into_iter().take(5) {
            if self.network(from, CLOSE_STOPS).iter().any(|s| s.0 == to) {
                continue;
            }
            let mut search = std::mem::take(&mut self.search);
            let detour = self.manhattan(from, to) + 40;
            let land = |n: &u32| {
                tile::is_land(self.tiles[*n as usize])
                    && self.manhattan(from, *n) + self.manhattan(*n, to) <= detour
            };
            let track = search.run(to, |t| self.neighbors(t).filter(land), |t| t == from);
            self.search = search;
            if let Some(track) = track.filter(|t| t.len() < longest) {
                self.rails.push(Rail { a: from, b: to, track: track.into() });
            }
        }
    }

    fn launch_trains(&mut self) {
        let cars = (self.trains.len() * CARS) as f64;
        let ln2 = std::f64::consts::LN_2;
        let calm = (1.0 - sigmoid(ln2 / 100.0 * (cars - 560.0)))
            .max(0.25 * (1.0 - sigmoid(ln2 / 150.0 * (cars - 900.0))));
        for i in 0..self.buildings.len() {
            let b = &self.buildings[i];
            if self.rules[b.kind].sends_trains.is_none() || b.next_train > self.tick {
                continue;
            }
            let (at, owner) = (b.at, self.owner(b.at));
            let levels = self.levels(owner, |b| b.sends_trains.is_some());
            let odds = (levels as f64 + 20.0) * 165.0 / 21.0 / (Self::start_up_bonus(levels) * calm);
            if !(0..b.level).any(|l| self.roll(at, 60 + l, odds as u32) == 0) {
                continue;
            }
            let network = self.network(at, usize::MAX);
            let goals: Vec<u32> = network
                .iter()
                .map(|s| s.0)
                .filter(|&s| s != at && self.kind_at(s).is_some_and(|k| self.rules[k].pays_trains))
                .filter(|&s| self.owner(s) == owner || self.trades(owner, self.owner(s)))
                .collect();
            if goals.is_empty() {
                continue;
            }
            let mut stops = vec![goals[self.roll(at, 70, goals.len() as u32) as usize]];
            while stops[stops.len() - 1] != at {
                let last = stops[stops.len() - 1];
                stops.push(network.iter().find(|s| s.0 == last).expect("in the network").1);
            }
            stops.reverse();
            let mut path = vec![at];
            for leg in stops.windows(2) {
                let (_, rail) = self.links(leg[0]).find(|l| l.0 == leg[1]).expect("linked");
                let track = rail.track.iter().copied();
                if rail.a == leg[0] { path.extend(track.skip(1)) } else { path.extend(track.rev().skip(1)) }
            }
            self.buildings[i].next_train = self.tick + TICKS_PER_SECOND;
            self.trains.push(Train { player: owner, path: path.into(), step: 0, stops, stopped: 0 });
        }
    }

    pub(crate) fn move_trains(&mut self) {
        if self.tick.is_multiple_of(TICKS_PER_SECOND) {
            self.lay_rails();
        }
        self.launch_trains();
        let mut trains = std::mem::take(&mut self.trains);
        trains.retain_mut(|train| {
            for _ in 0..SPEED {
                if train.step + 1 >= train.path.len() {
                    return false;
                }
                train.step += 1;
                let at = train.at();
                if train.stops.contains(&at) && !self.stop(train, at) {
                    return false;
                }
            }
            true
        });
        self.trains = trains;
    }

    /// Pays for a stop; false if the train can't go on.
    fn stop(&mut self, train: &mut Train, at: u32) -> bool {
        let owner = self.owner(at);
        let Some(kind) = self.kind_at(at) else { return false };
        if !self.rules[kind].pays_trains {
            return self.rules[kind].is_station();
        }
        if owner != train.player && !self.trades(owner, train.player) {
            return false;
        }
        let full = match owner {
            _ if owner == train.player => self.rules.gold.train_at_own,
            _ if self.allied(owner, train.player) => self.rules.gold.train_at_ally,
            _ => self.rules.gold.train_at_other,
        };
        train.stopped += 1;
        let gold = full.saturating_sub(5_000 * train.stopped.saturating_sub(10) as u64).max(full.min(5_000));
        self.earn(train.player, at, gold);
        if owner != train.player {
            self.earn(owner, at, gold);
        }
        true
    }
}
