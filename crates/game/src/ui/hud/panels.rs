//! The panels of mods, under the leaderboard.

use sim::{Line, Order};

use crate::game::{Action, ME};
use crate::ui::paint::{INK, LEFT, MUTED, OURS, RAISED, RIGHT, SOFT};

use super::{GAP, Hud};

const WIDE: f64 = 252.0;

impl Hud<'_> {
    pub(super) fn has_panels(&self) -> bool {
        self.game.world.panels.iter().any(|p| p.player == ME)
    }

    /// How far to the right the leaderboard, its button or the panels below them reach.
    pub(super) fn left_side(&self) -> f64 {
        if self.game.leaderboard {
            self.board()
        } else if self.has_panels() {
            WIDE
        } else {
            40.0
        }
    }

    /// From `y` down, but not over what's in the middle at the bottom.
    pub(super) fn panels(&mut self, mut y: f64, above: f64) {
        let (game, x, room) = (self.game, GAP, WIDE - 32.0);
        let beside = self.w >= self.width() + 2.0 * (WIDE + 2.0 * GAP);
        let lowest = if beside { self.h } else { above } - GAP;
        for panel in game.world.panels.iter().filter(|p| p.player == ME) {
            let named = |text: &str| game.looks.named(text, &game.world, ME);
            let mut rows = Vec::new();
            for line in &panel.lines {
                match line {
                    Line::Text(text) => {
                        let lines = self.lines(&named(text), 13.0, room, 3);
                        rows.extend(lines.into_iter().map(|text| (24.0, Line::Text(text))));
                    }
                    Line::Value(name, value) => {
                        let value = self.cut(&named(value), 13.0, room / 2.0);
                        let left = room - self.p.width(&value, 13.0) - GAP;
                        rows.push((24.0, Line::Value(self.cut(&named(name), 13.0, left), value)));
                    }
                    Line::Bar(name, full) => {
                        rows.push((36.0, Line::Bar(self.cut(&named(name), 13.0, room), *full)));
                    }
                    Line::Button(id, name) => {
                        rows.push((36.0, Line::Button(*id, self.cut(&named(name), 14.0, room - 16.0))));
                    }
                }
            }
            let tall = 52.0 + rows.iter().map(|r| r.0).sum::<f64>();
            // shortcut: those that don't fit aren't there; give them pages once mods have that many
            if y + tall > lowest {
                break;
            }
            self.panel(x, y, WIDE, tall);
            let (left, right) = (x + 16.0, x + WIDE - 16.0);
            let title = self.cut(&named(&panel.title), 14.0, room);
            self.strong(&title, 14.0, left, y + 24.0, LEFT, INK);
            let mut row = y + 40.0;
            for (tall, line) in rows {
                match line {
                    Line::Text(text) => self.text(&text, 13.0, left, row + 12.0, LEFT, SOFT),
                    Line::Value(name, value) => {
                        self.text(&name, 13.0, left, row + 12.0, LEFT, MUTED);
                        self.text(&value, 13.0, right, row + 12.0, RIGHT, INK);
                    }
                    Line::Bar(name, full) => {
                        self.text(&name, 13.0, left, row + 12.0, LEFT, MUTED);
                        self.block(left, row + 24.0, room, 4.0, RAISED);
                        self.block(left, row + 24.0, room * full, 4.0, OURS);
                    }
                    Line::Button(button, name) => {
                        let press = Order::Press { player: ME, script: panel.script, button };
                        self.choice((left, row + 4.0, room, 28.0), false, &name, Action::Order(press));
                    }
                }
                row += tall;
            }
            y += tall + GAP;
        }
    }
}
