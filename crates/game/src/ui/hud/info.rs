//! The panel about whoever the mouse is on, or the picked player.

use sim::{Order, Role, TICKS_PER_SECOND};

use crate::game::{Action, ME, Tool};
use crate::ui::look;
use crate::ui::paint::{
    ALLIED, CENTER, GOLD, HOSTILE, INK, Icon, LEFT, MUTED, OURS, RAISED, RIGHT, SOFT, short, troops,
};

use super::{GAP, Hud, WIDTH};

/// Kinds of buildings the panel always has room for.
const KINDS: usize = 6;

impl Hud<'_> {
    /// The left and top of a panel at the top in the middle, or as near as the others let it.
    pub(super) fn lane(&self) -> (f64, f64) {
        let left = 2.0 * GAP + if self.game.leaderboard { self.board() } else { 40.0 };
        let middle = ((self.w - WIDTH) / 2.0).max(left);
        // The clock is at the right.
        if middle + WIDTH <= self.w - self.clock() - 2.0 * GAP {
            (middle, GAP)
        } else {
            (middle.min(self.w - WIDTH - GAP), 2.0 * GAP + 40.0)
        }
    }

    /// Who was picked to deal with, until a click elsewhere.
    pub(super) fn pinned(&self) -> Option<u32> {
        self.game.pinned.filter(|&p| self.game.world.is_player(p))
    }

    pub(super) fn info_height(&self) -> f64 {
        let tall = 72.0 + self.annex();
        if self.pinned().is_some() { tall + 40.0 } else { tall }
    }

    /// The height of the row for buildings from mods.
    fn annex(&self) -> f64 {
        if self.game.world.rules.buildings.len() > KINDS { 28.0 } else { 0.0 }
    }

    /// Buttons for what can be done with a player.
    pub(super) fn deeds(&mut self, id: u32, x: f64, y: f64) {
        let (game, world) = (self.game, &self.game.world);
        let able = |can: Result<(), &'static str>, action| can.map_or_else(Action::Say, |()| action);
        let mut deeds = Vec::new();
        if !game.me().alive() {
            // Only the way out is left.
        } else if id == ME {
            let others = || (1..world.players.len() as u32).filter(|&p| p != ME && world.is_player(p));
            let stop = others().any(|p| !world.has_embargo(ME, p));
            let start = others().any(|p| world.has_embargo(ME, p));
            let stop = stop.then_some(()).ok_or("You trade with nobody");
            let start = start.then_some(()).ok_or("You already trade with everyone");
            deeds.push(("Stop all trade", INK, able(stop, Action::TradeAll { stop: true })));
            deeds.push(("Trade with everyone", INK, able(start, Action::TradeAll { stop: false })));
        } else {
            let stop = !world.has_embargo(ME, id);
            let trade = Action::Order(Order::Embargo { player: ME, on: id, stop });
            deeds.push((if stop { "Stop trade" } else { "Resume trade" }, INK, trade));
            let ally = able(world.can_ally(ME, id), Action::Order(Order::Ally { player: ME, with: id }));
            if world.allied(ME, id) {
                let give = |troops, gold| {
                    let gift = Order::Give { player: ME, to: id, troops, gold };
                    able(world.can_give(ME, id), Action::Order(gift))
                };
                deeds.push(("Send troops", INK, give(game.sends(), 0)));
                deeds.push(("Send gold", INK, give(0, game.me().gold / 3)));
                deeds.push(("Extend", ALLIED, ally));
                deeds.push(("Break", HOSTILE, Action::Order(Order::Betray { player: ME, ally: id })));
            } else {
                deeds.push(("Ask for an alliance", ALLIED, ally));
                let target = Action::Order(Order::Target { player: ME, who: id });
                deeds.push(("Mark as target", HOSTILE, able(world.can_target(ME, id), target)));
            }
        }
        // The words share the room that's left evenly.
        let close = WIDTH - 2.0 * GAP - 32.0;
        let words: f64 = deeds.iter().map(|d| self.p.width(d.0, 14.0)).sum();
        let spare = (close - words) / deeds.len().max(1) as f64 - 4.0;
        let mut at = x;
        // Right after they change, a click could hit the wrong one.
        let settled = game.now - game.deal.1 > 0.3;
        for (name, ink, action) in deeds {
            let wide = self.p.width(name, 14.0) + spare;
            self.block(at, y, wide, 32.0, RAISED);
            self.frame(at, y, wide, 32.0, INK.with_alpha(0.08));
            self.press((at, y, wide, 32.0), INK, if settled { action } else { Action::Nothing });
            let ink = if matches!(action, Action::Say(_)) { MUTED } else { ink };
            self.strong(name, 14.0, at + wide / 2.0, y + 16.0, CENTER, ink);
            at += wide + 4.0;
        }
        self.block(x + close, y, 32.0, 32.0, RAISED);
        self.frame(x + close, y, 32.0, 32.0, INK.with_alpha(0.08));
        self.press((x + close, y, 32.0, 32.0), INK, Action::Unpin);
        self.icon(Icon::Cross, x + close + 16.0, y + 16.0, 6.0, SOFT);
    }

    /// Whose land the mouse is on, or who was picked.
    pub(super) fn info(&mut self) {
        let world = &self.game.world;
        let pointed = self.game.pointed.map(|p| p.0).filter(|&p| world.is_player(p));
        let Some(id) = self.pinned().or(pointed) else { return };
        let (player, (x, top)) = (&world.players[id as usize], self.lane());
        self.panel(x, top, WIDTH, self.info_height());
        if self.pinned().is_some() {
            self.deeds(id, x + GAP, top + 72.0 + self.annex());
        }
        let (row, right) = (top + 20.0, x + WIDTH - 16.0);
        self.block(x + 16.0, row - 6.0, 12.0, 12.0, look::color(world, id));
        let ink = if world.allied(id, ME) { ALLIED } else { INK };
        let name = look::name(world, id, ME);
        self.strong(&name, 16.0, x + 36.0, row, LEFT, ink);
        let role = match player.role {
            Role::Human => "Player",
            Role::Nation => "Nation",
            Role::Tribe => "Tribe",
        };
        let feeling = match world.opinion(id, ME) {
            _ if id == ME || player.role != Role::Nation => String::new(),
            _ if world.allied(id, ME) => {
                let left = world.alliance(id, ME).map_or(0, |a| a.ends - world.tick) / TICKS_PER_SECOND;
                format!(", ally for {}:{:02}", left / 60, left % 60)
            }
            o if o < -50.0 => ", hostile".into(),
            o if o < 0.0 => ", distrustful".into(),
            o if o < 50.0 => ", neutral".into(),
            _ => ", friendly".into(),
        };
        let mut traits = String::new();
        if world.is_traitor(id) {
            traits += ", traitor";
        }
        // Your own ban shows on the button.
        if world.has_embargo(id, ME) {
            traits += ", won't trade";
        }
        let after = x + 44.0 + self.p.width(&name, 16.0);
        self.text(&format!("{role}{feeling}{traits}"), 13.0, after, row + 1.0, LEFT, SOFT);
        let gold = short(player.gold);
        self.text(&gold, 13.0, right, row, RIGHT, GOLD);
        let coin = right - self.p.width(&gold, 13.0) - 12.0;
        self.icon(Icon::Coin, coin, row, 6.0, GOLD);
        let away = world.troops_away(id);
        if away > 0 {
            let (ink, away) = (if id == ME { OURS } else { HOSTILE }, troops(away));
            self.text(&away, 13.0, coin - 20.0, row, RIGHT, ink);
            let swords = coin - 32.0 - self.p.width(&away, 13.0);
            self.icon(Icon::Swords, swords, row, 6.0, ink);
        }
        let (row, max) = (top + 48.0, world.max_troops(id));
        self.troop_bar(x + 16.0, row - 12.0, 184.0, player.troops as f64 / max as f64, 0.0, id == ME);
        let count = format!("{} / {}", troops(player.troops), troops(max));
        self.text(&count, 13.0, x + 108.0, row, CENTER, INK);
        // In the order of the buttons at the bottom.
        let kinds = Tool::ALL.into_iter().chain(Tool::added(&world.rules));
        let kinds = kinds.filter_map(|t| if let Tool::Build(kind) = t { Some(kind) } else { None });
        // shortcut: the second row ends after ten kinds. Make it scroll if a mod needs more.
        for (i, kind) in kinds.enumerate().take(KINDS + 10) {
            let n = player.levels[kind.index()];
            let (bx, row) = if i < KINDS {
                (x + 212.0 + 44.0 * i as f64, row)
            } else {
                (x + 16.0 + 44.0 * (i - KINDS) as f64, row + 28.0)
            };
            let ink = INK.with_alpha(if n > 0 { 1.0 } else { 0.5 });
            self.icon(Tool::Build(kind).words(&world.rules).2, bx + 8.0, row, 8.0, ink);
            self.text(&n.to_string(), 13.0, bx + 20.0, row, LEFT, ink);
        }
    }
}
