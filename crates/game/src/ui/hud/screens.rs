//! Before the start, under attack, and the end.

use sim::{Difficulty, TICKS_PER_SECOND};

use crate::game::{Action, ME};
use crate::ui::look;
use crate::ui::paint::{BLACK, CENTER, INK, LEFT, OURS, RIGHT, SOFT};

use super::{GAP, Hud, TITLE, WIDTH};

impl Hud<'_> {
    /// The title, as in the corner of a map sheet, and how strong the nations are. Returns the
    /// top edge.
    pub(super) fn start(&mut self) -> f64 {
        let (x, y) = ((self.w - WIDTH) / 2.0, self.h - TITLE - GAP);
        self.panel(x, y, WIDTH, TITLE);
        let (left, right, s) = (x + 24.0, x + WIDTH - 24.0, self.s);
        self.strong("Dreadfront", 32.0, left, y + 36.0, LEFT, INK);
        self.strong("Click the map to start", 16.0, right, y + 42.0, RIGHT, INK);
        self.p.front(OURS, left * s..right * s, (y + 68.0) * s, s);
        self.text("How strong the nations are", 13.0, left, y + 96.0, LEFT, SOFT);
        let on = self.game.mods.list.iter().filter(|m| m.on && m.error.is_none()).count();
        let label = if on == 0 { "Mods".into() } else { format!("Mods ({on} on)") };
        let wide = self.p.width(&label, 13.0) + 16.0;
        // It has no shade under the mouse: the cursor turns into a hand.
        let area = self.rect(right - wide + 8.0, y + 84.0, wide, 24.0);
        self.p.hits.push((area, Action::Mods));
        self.text(&label, 13.0, right - wide / 2.0 + 8.0, y + 96.0, CENTER, INK);
        let names = ["Easy", "Medium", "Hard", "Impossible"];
        let wide = (right - left - 3.0 * GAP) / 4.0;
        for (i, (difficulty, name)) in Difficulty::ALL.into_iter().zip(names).enumerate() {
            let picked = self.game.world.difficulty == difficulty;
            let bx = left + (wide + GAP) * i as f64;
            self.choice((bx, y + 112.0, wide, 40.0), picked, name, Action::Difficulty(difficulty));
        }
        y
    }

    pub(super) fn alarm(&mut self) {
        let Some((color, since)) = self.game.alarm else { return };
        let t = (self.game.now - since) / 1.6;
        let bright = (0.5 - 0.5 * (t * std::f64::consts::TAU).cos()) as f32;
        let frame = self.rect(0.0, 0.0, self.w, self.h).inset(-4.0 * self.s);
        self.p.stroke(8.0 * self.s, color.with_alpha(bright * 0.8), &frame);
    }

    pub(super) fn end(&mut self, age: f64) {
        let world = &self.game.world;
        let all = self.rect(0.0, 0.0, self.w, self.h);
        self.p.fade((age / 0.18).clamp(0.0, 1.0), all);
        self.p.fill(BLACK.with_alpha(0.55), &all);
        self.p.hits.push((all, Action::Nothing));
        let title = match world.winner {
            Some(ME) => "Victory".into(),
            Some(winner) => format!("{} won", look::name(world, winner, ME)),
            None => "You fell".into(),
        };
        let (wide, tall) = (WIDTH, 200.0);
        let (x, y) = ((self.w - wide) / 2.0, (self.h - tall) / 2.0);
        self.panel(x, y, wide, tall);
        let (left, right) = (x + 24.0, x + wide - 24.0);
        let size = (40.0 * (right - left) / self.p.width(&title, 40.0)).min(40.0);
        self.strong(&title, size, left, y + 40.0, LEFT, INK);
        // The front line, as far across as the land you hold.
        let share = self.game.me().tiles as f64 / (world.land - world.fallout).max(1) as f64;
        let (s, line) = (self.s, y + 80.0);
        self.p.fill(INK.with_alpha(0.16), &self.rect(left, line - 1.0, right - left, 2.0));
        if self.game.me().alive() {
            self.p.front(OURS, left * s..(left + (right - left) * share) * s, line * s, s);
            let percent = format!("{:.1}%", share * 100.0);
            let after = left + self.p.width(&percent, 14.0) + 8.0;
            self.strong(&percent, 14.0, left, y + 108.0, LEFT, OURS);
            self.text("of the land is yours", 14.0, after, y + 108.0, LEFT, SOFT);
        } else {
            self.text("You hold no land", 14.0, left, y + 108.0, LEFT, SOFT);
        }
        let seconds = world.tick / TICKS_PER_SECOND;
        self.text(&format!("{:02}:{:02}", seconds / 60, seconds % 60), 14.0, right, y + 108.0, RIGHT, SOFT);
        let watch = if self.game.me().alive() { "Keep playing" } else { "Watch" };
        let half = (right - left - GAP) / 2.0;
        // It can come up under a click that was meant for the map.
        let act = |action| if age > 0.4 { action } else { Action::Nothing };
        self.choice((left, y + 136.0, half, 40.0), true, "New game", act(Action::NewGame));
        self.choice((left + half + GAP, y + 136.0, half, 40.0), false, watch, act(Action::Watch));
        self.p.end_fade();
    }
}
