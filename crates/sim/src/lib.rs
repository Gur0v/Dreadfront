//! The rules of Dreadfront. Every machine in a match runs this on the same orders and must
//! end up with the same world, so: integers only, no clocks, no randomness from outside.
#![feature(portable_simd)]
#![deny(clippy::float_arithmetic)]

mod map;

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::simd::prelude::*;

const SPAWN_RADIUS: i32 = 5;
const SPAWN_TROOPS: u64 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Start on the free land around `at`.
    Spawn { player: u32, at: u32 },
    /// Send `percent` of the army into land owned by `target`, or free land for [`tile::NOBODY`].
    Attack { player: u32, target: u32, percent: u32 },
}

#[derive(Clone, Debug, Default)]
pub struct Player {
    pub troops: u64,
    pub tiles: u64,
    /// The map rows the player has ever held land in.
    rows: Option<(u32, u32)>,
}

impl Player {
    pub fn max_troops(&self) -> u64 {
        1_000 + self.tiles * 20
    }

    pub fn alive(&self) -> bool {
        self.tiles > 0
    }
}

struct Attack {
    player: u32,
    target: u32,
    troops: u64,
    /// Tiles to take, by the tick they fall on.
    front: BinaryHeap<Reverse<(u32, u32)>>,
}

pub struct World {
    pub width: u32,
    pub height: u32,
    /// Packed as in the `tile` crate.
    pub tiles: Vec<u32>,
    /// Indexed by player id; the first is [`tile::NOBODY`] and stays empty.
    pub players: Vec<Player>,
    /// Tiles that changed since the renderer last cleared this.
    pub changed: Vec<u32>,
    attacks: Vec<Attack>,
    tick: u32,
}

impl World {
    pub fn new(width: u32, height: u32, players: u32, seed: u32) -> Self {
        assert!(players < 0xffff, "a tile holds a 16-bit owner");
        Self {
            width,
            height,
            tiles: map::generate(width, height, seed),
            players: vec![Player::default(); players as usize + 1],
            changed: Vec::new(),
            attacks: Vec::new(),
            tick: 0,
        }
    }

    /// Applies the orders, then advances the world one tick. Invalid orders are ignored:
    /// they come from other machines.
    pub fn step(&mut self, orders: &[Order]) {
        self.tick += 1;
        for &order in orders {
            match order {
                Order::Spawn { player, at } => self.spawn(player, at),
                Order::Attack { player, target, percent } => self.attack(player, target, percent),
            }
        }
        for p in self.players.iter_mut().filter(|p| p.alive()) {
            // Fastest at half full, and nothing at all once full.
            let max = p.max_troops();
            p.troops = (p.troops + p.troops * max.saturating_sub(p.troops) / max / 40 + 1).min(max);
        }
        let mut attacks = std::mem::take(&mut self.attacks);
        attacks.retain_mut(|a| self.advance(a));
        self.attacks = attacks;
    }

    /// Orders for the computer players, to be passed to the next [`World::step`].
    pub fn bot_orders(&self, bots: std::ops::RangeInclusive<u32>) -> Vec<Order> {
        bots.filter_map(|player| {
            let me = self.players.get(player as usize)?;
            if !me.alive() {
                let at = map::hash(player, self.tick, 7) % self.tiles.len() as u32;
                return (self.tick < 100).then_some(Order::Spawn { player, at });
            }
            // Take turns, and only attack with an army worth sending.
            if !(self.tick + player * 7).is_multiple_of(30) || me.troops * 2 < me.max_troops() {
                return None;
            }
            let target = self
                .border(player)
                .map(|(_, target)| target)
                .min_by_key(|&t| (self.players[t as usize].troops, t))?;
            let weaker = self.players[target as usize].troops < me.troops;
            weaker.then_some(Order::Attack { player, target, percent: 35 })
        })
        .collect()
    }

    /// Fingerprint of the world, to check that machines agree.
    pub fn checksum(&self) -> u64 {
        let players = self.players.iter().flat_map(|p| [p.troops, p.tiles]);
        let attacks = self.attacks.iter().flat_map(|a| [a.player as u64, a.target as u64, a.troops]);
        self.tiles
            .iter()
            .map(|&t| t as u64)
            .chain(players)
            .chain(attacks)
            .fold(0xcbf2_9ce4_8422_2325, |h, v| (h ^ v).wrapping_mul(0x0100_0000_01b3))
    }

    fn neighbors(&self, at: u32) -> impl Iterator<Item = u32> + use<> {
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
    /// rows are left out: maps end in water.
    fn edge(&self, player: u32) -> impl Iterator<Item = u32> {
        const LANES: usize = 16;
        let w = self.width as usize;
        let last = self.tiles.len() - w;
        let range = match self.players[player as usize].rows {
            Some((top, bottom)) => (top as usize * w).max(w)..((bottom as usize + 1) * w).min(last),
            None => 0..0,
        };
        let end = range.end;
        range.step_by(LANES).flat_map(move |at| {
            let mine = |from: usize| {
                let tiles = Simd::<u32, LANES>::load_or_default(&self.tiles[from..]);
                (tiles & Simd::splat(0xffff)).simd_eq(Simd::splat(player))
            };
            let here = mine(at);
            let mut edge = 0;
            if here.any() {
                let inside = mine(at - 1) & mine(at + 1) & mine(at - w) & mine(at + w);
                edge = (here & !inside).to_bitmask();
            }
            std::iter::from_fn(move || {
                let lane = (edge != 0).then(|| edge.trailing_zeros())?;
                edge &= edge - 1;
                Some(at as u32 + lane)
            })
            .filter(move |&t| (t as usize) < end)
        })
    }

    fn spawn(&mut self, player: u32, at: u32) {
        let free = |t: u32| tile::is_land(t) && tile::owner(t) == tile::NOBODY;
        let valid = player != tile::NOBODY
            && self.players.get(player as usize).is_some_and(|p| !p.alive() && p.troops == 0)
            && self.tiles.get(at as usize).is_some_and(|&t| free(t));
        if !valid {
            return;
        }
        let (cx, cy) = ((at % self.width) as i32, (at / self.width) as i32);
        for y in (cy - SPAWN_RADIUS).max(0)..=(cy + SPAWN_RADIUS).min(self.height as i32 - 1) {
            for x in (cx - SPAWN_RADIUS).max(0)..=(cx + SPAWN_RADIUS).min(self.width as i32 - 1) {
                let t = y as u32 * self.width + x as u32;
                let near = (x - cx).pow(2) + (y - cy).pow(2) <= SPAWN_RADIUS.pow(2);
                if near && free(self.tiles[t as usize]) {
                    self.take(t, player);
                }
            }
        }
        self.players[player as usize].troops = SPAWN_TROOPS;
    }

    fn attack(&mut self, player: u32, target: u32, percent: u32) {
        let count = self.players.len() as u32;
        if player == tile::NOBODY || player >= count || target >= count || target == player {
            return;
        }
        let troops = self.players[player as usize].troops * percent.min(100) as u64 / 100;
        if troops == 0 {
            return;
        }
        if let Some(a) = self.attacks.iter_mut().find(|a| a.player == player && a.target == target) {
            a.troops += troops;
        } else {
            let front: BinaryHeap<_> = self
                .border(player)
                .filter(|&(_, owner)| owner == target)
                .map(|(t, _)| Reverse((self.falls_at(t), t)))
                .collect();
            if front.is_empty() {
                return;
            }
            self.attacks.push(Attack { player, target, troops, front });
        }
        self.players[player as usize].troops -= troops;
    }

    /// The tick a tile reached now falls on: high ground takes longer, with some scatter so
    /// fronts look ragged.
    fn falls_at(&self, at: u32) -> u32 {
        let climb = (tile::height(self.tiles[at as usize]) - tile::SEA) / 24;
        self.tick + 1 + climb + map::hash(at, self.tick, 0) % 3
    }

    /// Moves an attack forward one tick; false once it's over.
    fn advance(&mut self, a: &mut Attack) -> bool {
        if !self.players[a.player as usize].alive() {
            return false;
        }
        while let Some(&Reverse((due, at))) = a.front.peek() {
            if due > self.tick {
                return true;
            }
            a.front.pop();
            // The front moved on since this tile was queued.
            let cut_off = !self.neighbors(at).any(|n| tile::owner(self.tiles[n as usize]) == a.player);
            if tile::owner(self.tiles[at as usize]) != a.target || cut_off {
                continue;
            }
            // Each tile is held by an even share of the defender's army.
            let defender = &mut self.players[a.target as usize];
            let garrison = defender.troops / defender.tiles.max(1);
            let cost = 2 + (tile::height(self.tiles[at as usize]) - tile::SEA) as u64 / 16 + garrison;
            if a.troops < cost {
                return false;
            }
            a.troops -= cost;
            defender.troops -= garrison;
            self.take(at, a.player);
            for n in self.neighbors(at) {
                let t = self.tiles[n as usize];
                if tile::is_land(t) && tile::owner(t) == a.target {
                    a.front.push(Reverse((self.falls_at(n), n)));
                }
            }
        }
        // Nothing left to take: the survivors go home.
        self.players[a.player as usize].troops += a.troops;
        false
    }

    fn take(&mut self, at: u32, player: u32) {
        let t = &mut self.tiles[at as usize];
        let old = tile::owner(*t);
        *t = tile::with_owner(*t, player);
        if old != tile::NOBODY {
            self.players[old as usize].tiles -= 1;
        }
        let y = at / self.width;
        let p = &mut self.players[player as usize];
        p.tiles += 1;
        p.rows = p.rows.map_or(Some((y, y)), |(top, bottom)| Some((top.min(y), bottom.max(y))));
        self.changed.push(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(seed: u32, ticks: u32) -> World {
        let mut w = World::new(256, 256, 8, seed);
        for _ in 0..ticks {
            let orders = w.bot_orders(1..=8);
            w.step(&orders);
        }
        w
    }

    #[test]
    fn same_orders_same_world() {
        assert_eq!(play(1, 1500).checksum(), play(1, 1500).checksum());
        assert_ne!(play(1, 1500).checksum(), play(2, 1500).checksum());
    }

    #[test]
    fn tile_counts_match_the_map() {
        let w = play(3, 1500);
        assert!(w.players.iter().map(|p| p.tiles).sum::<u64>() > 5_000, "bots barely expanded");
        for (id, p) in w.players.iter().enumerate().skip(1) {
            let owned = w.tiles.iter().filter(|&&t| tile::owner(t) == id as u32).count();
            assert_eq!(p.tiles, owned as u64, "player {id}");
        }
        assert!(w.tiles.iter().all(|&t| tile::is_land(t) || tile::owner(t) == tile::NOBODY));
    }

    #[test]
    fn edge_finds_every_border_tile() {
        let w = play(3, 1500);
        for player in 1..=8 {
            let slow: Vec<u32> = (0..w.tiles.len() as u32)
                .filter(|&t| tile::owner(w.tiles[t as usize]) == player)
                .filter(|&t| w.neighbors(t).any(|n| tile::owner(w.tiles[n as usize]) != player))
                .collect();
            assert!(w.edge(player).eq(slow), "player {player}");
        }
    }

    #[test]
    fn players_conquer_each_other() {
        let w = play(3, 6000);
        let spawned = w.players.iter().filter(|p| p.troops > 0 || p.alive()).count();
        let alive = w.players.iter().filter(|p| p.alive()).count();
        assert!(alive >= 1 && (alive < 8 || spawned < 8), "{alive} of 8 still standing");
    }

    #[test]
    fn bad_orders_change_nothing() {
        let mut w = play(1, 200);
        let mut same = play(1, 200);
        w.step(&[
            Order::Spawn { player: 0, at: 0 },
            Order::Spawn { player: 99, at: 0 },
            Order::Spawn { player: 1, at: u32::MAX },
            Order::Attack { player: 99, target: 0, percent: 50 },
            Order::Attack { player: 1, target: 99, percent: 50 },
            Order::Attack { player: 1, target: 1, percent: 50 },
            Order::Attack { player: 0, target: 1, percent: 50 },
        ]);
        same.step(&[]);
        assert_eq!(w.checksum(), same.checksum());
    }
}
