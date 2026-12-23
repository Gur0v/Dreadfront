//! What the player hears about: the event log, floating numbers and blasts.

use sim::{Event, Role, Weapon};
use spirv_std::glam::Vec2;
use vello::peniko::Color;

use crate::ui::look;
use crate::ui::paint::{ALLIED, HOSTILE, INK, WARNING, short, troops};

use super::{Game, ME};

pub struct LogLine {
    pub text: String,
    pub color: Color,
    pub born: f64,
}

/// Text that rises from a place on the map and fades.
pub struct Float {
    pub at: Vec2,
    pub text: String,
    pub born: f64,
    /// A battle won, not income.
    pub battle: bool,
}

pub struct Blast {
    pub at: Vec2,
    pub weapon: Option<Weapon>,
    pub born: f64,
}

impl Game {
    pub(super) fn say(&mut self, what: &'static str) {
        self.toast = Some((what, self.now));
    }

    pub(super) fn write(&mut self, color: Color, text: String) {
        self.log.push_front(LogLine { text, color, born: self.now });
        self.log.truncate(8);
    }

    pub(super) fn notice(&mut self, event: Event) {
        let name = |p: u32| look::name(&self.world, p, ME);
        match event {
            Event::Attacked { by, target: ME, troops: sent } if self.world.role(by) != Role::Tribe => {
                let text = format!("{} attacks you with {}", name(by), troops(sent));
                let big = sent * 5 >= self.me().troops;
                self.write(HOSTILE, text);
                if big && self.alarm.is_none() {
                    self.alarm = Some((WARNING, self.now));
                }
            }
            Event::Conquered { winner: ME, loser, gold } => {
                let label = self.labels.get(loser as usize).copied().unwrap_or_default();
                let text = format!("You conquered {} and took {} gold", name(loser), short(gold));
                self.write(INK, text);
                let text = format!("+ {}", short(gold));
                self.floats.push(Float { at: label.at, text, born: self.now, battle: true });
            }
            Event::Income { player: ME, at, gold } => {
                let (at, text) = (self.middle_of(at), format!("+ {}", short(gold)));
                self.floats.push(Float { at, text, born: self.now, battle: false });
            }
            Event::Launched { by, weapon, at } if self.world.owner(at) == ME && by != ME => {
                let what = if weapon == Weapon::Atom { "an atom bomb" } else { "a huge nuke" };
                self.write(HOSTILE, format!("{} launched {what} at you", name(by)));
            }
            Event::Blast { weapon, at } => {
                self.blasts.push(Blast { at: self.middle_of(at), weapon: Some(weapon), born: self.now });
            }
            Event::Intercepted { at } | Event::ShipLost { at } | Event::BuildingLost { at } => {
                self.blasts.push(Blast { at: self.middle_of(at), weapon: None, born: self.now });
            }
            Event::Allied { a, b } if a == ME || b == ME => {
                self.write(ALLIED, format!("You and {} are now allies", name(if a == ME { b } else { a })));
            }
            Event::Refused { by, from: ME } => self.write(INK, format!("{} refused your alliance", name(by))),
            Event::Betrayed { by, ally: ME } => {
                self.write(HOSTILE, format!("{} betrayed you", name(by)));
                self.alarm = Some((HOSTILE, self.now));
            }
            Event::Betrayed { by: ME, ally } => {
                // Nobody minds betraying a traitor.
                let price = if self.world.is_traitor(ME) { " and are a traitor for 30s" } else { "" };
                self.write(WARNING, format!("You betrayed {}{price}", name(ally)));
            }
            Event::Expired { a, b } if a == ME || b == ME => {
                let other = name(if a == ME { b } else { a });
                self.write(INK, format!("Your alliance with {other} ended"));
            }
            Event::Gift { from, to: ME, troops: sent, gold } => {
                let what = if sent > 0 {
                    format!("{} troops", troops(sent))
                } else {
                    format!("{} gold", short(gold))
                };
                self.write(ALLIED, format!("{} sent you {what}", name(from)));
            }
            Event::Targeted { by, who } if self.world.allied(by, ME) => {
                self.write(INK, format!("{} wants help against {}", name(by), name(who)));
            }
            _ => {}
        }
    }
}
