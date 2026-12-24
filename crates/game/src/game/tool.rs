//! What the player can use: buildings, ships, nukes and actions.

use sim::{Kind, Order, Rules, Ship, Weapon, World};

use crate::ui::paint::Icon;

use super::{Game, ME};

/// What the next click on the map places, or an action that happens at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Build(Kind),
    Warship(Ship),
    Nuke(Weapon),
    Act(u8),
}

impl Tool {
    /// Those of the base game, in the order of the buttons and their number keys.
    pub const ALL: [Self; 10] = [
        Self::Build(Kind::CITY),
        Self::Build(Kind::FACTORY),
        Self::Build(Kind::PORT),
        Self::Build(Kind::POST),
        Self::Build(Kind::SILO),
        Self::Build(Kind::SAM),
        Self::Warship(Ship::WARSHIP),
        Self::Nuke(Weapon::ATOM),
        Self::Nuke(Weapon::HYDROGEN),
        Self::Nuke(Weapon::MIRV),
    ];

    /// What mods add, after those.
    pub fn added(rules: &Rules) -> Vec<Self> {
        let new = |base: usize, all: usize| (base..all).map(|i| i as u8);
        let base = |of: fn(Self) -> bool| Self::ALL.into_iter().filter(|&t| of(t)).count();
        let kinds =
            new(base(|t| matches!(t, Self::Build(_))), rules.buildings.len()).map(|i| Self::Build(Kind(i)));
        let ships =
            new(base(|t| matches!(t, Self::Warship(_))), rules.ships.len()).map(|i| Self::Warship(Ship(i)));
        // The base game also has the warhead, which isn't sold.
        let nukes = new(Weapon::WARHEAD.index() + 1, rules.nukes.len()).map(Weapon);
        let nukes = nukes.filter(|&w| rules[w].sold).map(Self::Nuke);
        kinds.chain(ships).chain(nukes).chain(new(0, rules.actions.len()).map(Self::Act)).collect()
    }

    /// Its name, what it does and its icon.
    pub fn words(self, rules: &Rules) -> (&str, &str, Icon) {
        let (name, about, icon) = match self {
            Self::Build(kind) => (&rules[kind].name, &rules[kind].about, &rules[kind].icon),
            Self::Warship(ship) => (&rules[ship].name, &rules[ship].about, &rules[ship].icon),
            Self::Nuke(weapon) => (&rules[weapon].name, &rules[weapon].about, &rules[weapon].icon),
            Self::Act(i) => {
                let action = &rules.actions[i as usize];
                (&action.name, &action.about, &action.icon)
            }
        };
        (name, about, Icon::named(icon))
    }

    pub fn price(self, world: &World) -> u64 {
        match self {
            Self::Build(kind) => world.price(ME, kind),
            Self::Warship(ship) => world.warship_price(ME, ship),
            Self::Nuke(weapon) => world.weapon_price(weapon),
            Self::Act(action) => world.action_price(ME, action),
        }
    }

    /// What has to be built before this can be used, if anything.
    pub fn needs(self, world: &World) -> Option<&'static str> {
        match self {
            Self::Warship(_) if !world.has(ME, |b| b.harbor) => Some("Needs a port"),
            Self::Nuke(_) if !world.has(ME, |b| b.launches) => Some("Needs a missile silo"),
            _ => None,
        }
    }

    /// The order a click at the tile gives, and the tile it's about, or why there is none.
    /// `new` builds next to a building of the same kind instead of upgrading it.
    pub fn place(self, game: &Game, at: u32, new: bool) -> Result<(Order, u32), &'static str> {
        let world = &game.world;
        match self {
            Self::Build(kind) => {
                let mine = world.buildings.iter().filter(|b| b.kind == kind && world.owner(b.at) == ME);
                let near = mine
                    .filter(|b| world.rules[kind].highest_level.is_none_or(|most| b.level < most))
                    .filter(|b| world.distance(b.at, at) < world.rules.game.building_gap.pow(2));
                if let Some(b) = near.min_by_key(|b| world.distance(b.at, at)).filter(|_| !new) {
                    return world
                        .can_upgrade(ME, b.at)
                        .map(|()| (Order::Upgrade { player: ME, at: b.at }, b.at));
                }
                world.can_build(ME, kind, at).map(|site| (Order::Build { player: ME, kind, at: site }, site))
            }
            Self::Warship(kind) => {
                world.can_buy_warship(ME, kind, at).map(|_| (Order::Warship { player: ME, kind, at }, at))
            }
            Self::Nuke(weapon) => {
                world.can_nuke(ME, weapon, at).map(|_| (Order::Nuke { player: ME, weapon, at }, at))
            }
            Self::Act(action) => {
                world.can_aim(ME, action, at).map(|()| (Order::Act { player: ME, action, at }, at))
            }
        }
    }
}
