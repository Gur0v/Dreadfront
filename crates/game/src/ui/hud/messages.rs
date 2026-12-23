//! Alliance offers, the event log and the messages in the middle.

use sim::{Order, TICKS_PER_SECOND};

use crate::game::{Action, ME};
use crate::ui::look;
use crate::ui::paint::{CENTER, HOSTILE, INK, LEFT, MUTED, PANEL, RIGHT};

use super::{GAP, Hud, RADIUS, WIDTH};

/// The width of the alliance offers and the events.
const EVENTS: f64 = 384.0;

impl Hud<'_> {
    /// Alliance offers and what happened lately, bottom right.
    pub(super) fn events(&mut self, above: f64) {
        let world = &self.game.world;
        let (wide, x) = (EVENTS, self.w - EVENTS - GAP);
        let beside = self.w >= WIDTH + 2.0 * (EVENTS + 2.0 * GAP);
        let mut y = if beside { self.h } else { above } - GAP;
        let messages = self.game.toast.is_some() || self.headline().is_some();
        let highest = self.lane().1 + self.info_height() + if messages { 112.0 } else { GAP };
        // Right after one comes or goes, a click could hit the wrong one.
        let settled = self.game.now - self.game.cards.1 > 0.3;
        let offers = self.game.offers();
        let fit = (((y - highest) / (80.0 + GAP)) as usize).min(4);
        for &(who, new, left) in offers.iter().take(fit) {
            y -= 80.0;
            self.panel(x, y, wide, 80.0);
            let name = look::name(world, who, ME);
            let text = if new {
                format!("{name} wants an alliance")
            } else {
                format!("Extend alliance with {name}?")
            };
            self.strong(&text, 14.0, x + 16.0, y + 20.0, LEFT, INK);
            // How long the offer stands.
            let seconds = format!("{}s", left.div_ceil(TICKS_PER_SECOND));
            self.text(&seconds, 12.0, x + wide - 16.0, y + 20.0, RIGHT, MUTED);
            let act = |order| if settled { Action::Order(order) } else { Action::Nothing };
            let yes = act(Order::Ally { player: ME, with: who });
            self.choice((x + 16.0, y + 36.0, 96.0, 28.0), true, if new { "Accept" } else { "Extend" }, yes);
            if new {
                let no = act(Order::Refuse { player: ME, from: who });
                self.choice((x + 120.0, y + 36.0, 96.0, 28.0), false, "Refuse", no);
            }
            y -= GAP;
        }
        if offers.len() > fit {
            y -= 24.0;
            self.block(x, y, wide, 24.0, PANEL.with_alpha(0.95));
            let text = format!("{} more alliances to answer", offers.len() - fit);
            self.text(&text, 14.0, x + 16.0, y + 12.0, LEFT, INK);
            y -= 4.0;
        }
        // A new line pushes the others up.
        let push = self.game.log.front().map_or(1.0, |l| ((self.game.now - l.born) / 0.14).min(1.0));
        y += 28.0 * (1.0 - push);
        for line in self.game.log.iter().take(6) {
            let age = self.game.now - line.born;
            let fade = (age / 0.14).min(1.0).min((8.0 - age) / 0.2).max(0.0) as f32;
            if y - 24.0 < highest {
                break;
            }
            y -= 24.0;
            self.block(x, y, wide, 24.0, PANEL.with_alpha(0.95 * fade));
            self.text(&line.text, 14.0, x + 16.0, y + 12.0, LEFT, line.color.with_alpha(fade));
            y -= 4.0;
        }
    }

    /// What matters most right now.
    pub(super) fn headline(&self) -> Option<&'static str> {
        if self.game.paused {
            Some("Paused")
        } else if self.game.world.immune() && self.game.me().alive() {
            Some("Nobody but tribes can be attacked yet")
        } else {
            None
        }
    }

    pub(super) fn messages(&mut self) {
        // Under the panel of whoever the mouse is on.
        let (x, y) = self.lane();
        let (x, y) = (x + WIDTH / 2.0, y + self.info_height() + GAP + 20.0);
        if let Some(line) = self.headline() {
            let wide = self.p.width(line, 20.0) + 32.0;
            self.p.panel(self.rect(x - wide / 2.0, y - 20.0, wide, 40.0), RADIUS, self.s);
            self.strong(line, 20.0, x, y, CENTER, INK);
        }
        if let Some((toast, born)) = self.game.toast {
            let wide = self.p.width(toast, 14.0) + 32.0;
            let (y, age) = (y + 48.0, self.game.now - born);
            let area = self.rect(x - wide / 2.0, y - 16.0, wide, 32.0);
            self.p.fade((age / 0.14).min((2.0 - age) / 0.2).clamp(0.0, 1.0), area.inflate(16.0, 16.0));
            self.p.panel(area, RADIUS, self.s);
            self.text(toast, 14.0, x, y, CENTER, HOSTILE);
            self.p.end_fade();
        }
    }
}
