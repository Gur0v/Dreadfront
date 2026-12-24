//! Boats that carry troops, trade ships and warships.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::formula::Var;
use crate::math::sigmoid;
use crate::{Event, Role, Ship, TICKS_PER_SECOND, World, map, ticks};

const SHELL_SPEED: u32 = 3;
const CAPTURE_RANGE: u32 = 5;
/// Kills for a warship's next stripe, in 50ths: a warship is worth 50, a boat 5, a trader 2.
const STRIPE: u32 = 50;

/// Carries troops to an attack.
pub struct Boat {
    pub id: u32,
    pub player: u32,
    pub troops: u64,
    /// On the way back.
    pub home: bool,
    /// From the land it's headed for back to where it is.
    pub path: Vec<u32>,
}

impl Boat {
    pub fn at(&self) -> u32 {
        self.path[self.path.len() - 1]
    }
}

pub struct TradeShip {
    pub id: u32,
    pub player: u32,
    /// The ports' tiles.
    pub from: u32,
    pub to: u32,
    pub path: Rc<[u32]>,
    pub step: usize,
    /// Tiles sailed.
    pub(crate) sailed: u32,
    /// Taken by a warship: only the captor gets paid.
    pub(crate) captured: bool,
}

impl TradeShip {
    pub fn at(&self) -> u32 {
        self.path[self.step]
    }
}

pub struct Warship {
    pub id: u32,
    pub kind: Ship,
    pub player: u32,
    pub at: u32,
    pub health: f64,
    /// The middle of the water it watches.
    pub post: u32,
    pub stripes: u32,
    /// On the way to a port for repairs.
    pub docking: bool,
    /// Who it's after.
    pub prey: Option<u32>,
    kills: u32,
    path: Vec<u32>,
    loaded: u32,
    /// No retreat until this tick, after an order.
    ordered: u32,
}

impl Warship {
    fn follow(&mut self, tiles: usize) {
        for _ in 0..tiles {
            self.at = self.path.pop().unwrap_or(self.at);
        }
    }

    /// Counts a kill towards the next stripe.
    fn credit(&mut self, worth: u32) {
        self.kills += worth;
        self.stripes = (self.kills / STRIPE).min(3);
    }
}

pub struct Shell {
    pub from: u32,
    pub to: u32,
    pub fired: u32,
    pub lands: u32,
    /// Who it's meant for. It never misses.
    pub ship: u32,
    /// Whose ship fired it.
    pub player: u32,
    by: u32,
    damage: f64,
}

/// Sea lanes between ports, kept because finding one takes long.
#[derive(Default)]
pub(crate) struct Lanes(BTreeMap<(u32, u32), Option<Rc<[u32]>>>);

impl World {
    fn ocean(&self, at: u32) -> bool {
        self.tiles[at as usize] & tile::OCEAN != 0
    }

    /// The ocean around a tile. Straight steps first, so ships don't wander.
    pub(crate) fn sea_steps(&self, at: u32) -> impl Iterator<Item = u32> {
        let (w, x) = (self.width, at % self.width);
        let diagonal = [(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().filter_map(move |(dx, dy)| {
            let nx = x.checked_add_signed(dx).filter(|nx| *nx < w)?;
            (at / w).checked_add_signed(dy).map(|ny| ny * w + nx)
        });
        let size = self.tiles.len() as u32;
        self.neighbors(at).chain(diagonal.filter(move |n| *n < size)).filter(|&n| self.ocean(n))
    }

    /// Why the player can't send a boat to `to`, if they can't.
    pub fn can_sail(&self, player: u32, to: u32) -> Result<(), &'static str> {
        if !self.is_player(player) {
            return Err("Not possible");
        }
        if !self.tiles.get(to as usize).is_some_and(|&t| tile::is_land(t) && tile::owner(t) != player) {
            return Err("Boats need land to attack");
        }
        self.can_attack(player, self.owner(to))?;
        if self.boats.iter().filter(|b| b.player == player).count() >= self.rules.game.boats {
            return Err("All your boats are at sea");
        }
        if !self.edge(player).any(|t| self.on_coast(t)) {
            return Err("You need a coast to launch from");
        }
        Ok(())
    }

    pub(crate) fn sail(&mut self, player: u32, to: u32, troops: u64) {
        if self.can_sail(player, to).is_err() {
            return;
        }
        let troops = troops.min(self.players[player as usize].troops);
        if troops == 0 {
            return;
        }
        let path = self.route(player, to);
        if let Some(path) = path {
            self.players[player as usize].troops -= troops;
            self.players[player as usize].attacked = true;
            let id = self.id();
            self.boats.push(Boat { id, player, troops, home: false, path });
        }
    }

    /// The way from the coast nearest `to` to the player's own nearest coast.
    fn route(&mut self, player: u32, to: u32) -> Option<Vec<u32>> {
        let owner = self.owner(to);
        let mut search = std::mem::take(&mut self.search);
        let same_land = |t: &u32| tile::is_land(self.tiles[*t as usize]) && self.owner(*t) == owner;
        let beach = search.run(to, |t| self.neighbors(t).filter(same_land), |t| self.on_coast(t));
        self.search = search;
        let beach = beach?[0];
        let start = self.neighbors(beach).find(|&t| self.ocean(t))?;
        let dock = self.nearest_shore(player, start)?;
        let mut path = self.sea_way(dock, start)?;
        path.insert(0, beach);
        Some(path)
    }

    pub(crate) fn recall(&mut self, player: u32, boat: u32) {
        let Some(i) = self.boats.iter().position(|b| b.id == boat && b.player == player && !b.home) else {
            return;
        };
        let at = self.boats[i].at();
        let way = self.nearest_shore(player, at).and_then(|dock| self.sea_way(at, dock));
        if let Some(mut way) = way {
            let shore = self.neighbors(way[0]).find(|&n| self.owner(n) == player);
            way.splice(0..0, shore);
            (self.boats[i].path, self.boats[i].home) = (way, true);
        } else {
            let b = self.boats.remove(i);
            self.players[player as usize].troops += b.troops;
        }
    }

    pub(crate) fn move_boats(&mut self) {
        let mut landed = Vec::new();
        self.boats.retain_mut(|b| {
            b.path.pop();
            if b.path.len() <= 1 {
                landed.push((b.player, b.path[0], b.troops));
            }
            b.path.len() > 1
        });
        for (player, at, troops) in landed {
            self.land(player, at, troops);
        }
    }

    fn land(&mut self, player: u32, at: u32, troops: u64) {
        if !self.players[player as usize].alive() {
            return;
        }
        let target = self.owner(at);
        if target == player || self.allied(player, target) {
            self.players[player as usize].troops += troops * 3 / 4;
            return;
        }
        self.take(at, player);
        let front: Vec<u32> = self
            .neighbors(at)
            .filter(|&n| tile::is_land(self.tiles[n as usize]) && self.owner(n) == target)
            .collect();
        if front.is_empty() {
            self.players[player as usize].troops += troops;
        } else {
            self.push_into(player, target, troops as f64, front);
        }
    }

    // --- Trade ---

    /// The lane between two ports, from the first to the second.
    fn lane(&mut self, from: u32, to: u32) -> Option<Rc<[u32]>> {
        if let Some(lane) = self.lanes.0.get(&(from, to)) {
            return lane.clone();
        }
        if self.lanes.0.len() > 4000 {
            self.lanes.0.clear();
        }
        let dock = |t: u32| self.neighbors(t).find(|&n| self.ocean(n));
        let way = dock(to).zip(dock(from)).and_then(|(end, start)| self.sea_way(end, start));
        let lane: Option<Rc<[u32]>> = way.map(Into::into);
        let back = lane.as_ref().map(|l| l.iter().rev().copied().collect::<Rc<[u32]>>());
        self.lanes.0.insert((to, from), back);
        self.lanes.0.insert((from, to), lane.clone());
        lane
    }

    fn launch_trade(&mut self) {
        let at_sea = self.trade.len() as f64;
        let ln2 = std::f64::consts::LN_2;
        let calm = (1.0 - sigmoid(ln2 / 50.0 * (at_sea - 330.0)))
            .max(0.25 * (1.0 - sigmoid(ln2 / 100.0 * (at_sea - 800.0))));
        let mut charted = false;
        for i in 0..self.buildings.len() {
            let b = &self.buildings[i];
            if !self.rules[b.kind].harbor
                || b.done > self.tick
                || !(self.tick + b.at).is_multiple_of(TICKS_PER_SECOND)
            {
                continue;
            }
            let (at, level, failures) = (b.at, b.level, b.failures);
            let owner = self.owner(at);
            let bonus = Self::start_up_bonus(self.levels(owner, |b| b.harbor));
            let mut sent = false;
            for roll in 0..level {
                let odds = (100.0 / (bonus * bonus * (failures + roll + 1) as f64 * calm)) as u32;
                if self.roll(at, 21 + roll, odds) == 0 {
                    sent = true;
                    break;
                }
            }
            let to = sent.then(|| self.trade_partner(at)).flatten();
            // Finding a lane takes milliseconds: one a tick, the others try again in a second.
            if to.is_some_and(|to| !self.lanes.0.contains_key(&(at, to)))
                && std::mem::replace(&mut charted, true)
            {
                continue;
            }
            self.buildings[i].failures = if sent { 0 } else { failures + level };
            if let Some(to) = to
                && let Some(path) = self.lane(at, to)
            {
                let id = self.id();
                self.trade.push(TradeShip {
                    id,
                    player: owner,
                    from: at,
                    to,
                    path,
                    step: 0,
                    sailed: 0,
                    captured: false,
                });
            }
        }
    }

    /// Picks another player's port to trade with: bigger, far but not too far, and friendly
    /// ones more often.
    fn trade_partner(&self, from: u32) -> Option<u32> {
        let owner = self.owner(from);
        let mut ports: Vec<(u32, &crate::Building)> = self
            .buildings
            .iter()
            .filter(|b| self.rules[b.kind].harbor && b.done <= self.tick)
            .filter(|b| self.owner(b.at) != owner && self.trades(owner, self.owner(b.at)))
            .map(|b| (self.manhattan(from, b.at), b))
            .collect();
        ports.sort_by_key(|p| (p.0, p.1.at));
        let near = (ports.len() / 3).max(4);
        let weights: Vec<u32> = ports
            .iter()
            .enumerate()
            .map(|(rank, (distance, b))| {
                let far = *distance >= 300;
                let ally = self.allied(owner, self.owner(b.at));
                b.level * (1 + (far && rank < near) as u32 + (far && ally) as u32)
            })
            .collect();
        let mut pick = self.roll(from, 40, weights.iter().sum());
        ports.iter().zip(weights).find_map(|(p, weight)| {
            let hit = pick < weight;
            pick = pick.saturating_sub(weight);
            hit.then_some(p.1.at)
        })
    }

    pub(crate) fn move_trade(&mut self) {
        self.launch_trade();
        let mut trade = std::mem::take(&mut self.trade);
        trade.retain_mut(|ship| {
            let to = self.owner(ship.to);
            let port = self.kind_at(ship.to).is_some_and(|k| self.rules[k].harbor);
            let barred = if ship.captured {
                to != ship.player
            } else {
                to == ship.player || !self.trades(ship.player, to)
            };
            if !port || barred {
                return false;
            }
            ship.step += 1;
            ship.sailed += 1;
            if ship.step < ship.path.len() {
                return true;
            }
            let gold = self.rules.gold.trade_ship.whole(&[(Var::Distance, ship.sailed as f64)]);
            self.earn(ship.player, ship.to, gold);
            if !ship.captured {
                self.earn(to, ship.to, gold);
            }
            false
        });
        self.trade = trade;
    }

    // --- Warships ---

    pub fn warship_price(&self, player: u32, kind: Ship) -> u64 {
        let owned = self.warships.iter().filter(|s| s.player == player && s.kind == kind).count();
        self.rules[kind].price.whole(&[(Var::Owned, owned as f64)])
    }

    pub fn max_health(&self, ship: &Warship) -> f64 {
        self.rules[ship.kind].health * (1.0 + 0.2 * ship.stripes as f64)
    }

    /// The port a new warship would leave from, or why there can't be one.
    pub fn can_buy_warship(&self, player: u32, kind: Ship, at: u32) -> Result<u32, &'static str> {
        let known = kind.index() < self.rules.ships.len();
        if !known || !self.is_player(player) || at as usize >= self.tiles.len() {
            return Err("Not possible");
        }
        if !self.ocean(at) {
            return Err("Warships need open water");
        }
        let port = self.nearest_port(player, at).ok_or("Needs a port")?;
        if self.players[player as usize].gold < self.warship_price(player, kind) {
            return Err("Not enough gold");
        }
        Ok(port)
    }

    fn nearest_port(&self, player: u32, at: u32) -> Option<u32> {
        let ports = self.buildings.iter().filter(|b| self.rules[b.kind].harbor && b.done <= self.tick);
        ports.map(|b| b.at).filter(|&b| self.owner(b) == player).min_by_key(|&b| (self.distance(b, at), b))
    }

    pub(crate) fn buy_warship(&mut self, player: u32, kind: Ship, at: u32) {
        let Ok(port) = self.can_buy_warship(player, kind, at) else { return };
        let Some(dock) = self.neighbors(port).find(|&n| self.ocean(n)) else { return };
        self.players[player as usize].gold -= self.warship_price(player, kind);
        let id = self.id();
        self.warships.push(Warship {
            id,
            kind,
            player,
            at: dock,
            health: self.rules[kind].health,
            post: at,
            stripes: 0,
            docking: false,
            prey: None,
            kills: 0,
            path: Vec::new(),
            loaded: self.tick,
            ordered: 0,
        });
    }

    pub(crate) fn order_warship(&mut self, player: u32, ship: u32, at: u32) {
        if self.tiles.get(at as usize).is_none_or(|t| t & tile::OCEAN == 0) {
            return;
        }
        let ordered = self.tick + 5 * TICKS_PER_SECOND;
        if let Some(s) = self.warships.iter_mut().find(|s| s.id == ship && s.player == player) {
            (s.post, s.ordered, s.docking) = (at, ordered, false);
            s.path.clear();
        }
    }

    /// Where a ship of any kind is, by id.
    fn ship_at(&self, id: u32) -> Option<u32> {
        let boat = self.boats.iter().find(|b| b.id == id).map(Boat::at);
        let warship = || self.warships.iter().find(|s| s.id == id).map(|s| s.at);
        boat.or_else(warship).or_else(|| self.trade.iter().find(|t| t.id == id).map(TradeShip::at))
    }

    /// Whose ship of any kind this is, by id.
    pub fn ship_owner(&self, id: u32) -> Option<u32> {
        let boat = self.boats.iter().find(|b| b.id == id).map(|b| b.player);
        let warship = || self.warships.iter().find(|s| s.id == id).map(|s| s.player);
        boat.or_else(warship).or_else(|| self.trade.iter().find(|t| t.id == id).map(|t| t.player))
    }

    /// The best target in sight: boats, then warships, then boats that a shell is about to sink,
    /// then trade ships, the nearest first.
    /// Leaves trade ships to whichever ship of the fleet is nearest of those after them.
    fn prey(&self, ship: &Warship) -> Option<(u32, u32)> {
        let foe = |p: u32| p != ship.player && !self.allied(p, ship.player);
        let rules = &self.rules[ship.kind];
        let sight = |at: u32, rank: u32, id: u32| {
            let far = self.distance(ship.at, at);
            (far <= rules.sight * rules.sight).then_some((rank, far, id))
        };
        let boats = self.boats.iter().filter(|b| foe(b.player)).filter_map(|b| {
            let doomed = self.shells.iter().any(|s| s.ship == b.id);
            sight(b.at(), if doomed { 2 } else { 0 }, b.id)
        });
        let warships = self.warships.iter().filter(|s| foe(s.player)).filter_map(|s| sight(s.at, 1, s.id));
        let taken = |id: u32, at: u32| {
            let far = (self.distance(ship.at, at), ship.id);
            let fleet = self.warships.iter().filter(|s| s.player == ship.player && !s.docking);
            fleet.filter(|s| s.prey == Some(id)).any(|s| (self.distance(s.at, at), s.id) < far)
        };
        let captures = rules.captures && self.has(ship.player, |b| b.harbor);
        let trade = self
            .trade
            .iter()
            .filter(|t| captures && foe(t.player) && foe(self.owner(t.to)))
            .filter(|t| self.distance(ship.post, t.at()) <= 100 * 100 && t.sailed > 20)
            .filter_map(|t| sight(t.at(), 3, t.id).filter(|_| !taken(t.id, t.at())));
        boats.chain(warships).chain(trade).min().map(|(rank, _, id)| (rank, id))
    }

    pub(crate) fn move_warships(&mut self) {
        self.land_shells();
        let mut ships = std::mem::take(&mut self.warships);
        for i in 0..ships.len() {
            // Others can only see the fleet while it's in the world.
            let mut ship = ships.remove(i);
            self.warships = ships;
            self.command(&mut ship);
            ships = std::mem::take(&mut self.warships);
            ships.insert(i, ship);
        }
        self.warships = ships;
    }

    fn command(&mut self, ship: &mut Warship) {
        let rules = &self.rules[ship.kind];
        let (speed, reload, damage) = (rules.speed, ticks(rules.reload_seconds), rules.damage);
        let max_health = self.max_health(ship);
        let port = self.nearest_port(ship.player, ship.at);
        if let Some(port) = port.filter(|&p| self.distance(p, ship.at) <= 150 * 150) {
            ship.health += 1.0;
            if self.distance(port, ship.at) <= 5 * 5 && ship.docking {
                ship.health += 5.0 * self.building(port).map_or(0, |b| b.level) as f64;
            }
            ship.health = ship.health.min(max_health);
        }
        if ship.health >= max_health || port.is_none() {
            ship.docking = false;
        } else if ship.health < 0.75 * max_health && self.tick >= ship.ordered && !ship.docking {
            ship.docking = port.is_some();
            ship.path.clear();
        }
        let prey = self.prey(ship);
        ship.prey = prey.map(|p| p.1);
        if let Some((rank, id)) = prey {
            let at = self.ship_at(id).expect("just seen");
            if rank < 2 && self.tick >= ship.loaded {
                let lands = self.tick + self.distance(ship.at, at).isqrt() / SHELL_SPEED + 1;
                let power = damage * (1.0 + 0.125 * self.roll(ship.id, 50, 5) as f64);
                self.shells.push(Shell {
                    from: ship.at,
                    to: at,
                    fired: self.tick,
                    lands,
                    ship: id,
                    player: ship.player,
                    by: ship.id,
                    damage: power * (1.0 + 0.2 * ship.stripes as f64),
                });
                ship.loaded = self.tick + reload;
            } else if rank == 3 && !ship.docking {
                if self.distance(ship.at, at) <= CAPTURE_RANGE * CAPTURE_RANGE {
                    self.capture(ship, id);
                    return;
                }
                if self.tick.is_multiple_of(5) || ship.path.is_empty() {
                    ship.path = self.heading(ship.at, at);
                }
                ship.follow(2 * speed);
                return;
            }
        }
        if ship.path.is_empty() {
            let goal = if ship.docking {
                port.filter(|&p| self.distance(p, ship.at) > 5 * 5)
                    .and_then(|p| self.neighbors(p).find(|&n| self.ocean(n)))
            } else {
                self.patrol_point(ship)
            };
            if let Some(goal) = goal {
                ship.path = self.heading(ship.at, goal);
            }
        }
        ship.follow(speed);
    }

    fn patrol_point(&self, ship: &Warship) -> Option<u32> {
        let patrol = self.rules[ship.kind].patrol;
        if self.distance(ship.at, ship.post) > (2 * patrol * patrol) {
            return Some(ship.post);
        }
        (0..8).find_map(|i| {
            let spot = |salt, middle: u32| {
                (middle + map::hash(ship.id, self.tick * 8 + i, salt) % (2 * patrol)).checked_sub(patrol)
            };
            let (x, y) = (spot(51, ship.post % self.width)?, spot(52, ship.post / self.width)?);
            let at = y * self.width + x;
            (x < self.width && y < self.height && self.ocean(at)).then_some(at)
        })
    }

    /// The way over water, the next tile last.
    fn heading(&mut self, from: u32, to: u32) -> Vec<u32> {
        let mut way = self.sea_way(from, to).unwrap_or_default();
        way.pop();
        way
    }

    fn capture(&mut self, ship: &mut Warship, prey: u32) {
        let Some(port) = self.nearest_port(ship.player, ship.at) else { return };
        let Some(i) = self.trade.iter().position(|t| t.id == prey) else { return };
        let at = self.trade[i].at();
        let Some(dock) = self.neighbors(port).find(|&n| self.ocean(n)) else { return };
        let mut way = self.heading(at, dock);
        way.push(at);
        way.reverse();
        let t = &mut self.trade[i];
        (t.player, t.to, t.captured) = (ship.player, port, true);
        (t.path, t.step) = (way.into(), 0);
        ship.credit(2);
    }

    fn land_shells(&mut self) {
        let mut shells = std::mem::take(&mut self.shells);
        shells.retain_mut(|s| {
            s.to = self.ship_at(s.ship).unwrap_or(s.to);
            if self.tick < s.lands {
                return true;
            }
            let mut worth = 0;
            if let Some(i) = self.boats.iter().position(|b| b.id == s.ship) {
                self.events.push(Event::ShipLost {
                    at: self.boats[i].at(),
                    by: s.player,
                    of: self.boats[i].player,
                });
                self.boats.remove(i);
                worth = 5;
            } else if let Some(i) = self.warships.iter().position(|w| w.id == s.ship) {
                self.warships[i].health -= s.damage;
                if self.warships[i].health <= 0.0 {
                    self.events.push(Event::ShipLost {
                        at: self.warships[i].at,
                        by: s.player,
                        of: self.warships[i].player,
                    });
                    self.warships.remove(i);
                    worth = 50;
                }
            }
            if let Some(i) = self.warships.iter().position(|w| w.id == s.by) {
                let mut ship = self.warships.remove(i);
                ship.credit(worth);
                self.warships.insert(i, ship);
            }
            false
        });
        self.shells = shells;
    }

    /// The troops a player has away from home, in attacks and boats.
    pub fn troops_away(&self, player: u32) -> u64 {
        let attacks = self.attacks.iter().filter(|a| a.player == player).map(|a| a.troops as u64);
        attacks.chain(self.boats.iter().filter(|b| b.player == player).map(|b| b.troops)).sum()
    }

    pub fn role(&self, player: u32) -> Role {
        self.players[player as usize].role
    }
}
