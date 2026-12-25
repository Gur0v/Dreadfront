//! Computer players. They see the same world as everyone and only give orders. Tribes follow
//! habits. Nations ask a neural network that learned by playing.

mod brain;
mod look;
mod tribe;

use std::sync::LazyLock;

pub use brain::{Brain, Net};
pub use look::{AT_ONCE, CHOICES, Choice, Eyes, MOVE, SELF};

use crate::{Order, Role, TICKS_PER_SECOND, World, map};

/// What `examples/train.rs` made.
static BRAIN: LazyLock<Brain> =
    LazyLock::new(|| Brain::read(include_bytes!("brain.bin")).expect("a brain of the right size"));

impl World {
    /// What a computer player in this one's place would order this tick.
    pub fn think(&self, player: u32) -> Vec<Order> {
        let me = &self.players[player as usize];
        if !me.alive() {
            return Vec::new();
        }
        if me.role == Role::Tribe {
            let second = TICKS_PER_SECOND as f64;
            let fixed = map::hash(player, 1, 17);
            let period = (second * (4.0 + 3.9 * (fixed % 100) as f64 / 100.0)) as u32;
            let mut orders = Vec::new();
            if (self.tick + fixed / 128).is_multiple_of(period) {
                self.tribe(player, &mut orders);
            }
            return orders;
        }
        // Weaker nations think less often, and more often do something else than what's best.
        let (pace, heat) = me.skill.pick([(50, 1.0), (30, 0.7), (15, 0.5), (5, 0.3)]);
        if !self.due(player, pace) {
            return Vec::new();
        }
        BRAIN.decide(self, player, heat, map::hash(player, self.tick, 78))
    }

    /// Whether it's time for a nation to decide, if it does so once in this many ticks. Not all
    /// decide in the same one.
    pub fn due(&self, player: u32, every: u32) -> bool {
        (self.tick + map::hash(player, 1, 17) / 128).is_multiple_of(every)
    }
}
