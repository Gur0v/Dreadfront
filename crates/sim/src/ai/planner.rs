//! How nations above Easy think: they weigh what each move gains against what it costs, and the
//! harder they are, the more kinds of moves they see. They get no secrets, only orders.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::formula::Var;
use crate::math::{exp, pow};
use crate::{Difficulty, Kind, Order, Role, Ship, TradeShip, Warship, Weapon, World, map};

/// Troops a tile of plains costs, before the odds.
const PLAINS: f64 = 80.0;
/// Free land costs a fifth.
const FREE: f64 = 16.0;

/// The land a player shares a border with.
#[derive(Default)]
struct Front {
    tiles: f64,
    /// Troops its tiles cost on average, before the odds.
    blood: f64,
}

/// What a player sees before deciding. Borders are long, so they're looked at only once.
pub(crate) struct Scene {
    /// The player's own tiles along every border and coast.
    edge: Vec<u32>,
    pub(crate) coastal: bool,
    /// Everyone across the borders the player may attack. Fallout nobody owns is left out.
    fronts: BTreeMap<u32, Front>,
    /// The nations and humans among all neighbors, allies included.
    near: BTreeSet<u32>,
    /// What each player's buildings are worth.
    estates: Vec<f64>,
}

/// What a war would bring.
struct War {
    target: u32,
    /// Troops to win it all, and to win tiles at a good price.
    need: f64,
    /// Everything it brings, in troops the player could then have.
    gain: f64,
    /// Already on the way.
    sent: f64,
    /// Troops for the war.
    army: f64,
}

/// What a level of a building is worth, in troops its owner can have.
fn value(kind: Kind) -> f64 {
    match kind {
        Kind::CITY => 250_000.0,
        Kind::POST => 10_000.0,
        _ => 150_000.0,
    }
}

/// How a planner judges. Shares are of its largest possible army unless they say otherwise.
struct Wits {
    /// Ticks between decisions.
    pace: u32,
    /// Stays home when marching on free land,
    settling: f64,
    /// when meeting an attacker,
    defending: f64,
    /// and when attacking.
    attacking: f64,
    /// How much more than an attacker's army it sends to meet it.
    answer: f64,
    /// The share of the army that opens the match.
    opening: f64,
    /// The lead in troops it wants over a nation, and over any victim when its own army is full.
    lead: f64,
    full_lead: f64,
    /// Calls off attacks on armies this many times larger.
    hopeless: f64,
    /// Ports and factories for each city.
    trade: f64,
    /// Cities before the first silo.
    silo: f64,
    /// Ticks between boats to free and tribal land, roughly.
    raids: u32,
}

/// The settings that won the most matches against others in `examples/arena.rs`.
const GENIUS: Wits = Wits {
    pace: 5,
    settling: 0.2,
    defending: 0.2,
    attacking: 0.3,
    answer: 1.2,
    opening: 0.4,
    lead: 1.1,
    full_lead: 0.7,
    hopeless: 2.5,
    trade: 0.5,
    silo: 7.0,
    raids: 100,
};
const HARD: Wits = Wits {
    pace: 25,
    settling: 0.12,
    defending: 0.1,
    attacking: 0.3,
    answer: 1.0,
    opening: 0.5,
    lead: 1.3,
    full_lead: 0.7,
    hopeless: f64::INFINITY,
    trade: 1.0,
    silo: 4.0,
    raids: 250,
};
const MEDIUM: Wits = Wits { pace: 45, ..HARD };

fn wits(skill: Difficulty) -> &'static Wits {
    skill.pick([&MEDIUM, &MEDIUM, &HARD, &GENIUS])
}

fn room(tiles: f64) -> f64 {
    2000.0 * pow(tiles, 0.6)
}

impl World {
    pub(crate) fn plan(&self, player: u32) -> Vec<Order> {
        let me = &self.players[player as usize];
        if !(self.tick + map::hash(player, 1, 17) / 128).is_multiple_of(wits(me.skill).pace) {
            return Vec::new();
        }
        let mut orders = Vec::new();
        let scene = self.scene(player);
        if me.skill >= Difficulty::Hard {
            self.court(player, &scene, &mut orders);
        } else {
            self.greet(player, &scene, &mut orders);
        }
        let home = self.wage(player, &scene, &mut orders);
        self.expand(player, &scene, home, &mut orders);
        orders
    }

    pub(crate) fn scene(&self, player: u32) -> Scene {
        let edge: Vec<u32> = self.edge(player).collect();
        let mut fronts = BTreeMap::<u32, Front>::new();
        for n in edge.iter().flat_map(|&t| self.neighbors(t)) {
            let t = self.tiles[n as usize];
            let owner = tile::owner(t);
            let burnt = owner == tile::NOBODY && t & tile::FALLOUT != 0;
            if !tile::is_land(t) || owner == player || burnt {
                continue;
            }
            let ground = match tile::terrain(t) {
                tile::Terrain::Highland => 100.0,
                tile::Terrain::Mountain => 120.0,
                _ => PLAINS,
            };
            let front = fronts.entry(owner).or_default();
            front.tiles += 1.0;
            front.blood += ground * if t & tile::GUARDED != 0 { 5.0 } else { 1.0 };
        }
        let near =
            fronts.keys().copied().filter(|&p| p != tile::NOBODY && self.role(p) != Role::Tribe).collect();
        fronts.retain(|&who, front| {
            front.blood /= front.tiles;
            self.can_attack(player, who).is_ok()
        });
        let mut estates = vec![0.0; self.players.len()];
        for b in &self.buildings {
            estates[self.owner(b.at) as usize] += value(b.kind) * b.level as f64;
        }
        Scene { coastal: edge.iter().any(|&t| self.on_coast(t)), edge, fronts, near, estates }
    }

    /// Troops marching from one player on another.
    fn marching(&self, from: u32, on: u32) -> f64 {
        let on = self.attacks.iter().filter(|a| a.player == from && a.target == on && a.home.is_none());
        on.map(|a| a.troops).sum()
    }

    /// What an army would win from `target`.
    fn weigh(&self, player: u32, target: u32, front: &Front, spare: f64, estates: &[f64]) -> War {
        let (me, them) = (&self.players[player as usize], &self.players[target as usize]);
        let (tiles, troops) = (them.tiles as f64, them.troops as f64);
        let sent = self.marching(player, target);
        let army = sent + spare;
        let fight = self.fight(player, target);
        let price = front.blood * (fight.0 + fight.1 * troops / tiles);
        let odds = (troops / army.max(1.0)).clamp(0.6, 2.0);
        let share = (army / (price * odds * tiles)).min(1.0);
        let mine = me.tiles as f64;
        let mut gain = room(mine + tiles * share) - room(mine) + estates[target as usize] * share;
        if share >= 1.0 {
            // What the gold buys in cities, worth 250K troops each. The first ones are cheap.
            let price =
                if me.skill == Difficulty::Impossible { self.price(player, Kind::CITY) } else { 1_000_000 };
            gain += them.gold as f64 * 250_000.0 / price as f64;
        }
        let need = (price * 0.6 * tiles).max(troops / 0.6);
        War { target, need, gain, sent, army }
    }

    /// Sends armies over land. Returns the troops that are still free to go.
    pub(crate) fn wage(&self, player: u32, scene: &Scene, orders: &mut Vec<Order>) -> f64 {
        let fronts = &scene.fronts;
        let me = &self.players[player as usize];
        let wits = wits(me.skill);
        let max = self.max_troops(player) as f64;
        let mut home = me.troops as f64;
        for a in self.attacks.iter().filter(|a| a.player == player && a.home.is_none()) {
            let them = self.players[a.target as usize].troops as f64;
            if a.target != tile::NOBODY && them > wits.hopeless * a.troops && a.troops > 0.02 * max {
                orders.push(Order::Retreat { player, target: a.target });
            }
        }
        let mut attack = |target, troops: f64, home: &mut f64| {
            if troops >= 100.0 {
                *home -= troops;
                orders.push(Order::Attack { player, target, troops: troops as u64 });
            }
        };
        // Meet whoever marches on the player: armies cancel out, and land stays whole.
        let mut besieged = false;
        for a in self.attacks.iter().filter(|a| a.target == player && a.home.is_none()) {
            if self.role(a.player) == Role::Tribe || !fronts.contains_key(&a.player) {
                continue;
            }
            besieged |= a.troops > 0.2 * home;
            let spare = home - wits.defending * max;
            if spare > a.troops {
                attack(a.player, spare.min(wits.answer * a.troops), &mut home);
            }
        }
        if let Some(free) = fronts.get(&tile::NOBODY) {
            let left = home - wits.settling * max;
            let useful = free.tiles * FREE * 60.0 - self.marching(player, tile::NOBODY);
            let troops = if me.attacked { left.min(useful) } else { home * wits.opening };
            attack(tile::NOBODY, troops, &mut home);
        }
        if besieged {
            return 0.0;
        }
        // Enough stays home that no neighbor sees an easy win.
        let threat = fronts.keys().map(|&f| (f, self.players[f as usize].troops as f64));
        let threat = |target: u32| {
            let others = threat.clone().filter(|t| t.0 != target && t.0 != tile::NOBODY);
            others.filter(|t| self.role(t.0) != Role::Tribe).map(|t| t.1).fold(0.0, f64::max)
        };
        let wars = fronts.iter().filter(|f| *f.0 != tile::NOBODY).filter_map(|(&target, front)| {
            let kept = (wits.attacking * max).max(0.3 * threat(target));
            let spare = (home - kept).max(0.0);
            let mut war = self.weigh(player, target, front, spare, &scene.estates);
            let them = &self.players[target as usize];
            let tribe = them.role == Role::Tribe;
            let good = war.army >= if tribe { 1.0 } else { wits.lead } * them.troops as f64;
            let bursting = home > 0.8 * max && war.army > wits.full_lead * them.troops as f64;
            war.gain *= self.grudge(player, target);
            (spare > 0.0 && (good || bursting)).then_some(war)
        });
        let rate = |w: &War| w.gain / w.army.min(1.2 * w.need);
        let Some(war) = wars.max_by(|a, b| rate(a).total_cmp(&rate(b))) else { return home };
        let enough = 1.2 * war.need - war.sent;
        let least = 0.02 * max;
        if enough > least && war.army - war.sent > least {
            attack(war.target, enough.min(war.army - war.sent), &mut home);
        }
        home
    }

    /// The player who's about to win, if anyone is that far.
    fn giant(&self) -> Option<u32> {
        let largest = (1..self.players.len() as u32).max_by_key(|&p| self.players[p as usize].tiles)?;
        (self.players[largest as usize].tiles as f64 > 0.3 * self.land as f64).then_some(largest)
    }

    /// How much more a player's land is worth than another's, for reasons of state.
    fn grudge(&self, player: u32, target: u32) -> f64 {
        let mut grudge = 1.0;
        if self.allies(player).any(|a| self.targets.get(&a).is_some_and(|t| t.0 == target)) {
            grudge *= 1.3;
        }
        if self.players[player as usize].skill < Difficulty::Impossible {
            return grudge;
        }
        // Whoever fights elsewhere can't fight back.
        let busy = |a: &&crate::Attack| a.target == target && a.player != player && a.home.is_none();
        let busy: f64 = self.attacks.iter().filter(busy).map(|a| a.troops).sum();
        grudge * (1.0 + 0.5 * (busy / self.players[target as usize].troops.max(1) as f64).min(1.0))
    }

    /// Answers requests by the same rules as simple nations.
    fn greet(&self, player: u32, scene: &Scene, orders: &mut Vec<Order>) {
        self.answer_requests(player, orders);
        for &rival in &scene.near {
            if self.roll(player, 1000 + rival, 30) == 0
                && self.opinion(player, rival) >= 0.0
                && self.can_ally(player, rival).is_ok()
            {
                orders.push(Order::Ally { player, with: rival });
            }
        }
    }

    /// Makes friends of the strong and prey of the weak, friends included.
    pub(crate) fn court(&self, player: u32, scene: &Scene, orders: &mut Vec<Order>) {
        let me = &self.players[player as usize];
        let mine = me.troops as f64;
        let giant = self.giant();
        let strength = |p: u32| self.players[p as usize].troops as f64;
        // Who's left to take land from. With nobody, both sides would only sit there.
        // Whoever was asked may still agree.
        let asked = |p: u32| self.requests.iter().any(|r| r.from == player && r.to == p);
        let mut prey: BTreeSet<u32> = scene.fronts.keys().copied().filter(|&p| !asked(p)).collect();
        let useful = |p: u32, prey: &BTreeSet<u32>| {
            let strong =
                strength(p) > me.skill.pick([0.7, 0.7, 0.7, 0.4]) * mine && prey.iter().any(|&o| o != p);
            giant != Some(p) && !self.is_traitor(p) && (strong || !scene.near.contains(&p))
        };
        for from in self.requests.iter().filter(|r| r.to == player).map(|r| r.from) {
            if useful(from, &prey) {
                prey.remove(&from);
                orders.push(Order::Ally { player, with: from });
            } else {
                orders.push(Order::Refuse { player, from });
            }
        }
        let mut near: Vec<u32> = scene.near.iter().copied().collect();
        near.sort_by_key(|&p| Reverse(self.players[p as usize].troops));
        // Friends over the sea only get an answer.
        let far = self.allies(player).filter(|p| !scene.near.contains(p));
        near.extend(
            far.filter(|&p| self.alliance(player, p).is_some_and(|a| a.extend[(p > player) as usize])),
        );
        for p in near {
            if useful(p, &prey) && self.can_ally(player, p).is_ok() {
                prey.remove(&p);
                orders.push(Order::Ally { player, with: p });
            }
        }
        // Land can only come from someone, and nobody expects a friend.
        let max = self.max_troops(player) as f64;
        let spare = mine - 0.3 * max;
        let calm =
            !self.attacks.iter().any(|a| {
                a.player == player && a.target != tile::NOBODY && self.role(a.target) != Role::Tribe
            }) && !self.attacks.iter().any(|a| a.target == player);
        if me.skill < Difficulty::Impossible || !calm || self.is_traitor(player) || spare <= 0.0 {
            return;
        }
        let safe = |victim: u32| scene.near.iter().all(|&p| p == victim || strength(p) < 1.2 * mine);
        let victims = scene.near.iter().copied().filter(|&p| self.allied(player, p));
        // An army that's full anyway needs less of a lead.
        let lead = if scene.fronts.is_empty() && mine > 0.8 * max { 1.7 } else { 5.0 };
        let victims = victims.filter(|&p| spare > lead * strength(p) && safe(p));
        let gain = |p: u32| scene.estates[p as usize] + room(self.players[p as usize].tiles as f64);
        if let Some(ally) = victims.max_by(|&a, &b| gain(a).total_cmp(&gain(b))) {
            orders.push(Order::Betray { player, ally });
        }
    }

    /// The best of a few places for a building.
    fn site(&self, player: u32, scene: &Scene, kind: Kind) -> Option<u32> {
        let salt = self.roll(player, 8, 1 << 30);
        // Up to 48 tiles across the borders with other nations and humans.
        let across = scene.edge.iter().flat_map(|&t| self.neighbors(t));
        let danger: Vec<u32> = across.filter(|&n| scene.near.contains(&self.owner(n))).collect();
        let danger: Vec<u32> = danger.iter().copied().step_by(danger.len() / 48 + 1).collect();
        // Up to 1, some way from the borders.
        let safety = |t: u32| {
            let far = danger.iter().map(|&d| self.distance(d, t)).min().unwrap_or(u32::MAX);
            (far as f64).sqrt().min(60.0) / 60.0
        };
        let mine = |b: &&crate::Building| self.owner(b.at) == player;
        let near = |a: u32, b: u32, reach: u32| self.distance(a, b) <= reach * reach;
        let sams: Vec<_> = self.buildings.iter().filter(mine).filter(|b| b.kind == Kind::SAM).collect();
        let covered = |t: u32| sams.iter().any(|s| near(s.at, t, self.rules[s.kind].range(s.level)));
        let smart = self.players[player as usize].skill == Difficulty::Impossible;
        let rate = |t: u32| {
            let others = self.buildings.iter().filter(mine);
            match kind {
                Kind::SAM => {
                    let guards =
                        others.filter(|b| near(b.at, t, self.rules[Kind::SAM].range(1).saturating_sub(10)));
                    guards
                        .map(|b| value(b.kind) * b.level as f64 * if covered(b.at) { 0.3 } else { 1.0 })
                        .sum::<f64>()
                        / 100_000.0
                        + safety(t)
                }
                Kind::FACTORY => {
                    let rails = self.rules[kind].sends_trains.map_or(0, |r| r.radius);
                    let stops = self.buildings.iter().filter(|b| matches!(b.kind, Kind::CITY | Kind::PORT));
                    let stops = stops.filter(|b| near(b.at, t, rails)).count();
                    stops.min(6) as f64 / 3.0 + safety(t)
                }
                // What stands on a beach falls to any landing.
                _ if smart && kind != Kind::PORT && self.on_coast(t) => 0.0,
                _ => safety(t) + if covered(t) { 0.5 } else { 0.0 },
            }
        };
        let spots: Vec<u32> = if kind == Kind::PORT {
            let coast: Vec<u32> = scene.edge.iter().copied().filter(|&t| self.on_coast(t)).collect();
            (0..12)
                .filter_map(|i| coast.get(map::hash(salt, i, 33) as usize % coast.len().max(1)).copied())
                .collect()
        } else {
            (0..12).filter_map(|i| self.some_tile(player, salt.wrapping_add(i))).collect()
        };
        let mut spots: Vec<(f64, u32)> = spots.into_iter().map(|t| (rate(t), t)).collect();
        spots.sort_by(|a, b| b.0.total_cmp(&a.0));
        spots.into_iter().take(4).find_map(|s| self.can_build(player, kind, s.1).ok())
    }

    /// A place for a post behind the border with `foe`, unless posts guard that border.
    fn outpost(&self, player: u32, scene: &Scene, foe: u32) -> Option<u32> {
        let front: Vec<u32> = scene
            .edge
            .iter()
            .copied()
            .filter(|&t| self.tiles[t as usize] & tile::GUARDED == 0)
            .filter(|&t| self.neighbors(t).any(|n| self.owner(n) == foe))
            .collect();
        // Some steps back, so that it stands for a while.
        let (cx, cy) = self.players[player as usize].center()?;
        let back = |at: u32| {
            let (x, y) = (at % self.width, at / self.width);
            let (dx, dy) = (cx as f64 - x as f64, cy as f64 - y as f64);
            let far = (dx * dx + dy * dy).sqrt().max(1.0);
            let step = |v: u32, d: f64| (v as f64 + d / far * 12.0f64.min(far)) as u32;
            let back = step(y, dy) * self.width + step(x, dx);
            if self.owner(back) == player { back } else { at }
        };
        let salt = self.roll(player, 14, 1 << 30);
        // The best ones look for the spot that guards most of the border.
        let looks = if self.players[player as usize].skill == Difficulty::Impossible { 8 } else { 1 };
        let reach = self.rules[Kind::POST].guards.map_or(0, |g| g.radius).pow(2);
        let guards = |t: u32| front.iter().filter(|&&f| self.distance(f, t) <= reach).count();
        let spots =
            (0..looks).filter_map(|i| front.get(map::hash(salt, i, 35) as usize % front.len().max(1)));
        spots.map(|&at| back(at)).max_by_key(|&t| (guards(t), t))
    }

    /// What to spend gold on.
    pub(crate) fn develop(&self, player: u32, scene: &Scene) -> Option<Order> {
        let me = &self.players[player as usize];
        let wits = wits(me.skill);
        let levels = |k: Kind| me.levels[k.index()] as f64;
        let affords = |k: Kind| me.gold >= self.price(player, k);
        let foes = scene.fronts.keys().copied().filter(|f| scene.near.contains(f));
        let danger = |f: u32| self.marching(f, player) * 3.0 + self.players[f as usize].troops as f64;
        let worst = foes.max_by(|&a, &b| danger(a).total_cmp(&danger(b)));
        // The best ones don't pay for posts until a real army comes.
        let alarmed = |f: u32| match me.skill {
            Difficulty::Impossible => self.marching(f, player) > 0.3 * me.troops as f64,
            _ => danger(f) > me.troops as f64,
        };
        if let Some(foe) = worst.filter(|&f| alarmed(f)) {
            let marched = self.marching(foe, player) > 0.0;
            if affords(Kind::POST)
                && (marched || levels(Kind::POST) < 0.5 * levels(Kind::CITY))
                && let Some(at) = self
                    .outpost(player, scene, foe)
                    .filter(|&t| self.can_build(player, Kind::POST, t).is_ok())
            {
                return Some(Order::Build { player, kind: Kind::POST, at });
            }
        }
        let cities = levels(Kind::CITY);
        let trade = levels(Kind::PORT) + levels(Kind::FACTORY);
        let nuked = (1..self.players.len() as u32).any(|p| {
            p != player && !self.allied(p, player) && self.players[p as usize].levels[Kind::SILO.index()] > 0
        });
        // They guard the player's trade and take that of others. Harder nations place them better.
        let fleet = self.warships.iter().filter(|s| s.player == player).count() as f64;
        if me.skill < Difficulty::Hard
            && fleet < (levels(Kind::PORT) / 2.0).floor().min(3.0)
            && me.gold >= self.warship_price(player, Ship::WARSHIP)
        {
            let port = self.buildings.iter().filter(|b| b.kind == Kind::PORT && self.owner(b.at) == player);
            let ports: Vec<u32> = port.map(|b| b.at).collect();
            let port = *ports.get(self.roll(player, 9, ports.len() as u32) as usize)?;
            return self.dock(port).map(|at| Order::Warship { player, kind: Ship::WARSHIP, at });
        }
        let kind = if scene.coastal && levels(Kind::PORT) < 1.0 {
            Kind::PORT
        } else if nuked && cities >= 3.0 && levels(Kind::SAM) < (cities * 0.25).ceil() {
            Kind::SAM
        } else if cities >= 2.0 && levels(Kind::SILO) < 1.0 && self.menace(player).len() >= 3 {
            // Only bombs beat a fleet that someone keeps adding to.
            Kind::SILO
        } else if cities >= wits.silo && levels(Kind::SILO) < (cities * 0.15).ceil().min(3.0) {
            Kind::SILO
        } else if cities >= 1.0 && trade < wits.trade * cities {
            if scene.coastal && levels(Kind::PORT) <= levels(Kind::FACTORY) * 2.0 {
                Kind::PORT
            } else {
                Kind::FACTORY
            }
        } else {
            Kind::CITY
        };
        if !affords(kind) {
            return None;
        }
        let raise = |kind: Option<Kind>| {
            let mine = self.buildings.iter().filter(|b| kind.is_none_or(|k| b.kind == k));
            let able = mine.filter(|b| self.can_upgrade(player, b.at).is_ok());
            able.min_by_key(|b| (b.level, b.at)).map(|b| Order::Upgrade { player, at: b.at })
        };
        let build = |kind| self.site(player, scene, kind).map(|at| Order::Build { player, kind, at });
        let built: u32 = me.levels.iter().sum();
        let crowded = built as u64 * 1500 > me.tiles;
        let first = if crowded { raise(Some(kind)) } else { None };
        // With no room for it, the gold still goes somewhere.
        first
            .or_else(|| build(kind))
            .or_else(|| raise(Some(kind)))
            .or_else(|| build(Kind::CITY))
            .or_else(|| raise(None))
    }

    /// The tubes that would shoot at a nuke fired now.
    fn guards(&self, player: u32, from: u32, to: u32) -> usize {
        let foe = |b: &&crate::Building| {
            let owner = self.owner(b.at);
            b.kind == Kind::SAM && b.done <= self.tick && owner != player && !self.allied(player, owner)
        };
        let path = self.flight(Weapon::ATOM, from, to);
        let sams = self.buildings.iter().filter(foe);
        sams.map(|sam| self.shots(sam, (from, to), &path, self.tick)).sum()
    }

    /// Nukes where they do far more harm than they cost: the largest cities, or the SAMs that
    /// guard them, with enough bombs at once to get one through. Also returns whether to save up
    /// for a better strike than the player can pay for now.
    pub(crate) fn bombard(&self, player: u32, scene: &Scene) -> (Vec<Order>, bool) {
        let me = &self.players[player as usize];
        if me.finished[Kind::SILO.index()] == 0 || me.gold < self.weapon_price(Weapon::ATOM) {
            return (Vec::new(), false);
        }
        let ready = |b: &crate::Building| b.tubes.iter().filter(|&&t| t <= self.tick).count();
        let silos = self.buildings.iter().filter(|b| b.kind == Kind::SILO && b.done <= self.tick);
        let silos: Vec<_> = silos.filter(|b| self.owner(b.at) == player && ready(b) > 0).collect();
        let tubes: usize = silos.iter().map(|b| ready(b)).sum();
        let fair = |p: u32| {
            p != tile::NOBODY && p != player && self.role(p) != Role::Tribe && !self.allied(player, p)
        };
        let near = |a: u32, b: u32, reach: u32| self.distance(a, b) <= reach * reach;
        let full = |b: &crate::Building| value(b.kind) * b.level as f64;
        let theirs: Vec<_> = self.buildings.iter().filter(|b| fair(self.owner(b.at))).collect();
        let mine: Vec<_> = self.buildings.iter().filter(|b| self.owner(b.at) == player).collect();
        let sams: Vec<_> = theirs.iter().filter(|b| b.kind == Kind::SAM && b.done <= self.tick).collect();
        // A SAM is worth its share of half of what it guards, too: the next bombs get that.
        let worth = |b: &crate::Building| {
            let guards = |s: &crate::Building, at: u32| near(s.at, at, self.rules[s.kind].range(s.level));
            if b.kind != Kind::SAM {
                return full(b);
            }
            let guarded = theirs.iter().filter(|o| o.kind != Kind::SAM && guards(b, o.at));
            let shared = |at: u32| sams.iter().filter(|s| guards(s, at)).count().max(1) as f64;
            full(b) + 0.5 * guarded.map(|o| full(o) / shared(o.at)).sum::<f64>()
        };
        let worth: Vec<f64> = theirs.iter().map(|b| worth(b)).collect();
        // Neither the player's own land nor an ally's suffers much.
        let clear = |weapon: Weapon, at: u32| {
            let (inner, outer) = (self.rules[weapon].blast.all, self.rules[weapon].blast.half);
            let mine = self.around(at, outer).filter(|&t| self.owner(t) == player).count() as u32;
            mine <= inner * inner / 2 + 200
                && self.blast_betrays(player, at, self.rules[weapon].blast).is_empty()
        };
        let limit = self.max_troops(player) as f64;
        let rival = |p: u32, share: f64| self.max_troops(p) as f64 > share * limit;
        // Harm to one of many rivals mostly helps the others. Harm to the last one wins.
        let rivals = (1..self.players.len() as u32).filter(|&p| fair(p) && rival(p, 0.5)).count();
        // Near the end, half the price in hand is worth waiting for the rest.
        let soon = if rivals <= 3 { 2 * me.gold } else { me.gold };
        let mut best = ((2.5 * rivals as f64).clamp(4.0, 25.0), None);
        for goal in &theirs {
            let who = self.owner(goal.at);
            let them = &self.players[who as usize];
            if self.nukes.iter().any(|n| n.player == player && near(n.to, goal.at, 60)) {
                continue;
            }
            let reason = if rival(who, 0.8) {
                1.5
            } else if scene.fronts.contains_key(&who) {
                1.2
            } else {
                0.2
            };
            let silo = silos.iter().map(|b| b.at).min_by_key(|&b| (self.distance(b, goal.at), b));
            let mut guards = None;
            for (weapon, hits) in [(Weapon::ATOM, 1600.0), (Weapon::HYDROGEN, 25_000.0), (Weapon::MIRV, 0.0)]
            {
                let price = self.weapon_price(weapon);
                let harm = if weapon == Weapon::MIRV {
                    0.8 * scene.estates[who as usize] + 0.9 * them.troops as f64
                } else {
                    let reach = self.rules[weapon].blast.half;
                    let hit = theirs.iter().zip(&worth).filter(|(b, _)| near(b.at, goal.at, reach));
                    let own = mine.iter().filter(|b| near(b.at, goal.at, reach)).map(|b| full(b));
                    hit.map(|h| h.1).sum::<f64>() - own.sum::<f64>()
                        + them.troops as f64 * (1.0 - exp(-5.0 * hits / them.tiles as f64))
                };
                let rate = |count: usize| reason * harm / (price as f64 * count as f64 / 4.0);
                // Working out who could shoot takes longest.
                let Some(silo) = silo.filter(|_| soon >= price && rate(1) > best.0) else { continue };
                let shots = if weapon == Weapon::MIRV {
                    0
                } else {
                    *guards.get_or_insert_with(|| self.guards(player, silo, goal.at))
                };
                // SAMs pick hydrogen bombs out first. Those wait until atom bombs drew all fire.
                if weapon == Weapon::HYDROGEN && shots > 0 {
                    continue;
                }
                let count = shots + 1;
                let able = count <= tubes && price * count as u64 <= soon;
                if able && rate(count) > best.0 && clear(weapon, goal.at) {
                    best = (rate(count), Some((weapon, goal.at, count)));
                }
            }
        }
        let Some((weapon, at, count)) = best.1 else { return (Vec::new(), false) };
        if self.weapon_price(weapon) * count as u64 > me.gold {
            return (Vec::new(), true);
        }
        ((0..count).map(|_| Order::Nuke { player, weapon, at }).collect(), false)
    }

    /// Others' warships that can reach what the player has built.
    fn menace(&self, player: u32) -> Vec<&Warship> {
        let mine: Vec<u32> =
            self.buildings.iter().map(|b| b.at).filter(|&b| self.owner(b) == player).collect();
        let foes = self.warships.iter().filter(|s| s.player != player && !self.allied(s.player, player));
        let close = |s: &&Warship| {
            let reach = self.rules[s.kind].sight + self.rules[s.kind].patrol;
            mine.iter().any(|&b| self.distance(b, s.at) <= reach * reach)
        };
        foes.filter(close).collect()
    }

    /// Nukes on warships off the player's coast that stand close enough together to be worth it.
    /// Ships can't outnumber a bomb. Also returns whether to save up for that.
    pub(crate) fn sink(&self, player: u32) -> (Vec<Order>, bool) {
        let me = &self.players[player as usize];
        let nothing = (Vec::new(), false);
        if self.immune() || me.finished[Kind::SILO.index()] == 0 {
            return nothing;
        }
        let ready = |b: &crate::Building| b.tubes.iter().filter(|&&t| t <= self.tick).count();
        let silos = self.buildings.iter().filter(|b| b.kind == Kind::SILO && b.done <= self.tick);
        let silos: Vec<_> = silos.filter(|b| self.owner(b.at) == player && ready(b) > 0).collect();
        let tubes: usize = silos.iter().map(|b| ready(b)).sum();
        let foes = self.menace(player);
        if tubes == 0 || foes.len() < 2 {
            return nothing;
        }
        // What the owner paid for the last one. Some will have sailed on by the time it hits.
        let mut prices = BTreeMap::new();
        let foes: Vec<(u32, f64)> = foes
            .iter()
            .map(|s| {
                let price = prices.entry((s.player, s.kind)).or_insert_with(|| {
                    let owned = self.warships.iter().filter(|o| (o.player, o.kind) == (s.player, s.kind));
                    let before = owned.count() as f64 - 1.0;
                    0.7 * self.rules[s.kind].price.whole(&[(Var::Owned, before)]) as f64
                });
                (s.at, *price)
            })
            .collect();
        let near = |a: u32, b: u32, reach: u32| self.distance(a, b) <= reach * reach;
        let friend = |p: u32| p == player || self.allied(p, player);
        // Whether the player can pay for it now, what it gains, and what it is.
        let mut best = (false, 0.0, None);
        for &(at, _) in foes.iter().step_by(foes.len() / 24 + 1) {
            // One at a time: what's left of them may sail away.
            let coming =
                |n: &crate::Nuke| n.player == player && near(n.to, at, 2 * self.rules[n.weapon].blast.half);
            if self.nukes.iter().any(coming) {
                continue;
            }
            let Some(silo) = silos.iter().map(|b| b.at).min_by_key(|&b| (self.distance(b, at), b)) else {
                continue;
            };
            for weapon in [Weapon::ATOM, Weapon::HYDROGEN] {
                let (blast, price) = (self.rules[weapon].blast, self.weapon_price(weapon) as f64);
                let sunk = foes.iter().filter(|f| near(f.0, at, blast.half)).map(|f| f.1).sum::<f64>();
                let ours = self.warships.iter().filter(|s| friend(s.player) && near(s.at, at, blast.half));
                let ours = ours.map(|s| self.warship_price(s.player, s.kind) as f64).sum::<f64>();
                let harm = sunk - ours;
                let better = |cost: f64| (cost <= me.gold as f64, harm - cost) > (best.0, best.1);
                if harm < 1.5 * price || !better(price) {
                    continue;
                }
                let shots = self.guards(player, silo, at);
                // SAMs pick hydrogen bombs out first.
                if weapon == Weapon::HYDROGEN && shots > 0 {
                    continue;
                }
                let (count, cost) = (shots + 1, price * (shots + 1) as f64);
                // A big fleet is worth any wait for atom bombs, but the rest has to be in reach.
                let patient = weapon == Weapon::ATOM && harm > 3.0 * cost;
                let soon = patient || cost <= 2.0 * me.gold as f64;
                if count > tubes || harm < 1.5 * cost || !better(cost) || !soon {
                    continue;
                }
                let burnt = self.around(at, blast.half).filter(|&t| self.owner(t) == player);
                let safe = burnt.take(201).count() <= 200
                    && !self
                        .buildings
                        .iter()
                        .any(|b| self.owner(b.at) == player && near(b.at, at, blast.half))
                    && self.blast_betrays(player, at, blast).is_empty();
                if safe {
                    best = (cost <= me.gold as f64, harm - cost, Some((weapon, at, count)));
                }
            }
        }
        let (true, _, Some((weapon, at, count))) = best else { return (Vec::new(), best.2.is_some()) };
        ((0..count).map(|_| Order::Nuke { player, weapon, at }).collect(), false)
    }

    /// The trade ships a warship posted at `at` could take, less the warships it would meet.
    fn booty(&self, player: u32, at: u32) -> f64 {
        let foe = |p: u32| p != player && !self.allied(p, player);
        let near = |t: u32, reach: u32| self.distance(t, at) <= reach * reach;
        let traders = self.trade.iter().filter(|t| foe(t.player) && foe(self.owner(t.to)));
        let traders = traders.filter(|t| near(t.at(), 100)).count() as f64;
        let foes = self.warships.iter().filter(|s| foe(s.player) && near(s.at, 130)).count() as f64;
        let friends = self.warships.iter().filter(|s| s.player == player && near(s.post, 100)).count() as f64;
        traders / (1.0 + friends) - 5.0 * (foes - friends).max(0.0)
    }

    /// Posts warships on others' busiest trade routes, close enough to a port for repairs.
    pub(crate) fn hunt(&self, player: u32) -> Option<Order> {
        let me = &self.players[player as usize];
        if me.finished[Kind::PORT.index()] == 0 || self.roll(player, 61, 2) != 0 {
            return None;
        }
        let foe = |p: u32| p != player && !self.allied(p, player);
        let ports = self.buildings.iter().filter(|b| b.kind == Kind::PORT && self.owner(b.at) == player);
        let ports: Vec<u32> = ports.map(|b| b.at).collect();
        let traders = self.trade.iter().filter(|t| foe(t.player) && foe(self.owner(t.to))).map(TradeShip::at);
        let traders: Vec<u32> =
            traders.filter(|&t| ports.iter().any(|&p| self.distance(p, t) <= 140 * 140)).collect();
        let salt = self.roll(player, 60, 1 << 30);
        let spots = (0..12)
            .filter_map(|i| traders.get(map::hash(salt, i, 34) as usize % traders.len().max(1)).copied());
        let (rate, at) = spots.map(|at| (self.booty(player, at), at)).max_by(|a, b| a.0.total_cmp(&b.0))?;
        let fleet: Vec<_> = self.warships.iter().filter(|s| s.player == player).collect();
        let room = fleet.len() < (me.levels[Kind::PORT.index()] as usize / 2).min(5);
        if room && rate >= 6.0 && self.can_buy_warship(player, Ship::WARSHIP, at).is_ok() {
            return Some(Order::Warship { player, kind: Ship::WARSHIP, at });
        }
        let posted = fleet.iter().filter(|s| !s.docking).map(|s| (self.booty(player, s.post), s.id));
        let (worst, ship) = posted.min_by(|a, b| a.0.total_cmp(&b.0))?;
        (rate > 2.0 * worst.max(0.0) + 1.0).then_some(Order::MoveWarship { player, ship, at })
    }

    /// Stops trade with whoever the player hates, and resumes it later. Impossible nations also
    /// starve strong neighbors: their ships find other ports, and trade pays both sides.
    pub(crate) fn blockade(&self, player: u32, scene: &Scene) -> Option<Order> {
        let me = &self.players[player as usize];
        let has_port = |p: &u32| *p != player && self.players[*p as usize].levels[Kind::PORT.index()] > 0;
        let ports: Vec<u32> = (1..self.players.len() as u32).filter(has_port).collect();
        let open = ports.iter().filter(|&&p| self.trades(player, p)).count();
        let strong = 1.2 * self.max_troops(player) as f64;
        let rival = |p: u32| {
            me.skill == Difficulty::Impossible
                && scene.near.contains(&p)
                && self.max_troops(p) as f64 > strong
        };
        ports.into_iter().find_map(|on| {
            // Those that come with an attack end by themselves.
            let stopped = self.embargoes.get(&(player, on)) == Some(&u32::MAX);
            let bad = !self.allied(player, on) && (self.opinion(player, on) < -50.0 || rival(on));
            let stop = bad && (stopped || open > 4);
            (stop != stopped).then_some(Order::Embargo { player, on, stop })
        })
    }

    /// Small landings on beaches with buildings: a landing takes its beach whatever it brings, and
    /// what stands there with it.
    pub(crate) fn seize(&self, player: u32) -> Option<Order> {
        if self.immune() {
            return None;
        }
        let (x, y) = self.players[player as usize].center()?;
        let middle = y * self.width + x;
        let foe = |p: u32| p != tile::NOBODY && self.can_attack(player, p).is_ok();
        let bound: Vec<u32> = self.boats.iter().filter(|b| b.player == player).map(|b| b.path[0]).collect();
        let near = |a: u32, b: u32, reach: u32| self.distance(a, b) < reach * reach;
        let prizes = self.buildings.iter().filter(|b| foe(self.owner(b.at)) && near(b.at, middle, 600));
        let prizes = prizes.filter(|b| self.on_coast(b.at) && !bound.contains(&b.at)).map(|b| {
            let far = (self.distance(b.at, middle) as f64).sqrt();
            let watched = self.warships.iter().filter(|s| foe(s.player) && near(s.at, b.at, 130)).count();
            (value(b.kind) * b.level as f64 / (far + 100.0) / (1.0 + 2.0 * watched as f64), b.at)
        });
        let (_, to) = prizes.max_by(|a, b| a.0.total_cmp(&b.0))?;
        self.can_sail(player, to).ok()?;
        Some(Order::Boat { player, to, troops: self.max_troops(player) / 100 })
    }

    /// Ships troops behind someone too weak or too busy to stop them.
    fn embark(&self, player: u32, scene: &Scene, home: f64) -> Option<Order> {
        let me = &self.players[player as usize];
        let max = self.max_troops(player) as f64;
        let spare = home - 0.3 * max;
        if spare < 0.03 * max || !scene.coastal {
            return None;
        }
        let bound: Vec<u32> = self.boats.iter().filter(|b| b.player == player).map(|b| b.path[0]).collect();
        let (x, y) = me.center()?;
        let reach = 300;
        let spots = (0..60).filter_map(|i| {
            let near = |salt, middle: u32| {
                (middle + map::hash(player, self.tick * 64 + i, salt) % (2 * reach)).checked_sub(reach)
            };
            let (x, y) = (near(31, x)?, near(32, y)?);
            (x < self.width && y < self.height).then(|| y * self.width + x)
        });
        // Troops that stay home then don't grow in number.
        let full = home > 0.8 * max;
        let open = Front { tiles: 1.0, blood: 85.0 };
        let rated = spots.filter_map(|to| {
            let (t, who) = (self.tiles[to as usize], self.owner(to));
            if !tile::is_land(t)
                || who == tile::NOBODY
                || self.can_attack(player, who).is_err()
                || bound.iter().any(|&b| self.manhattan(b, to) < 80)
            {
                return None;
            }
            let army = spare.min(if full { 0.35 } else { 0.25 } * max);
            let war = self.weigh(player, who, &open, army, &scene.estates);
            let lead = army / self.players[who as usize].troops as f64;
            (if full { lead > 0.4 } else { lead > 1.5 && war.sent == 0.0 })
                .then(|| (0.7 * self.grudge(player, who) * war.gain / army, to, army.min(1.3 * war.need)))
        });
        let (rate, to, troops) = rated.max_by(|a, b| a.0.total_cmp(&b.0))?;
        ((full || rate > 0.5) && self.can_sail(player, to).is_ok()).then_some(Order::Boat {
            player,
            to,
            troops: troops as u64,
        })
    }

    fn expand(&self, player: u32, scene: &Scene, home: f64, orders: &mut Vec<Order>) {
        let skill = self.players[player as usize].skill;
        let (wits, hard) = (wits(skill), skill >= Difficulty::Hard);
        // Nukes first: buildings can always use up all gold.
        let (nukes, mut saving) = self.sink(player);
        let busy = saving || !nukes.is_empty();
        orders.extend(nukes);
        if hard {
            if !busy {
                let (nukes, wait) = self.bombard(player, scene);
                orders.extend(nukes);
                saving = wait;
            }
            orders.extend(self.hunt(player));
            if self.roll(player, 70, 50 / wits.pace) == 0 {
                orders.extend(self.blockade(player, scene));
            }
        } else if !busy {
            orders.extend(self.aim(player));
        }
        if !saving {
            orders.extend(self.develop(player, scene));
        }
        // As often for those who think fast as for those who think slowly.
        let every = if scene.fronts.is_empty() { 125 } else { wits.raids };
        if skill == Difficulty::Impossible && self.roll(player, 71, 5) == 0 {
            orders.extend(self.seize(player));
        }
        if self.roll(player, 5, every / wits.pace) == 0 {
            orders.extend(self.raid(player, home as u64));
        } else if hard && self.roll(player, 6, 3) == 0 {
            orders.extend(self.embark(player, scene, home));
        }
    }
}
