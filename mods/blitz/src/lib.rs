//! Changes how nations think: on top of what they'd do anyway, each looks for its weakest neighbor
//! every few seconds and sends half its army there.

use sim::{Order, Role, Script, TICKS_PER_SECOND, World};

struct Blitz;

impl Script for Blitz {
    fn name(&self) -> &'static str {
        "Blitz"
    }

    fn think(&mut self, world: &World, player: u32) -> Option<Vec<Order>> {
        if world.role(player) != Role::Nation || !world.is_player(player) {
            return None;
        }
        // The game's own idea of what to do.
        let mut orders = world.think(player);
        // Not all in the same tick.
        if (world.tick + player).is_multiple_of(5 * TICKS_PER_SECOND) {
            let mine = world.players[player as usize].troops;
            let weakest = (1..world.players.len() as u32)
                .filter(|&other| world.can_attack(player, other).is_ok() && world.touches(player, other))
                .min_by_key(|&other| world.players[other as usize].troops);
            if let Some(target) = weakest.filter(|&t| world.players[t as usize].troops < mine) {
                orders.push(Order::Attack { player, target, troops: mine / 2 });
            }
        }
        Some(orders)
    }
}

sim::native_mod!(Blitz);
