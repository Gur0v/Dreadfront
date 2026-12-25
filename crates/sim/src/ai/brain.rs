//! The neural network nations think with. It rates every move they could make.
//! Only additions and multiplications in a fixed order, so every machine gets the same numbers.

use super::look::{AT_ONCE, Choice, MOVE, SELF};
use crate::math::exp;
use crate::{Order, World, map};

/// Neurons in the two hidden layers.
pub const FIRST: usize = 96;
pub const SECOND: usize = 48;
const INPUTS: usize = SELF + MOVE;

/// Rates moves: what the player sees of itself and a move go in, how good the move is comes out.
#[derive(Clone)]
pub struct Net {
    /// For each input its weights to the first layer, for each neuron there its weights to the
    /// second, then those to the output, then what each neuron adds.
    pub weights: Vec<f32>,
}

/// Adds `x` times the weights to the sums.
#[inline]
fn add(sums: &mut [f32], x: f32, weights: &[f32]) {
    if x != 0.0 {
        sums.iter_mut().zip(weights).for_each(|(s, w)| *s += x * w);
    }
}

impl Net {
    pub const SECOND_AT: usize = INPUTS * FIRST;
    pub const OUT_AT: usize = Self::SECOND_AT + FIRST * SECOND;
    pub const BIAS_AT: usize = Self::OUT_AT + SECOND;
    pub const SIZE: usize = Self::BIAS_AT + FIRST + SECOND;

    /// What the player sees of itself is the same for all its moves, so it's only added up once.
    pub fn start(&self, me: &[f32; SELF]) -> [f32; FIRST] {
        let mut sums = [0.0; FIRST];
        sums.copy_from_slice(&self.weights[Self::BIAS_AT..][..FIRST]);
        for (x, w) in me.iter().zip(self.weights.as_chunks::<FIRST>().0) {
            add(&mut sums, *x, w);
        }
        sums
    }

    /// The rating, with both layers for whoever trains it.
    pub fn rate(&self, start: &[f32; FIRST], choice: &[f32; MOVE]) -> (f32, [f32; FIRST], [f32; SECOND]) {
        let mut first = *start;
        for (x, w) in choice.iter().zip(self.weights[SELF * FIRST..].as_chunks::<FIRST>().0) {
            add(&mut first, *x, w);
        }
        first.iter_mut().for_each(|x| *x = x.max(0.0));
        let mut second = [0.0; SECOND];
        second.copy_from_slice(&self.weights[Self::BIAS_AT + FIRST..][..SECOND]);
        for (x, w) in first.iter().zip(self.weights[Self::SECOND_AT..].as_chunks::<SECOND>().0) {
            add(&mut second, *x, w);
        }
        second.iter_mut().for_each(|x| *x = x.max(0.0));
        let out = second.iter().zip(&self.weights[Self::OUT_AT..]).map(|(x, w)| x * w).sum();
        (out, first, second)
    }
}

/// One network each for war, money and diplomacy.
#[derive(Clone)]
pub struct Brain(pub [Net; 3]);

impl Brain {
    pub const BYTES: usize = 3 * 4 * Net::SIZE;

    pub fn read(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != Self::BYTES {
            return None;
        }
        let weights: Vec<f32> = bytes.as_chunks().0.iter().map(|&b| f32::from_le_bytes(b)).collect();
        let net = |i: usize| Net { weights: weights[i * Net::SIZE..][..Net::SIZE].to_vec() };
        Some(Self([net(0), net(1), net(2)]))
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|n| &n.weights).flat_map(|w| w.to_le_bytes()).collect()
    }

    /// How likely each move of a choice is. The higher the heat, the more often it isn't the best.
    pub fn odds(&self, which: usize, me: &[f32; SELF], choice: &Choice, heat: f64) -> Vec<f64> {
        let net = &self.0[which];
        let start = net.start(me);
        let rated: Vec<f64> = choice.moves.iter().map(|m| net.rate(&start, m).0 as f64).collect();
        let best = rated.iter().copied().fold(f64::MIN, f64::max);
        let odds: Vec<f64> = rated.iter().map(|r| exp((r - best) / heat)).collect();
        let sum: f64 = odds.iter().sum();
        odds.into_iter().map(|o| o / sum).collect()
    }

    /// What to do now, by dice that `salt` makes.
    pub fn decide(&self, world: &World, player: u32, heat: f64, salt: u32) -> Vec<Order> {
        let eyes = world.look(player);
        let (me, mut orders) = (eyes.myself(), Vec::new());
        for (which, at_once) in AT_ONCE.into_iter().enumerate() {
            for turn in 0..at_once {
                let mut choice = eyes.choice(which, &orders);
                if choice.moves.len() < 2 {
                    break;
                }
                let odds = self.odds(which, &me, &choice, heat);
                let mut dice =
                    map::hash(salt, (which * 8 + turn) as u32, 77) as f64 / (u32::MAX as f64 + 1.0);
                let hit = |o: &f64| {
                    dice -= o;
                    dice < 0.0
                };
                let picked = odds.iter().position(hit).unwrap_or(0);
                if picked == 0 {
                    break;
                }
                orders.append(&mut choice.orders[picked]);
            }
        }
        orders
    }
}
