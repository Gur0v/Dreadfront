//! Attacks over land, and what happens to land that gets cut off.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashSet};

use crate::math::{ln, sigmoid};
use crate::{Role, Stat, World, map};
use tile::Terrain;

const RETREAT_TICKS: u32 = 20;
/// Players pushed below this many tiles fall at once.
const COLLAPSE: u64 = 100;
/// Ticks between checks for land that got cut off.
const ANNEX_EVERY: u32 = 20;

pub struct Attack {
    pub player: u32,
    pub target: u32,
    pub troops: f64,
    /// The tick a called-off attack gets home.
    pub home: Option<u32>,
    /// Tiles to take, lowest first: 1024ths of a tick, then the tile.
    front: BinaryHeap<Reverse<(u64, u32)>>,
    /// The tiles in `front`, once each: how wide it is.
    width: HashSet<u32>,
}

impl Attack {
    /// The middle of the front, in tiles.
    pub fn middle(&self, map_width: u32) -> Option<(f32, f32)> {
        let count = self.width.len() as f32;
        let sum = self
            .width
            .iter()
            .fold((0u64, 0u64), |sum, t| (sum.0 + (t % map_width) as u64, sum.1 + (t / map_width) as u64));
        (count > 0.0).then_some((sum.0 as f32 / count + 0.5, sum.1 as f32 / count + 0.5))
    }
}

/// One closed line of border tiles, and what lies across it.
struct Ring {
    sample: u32,
    /// Left, top, right, bottom.
    bounds: [u32; 4],
    outside: [u32; 4],
    /// Border tiles shared with each player.
    owners: BTreeMap<u32, u32>,
    /// Touches water, the end of the map, or free land without fallout.
    open: bool,
    ocean: bool,
    free: bool,
}

fn grow(b: &mut [u32; 4], x: u32, y: u32) {
    *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
}

/// How much a player's size changes their fights: 1 for small ones, down to `1 - depth`.
fn size_factor(tiles: u64, depth: f64) -> f64 {
    1.0 - depth * sigmoid(2.5 * ln(tiles.max(1) as f64 / 300_000.0))
}

impl World {
    /// Why the player can't attack `target` over land, if they can't.
    pub fn can_attack(&self, player: u32, target: u32) -> Result<(), &'static str> {
        let count = self.players.len() as u32;
        if player == tile::NOBODY || player >= count || target >= count || target == player {
            return Err("Not possible");
        }
        if self.allied(player, target) {
            return Err("You can't attack an ally");
        }
        let role = |p: u32| self.players[p as usize].role;
        if self.immune()
            && target != tile::NOBODY
            && role(player) != Role::Tribe
            && role(target) != Role::Tribe
        {
            return Err("Too early to attack them");
        }
        Ok(())
    }

    /// Whether an attack on the owner of `at` can start over land and lead there: the two
    /// share a border, or free land joins the tile to the player's.
    pub fn in_reach(&self, player: u32, at: u32) -> bool {
        let target = self.owner(at);
        if target != tile::NOBODY {
            return self.touches(player, target);
        }
        let mut seen = vec![false; self.tiles.len()];
        seen[at as usize] = true;
        let mut open = vec![at];
        while let Some(t) = open.pop() {
            for n in self.neighbors(t) {
                if self.owner(n) == player {
                    return true;
                }
                if !seen[n as usize] && self.free(n) && self.manhattan(n, at) <= 200 {
                    seen[n as usize] = true;
                    open.push(n);
                }
            }
        }
        false
    }

    pub(crate) fn attack(&mut self, player: u32, target: u32, troops: u64) {
        if self.can_attack(player, target).is_err() {
            return;
        }
        let front: Vec<u32> = self.border(player).filter(|b| b.1 == target).map(|b| b.0).collect();
        let p = &mut self.players[player as usize];
        let troops = troops.min(p.troops);
        if front.is_empty() || troops == 0 {
            return;
        }
        p.troops -= troops;
        p.attacked = true;
        self.push_into(player, target, troops as f64, front);
    }

    /// Starts an attack at the `front` tiles with the troops of any other on the same target.
    pub(crate) fn push_into(&mut self, player: u32, target: u32, mut troops: f64, mut front: Vec<u32>) {
        // Armies that meet cancel out.
        if let Some(i) = self.attacks.iter().position(|a| a.player == target && a.target == player) {
            let theirs = self.attacks[i].troops;
            if theirs > troops {
                self.attacks[i].troops -= troops;
                return;
            }
            troops -= theirs;
            self.attacks.remove(i);
        }
        let same = |a: &Attack| a.player == player && a.target == target && a.home.is_none();
        self.attacks.retain(|a| {
            if same(a) {
                troops += a.troops;
                // Fronts started from boats may be away from the main border.
                front.extend(a.front.iter().map(|t| t.0.1));
            }
            !same(a)
        });
        let width: HashSet<u32> = front.into_iter().collect();
        let front = width.iter().map(|&t| Reverse((self.falls_at(t, player), t))).collect();
        self.attacks.push(Attack { player, target, troops, home: None, front, width });
        self.sour(target, player, troops);
    }

    pub(crate) fn retreat(&mut self, player: u32, target: u32) {
        let home = self.tick + RETREAT_TICKS;
        for a in self.attacks.iter_mut().filter(|a| a.player == player && a.target == target) {
            a.home.get_or_insert(home);
        }
    }

    /// When a tile's turn comes: pockets first, high ground last, with scatter so fronts look
    /// ragged.
    fn falls_at(&self, at: u32, player: u32) -> u64 {
        let held = self.neighbors(at).filter(|&n| self.owner(n) == player).count() as u64;
        // In quarters.
        let ground = match tile::terrain(self.tiles[at as usize]) {
            Terrain::Highland => 3,
            Terrain::Mountain => 4,
            _ => 2u64,
        };
        let scatter = 10 + map::hash(at, self.tick, 0) as u64 % 7;
        self.tick as u64 * 1024 + scatter * (4 + ground).saturating_sub(2 * held) * 256
    }

    pub(crate) fn move_attacks(&mut self) {
        let mut attacks = std::mem::take(&mut self.attacks);
        attacks.retain_mut(|a| self.advance(a));
        self.attacks = attacks;
    }

    /// Moves an attack forward one tick; false once it's over.
    fn advance(&mut self, a: &mut Attack) -> bool {
        if !self.players[a.player as usize].alive() {
            return false;
        }
        if let Some(home) = a.home {
            if self.tick >= home {
                let kept =
                    if a.target == tile::NOBODY { 1.0 } else { 1.0 - self.rules.troops.lost_in_retreat };
                self.players[a.player as usize].troops += (a.troops * kept) as u64;
            }
            return self.tick < home;
        }
        if self.allied(a.player, a.target) {
            self.players[a.player as usize].troops += a.troops as u64;
            return false;
        }
        let width = (a.width.len() as u32 + map::hash(a.player, self.tick, a.target) % 5).max(1) as f64;
        let fight = self.fight(a.player, a.target);
        let mut left = 1.0;
        while left > 0.0 {
            if a.troops < 1.0 {
                return false;
            }
            let Some(Reverse((_, at))) = a.front.pop() else {
                self.players[a.player as usize].troops += a.troops as u64;
                return false;
            };
            a.width.remove(&at);
            // The front moved on since this tile was queued.
            if self.owner(at) != a.target || !self.neighbors(at).any(|n| self.owner(n) == a.player) {
                continue;
            }
            let (lost, killed, time) = self.cost(at, a, &fight);
            left -= time / width;
            a.troops -= lost;
            let defender = &mut self.players[a.target as usize];
            defender.troops -= (killed as u64).min(defender.troops);
            self.take(at, a.player);
            for n in self.neighbors(at) {
                let t = self.tiles[n as usize];
                if tile::is_land(t) && tile::owner(t) == a.target {
                    a.front.push(Reverse((self.falls_at(n, a.player), n)));
                    a.width.insert(n);
                }
            }
            if a.target != tile::NOBODY && self.players[a.target as usize].tiles < COLLAPSE {
                self.collapse(a.target, a.player);
            }
        }
        true
    }

    /// What about a fight is the same for every tile this tick: multipliers for the attacker's
    /// losses, for the losses by the defender's density, and for the time.
    pub(crate) fn fight(&self, player: u32, target: u32) -> (f64, f64, f64) {
        let (p, t) = (&self.players[player as usize], &self.players[target as usize]);
        let easy = if t.role == Role::Tribe && p.role != Role::Tribe { 0.7 } else { 1.0 };
        let (hurt, haste) = if self.is_traitor(target) { (0.5, 0.8) } else { (1.0, 1.0) };
        let theirs = size_factor(t.tiles, 0.3);
        // Free land has no boosts.
        let dear = self.boosted(target, Stat::Defense) / self.boosted(player, Stat::Attack);
        (
            easy * hurt * 0.463 * size_factor(p.tiles, 0.7) * theirs * dear,
            easy * hurt * 0.0039 * dear,
            haste / 8.55 * size_factor(p.tiles, 0.73) * theirs / self.boosted(player, Stat::Speed),
        )
    }

    /// The troops a tile costs both sides, and its share of a tick on a front one tile wide.
    fn cost(&self, at: u32, a: &Attack, fight: &(f64, f64, f64)) -> (f64, f64, f64) {
        let t = self.tiles[at as usize];
        let ground = match tile::terrain(t) {
            Terrain::Highland => self.rules.terrain.highland,
            Terrain::Mountain => self.rules.terrain.mountain,
            _ => self.rules.terrain.plains,
        };
        let (mut blood, mut time) = (ground.losses, ground.time);
        if t & tile::FALLOUT != 0 {
            let thick = 5.0 - 2.0 * self.fallout as f64 / self.land as f64;
            (blood, time) = (blood * thick, time * thick);
        }
        if a.target == tile::NOBODY {
            let tribe = self.players[a.player as usize].role == Role::Tribe;
            let lost = blood / if tribe { 10.0 } else { 5.0 } / self.boosted(a.player, Stat::Attack);
            let time = (2000.0 * time / a.troops).clamp(5.0, 100.0) / 2.0;
            return (lost, 0.0, time / self.boosted(a.player, Stat::Speed));
        }
        if let Some((losses, slower)) = self.guard(at, a.target) {
            (blood, time) = (blood * losses, time * slower);
        }
        let d = &self.players[a.target as usize];
        let density = d.troops as f64 / d.tiles as f64;
        let ratio = d.troops as f64 / a.troops;
        let lost = blood * ratio.clamp(0.6, 2.0) * (fight.0 + fight.1 * density);
        let time = time * ratio.clamp(0.82, 7.5) * (ratio / 20.0).clamp(1.0, 50.0) * fight.2;
        (lost, density, time)
    }

    /// The last land of a beaten player goes to the winner, or to whoever is next to it.
    fn collapse(&mut self, loser: u32, winner: u32) {
        let mut left: Vec<u32> = self.tiles_of(loser).collect();
        for anyone in [false, true] {
            loop {
                let before = left.len();
                left.retain(|&t| {
                    let heir = self.neighbors(t).map(|n| self.owner(n)).find(|&o| {
                        o == winner || anyone && o != tile::NOBODY && o != loser && !self.allied(o, loser)
                    });
                    if let Some(heir) = heir {
                        self.take(t, heir);
                    }
                    heir.is_none()
                });
                if left.len() == before {
                    break;
                }
            }
        }
    }

    /// Hands over land that enemies have closed in, player by player.
    // shortcut: like OpenFront, skips players whose own land is unchanged, even if those around
    // them changed. Check them all if closed-in players linger.
    pub(crate) fn annex_enclosed(&mut self) {
        for player in 1..self.players.len() as u32 {
            let p = &self.players[player as usize];
            let turn = (self.tick + player).is_multiple_of(ANNEX_EVERY) || p.tiles < COLLAPSE;
            if p.alive() && p.moved && turn {
                self.players[player as usize].moved = false;
                self.annex(player);
            }
        }
    }

    fn annex(&mut self, player: u32) {
        let rings = self.rings(player);
        let closed = |r: &Ring| {
            let (b, o) = (r.bounds, r.outside);
            !r.owners.is_empty() && o[0] < b[0] && o[1] < b[1] && o[2] > b[2] && o[3] > b[3]
        };
        // Whoever could take the main body is alone around it; smaller pieces fall to any mix.
        let hostile = |r: &Ring| r.owners.keys().any(|&o| !self.allied(o, player));
        let alone = |r: &Ring| r.owners.len() == 1 && !r.ocean && !r.free;
        let suspects: Vec<&Ring> =
            rings.iter().filter(|r| closed(r) && hostile(r) && (!r.open || alone(r))).collect();
        if suspects.is_empty() {
            return;
        }
        let mut search = std::mem::take(&mut self.search);
        let pieces: Vec<Vec<u32>> = suspects
            .iter()
            .map(|r| {
                let mine = |n: &u32| self.owner(*n) == player;
                search.flood(r.sample, |t| self.neighbors(t).filter(mine)).to_vec()
            })
            .collect();
        self.search = search;
        let total = self.players[player as usize].tiles as usize;
        // The largest piece holds over half the land, or is the largest of all of them.
        let largest = |piece: &Vec<u32>| {
            piece.len() * 2 > total || {
                let listed: usize = pieces.iter().map(Vec::len).sum();
                listed >= total && pieces.iter().all(|p| p.len() <= piece.len())
            }
        };
        let doomed: Vec<(u32, usize)> = suspects
            .iter()
            .zip(&pieces)
            .enumerate()
            .filter(|(_, (r, piece))| if largest(piece) { alone(r) } else { !r.open })
            .filter_map(|(i, (r, _))| Some((self.captor(player, r)?, i)))
            .collect();
        for (captor, i) in doomed {
            for &t in &pieces[i] {
                if self.owner(t) == player {
                    self.take(t, captor);
                }
            }
        }
    }

    /// Who gets a closed-in piece: the neighbor attacking hardest, or with the most border.
    fn captor(&self, victim: u32, ring: &Ring) -> Option<u32> {
        let force = |o: u32| {
            let against = self.attacks.iter().filter(|a| a.player == o && a.target == victim);
            against.map(|a| a.troops as u64).sum::<u64>()
        };
        let hostile = ring.owners.iter().filter(|(o, _)| !self.allied(**o, victim));
        hostile.max_by_key(|(o, shared)| (force(**o), **shared, Reverse(**o))).map(|(o, _)| *o)
    }

    /// The player's border tiles, grouped into the lines they form.
    fn rings(&mut self, player: u32) -> Vec<Ring> {
        let edge: Vec<u32> = self.edge(player).collect();
        let mut search = std::mem::take(&mut self.search);
        let on_edge = search.mark(&edge);
        let (w, h) = (self.width, self.height);
        let mut rings = Vec::new();
        for &start in &edge {
            if !search.unmark(start, on_edge) {
                continue;
            }
            let mut ring = Ring {
                sample: start,
                bounds: [u32::MAX, u32::MAX, 0, 0],
                outside: [u32::MAX, u32::MAX, 0, 0],
                owners: BTreeMap::new(),
                open: false,
                ocean: false,
                free: false,
            };
            let mut line = vec![start];
            while let Some(at) = line.pop() {
                let (x, y) = (at % w, at / w);
                grow(&mut ring.bounds, x, y);
                if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                    (ring.open, ring.free) = (true, true);
                    continue;
                }
                for n in self.neighbors(at) {
                    let t = self.tiles[n as usize];
                    let owner = tile::owner(t);
                    if owner == player {
                        continue;
                    }
                    if owner != tile::NOBODY {
                        *ring.owners.entry(owner).or_default() += 1;
                        grow(&mut ring.outside, n % w, n / w);
                    } else if !tile::is_land(t) {
                        ring.open = true;
                        ring.ocean |= t & tile::OCEAN != 0;
                    } else if t & tile::FALLOUT != 0 {
                        ring.free = true;
                        grow(&mut ring.outside, n % w, n / w);
                    } else {
                        (ring.open, ring.free) = (true, true);
                    }
                }
                for n in [at - w - 1, at - w, at - w + 1, at - 1, at + 1, at + w - 1, at + w, at + w + 1] {
                    if search.unmark(n, on_edge) {
                        line.push(n);
                    }
                }
            }
            rings.push(ring);
        }
        self.search = search;
        rings
    }
}
