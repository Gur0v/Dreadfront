//! The computer players. They see the same world as everyone and only give orders.

use std::collections::BTreeMap;

use crate::{Difficulty, Kind, Order, Role, Ship, TICKS_PER_SECOND, Weapon, World, map};

/// The armies a computer player keeps, as shares of its largest possible one.
struct Nerve {
    /// Attacks others above this,
    trigger: f64,
    /// and keeps this much at home,
    reserve: f64,
    /// or this much while there's free land.
    expansion: f64,
}

impl Nerve {
    fn of(player: u32) -> Self {
        let pick = |salt, least: u32| (least + map::hash(player, salt, 18) % 10) as f64 / 100.0;
        Self { trigger: pick(1, 50), reserve: pick(2, 30), expansion: pick(3, 10) }
    }
}

impl World {
    /// A computer player's orders for this tick.
    pub(crate) fn think(&self, player: u32) -> Vec<Order> {
        let me = &self.players[player as usize];
        if me.role == Role::Human || !me.alive() {
            return Vec::new();
        }
        if me.role == Role::Nation && me.skill > Difficulty::Easy {
            return self.plan(player);
        }
        let second = TICKS_PER_SECOND as f64;
        let (least, spread) = match me.role {
            Role::Tribe => (4.0, 3.9),
            _ => self.difficulty.pick([(6.5, 3.4), (5.5, 1.4), (4.5, 1.4), (3.0, 1.9)]),
        };
        let fixed = map::hash(player, 1, 17);
        let period = (second * (least + spread * (fixed % 100) as f64 / 100.0)) as u32;
        let phase = (self.tick + fixed / 128) % period;
        let mut orders = Vec::new();
        if phase == 0 {
            if me.role == Role::Tribe {
                self.tribe(player, &mut orders);
            } else {
                self.nation(player, &mut orders);
            }
        }
        if me.role == Role::Nation && phase.is_multiple_of(period / 3) {
            orders.extend(self.invest(player));
        }
        orders
    }

    /// Troops above a share of the largest army.
    fn spare(&self, player: u32, keep: f64) -> u64 {
        let kept = self.max_troops(player) as f64 * keep;
        self.players[player as usize].troops.saturating_sub(kept as u64)
    }

    /// Who the player borders and could attack, with the tiles shared. Free land is
    /// [`tile::NOBODY`], fallout is left out.
    fn rivals(&self, player: u32) -> BTreeMap<u32, u32> {
        let mut shared = BTreeMap::new();
        for (at, owner) in self.border(player) {
            let fallout = self.tiles[at as usize] & tile::FALLOUT != 0;
            if !(fallout && owner == tile::NOBODY || self.allied(player, owner)) {
                *shared.entry(owner).or_default() += 1;
            }
        }
        shared
    }

    /// Whoever has the most troops marching on the player.
    fn attacker(&self, player: u32) -> Option<u32> {
        let on_me = self.attacks.iter().filter(|a| a.target == player && a.home.is_none());
        on_me.max_by(|a, b| a.troops.total_cmp(&b.troops)).map(|a| a.player)
    }

    fn tribe(&self, player: u32, orders: &mut Vec<Order>) {
        let (me, nerve) = (&self.players[player as usize], Nerve::of(player));
        for r in self.requests.iter().filter(|r| r.to == player) {
            orders.push(Order::Ally { player, with: r.from });
        }
        for ally in self.allies(player) {
            let theirs = &self.alliance(player, ally).expect("allied").extend;
            if theirs[(ally > player) as usize] {
                orders.push(Order::Ally { player, with: ally });
            }
        }
        if me.can_demolish(self.tick)
            && let Some(b) = self.buildings.iter().find(|b| self.owner(b.at) == player && b.gone.is_none())
        {
            orders.push(Order::Demolish { player, at: b.at });
        }
        let rivals = self.rivals(player);
        let mut strike = |target, keep| {
            let troops = self.spare(player, keep);
            if troops > 0 {
                orders.push(Order::Attack { player, target, troops });
            }
        };
        if let Some(&traitor) = rivals.keys().find(|&&r| r != 0 && self.is_traitor(r))
            && self.roll(player, 1, 3) == 0
        {
            return strike(traitor, nerve.reserve);
        }
        if rivals.contains_key(&tile::NOBODY) {
            return strike(tile::NOBODY, nerve.expansion);
        }
        if (me.troops as f64) < self.max_troops(player) as f64 * nerve.trigger {
            return;
        }
        if let Some(by) = self.attacker(player).filter(|by| rivals.contains_key(by)) {
            return strike(by, nerve.reserve);
        }
        let Some(&target) = rivals.keys().nth(self.roll(player, 2, rivals.len() as u32) as usize) else {
            return;
        };
        if self.role(target) == Role::Tribe || self.roll(player, 3, 2) == 0 {
            strike(target, nerve.reserve);
        }
    }

    fn nation(&self, player: u32, orders: &mut Vec<Order>) {
        self.answer_requests(player, orders);
        let rivals = self.rivals(player);
        for &rival in rivals.keys().filter(|&&r| r != 0 && self.role(r) != Role::Tribe) {
            if self.roll(player, 1000 + rival, 30) == 0
                && self.opinion(player, rival) >= 0.0
                && self.can_ally(player, rival).is_ok()
            {
                orders.push(Order::Ally { player, with: rival });
            }
        }
        if let Some(nuke) = self.aim(player) {
            orders.push(nuke);
        }
        if let Some((target, troops)) = self.pick_fight(player, &rivals) {
            let answering = self.attacker(player) == Some(target);
            if troops > 0 && (answering || !self.spares(player, target)) {
                orders.push(Order::Attack { player, target, troops });
            }
        }
        let landlocked = rivals.is_empty();
        if self.roll(player, 5, if landlocked { 5 } else { 10 }) == 0 {
            orders.extend(self.raid(player, self.players[player as usize].troops));
        }
    }

    pub(crate) fn answer_requests(&self, player: u32, orders: &mut Vec<Order>) {
        let me = &self.players[player as usize];
        let friends = self.allies(player).count() as u32;
        let easy = self.difficulty == Difficulty::Easy;
        for from in self.requests.iter().filter(|r| r.to == player).map(|r| r.from) {
            let them = &self.players[from as usize];
            let roll = self.roll(player, 2000 + from, 100);
            let opinion = self.opinion(player, from);
            let yes = if roll < self.difficulty.pick([10, 5, 2, 0]) {
                roll.is_multiple_of(2)
            } else if self.is_traitor(from) {
                roll >= 90
            } else if !easy && them.troops as f64 > 2.5 * me.troops as f64 {
                true
            } else if opinion < 0.0 {
                false
            } else if opinion >= 50.0 {
                true
            } else if !easy && friends >= 4 + map::hash(player, 4, 18) % 2 {
                false
            } else if self.tick < if easy { 300 } else { 180 } * TICKS_PER_SECOND {
                roll >= if easy { 10 } else { 30 }
            } else if easy {
                them.troops * 100 > me.troops * 65 || them.tiles * 4 > me.tiles * 3
            } else {
                them.troops * 4 > me.troops * 3 || them.tiles * 100 > me.tiles * 85
            };
            orders.push(if yes {
                Order::Ally { player, with: from }
            } else {
                Order::Refuse { player, from }
            });
        }
        for ally in self.allies(player) {
            let asked = self.alliance(player, ally).expect("allied").extend[(ally > player) as usize];
            if asked && self.opinion(player, ally) >= 0.0 {
                orders.push(Order::Ally { player, with: ally });
            }
        }
    }

    fn pick_fight(&self, player: u32, rivals: &BTreeMap<u32, u32>) -> Option<(u32, u64)> {
        let (me, nerve) = (&self.players[player as usize], Nerve::of(player));
        if !me.attacked {
            return rivals.contains_key(&tile::NOBODY).then_some((tile::NOBODY, me.troops / 2));
        }
        if rivals.contains_key(&tile::NOBODY) {
            return Some((tile::NOBODY, self.spare(player, nerve.expansion)));
        }
        let them = |p: u32| &self.players[p as usize];
        let spare = self.spare(player, nerve.reserve);
        let tribes = || rivals.keys().copied().filter(|&r| self.role(r) == Role::Tribe);
        if let Some(rich) = tribes().find(|&t| them(t).levels.iter().any(|&l| l > 0)) {
            return Some((rich, spare));
        }
        let full = me.troops as f64 / self.max_troops(player) as f64;
        if full < nerve.reserve && self.difficulty != Difficulty::Easy {
            let crushed = rivals.keys().copied().find(|&r| them(r).troops * 20 < me.troops)?;
            return Some((crushed, me.troops / 10));
        }
        let attacker = self.attacker(player).filter(|&a| self.role(a) != Role::Tribe);
        if let Some(by) = attacker.filter(|by| rivals.contains_key(by)) {
            return Some((by, spare));
        }
        if full < nerve.trigger && self.roll(player, 6, 10) != 0 {
            return None;
        }
        let density = |t: u32| them(t).troops * 1000 / them(t).tiles.max(1);
        if let Some(thin) = tribes().min_by_key(|&t| (density(t), t))
            && spare >= 2 * them(thin).troops
        {
            return Some((thin, spare.min(4 * them(thin).troops.max(500))));
        }
        let foes = || rivals.keys().copied().filter(|&r| self.role(r) != Role::Tribe);
        let marked = self
            .allies(player)
            .filter_map(|a| self.targets.get(&a))
            .map(|t| t.0)
            .find(|t| rivals.contains_key(t));
        let hated = || foes().find(|&f| self.opinion(player, f) < -50.0 && them(f).troops < 3 * me.troops);
        let traitor = || foes().find(|&f| self.is_traitor(f) && them(f).troops * 5 < me.troops * 6);
        let weakest = || foes().filter(|&f| them(f).troops < me.troops).min_by_key(|&f| (them(f).troops, f));
        let target = marked.or_else(hated).or_else(traitor).or_else(weakest)?;
        Some((target, spare))
    }

    /// Whether a nation lets a human off this time.
    pub(crate) fn spares(&self, player: u32, target: u32) -> bool {
        let human = target != tile::NOBODY && self.role(target) == Role::Human;
        let mercy = self.difficulty.pick([75, 25, 0, 0]);
        human && !self.is_traitor(target) && self.roll(player, 4, 100) < mercy
    }

    /// Sends a boat to a spot nearby, free or tribal land first.
    pub(crate) fn raid(&self, player: u32, home: u64) -> Option<Order> {
        let me = &self.players[player as usize];
        let (x, y) = me.center()?;
        let spots: Vec<u32> = (0..60)
            .filter_map(|i| {
                let near = |salt, middle: u32| {
                    (middle + map::hash(player, self.tick * 64 + i, salt) % 300).checked_sub(150)
                };
                let (x, y) = (near(31, x)?, near(32, y)?);
                (x < self.width && y < self.height).then(|| y * self.width + x)
            })
            .filter(|&t| tile::is_land(self.tiles[t as usize]) && self.owner(t) != player)
            .filter(|&t| !self.allied(player, self.owner(t)))
            .collect();
        let easy = spots.iter().find(|&&t| {
            self.owner(t) == tile::NOBODY && self.tiles[t as usize] & tile::FALLOUT == 0
                || self.owner(t) != tile::NOBODY && self.role(self.owner(t)) == Role::Tribe
        });
        let weaker = |t: &&u32| self.players[self.owner(**t) as usize].troops < home / 5;
        let to = *easy.or_else(|| spots.iter().find(weaker))?;
        Some(Order::Boat { player, to, troops: home / 5 })
    }

    /// What a nation spends its gold on.
    fn invest(&self, player: u32) -> Option<Order> {
        let me = &self.players[player as usize];
        let salt = self.roll(player, 8, 1 << 30);
        let marching: f64 = self.attacks.iter().filter(|a| a.target == player).map(|a| a.troops).sum();
        let easy = self.difficulty == Difficulty::Easy;
        let siege = !easy && marching > 0.35 * me.troops as f64;
        let coast = || self.edge(player).filter(|&t| self.on_coast(t)).collect::<Vec<_>>();
        let levels = |k: Kind| me.levels[k.index()] as f64;
        let cities = levels(Kind::CITY).max(0.0);
        let kind = if siege {
            if salt & 1 == 0 {
                return None;
            }
            Kind::POST
        } else {
            let (first_silo, coastal) = (levels(Kind::SILO) < 1.0, levels(Kind::PORT) > 0.0);
            let wants = [
                (Kind::PORT, 0.75),
                (Kind::FACTORY, if coastal { 0.34 } else { 0.75 }),
                (Kind::SAM, if easy { 0.15 } else { 0.2 }),
                (Kind::SILO, if first_silo { 0.4 } else { 0.2 }),
            ];
            let lacking = |k: Kind, per_city: f64| {
                levels(k) < (cities * per_city).floor().min(if k == Kind::SILO { 3.0 } else { f64::MAX })
            };
            wants
                .into_iter()
                .find(|&(k, n)| {
                    lacking(k, n) && (k != Kind::PORT || self.edge(player).any(|t| self.on_coast(t)))
                })
                .map_or(Kind::CITY, |w| w.0)
        };
        if me.gold < self.price(player, kind) {
            return None;
        }
        let built: u32 = me.levels.iter().sum();
        if built as u64 * 1500 > me.tiles && kind != Kind::POST {
            let same = self.buildings.iter().filter(|b| b.kind == kind && self.owner(b.at) == player);
            if let Some(b) = same.min_by_key(|b| (b.level, b.at)) {
                return Some(Order::Upgrade { player, at: b.at });
            }
        }
        let at = match kind {
            Kind::PORT => {
                let coast = coast();
                *coast.get(salt as usize % coast.len().max(1))?
            }
            Kind::POST => {
                let by = self.attacker(player)?;
                let front: Vec<u32> =
                    self.edge(player).filter(|&t| self.neighbors(t).any(|n| self.owner(n) == by)).collect();
                *front.get(salt as usize % front.len().max(1))?
            }
            _ => self.some_tile(player, salt)?,
        };
        if kind == Kind::PORT
            && levels(Kind::PORT) > 0.0
            && self.warships.iter().all(|s| s.player != player)
            && self.roll(player, 9, 50) == 0
        {
            let sea = self.neighbors(at).find(|&n| self.tiles[n as usize] & tile::OCEAN != 0)?;
            return Some(Order::Warship { player, kind: Ship::WARSHIP, at: sea });
        }
        self.can_build(player, kind, at).is_ok().then_some(Order::Build { player, kind, at })
    }

    /// Fires the best nuke a nation can pay for at whoever it dislikes most.
    pub(crate) fn aim(&self, player: u32) -> Option<Order> {
        let me = &self.players[player as usize];
        if me.finished[Kind::SILO.index()] == 0 || me.gold < self.weapon_price(Weapon::ATOM) {
            return None;
        }
        let fair = |&t: &u32| t != player && self.role(t) != Role::Tribe && !self.allied(player, t);
        let everyone = || (1..self.players.len() as u32).filter(|&p| self.players[p as usize].alive());
        let nuking =
            self.nukes.iter().find(|n| self.owner(n.to) == player && n.player != player).map(|n| n.player);
        let hated = || {
            everyone()
                .filter(fair)
                .filter(|&p| self.opinion(player, p) < -50.0)
                .min_by(|&a, &b| self.opinion(player, a).total_cmp(&self.opinion(player, b)))
        };
        let giant = || everyone().filter(fair).find(|&p| self.players[p as usize].tiles * 2 > self.land);
        let target =
            self.attacker(player).filter(fair).or(nuking.filter(fair)).or_else(hated).or_else(giant)?;
        let weapon = if me.gold >= self.weapon_price(Weapon::MIRV) && self.roll(player, 10, 4) != 0 {
            Weapon::MIRV
        } else if me.gold >= self.weapon_price(Weapon::HYDROGEN) {
            Weapon::HYDROGEN
        } else {
            Weapon::ATOM
        };
        if self.spares(player, target) {
            return None;
        }
        // Buildings first, then anywhere.
        let salt = self.roll(player, 11, 1 << 30);
        let sites: Vec<u32> =
            self.buildings.iter().map(|b| b.at).filter(|&b| self.owner(b) == target).collect();
        let at = sites.get(salt as usize % sites.len().max(1)).copied();
        let at = at.or_else(|| self.some_tile(target, salt))?;
        // Not where the target's SAMs would stop it.
        let covered = self.difficulty != Difficulty::Easy
            && self.buildings.iter().any(|b| {
                b.kind == Kind::SAM && self.owner(b.at) == target && self.distance(b.at, at) <= 50 * 50
            });
        let safe = !covered && self.blast_betrays(player, at, self.rules[weapon].blast).is_empty();
        let mine =
            self.around(at, self.rules[weapon].blast.half).filter(|&t| self.owner(t) == player).count();
        (safe && mine < 200 && self.can_nuke(player, weapon, at).is_ok()).then_some(Order::Nuke {
            player,
            weapon,
            at,
        })
    }

    /// A tile of the player's, from a row picked with `salt`.
    pub(crate) fn some_tile(&self, player: u32, salt: u32) -> Option<u32> {
        let (top, bottom) = self.players[player as usize].rows?;
        let y = top + map::hash(salt, player, 14) % (bottom - top + 1);
        let row = y * self.width..(y + 1) * self.width;
        let mine: Vec<u32> = row.filter(|&t| self.owner(t) == player).collect();
        mine.get(map::hash(salt, player, 15) as usize % mine.len().max(1)).copied()
    }
}
