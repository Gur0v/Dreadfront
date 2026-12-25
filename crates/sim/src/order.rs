//! What players can do, and what they hear about.

use crate::{Kind, Ship, Weapon};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// Start on the free land around `at`.
    Spawn {
        player: u32,
        at: u32,
    },
    /// Send troops into land owned by `target`, or free land for [`tile::NOBODY`].
    Attack {
        player: u32,
        target: u32,
        troops: u64,
    },
    /// Call an attack off.
    Retreat {
        player: u32,
        target: u32,
    },
    /// Ship troops to the coast nearest `to`, and attack from there.
    Boat {
        player: u32,
        to: u32,
        troops: u64,
    },
    /// Turn a boat around.
    Recall {
        player: u32,
        boat: u32,
    },
    Build {
        player: u32,
        kind: Kind,
        at: u32,
    },
    /// Add a level to the building on the tile.
    Upgrade {
        player: u32,
        at: u32,
    },
    Demolish {
        player: u32,
        at: u32,
    },
    Nuke {
        player: u32,
        weapon: Weapon,
        at: u32,
    },
    /// Buy a warship to patrol around `at`.
    Warship {
        player: u32,
        kind: Ship,
        at: u32,
    },
    MoveWarship {
        player: u32,
        ship: u32,
        at: u32,
    },
    /// Ask for an alliance, accept one, or ask to extend it.
    Ally {
        player: u32,
        with: u32,
    },
    Refuse {
        player: u32,
        from: u32,
    },
    Betray {
        player: u32,
        ally: u32,
    },
    Give {
        player: u32,
        to: u32,
        troops: u64,
        gold: u64,
    },
    Embargo {
        player: u32,
        on: u32,
        stop: bool,
    },
    /// Point an enemy out to allies.
    Target {
        player: u32,
        who: u32,
    },
    /// Buy an action, by its place in [`Rules::actions`](crate::Rules::actions). Those that need
    /// no aim ignore the tile.
    Act {
        player: u32,
        action: u8,
        at: u32,
    },
    /// Press a button that a mod's code put on a panel.
    Press {
        player: u32,
        /// The mod's place in [`World::scripts`](crate::World::scripts).
        script: u8,
        button: u32,
    },
}

/// Something the players should see or hear about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Attacked {
        by: u32,
        target: u32,
        troops: u64,
    },
    Conquered {
        winner: u32,
        loser: u32,
        gold: u64,
    },
    Income {
        player: u32,
        at: u32,
        gold: u64,
    },
    Launched {
        by: u32,
        weapon: Weapon,
        at: u32,
    },
    Blast {
        by: u32,
        /// Whose land it hit.
        of: u32,
        weapon: Weapon,
        at: u32,
    },
    /// Whose building shot down whose nuke.
    Intercepted {
        at: u32,
        by: u32,
        of: u32,
    },
    BuildingStarted {
        by: u32,
        kind: Kind,
        at: u32,
    },
    /// Razed by whoever took the land or launched the nuke.
    BuildingLost {
        kind: Kind,
        at: u32,
        by: u32,
        of: u32,
    },
    BuildingTaken {
        kind: Kind,
        at: u32,
        by: u32,
        of: u32,
    },
    /// A boat or a warship.
    ShipLost {
        at: u32,
        by: u32,
        of: u32,
    },
    Asked {
        from: u32,
        to: u32,
    },
    Allied {
        a: u32,
        b: u32,
    },
    Refused {
        by: u32,
        from: u32,
    },
    Betrayed {
        by: u32,
        ally: u32,
    },
    Expired {
        a: u32,
        b: u32,
    },
    Gift {
        from: u32,
        to: u32,
        troops: u64,
        gold: u64,
    },
    /// Someone bought an action, and where they aimed it.
    Acted {
        by: u32,
        action: u8,
        at: Option<u32>,
    },
    Targeted {
        by: u32,
        who: u32,
    },
    Won {
        player: u32,
    },
}
