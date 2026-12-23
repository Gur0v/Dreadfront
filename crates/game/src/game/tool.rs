//! What the player can hold: buildings, ships and nukes.
use sim::{Kind, Order, Weapon, World};

use super::{Game, ME};

/// What the next click on the map places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Build(Kind),
    Warship,
    Nuke(Weapon),
}

impl Tool {
    /// In the order of the buttons and their number keys.
    pub const ALL: [Tool; 10] = [
        Tool::Build(Kind::City),
        Tool::Build(Kind::Factory),
        Tool::Build(Kind::Port),
        Tool::Build(Kind::Post),
        Tool::Build(Kind::Silo),
        Tool::Build(Kind::Sam),
        Tool::Warship,
        Tool::Nuke(Weapon::Atom),
        Tool::Nuke(Weapon::Hydrogen),
        Tool::Nuke(Weapon::Mirv),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Build(Kind::City) => "City",
            Tool::Build(Kind::Factory) => "Factory",
            Tool::Build(Kind::Port) => "Port",
            Tool::Build(Kind::Post) => "Defence post",
            Tool::Build(Kind::Silo) => "Missile silo",
            Tool::Build(Kind::Sam) => "SAM launcher",
            Tool::Warship => "Warship",
            Tool::Nuke(Weapon::Atom) => "Atom bomb",
            Tool::Nuke(Weapon::Hydrogen) => "Hydrogen bomb",
            Tool::Nuke(_) => "MIRV",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Tool::Build(Kind::City) => "Room for 25K more troops",
            Tool::Build(Kind::Factory) => "Lays rails and sends trains that earn gold",
            Tool::Build(Kind::Port) => "Sends trade ships that earn gold",
            Tool::Build(Kind::Post) => "Makes land around it hard to take",
            Tool::Build(Kind::Silo) => "Launches nukes",
            Tool::Build(Kind::Sam) => "Shoots down nukes in range",
            Tool::Warship => "Sinks boats and captures trade ships",
            Tool::Nuke(Weapon::Atom) => "Small blast",
            Tool::Nuke(Weapon::Hydrogen) => "Huge blast",
            Tool::Nuke(_) => "Splits over one player's land",
        }
    }

    pub fn price(self, world: &World) -> u64 {
        match self {
            Tool::Build(kind) => world.price(ME, kind),
            Tool::Warship => world.warship_price(ME),
            Tool::Nuke(weapon) => world.weapon_price(weapon),
        }
    }

    /// What has to be built before this can be used.
    pub fn needs(self) -> Option<Kind> {
        match self {
            Tool::Build(_) => None,
            Tool::Warship => Some(Kind::Port),
            Tool::Nuke(_) => Some(Kind::Silo),
        }
    }

    /// The order a click at the tile gives, and the tile it's about, or why there is none.
    /// `new` builds next to a building of the same kind instead of upgrading it.
    pub fn place(self, game: &Game, at: u32, new: bool) -> Result<(Order, u32), &'static str> {
        let world = &game.world;
        match self {
            Tool::Build(kind) => {
                let mine = world.buildings.iter().filter(|b| b.kind == kind && world.owner(b.at) == ME);
                let near = mine.filter(|b| kind != Kind::Post && world.distance(b.at, at) < 15 * 15);
                if let Some(b) = near.min_by_key(|b| world.distance(b.at, at)).filter(|_| !new) {
                    return world
                        .can_upgrade(ME, b.at)
                        .map(|()| (Order::Upgrade { player: ME, at: b.at }, b.at));
                }
                world.can_build(ME, kind, at).map(|site| (Order::Build { player: ME, kind, at: site }, site))
            }
            Tool::Warship => world.can_buy_warship(ME, at).map(|_| (Order::Warship { player: ME, at }, at)),
            Tool::Nuke(weapon) => world
                .can_nuke(ME, weapon, at)
                .map(|_| (Order::Nuke { player: ME, weapon, at, flip: game.flip }, at)),
        }
    }
}
