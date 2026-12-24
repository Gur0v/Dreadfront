//! Who plays, and how well they do.

use std::collections::BTreeMap;

use crate::Boost;
use crate::rules::MOST;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    Human,
    /// A computer player that builds, trades, makes friends and fires nukes.
    Nation,
    /// A weak computer player that only fights over land.
    #[default]
    Tribe,
}

/// How strong nations are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difficulty {
    #[default]
    Easy,
    Medium,
    Hard,
    Impossible,
}

impl Difficulty {
    pub const ALL: [Self; 4] = [Self::Easy, Self::Medium, Self::Hard, Self::Impossible];

    pub(crate) fn pick<T: Copy>(self, by_difficulty: [T; 4]) -> T {
        by_difficulty[self as usize]
    }
}

#[derive(Clone, Debug, Default)]
pub struct Player {
    pub role: Role,
    pub troops: u64,
    pub tiles: u64,
    pub gold: u64,
    /// How well a nation thinks. Easy ones follow simple habits, the others plan.
    pub skill: Difficulty,
    /// Has had land, so can't start over.
    pub spawned: bool,
    /// Where they started.
    pub home: u32,
    /// Has ever attacked anyone.
    pub(crate) attacked: bool,
    /// Lost or gained land since the last check for enclosed land.
    pub(crate) moved: bool,
    /// Levels the player has of each [`Kind`](crate::Kind), building sites included.
    pub levels: Vec<u32>,
    /// The same without building sites.
    pub finished: Vec<u32>,
    /// Levels ever paid for. Captured buildings don't raise prices.
    pub(crate) bought: Vec<u32>,
    /// How often they bought each action, and the tick it's next possible.
    pub(crate) acted: Vec<(u32, u32)>,
    /// What mods multiply for a while.
    pub boosts: Vec<Boost>,
    /// The tick being a traitor ends.
    pub traitor_until: u32,
    /// The tick a donation, target or demolition is next possible.
    pub(crate) next_gift: u32,
    pub(crate) next_target: u32,
    pub(crate) next_demolition: u32,
    /// What the player thinks of others, -100 to 100, as of a tick.
    pub(crate) opinions: BTreeMap<u32, (f64, u32)>,
    /// The coordinates of the player's tiles, summed.
    pub(crate) sum: (u64, u64),
    /// The map rows the player has ever held land in,
    pub(crate) rows: Option<(u32, u32)>,
    /// and the first and last column in each row of the map. Land far apart leaves gaps that
    /// searches can skip.
    pub(crate) spans: Vec<(u32, u32)>,
}

impl Player {
    /// The middle of the player's land.
    pub fn center(&self) -> Option<(u32, u32)> {
        let mean = |sum: u64| sum.checked_div(self.tiles).map(|v| v as u32);
        Some((mean(self.sum.0)?, mean(self.sum.1)?))
    }

    pub fn alive(&self) -> bool {
        self.tiles > 0
    }

    /// Whether the last demolition is over, so that another can start.
    pub fn can_demolish(&self, tick: u32) -> bool {
        tick >= self.next_demolition
    }

    pub(crate) fn gain(&mut self, gold: u64) {
        self.gold = (self.gold + gold).min(MOST);
    }
}
