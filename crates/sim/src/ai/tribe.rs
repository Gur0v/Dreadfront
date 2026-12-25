//! Tribes: they only fight over land, by simple habits.

use std::collections::BTreeMap;

use crate::{Order, Role, World, map};

/// The armies a tribe keeps, as shares of its largest possible one.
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
            if !(fallout && owner == tile::NOBODY || self.can_attack(player, owner).is_err()) {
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

    pub(super) fn tribe(&self, player: u32, orders: &mut Vec<Order>) {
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
}
