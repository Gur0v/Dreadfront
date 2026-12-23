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
    pub const ALL: [Self; 10] = [
        Self::Build(Kind::City),
        Self::Build(Kind::Factory),
        Self::Build(Kind::Port),
        Self::Build(Kind::Post),
        Self::Build(Kind::Silo),
        Self::Build(Kind::Sam),
        Self::Warship,
        Self::Nuke(Weapon::Atom),
        Self::Nuke(Weapon::Hydrogen),
        Self::Nuke(Weapon::Mirv),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Build(Kind::City) => "City",
            Self::Build(Kind::Factory) => "Factory",
            Self::Build(Kind::Port) => "Port",
            Self::Build(Kind::Post) => "Defence post",
            Self::Build(Kind::Silo) => "Missile silo",
            Self::Build(Kind::Sam) => "SAM launcher",
            Self::Warship => "Warship",
            Self::Nuke(Weapon::Atom) => "Atom bomb",
            Self::Nuke(Weapon::Hydrogen) => "Hydrogen bomb",
            Self::Nuke(_) => "MIRV",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Build(Kind::City) => "Room for 25K more troops",
            Self::Build(Kind::Factory) => "Lays rails and sends trains that earn gold",
            Self::Build(Kind::Port) => "Sends trade ships that earn gold",
            Self::Build(Kind::Post) => "Makes land around it hard to take",
            Self::Build(Kind::Silo) => "Launches nukes",
            Self::Build(Kind::Sam) => "Shoots down nukes in range",
            Self::Warship => "Sinks boats and captures trade ships",
            Self::Nuke(Weapon::Atom) => "Small blast",
            Self::Nuke(Weapon::Hydrogen) => "Huge blast",
            Self::Nuke(_) => "Splits over one player's land",
        }
    }

    pub fn price(self, world: &World) -> u64 {
        match self {
            Self::Build(kind) => world.price(ME, kind),
            Self::Warship => world.warship_price(ME),
            Self::Nuke(weapon) => world.weapon_price(weapon),
        }
    }

    /// What has to be built before this can be used.
    pub fn needs(self) -> Option<Kind> {
        match self {
            Self::Build(_) => None,
            Self::Warship => Some(Kind::Port),
            Self::Nuke(_) => Some(Kind::Silo),
        }
    }

    /// The order a click at the tile gives, and the tile it's about, or why there is none.
    /// `new` builds next to a building of the same kind instead of upgrading it.
    pub fn place(self, game: &Game, at: u32, new: bool) -> Result<(Order, u32), &'static str> {
        let world = &game.world;
        match self {
            Self::Build(kind) => {
                let mine = world.buildings.iter().filter(|b| b.kind == kind && world.owner(b.at) == ME);
                let near = mine.filter(|b| kind != Kind::Post && world.distance(b.at, at) < 15 * 15);
                if let Some(b) = near.min_by_key(|b| world.distance(b.at, at)).filter(|_| !new) {
                    return world
                        .can_upgrade(ME, b.at)
                        .map(|()| (Order::Upgrade { player: ME, at: b.at }, b.at));
                }
                world.can_build(ME, kind, at).map(|site| (Order::Build { player: ME, kind, at: site }, site))
            }
            Self::Warship => world.can_buy_warship(ME, at).map(|_| (Order::Warship { player: ME, at }, at)),
            Self::Nuke(weapon) => world
                .can_nuke(ME, weapon, at)
                .map(|_| (Order::Nuke { player: ME, weapon, at, flip: game.flip }, at)),
        }
    }
}
