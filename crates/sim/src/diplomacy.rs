//! Alliances, betrayal, gifts, embargoes, and what players think of others.

use crate::{Blast, Event, Role, TICKS_PER_SECOND, World};

pub const ALLIANCE_TICKS: u32 = 300 * TICKS_PER_SECOND;
/// How long before its end an alliance can be extended.
pub const RENEW_TICKS: u32 = 30 * TICKS_PER_SECOND;
const REQUEST_TICKS: u32 = 20 * TICKS_PER_SECOND;
const ASK_AGAIN: u32 = 30 * TICKS_PER_SECOND;
const TRAITOR_TICKS: u32 = 30 * TICKS_PER_SECOND;
const EMBARGO_TICKS: u32 = 300 * TICKS_PER_SECOND;

pub struct Alliance {
    pub ends: u32,
    /// Whether the lower and the higher id want it extended.
    pub extend: [bool; 2],
}

pub struct Request {
    pub from: u32,
    pub to: u32,
    pub expires: u32,
}

fn pair(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

impl World {
    pub fn allied(&self, a: u32, b: u32) -> bool {
        self.alliances.contains_key(&pair(a, b))
    }

    pub fn alliance(&self, a: u32, b: u32) -> Option<&Alliance> {
        self.alliances.get(&pair(a, b))
    }

    pub fn is_traitor(&self, player: u32) -> bool {
        self.tick < self.players[player as usize].traitor_until
    }

    pub fn allies(&self, player: u32) -> impl Iterator<Item = u32> {
        self.alliances
            .keys()
            .filter(move |p| p.0 == player || p.1 == player)
            .map(move |p| if p.0 == player { p.1 } else { p.0 })
    }

    /// Whether ships and trains may go between the two.
    pub fn trades(&self, a: u32, b: u32) -> bool {
        !self.embargoes.contains_key(&(a, b)) && !self.embargoes.contains_key(&(b, a))
    }

    pub(crate) fn expire(&mut self) {
        let (tick, players) = (self.tick, &self.players);
        let alive = |p: u32| players[p as usize].alive();
        self.requests.retain(|r| tick < r.expires && alive(r.from) && alive(r.to));
        self.embargoes.retain(|p, until| tick < *until && alive(p.0) && alive(p.1));
        self.targets.retain(|p, t| tick < t.1 && alive(*p) && alive(t.0));
        let events = &mut self.events;
        self.alliances.retain(|&(a, b), alliance| {
            if tick >= alliance.ends && alive(a) && alive(b) {
                events.push(Event::Expired { a, b });
            }
            tick < alliance.ends && alive(a) && alive(b)
        });
    }

    /// Why the player can't ask `with` for an alliance, if they can't.
    pub fn can_ally(&self, player: u32, with: u32) -> Result<(), &'static str> {
        if !self.is_player(player) || !self.is_player(with) || player == with {
            return Err("Not possible");
        }
        if let Some(alliance) = self.alliance(player, with) {
            let side = (player > with) as usize;
            return if alliance.extend[side] {
                Err("You already asked to extend")
            } else if alliance.ends > self.tick + RENEW_TICKS {
                Err("Too early to extend your alliance")
            } else {
                Ok(())
            };
        }
        let asked = self.asked.get(&(player, with));
        let waiting = asked.is_some_and(|&t| self.tick < t + ASK_AGAIN);
        let offered = self.requests.iter().any(|r| r.from == with && r.to == player);
        if waiting && !offered { Err("You asked them just now") } else { Ok(()) }
    }

    pub(crate) fn ally(&mut self, player: u32, with: u32) {
        if self.can_ally(player, with).is_err() {
            return;
        }
        if let Some(alliance) = self.alliances.get_mut(&pair(player, with)) {
            alliance.extend[(player > with) as usize] = true;
            if alliance.extend == [true; 2] {
                *alliance = Alliance { ends: self.tick + ALLIANCE_TICKS, extend: [false; 2] };
            }
            return;
        }
        if self.requests.iter().any(|r| r.from == with && r.to == player) {
            self.unite(player, with);
        } else {
            self.asked.insert((player, with), self.tick);
            self.requests.push(Request { from: player, to: with, expires: self.tick + REQUEST_TICKS });
            self.events.push(Event::Asked { from: player, to: with });
        }
    }

    pub(crate) fn unite(&mut self, player: u32, with: u32) {
        self.requests.retain(|r| pair(r.from, r.to) != pair(player, with));
        let alliance = Alliance { ends: self.tick + ALLIANCE_TICKS, extend: [false; 2] };
        self.alliances.insert(pair(player, with), alliance);
        self.embargoes.remove(&(player, with));
        self.embargoes.remove(&(with, player));
        // Nukes already on their way between the two are called off.
        let tiles = &self.tiles;
        self.nukes.retain(|n| pair(n.player, tile::owner(tiles[n.to as usize])) != pair(player, with));
        self.think_of(player, with, 100.0);
        self.think_of(with, player, 100.0);
        self.events.push(Event::Allied { a: player, b: with });
    }

    /// Ends an alliance as if its time were up.
    pub(crate) fn part(&mut self, a: u32, b: u32) {
        if self.alliances.remove(&pair(a, b)).is_some() {
            self.events.push(Event::Expired { a, b });
        }
    }

    pub(crate) fn refuse(&mut self, player: u32, from: u32) {
        let before = self.requests.len();
        self.requests.retain(|r| r.from != from || r.to != player);
        if self.requests.len() < before {
            self.events.push(Event::Refused { by: player, from });
        }
    }

    pub(crate) fn betray(&mut self, player: u32, ally: u32) {
        if self.alliances.remove(&pair(player, ally)).is_none() {
            return;
        }
        if !self.is_traitor(ally) {
            self.players[player as usize].traitor_until = self.tick + TRAITOR_TICKS;
        }
        self.think_of(ally, player, -100.0);
        let mut near: Vec<u32> = self.border(player).map(|b| b.1).collect();
        near.sort_unstable();
        near.dedup();
        for other in near.into_iter().filter(|&o| o != ally && o != tile::NOBODY) {
            self.think_of(other, player, -40.0);
        }
        self.events.push(Event::Betrayed { by: player, ally });
    }

    /// Why the player can't send `to` troops or gold, if they can't.
    pub fn can_give(&self, player: u32, to: u32) -> Result<(), &'static str> {
        if !self.is_player(player) || !self.is_player(to) || !self.allied(player, to) {
            return Err("You can only send gifts to allies");
        }
        let ready = self.tick >= self.players[player as usize].next_gift;
        if ready { Ok(()) } else { Err("You sent a gift just now") }
    }

    pub(crate) fn give(&mut self, player: u32, to: u32, troops: u64, gold: u64) {
        if self.can_give(player, to).is_err() {
            return;
        }
        let max = self.max_troops(to);
        let room = max.saturating_sub(self.players[to as usize].troops);
        let p = &mut self.players[player as usize];
        let (troops, gold) = (troops.min(p.troops).min(room), gold.min(p.gold));
        if troops == 0 && gold == 0 {
            return;
        }
        (p.troops, p.gold) = (p.troops - troops, p.gold - gold);
        p.next_gift = self.tick + 10 * TICKS_PER_SECOND;
        let other = &mut self.players[to as usize];
        other.troops += troops;
        other.gain(gold);
        let thanks = 500.0 * troops as f64 / max as f64 + gold as f64 / 1000.0;
        self.think_of(to, player, thanks.min(50.0));
        self.events.push(Event::Gift { from: player, to, troops, gold });
    }

    pub(crate) fn embargo(&mut self, player: u32, on: u32, stop: bool) {
        if !self.is_player(player) || !self.is_player(on) || player == on {
            return;
        }
        if stop {
            self.embargoes.insert((player, on), u32::MAX);
            self.think_of(on, player, -20.0);
        } else {
            self.embargoes.remove(&(player, on));
        }
    }

    /// Whether the player themself keeps ships and trains from going to `on`.
    pub fn has_embargo(&self, player: u32, on: u32) -> bool {
        self.embargoes.contains_key(&(player, on))
    }

    /// Why the player can't ask their allies for help against `who`, if they can't.
    pub fn can_target(&self, player: u32, who: u32) -> Result<(), &'static str> {
        if !self.is_player(player) || !self.is_player(who) || player == who || self.allied(player, who) {
            return Err("Not possible");
        }
        let ready = self.tick >= self.players[player as usize].next_target;
        if ready { Ok(()) } else { Err("You marked a target just now") }
    }

    pub(crate) fn target(&mut self, player: u32, who: u32) {
        if self.can_target(player, who).is_err() {
            return;
        }
        self.players[player as usize].next_target = self.tick + 15 * TICKS_PER_SECOND;
        self.targets.insert(player, (who, self.tick + 10 * TICKS_PER_SECOND));
        self.think_of(who, player, -40.0);
        self.events.push(Event::Targeted { by: player, who });
    }

    /// The victim of an attack holds it against the attacker.
    pub(crate) fn sour(&mut self, victim: u32, attacker: u32, troops: f64) {
        if victim == tile::NOBODY {
            return;
        }
        self.events.push(Event::Attacked { by: attacker, target: victim, troops: troops as u64 });
        if self.players[victim as usize].role == Role::Tribe {
            return;
        }
        if self.players[attacker as usize].role != Role::Tribe {
            let until = self.tick + EMBARGO_TICKS;
            self.embargoes.entry((victim, attacker)).and_modify(|t| *t = until.max(*t)).or_insert(until);
        }
        self.think_of(victim, attacker, self.difficulty.pick([-60.0, -70.0, -80.0, -100.0]));
    }

    /// What a player thinks of someone after all they did, from -100 to 100. Feelings fade, and
    /// tribes have none.
    pub fn opinion(&self, of: u32, about: u32) -> f64 {
        let Some(&(value, since)) = self.players[of as usize].opinions.get(&about) else { return 0.0 };
        let faded = (self.tick - since) as f64 * 0.05;
        if value > 0.0 { (value - faded).max(0.0) } else { (value + faded).min(0.0) }
    }

    fn think_of(&mut self, player: u32, about: u32, change: f64) {
        if self.role(player) != Role::Tribe {
            let opinion = (self.opinion(player, about) + change).clamp(-100.0, 100.0);
            self.players[player as usize].opinions.insert(about, (opinion, self.tick));
        }
    }

    /// The allies that a blast around `at` hurts enough to end the alliance: those who lose a
    /// building, or more land than the nuke's limit.
    pub fn blast_betrays(&self, player: u32, at: u32, blast: Blast) -> Vec<u32> {
        // In half tiles: the outer ring only burns half.
        let mut harm = std::collections::BTreeMap::<u32, u32>::new();
        for t in self.around(at, blast.half) {
            let tile = self.tiles[t as usize];
            if self.allied(player, tile::owner(tile)) {
                let inner = self.distance(t, at) <= blast.all * blast.all;
                *harm.entry(tile::owner(tile)).or_default() += if inner { 2 } else { 1 };
                if tile::building(tile) != 0 {
                    harm.insert(tile::owner(tile), u32::MAX / 2);
                }
            }
        }
        harm.into_iter().filter(|h| h.1 > 2 * blast.betrayal).map(|h| h.0).collect()
    }
}
