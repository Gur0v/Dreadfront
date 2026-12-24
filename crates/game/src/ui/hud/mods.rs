//! The list of mods on the start screen.

use vello::peniko::Color;

use crate::game::Action;
use crate::mods::Mod;
use crate::ui::paint::{CENTER, HOSTILE, INK, Icon, LEFT, MUTED, OURS, RAISED, SOFT, WARNING};

use super::{GAP, Hud, WIDTH};

/// The height of a mod with the gap below it.
const ROW: f64 = 52.0;
/// Of everything that isn't a mod: the title, and what's said about the one under the mouse.
const REST: f64 = 140.0;

/// What matters most about a mod, and its color.
fn said(m: &Mod) -> (String, Color) {
    match &m.error {
        Some(why) => (why.clone(), HOSTILE),
        None if m.on && !m.clashes.is_empty() => (m.clashes.join(". "), WARNING),
        None => (m.about.clone(), SOFT),
    }
}

impl Hud<'_> {
    /// As much of a text as fits.
    pub(super) fn cut(&mut self, text: &str, size: f64, room: f64) -> String {
        if self.p.width(text, size) <= room {
            return text.into();
        }
        let mut short: Vec<char> = text.chars().take(200).collect();
        while short.pop().is_some() {
            let cut = short.iter().collect::<String>().trim_end().to_owned() + "…";
            if self.p.width(&cut, size) <= room {
                return cut;
            }
        }
        String::new()
    }

    /// Several lines of a text, broken between words.
    pub(super) fn lines(&mut self, text: &str, size: f64, room: f64, most: usize) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let room_below = lines.len() < most;
            let last = lines.last_mut().expect("never empty");
            let longer = if last.is_empty() { word.into() } else { format!("{last} {word}") };
            if last.is_empty() || self.p.width(&longer, size) <= room {
                *last = longer;
            } else if room_below {
                lines.push(word.into());
            } else {
                *last = longer;
                break;
            }
        }
        lines.iter().map(|line| self.cut(line, size, room)).collect()
    }

    /// Everything between the top of the window and the start panel.
    pub(super) fn mods(&mut self, page: usize, bottom: f64) {
        let game = self.game;
        let list = &game.mods.list;
        let (x, tall) = ((self.w - WIDTH) / 2.0, bottom - 2.0 * GAP);
        let fit = ((tall - REST) / ROW).max(1.0) as usize;
        let shown = list.len().clamp(1, fit);
        let tall = REST + ROW * shown as f64;
        let y = bottom - GAP - tall;
        self.panel(x, y, WIDTH, tall);
        let (left, right) = (x + 24.0, x + WIDTH - 24.0);
        self.strong("Mods", 16.0, left, y + 26.0, LEFT, INK);
        self.press((right - 24.0, y + 10.0, 32.0, 32.0), INK, Action::CloseMods);
        self.icon(Icon::Cross, right - 8.0, y + 26.0, 6.0, SOFT);

        let pages = list.len().div_ceil(fit).max(1);
        let page = page.min(pages - 1);
        if pages > 1 {
            let at = right - 40.0;
            self.press((at - 32.0, y + 10.0, 32.0, 32.0), INK, Action::ModPage((page + 1) % pages));
            self.icon(Icon::Play, at - 16.0, y + 26.0, 6.0, SOFT);
            self.press((at - 112.0, y + 10.0, 32.0, 32.0), INK, Action::ModPage((page + pages - 1) % pages));
            self.turned(-1.0, at - 96.0, y + 26.0);
            self.text(&format!("{} / {pages}", page + 1), 13.0, at - 56.0, y + 26.0, CENTER, SOFT);
        }

        let mut about = None;
        for (i, m) in list.iter().enumerate().skip(page * fit).take(fit) {
            let row = y + 52.0 + ROW * (i - page * fit) as f64;
            let wide = right - left - 72.0;
            self.block(left, row, right - left, ROW - 4.0, RAISED);
            let works = m.error.is_none();
            // Also one with an error: it may only need the mod it builds on.
            if self.press((left, row, right - left, ROW - 4.0), INK, Action::SwitchMod(i)) {
                about = Some((i, self.p.width(&said(m).0, 13.0) <= wide - 52.0));
            }
            let (bx, by) = (left + 12.0, row + 16.0);
            if m.on {
                self.block(bx, by, 16.0, 16.0, if works { OURS } else { HOSTILE });
            } else {
                self.frame(bx, by, 16.0, 16.0, MUTED);
            }
            let ink = if works { INK } else { MUTED };
            let name = self.cut(&m.name, 14.0, wide - 52.0);
            let (line, color) = said(m);
            let line = self.cut(&line, 13.0, wide - 52.0);
            let high = if line.is_empty() { 24.0 } else { 16.0 };
            self.strong(&name, 14.0, left + 40.0, row + high, LEFT, ink);
            self.text(&line, 13.0, left + 40.0, row + 34.0, LEFT, color);
            if i > 0 {
                self.press((right - 72.0, row + 6.0, 36.0, 36.0), INK, Action::RaiseMod(i));
                self.turned(-0.5, right - 54.0, row + 24.0);
            }
            if i + 1 < list.len() {
                self.press((right - 36.0, row + 6.0, 36.0, 36.0), INK, Action::RaiseMod(i + 1));
                self.turned(0.5, right - 18.0, row + 24.0);
            }
        }
        if list.is_empty() {
            self.text("There are no mods yet", 14.0, left, y + 76.0, LEFT, SOFT);
        }

        // What's under the mouse, or how this works.
        let foot = y + tall - 80.0;
        if let Some((i, m)) = game.asking.and_then(|i| Some((i, list.get(i)?))) {
            let name = self.cut(&m.name, 13.0, 200.0);
            let ask = format!(
                "{name} is a program that can do anything on your computer that you can. Only turn it on if you trust whoever made it."
            );
            for (i, line) in self.lines(&ask, 13.0, right - left, 2).iter().enumerate() {
                self.text(line, 13.0, left, foot + 4.0 + 20.0 * i as f64, LEFT, WARNING);
            }
            self.choice((left, foot + 40.0, 112.0, 28.0), false, "Leave it off", Action::Distrust);
            self.choice((left + 120.0, foot + 40.0, 112.0, 28.0), false, "I trust it", Action::TrustMod(i));
            return;
        }
        let (text, ink) = match about.map(|(i, whole)| (&list[i], whole)) {
            _ if game.mods.error().is_some() => (game.mods.error().unwrap_or_default().to_owned(), HOSTILE),
            // The row says it all.
            Some((m, true)) if m.author.is_empty() => (String::new(), SOFT),
            Some((m, true)) => (format!("Made by {}", m.author), SOFT),
            Some((m, false)) => said(m),
            None => {
                let place = game.mods.path().map_or("This system has no folder for mods".into(), |p| {
                    format!("Mods go in {}", p.display())
                });
                let order = "Where two mods change the same thing, the lower one wins. ";
                (format!("{}{place}", if list.len() > 1 { order } else { "" }), SOFT)
            }
        };
        for (i, line) in self.lines(&text, 13.0, right - left, 3).iter().enumerate() {
            self.text(line, 13.0, left, foot + 12.0 + 20.0 * i as f64, LEFT, ink);
        }
    }

    /// An arrow, turned by so many half turns.
    fn turned(&mut self, half_turns: f64, x: f64, y: f64) {
        let turn = half_turns * std::f64::consts::PI;
        self.p.turned(Icon::Play, (x * self.s, y * self.s), 6.0 * self.s, turn, SOFT, None);
    }
}
