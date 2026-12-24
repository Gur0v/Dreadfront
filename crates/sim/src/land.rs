//! Who holds which tile, and what lies next to what.

use wide::u32x8;

use crate::{Event, Role, World};

/// The number of tiles that [`owned`] looks at.
const LANES: usize = 16;

/// Which of the tiles from here on are the player's, one bit for each.
#[expect(clippy::inline_always, reason = "each call is a few instructions, in the hottest loop")]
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
    pub(crate) fn tiles_of(&self, player: u32) -> impl Iterator<Item = u32> {
        let (top, bottom) = self.players[player as usize].rows.unwrap_or((1, 0));
        (top * self.width..(bottom + 1) * self.width).filter(move |&t| self.owner(t) == player)
    }

    pub(crate) fn manhattan(&self, a: u32, b: u32) -> u32 {
        let w = self.width;
        (a % w).abs_diff(b % w) + (a / w).abs_diff(b / w)
    }

    /// Squared, in tiles.
    pub fn distance(&self, a: u32, b: u32) -> u32 {
        let w = self.width;
        (a % w).abs_diff(b % w).pow(2) + (a / w).abs_diff(b / w).pow(2)
    }

    /// The tiles up to `radius` from `at`.
    pub(crate) fn around(&self, at: u32, radius: u32) -> impl Iterator<Item = u32> + use<> {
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
    pub(crate) fn border(&self, player: u32) -> impl Iterator<Item = (u32, u32)> {
        self.edge(player)
            .flat_map(|t| self.neighbors(t))
            .map(|n| (n, self.tiles[n as usize]))
            .filter(move |&(_, t)| tile::is_land(t) && tile::owner(t) != player)
            .map(|(n, t)| (n, tile::owner(t)))
    }

    /// The player's tiles with a neighbor that isn't theirs, 16 at a time. The first and last
    /// rows and the end of the one before are left out: maps end in water.
    pub(crate) fn edge(&self, player: u32) -> impl Iterator<Item = u32> {
        let w = self.width as usize;
        let last = self.tiles.len() - w - LANES;
        let p = &self.players[player as usize];
        let (top, bottom) = p.rows.map_or((1, 0), |r| (r.0.max(1) as usize, r.1 as usize));
        (top..=bottom).flat_map(move |y| {
            let (left, right) = p.spans[y];
            // Rows without any land have the first column after the last.
            let end = if left > right { 0 } else { (y * w + right as usize + 1).min(last) };
            (y * w + left as usize..end).step_by(LANES).flat_map(move |at| {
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

    /// Hands a tile to the player with the building on it, or to nobody, which razes it.
    pub(crate) fn take(&mut self, at: u32, player: u32) {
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
        let kind = self.kind_at(at);
        if let Some(kind) = kind {
            if player == tile::NOBODY || self.rules[kind].razed_when_taken {
                new = tile::with_building(new, 0);
                self.buildings.retain(|b| b.at != at);
                self.events.push(Event::BuildingLost { at, by: player, of: loser });
            } else {
                // Whoever captures a building saves it from being torn down.
                self.buildings.iter_mut().filter(|b| b.at == at).for_each(|b| b.gone = None);
                self.events.push(Event::BuildingTaken { at, by: player, of: loser });
            }
        }
        new &= !tile::GUARDED;
        if player != tile::NOBODY && old & tile::NEAR_POST != 0 {
            new |= self.post_flags(at, player) & tile::GUARDED;
        }
        self.tiles[at as usize] = new;
        self.changed.push(at);
        if let Some(guards) = kind.and_then(|k| self.rules[k].guards) {
            self.guard_again(at, guards.radius);
        }
        if player != tile::NOBODY {
            let p = &mut self.players[player as usize];
            p.tiles += 1;
            p.moved = true;
            p.sum = (p.sum.0 + x as u64, p.sum.1 + y as u64);
            let grown = |span: Option<(u32, u32)>, v: u32| span.map_or((v, v), |(a, b)| (a.min(v), b.max(v)));
            p.rows = Some(grown(p.rows, y));
            p.spans.resize(self.height as usize, (u32::MAX >> 1, 0));
            let span = &mut p.spans[y as usize];
            *span = (span.0.min(x), span.1.max(x));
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
    pub(crate) fn fall(&mut self, loser: u32, winner: u32) {
        let p = &mut self.players[loser as usize];
        let gold = std::mem::take(&mut p.gold);
        p.troops = 0;
        let loot = match p.role {
            _ if winner == tile::NOBODY => 0,
            Role::Human if p.attacked => gold / 2,
            Role::Human => 0,
            _ => gold,
        };
        self.players[winner as usize].gain(loot);
        self.boats.retain(|b| b.player != loser);
        self.warships.retain(|s| s.player != loser);
        self.trade.retain(|t| t.player != loser);
        self.trains.retain(|t| t.player != loser);
        self.events.push(Event::Conquered { winner, loser, gold: loot });
    }
}
