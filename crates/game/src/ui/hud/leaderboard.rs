//! Who holds the most land.

use crate::game::{Action, ME};
use crate::ui::paint::{INK, Icon, LEFT, MUTED, RAISED, RIGHT, SOFT, short, troops};

use super::{GAP, Hud};

impl Hud<'_> {
    /// How wide the leaderboard is: narrow windows only have room for the land.
    pub(super) fn board(&self) -> f64 {
        if self.w < 960.0 { 252.0 } else { 400.0 }
    }

    /// Returns where the space below it begins.
    pub(super) fn leaderboard(&mut self) -> f64 {
        let world = &self.game.world;
        self.panel(GAP, GAP, 40.0, 40.0);
        self.press((GAP + 4.0, GAP + 4.0, 32.0, 32.0), INK, Action::Leaderboard);
        self.icon(Icon::Crown, GAP + 20.0, GAP + 20.0, 9.0, if self.game.leaderboard { INK } else { MUTED });
        if !self.game.leaderboard {
            return 2.0 * GAP + 40.0;
        }
        let mut players: Vec<u32> =
            (1..world.players.len() as u32).filter(|&p| world.players[p as usize].alive()).collect();
        players.sort_by_key(|&p| std::cmp::Reverse((world.players[p as usize].tiles, std::cmp::Reverse(p))));
        let ranked = players.into_iter().enumerate().filter(|&(rank, p)| rank < 7 || p == ME);
        let rows: Vec<(usize, u32)> = ranked.collect();
        let (left, top, wide) = (GAP, 2.0 * GAP + 40.0, self.board());
        let tall = 28.0 * (rows.len() + 1) as f64 + 2.0 * GAP;
        self.panel(left, top, wide, tall);
        let columns = [(left + 236.0, "Land"), (left + 308.0, "Gold"), (left + 384.0, "Max troops")];
        let columns = columns.into_iter().filter(|c| c.0 < left + wide);
        self.text("Player", 12.0, left + 64.0, top + 22.0, LEFT, MUTED);
        for (x, title) in columns.clone() {
            self.text(title, 12.0, x, top + 22.0, RIGHT, MUTED);
        }
        for (i, (rank, id)) in rows.into_iter().enumerate() {
            let (y, player) = (top + GAP + 28.0 * (i + 1) as f64, &world.players[id as usize]);
            if id == ME {
                self.block(left + GAP, y, wide - 2.0 * GAP, 28.0, RAISED);
            }
            if let Some(label) = self.game.labels.get(id as usize) {
                self.press((left + GAP, y, wide - 2.0 * GAP, 28.0), INK, Action::Go(label.at));
            }
            let middle = y + 14.0;
            self.text(&(rank + 1).to_string(), 13.0, left + 36.0, middle, RIGHT, MUTED);
            self.block(left + 44.0, y + 8.0, 12.0, 12.0, self.game.looks.color(world, id));
            let name = self.game.looks.name(world, id, ME);
            if id == ME {
                self.strong(&name, 13.0, left + 64.0, middle, LEFT, INK);
            } else {
                self.text(&name, 13.0, left + 64.0, middle, LEFT, INK);
            }
            let share = player.tiles as f64 / (world.land - world.fallout).max(1) as f64 * 100.0;
            let share = if share < 10.0 { format!("{share:.2}%") } else { format!("{share:.1}%") };
            let values = [share, short(player.gold), troops(world.max_troops(id))];
            for (i, ((x, _), value)) in columns.clone().zip(values).enumerate() {
                // The ranking goes by land.
                self.text(&value, 13.0, x, middle, RIGHT, if i == 0 { INK } else { SOFT });
            }
        }
        top + tall + GAP
    }
}
