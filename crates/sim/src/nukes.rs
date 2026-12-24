//! Nukes, and the SAMs that shoot them down.

use std::collections::BTreeMap;

use crate::formula::Var;
use crate::math::exp;
use crate::rules::Split;
use crate::{BuildingRules, Event, Weapon, World, map};

const INTERCEPTOR_SPEED: f64 = 12.0;
/// Nukes can only be shot down this close to where they start or land.
const EXPOSED: u32 = 150;
/// Every SAM looks at every nuke. Without mods, gold runs out long before.
const MAX_NUKES: usize = 10_000;

pub struct Nuke {
    pub player: u32,
    pub weapon: Weapon,
    pub from: u32,
    pub to: u32,
    pub launched: u32,
    /// Where it is after each tick.
    pub path: Vec<(f32, f32)>,
    /// The tick an interceptor hits it.
    pub doomed: Option<u32>,
    /// Whose interceptor that is.
    pub shot_by: u32,
    /// One of those a larger one split into.
    pub part: bool,
}

impl Nuke {
    pub fn lands(&self) -> u32 {
        self.launched + self.path.len() as u32
    }
}

pub struct Interceptor {
    pub from: u32,
    pub to: (f32, f32),
    pub launched: u32,
    pub lands: u32,
}

/// A curve that bows up the map, like something thrown, in steps of `speed` tiles.
pub fn arc(from: (f64, f64), to: (f64, f64), speed: f64) -> Vec<(f32, f32)> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let distance = (dx * dx + dy * dy).sqrt();
    let bow = (distance / 3.0).max(50.0);
    let (a, b) = ((from.0 + dx / 4.0, from.1 + dy / 4.0 - bow), (to.0 - dx / 4.0, to.1 - dy / 4.0 - bow));
    let at = |t: f64| {
        let u = 1.0 - t;
        let mix = |p: f64, q: f64, r: f64, s: f64| {
            u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s
        };
        (mix(from.0, a.0, b.0, to.0), mix(from.1, a.1, b.1, to.1))
    };
    const FINE: u32 = 256;
    let (mut path, mut last, mut left) = (Vec::new(), from, speed);
    for i in 1..=FINE {
        let next = at(i as f64 / FINE as f64);
        let (sx, sy) = (next.0 - last.0, next.1 - last.1);
        left -= (sx * sx + sy * sy).sqrt();
        last = next;
        while left <= 0.0 {
            path.push((next.0 as f32, next.1 as f32));
            left += speed;
        }
    }
    path.push((to.0 as f32, to.1 as f32));
    path
}

impl World {
    pub fn weapon_price(&self, weapon: Weapon) -> u64 {
        self.rules[weapon].price.whole(&[(Var::Launched, self.launched[weapon.index()] as f64)])
    }

    fn middle_of(&self, at: u32) -> (f64, f64) {
        ((at % self.width) as f64 + 0.5, (at / self.width) as f64 + 0.5)
    }

    /// The way a nuke that doesn't split takes.
    pub(crate) fn flight(&self, weapon: Weapon, from: u32, to: u32) -> Vec<(f32, f32)> {
        arc(self.middle_of(from), self.middle_of(to), self.rules[weapon].speed)
    }

    /// How many of a SAM's tubes will be loaded in time to hit a nuke launched at a tick.
    pub(crate) fn shots(
        &self,
        sam: &crate::Building,
        (from, to): (u32, u32),
        path: &[(f32, f32)],
        launched: u32,
    ) -> usize {
        let far = |p: (f32, f32), at: u32| {
            let (x, y) = self.middle_of(at);
            let (dx, dy) = (p.0 as f64 - x, p.1 as f64 - y);
            (dx * dx + dy * dy).sqrt()
        };
        let range = self.rules[sam.kind].range(sam.level) as f64;
        // The last point is the blast itself: too late.
        let last = path
            .iter()
            .enumerate()
            .take(path.len().saturating_sub(1))
            .rev()
            .find(|&(_, &p)| far(p, from).min(far(p, to)) <= EXPOSED as f64 && far(p, sam.at) <= range);
        let Some((step, &p)) = last else { return 0 };
        let latest = (launched + step as u32 + 1) as f64 - far(p, sam.at) / INTERCEPTOR_SPEED;
        sam.tubes.iter().filter(|&&t| t as f64 <= latest).count()
    }

    /// The tile of the silo that would fire, or why none can.
    pub fn can_nuke(&self, player: u32, weapon: Weapon, at: u32) -> Result<u32, &'static str> {
        let sold = self.rules.nukes.get(weapon.index()).is_some_and(|n| n.sold);
        if !sold || !self.is_player(player) || at as usize >= self.tiles.len() {
            return Err("Not possible");
        }
        if !self.has(player, |b| b.launches) {
            return Err("Needs a missile silo");
        }
        if self.immune() {
            return Err("Too early for nukes");
        }
        let target = self.owner(at);
        if self.rules[weapon].split.is_some() && (target == tile::NOBODY || target == player) {
            return Err("Needs someone's land");
        }
        if self.players[player as usize].gold < self.weapon_price(weapon) {
            return Err("Not enough gold");
        }
        if self.nukes.len() >= MAX_NUKES {
            return Err("Too many nukes in the air");
        }
        self.buildings
            .iter()
            .filter(|b| self.rules[b.kind].launches && b.done <= self.tick && self.owner(b.at) == player)
            .filter(|b| b.tubes.iter().any(|&t| t <= self.tick))
            .map(|b| b.at)
            .min_by_key(|&b| (self.distance(b, at), b))
            .ok_or("Missile silos are reloading")
    }

    pub(crate) fn launch(&mut self, player: u32, weapon: Weapon, to: u32) {
        let Ok(from) = self.can_nuke(player, weapon, to) else { return };
        self.players[player as usize].gold -= self.weapon_price(weapon);
        self.launched[weapon.index()] += 1;
        let silo = self.buildings.iter_mut().find(|b| b.at == from).expect("just found");
        let ready = self.tick + self.rules[silo.kind].reload_ticks();
        *silo.tubes.iter_mut().min().expect("silos have tubes") = ready;
        let splits = self.rules[weapon].split.is_some();
        let hurt = if splits {
            Vec::from_iter(self.allied(player, self.owner(to)).then(|| self.owner(to)))
        } else {
            self.blast_betrays(player, to, self.rules[weapon].blast)
        };
        hurt.into_iter().for_each(|ally| self.betray(player, ally));
        let (start, end) = (self.middle_of(from), self.middle_of(to));
        let path = if splits {
            // To the point where it splits, over the target, in about 1.4 seconds.
            let distance = (self.distance(from, to) as f64).sqrt();
            let above = (end.0, (end.1 - 60.0).max(0.0));
            arc(start, above, (distance / 14.0).clamp(10.0, 60.0))
        } else {
            self.flight(weapon, from, to)
        };
        self.nukes.push(Nuke {
            player,
            weapon,
            from,
            to,
            launched: self.tick,
            path,
            doomed: None,
            shot_by: tile::NOBODY,
            part: false,
        });
        self.events.push(Event::Launched { by: player, weapon, at: to });
    }

    pub(crate) fn move_nukes(&mut self) {
        self.intercept();
        let mut nukes = std::mem::take(&mut self.nukes);
        let mut landed = Vec::new();
        nukes.retain(|n| {
            if n.doomed.is_some_and(|hit| hit <= self.tick) {
                let at = n.path[(self.tick - n.launched) as usize - 1];
                let at = at.1.max(0.0) as u32 * self.width + (at.0.max(0.0) as u32).min(self.width - 1);
                let at = at.min(self.tiles.len() as u32 - 1);
                self.events.push(Event::Intercepted { at, by: n.shot_by, of: n.player });
                return false;
            }
            if n.lands() <= self.tick {
                landed.push((n.player, n.weapon, n.to));
            }
            n.lands() > self.tick
        });
        self.nukes = nukes;
        self.interceptors.retain(|i| self.tick < i.lands);
        for (player, weapon, to) in landed {
            match self.rules[weapon].split {
                Some(split) => self.split(player, to, split),
                None => self.detonate(player, weapon, to),
            }
        }
    }

    /// Sends the parts of a nuke down on whoever owns the target.
    pub(crate) fn split(&mut self, player: u32, to: u32, split: Split) {
        let victim = self.owner(to);
        if victim == tile::NOBODY || victim == player {
            return;
        }
        let land: Vec<u32> =
            self.tiles_of(victim).filter(|&t| self.distance(t, to) <= split.spread.pow(2)).collect();
        let mut spots = vec![to];
        for i in 0..4 * split.count as u32 {
            let spot = land[map::hash(i, to, self.tick) as usize % land.len()];
            if spots.len() < split.count && spots.iter().all(|&s| self.manhattan(s, spot) >= split.gap) {
                spots.push(spot);
            }
        }
        let (x, y) = self.middle_of(to);
        let room = MAX_NUKES.saturating_sub(self.nukes.len());
        for (i, &spot) in spots.iter().enumerate().take(room) {
            let speed = 22.0 + map::hash(i as u32, to, 5) as f64 % 5.0;
            let mut path = arc((x, (y - 60.0).max(0.0)), self.middle_of(spot), speed);
            // Staggered by up to 1.4 seconds.
            let wait = map::hash(i as u32, to, 6) as usize % 15;
            path.splice(0..0, std::iter::repeat_n(path[0], wait));
            self.nukes.push(Nuke {
                player,
                weapon: split.into,
                from: to,
                to: spot,
                launched: self.tick,
                path,
                doomed: None,
                shot_by: tile::NOBODY,
                part: true,
            });
        }
    }

    /// Fires SAMs at every nuke they can still reach, those that draw fire first.
    fn intercept(&mut self) {
        let intercepts = |b: &BuildingRules| b.intercepts.is_some();
        if self.nukes.is_empty() || !self.buildings.iter().any(|b| intercepts(&self.rules[b.kind])) {
            return;
        }
        let mut order: Vec<usize> = (0..self.nukes.len())
            .filter(|&i| self.nukes[i].doomed.is_none() && self.rules[self.nukes[i].weapon].split.is_none())
            .collect();
        order.sort_by_key(|&i| (!self.rules[self.nukes[i].weapon].draws_fire, i));
        for i in order {
            let n = &self.nukes[i];
            let near = |p: (f32, f32), (x, y): (f64, f64)| {
                let (dx, dy) = (p.0 as f64 - x, p.1 as f64 - y);
                (dx * dx + dy * dy).sqrt()
            };
            let (from, to) = (self.middle_of(n.from), self.middle_of(n.to));
            // Where it can be hit. The last point is the blast itself: too late.
            let ahead: Vec<(u32, (f32, f32))> = ((self.tick - n.launched) as usize..n.path.len() - 1)
                .map(|step| (n.launched + step as u32 + 1, n.path[step]))
                .filter(|&(_, p)| near(p, from).min(near(p, to)) <= EXPOSED as f64)
                .collect();
            if ahead.is_empty() {
                continue;
            }
            let shot = self
                .buildings
                .iter()
                .enumerate()
                .filter(|(_, b)| intercepts(&self.rules[b.kind]) && b.done <= self.tick)
                .filter(|(_, b)| b.tubes.iter().any(|&t| t <= self.tick))
                .filter(|(_, b)| self.owner(b.at) != n.player && !self.allied(self.owner(b.at), n.player))
                .filter_map(|(s, b)| {
                    let (sam, range) = (self.middle_of(b.at), self.rules[b.kind].range(b.level) as f64);
                    // Too far from both ends of the way, and a bit more for rounding.
                    let close = |end| near((sam.0 as f32, sam.1 as f32), end) <= range + EXPOSED as f64 + 1.0;
                    if !close(from) && !close(to) {
                        return None;
                    }
                    ahead.iter().find_map(|&(hit, p)| {
                        let far = near(p, sam);
                        let reached = far / INTERCEPTOR_SPEED <= (hit - self.tick) as f64;
                        (far <= range && reached).then_some((hit, s, p))
                    })
                })
                .min_by_key(|s| (s.0, s.1));
            if let Some((hit, sam, to)) = shot {
                self.nukes[i].doomed = Some(hit);
                self.nukes[i].shot_by = self.owner(self.buildings[sam].at);
                let reload = self.tick + self.rules[self.buildings[sam].kind].reload_ticks();
                *self.buildings[sam].tubes.iter_mut().min().expect("SAMs have tubes") = reload;
                let from = self.buildings[sam].at;
                self.interceptors.push(Interceptor { from, to, launched: self.tick, lands: hit });
            }
        }
    }

    pub(crate) fn detonate(&mut self, by: u32, weapon: Weapon, at: u32) {
        let (of, before) = (self.owner(at), self.events.len());
        let rules = &self.rules[weapon];
        let (inner, outer) = (rules.blast.all, rules.blast.half);
        let (kills_share, kills_most) = (rules.kills_share, rules.kills_most);
        let mut search = std::mem::take(&mut self.search);
        // Ragged at the rim: half of the ring, where it hangs together with the rest.
        let hit = |n: &u32| {
            let far = self.distance(at, *n);
            far <= inner * inner || far <= outer * outer && map::hash(*n, self.tick, 3) & 0x10 != 0
        };
        let burnt = search.flood(at, |t| self.neighbors(t).filter(hit)).to_vec();
        self.search = search;

        // The share of each player's troops that survives.
        let mut alive = BTreeMap::<u32, f64>::new();
        for t in burnt {
            if !tile::is_land(self.tiles[t as usize]) {
                continue;
            }
            let owner = self.owner(t);
            if owner != tile::NOBODY {
                if kills_most > 0.0 {
                    let max = self.max_troops(owner) as f64;
                    let p = &mut self.players[owner as usize];
                    let over = ((p.troops as f64 - 0.03 * max) / max).max(0.0);
                    p.troops -= ((kills_most * (1.0 - exp(-2.0 * over))) as u64).min(p.troops);
                }
                if kills_share > 0.0 {
                    let p = &self.players[owner as usize];
                    *alive.entry(owner).or_insert(1.0) *= (1.0 - kills_share / p.tiles as f64).max(0.0);
                }
                self.take(t, tile::NOBODY);
            }
            if self.tiles[t as usize] & tile::FALLOUT == 0 {
                self.tiles[t as usize] |= tile::FALLOUT;
                self.fallout += 1;
                self.changed.push(t);
            }
        }
        for (player, share) in alive {
            let p = &mut self.players[player as usize];
            p.troops = (p.troops as f64 * share) as u64;
            self.attacks.iter_mut().filter(|a| a.player == player).for_each(|a| a.troops *= share);
            let boats = self.boats.iter_mut().filter(|b| b.player == player);
            boats.for_each(|b| b.troops = (b.troops as f64 * share) as u64);
        }

        let (w, reach) = (self.width, outer * outer);
        let far = |t: u32| (t % w).abs_diff(at % w).pow(2) + (t / w).abs_diff(at / w).pow(2) > reach;
        for (at, of) in self
            .boats
            .iter()
            .map(|b| (b.at(), b.player))
            .chain(self.warships.iter().map(|s| (s.at, s.player)))
        {
            if !far(at) {
                self.events.push(Event::ShipLost { at, by, of });
            }
        }
        self.boats.retain(|b| far(b.at()));
        self.trade.retain(|t| far(t.at()));
        self.warships.retain(|s| far(s.at));
        self.trains.retain(|t| far(t.at()));
        let mut posts = Vec::new();
        let (rules, tiles, changed, events) =
            (&self.rules, &mut self.tiles, &mut self.changed, &mut self.events);
        self.buildings.retain(|b| {
            if !far(b.at) {
                events.push(Event::BuildingLost { at: b.at, by, of: tile::owner(tiles[b.at as usize]) });
                tiles[b.at as usize] = tile::with_building(tiles[b.at as usize], 0);
                changed.push(b.at);
                posts.extend(rules[b.kind].guards.map(|g| (b.at, g.radius)));
            }
            far(b.at)
        });
        posts.into_iter().for_each(|(at, radius)| self.guard_again(at, radius));
        // Those whose land burned went to nobody.
        for event in &mut self.events[before..] {
            if let Event::BuildingLost { by: razed, .. } = event {
                *razed = by;
            }
        }
        self.events.push(Event::Blast { by, of, weapon, at });
    }
}
