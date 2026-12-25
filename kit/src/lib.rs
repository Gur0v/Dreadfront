//! Everything a mod's WebAssembly can do in Dreadfront, for mods written in Rust.
//!
//! Write a type that implements [`Mod`], and name it in [`play!`]. It lives as long as the match,
//! so its fields are where a mod remembers things.
//!
//! Players have numbers from 1 to [`players`]; [`NOBODY`] is free land, or everyone where a message
//! goes. Tiles are numbered row by row: `y * width() + x`.

pub use tile::{NOBODY, height, is_land, owner};

/// The functions of the game, as WebAssembly sees them.
mod raw {
    #[link(wasm_import_module = "game")]
    unsafe extern "C" {
        pub safe fn tick() -> u32;
        pub safe fn width() -> u32;
        pub safe fn height() -> u32;
        pub safe fn players() -> u32;
        pub safe fn player(id: u32, what: u32) -> i64;
        pub safe fn tile(at: u32) -> u32;
        pub fn tiles(from: u32, len: u32, to: *mut u32);
        pub safe fn count(list: u32) -> u32;
        pub safe fn thing(list: u32, i: u32, what: u32) -> i64;
        pub safe fn allied(a: u32, b: u32) -> u32;
        pub safe fn touches(a: u32, b: u32) -> u32;
        pub fn find(list: u32, name: *const u8, len: usize) -> i32;
        pub safe fn random(sides: u32) -> u32;
        pub safe fn give_troops(player: u32, troops: i64);
        pub safe fn give_gold(player: u32, gold: i64);
        pub safe fn boost(player: u32, stat: u32, times: f64, seconds: f64);
        pub safe fn give_building(player: u32, kind: u32, at: u32) -> u32;
        pub safe fn remove_building(at: u32) -> u32;
        pub safe fn give_warship(player: u32, kind: u32, at: u32) -> u32;
        pub safe fn set_allied(a: u32, b: u32, allied: u32) -> u32;
        pub safe fn strike(by: u32, weapon: u32, at: u32) -> u32;
        pub safe fn hand_over(at: u32, player: u32) -> u32;
        pub safe fn order(what: u32, player: u32, a: i64, b: i64, c: i64);
        pub safe fn win(player: u32);
        pub fn say(player: u32, text: *const u8, len: usize);
        pub fn sound(player: u32, name: *const u8, len: usize);
        pub fn mark(
            player: u32,
            at: u32,
            icon: *const u8,
            icon_len: usize,
            text: *const u8,
            len: usize,
            seconds: f64,
        );
        pub fn panel_text(text: *const u8, len: usize);
        pub fn panel_value(name: *const u8, len: usize, value: *const u8, value_len: usize);
        pub fn panel_bar(name: *const u8, len: usize, full: f64);
        pub fn panel_button(button: u32, name: *const u8, len: usize);
        pub fn panel_show(player: u32, title: *const u8, len: usize);
        pub fn log(text: *const u8, len: usize);
    }
}

/// What a mod does and when. Leave out what it doesn't need.
#[expect(unused_variables, reason = "the names say what they are")]
pub trait Mod: Default {
    /// Once, as the match begins.
    fn start(&mut self) {}
    /// Ten times a second.
    fn tick(&mut self) {}
    /// After something happened.
    fn event(&mut self, event: Event) {}
    /// A person gave an order, and it's about to be carried out. `false` turns it down.
    fn order(&mut self, player: u32, order: Order) -> bool {
        true
    }
    /// A player pressed one of the mod's buttons.
    fn press(&mut self, player: u32, button: u32) {}
}

/// Makes a type the mod's code: `kit::play!(MyMod);`
#[macro_export]
macro_rules! play {
    ($mod:ty) => {
        thread_local! {
            static MOD: std::cell::RefCell<$mod> = std::cell::RefCell::default();
        }

        fn run<T>(run: impl FnOnce(&mut $mod) -> T) -> T {
            MOD.with_borrow_mut(run)
        }

        #[unsafe(no_mangle)]
        extern "C" fn start() {
            $crate::log_crashes();
            run(|m| $crate::Mod::start(m));
        }

        #[unsafe(no_mangle)]
        extern "C" fn tick() {
            run(|m| $crate::Mod::tick(m));
        }

        #[unsafe(no_mangle)]
        extern "C" fn event(when: u32, by: u32, target: u32, at: i32, what: i64) {
            if let Some(when) = $crate::When::from_number(when) {
                let (at, what) = (u32::try_from(at).ok(), what as u64);
                run(|m| $crate::Mod::event(m, $crate::Event { when, by, target, at, what }));
            }
        }

        #[unsafe(no_mangle)]
        extern "C" fn order(what: u32, player: u32, a: i64, b: i64, c: i64) -> i32 {
            let order = $crate::Order::from_numbers(what, a, b, c);
            order.is_none_or(|order| run(|m| $crate::Mod::order(m, player, order))) as i32
        }

        #[unsafe(no_mangle)]
        extern "C" fn press(player: u32, button: u32) {
            run(|m| $crate::Mod::press(m, player, button));
        }
    };
}

/// Writes why the mod crashed to the terminal the game was started from.
pub fn log_crashes() {
    std::panic::set_hook(Box::new(|crash| log(&crash.to_string())));
}

/// Something that happened in the match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub when: When,
    /// Who did it, and to whom. [`NOBODY`] if there is no one.
    pub by: u32,
    pub target: u32,
    pub at: Option<u32>,
    /// The number of the building, nuke or action, the troops of an attack, or the gold of a
    /// conquest.
    pub what: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum When {
    Attack = 2,
    Conquest,
    Launch,
    Blast,
    Intercept,
    ShipSunk,
    BuildingStarted,
    BuildingLost,
    BuildingTaken,
    Alliance,
    Betrayal,
    Gift,
    /// Someone bought an action from `rules.toml`. With an empty `does`, the code decides what it
    /// does.
    Action,
    AllianceEnded,
}

impl When {
    pub fn from_number(n: u32) -> Option<Self> {
        use When::*;
        let all = [
            Attack,
            Conquest,
            Launch,
            Blast,
            Intercept,
            ShipSunk,
            BuildingStarted,
            BuildingLost,
            BuildingTaken,
            Alliance,
            Betrayal,
            Gift,
            Action,
            AllianceEnded,
        ];
        all.into_iter().find(|w| *w as u32 == n)
    }
}

// --- What there is ---

/// Tenths of a second since the match began.
pub fn tick() -> u32 {
    raw::tick()
}

pub fn width() -> u32 {
    raw::width()
}

/// How many rows of tiles the map has.
pub fn rows() -> u32 {
    raw::height()
}

/// How many players there were at the start. They keep their numbers.
pub fn players() -> u32 {
    raw::players()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Human,
    Nation,
    Tribe,
}

/// A player as they are right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    pub id: u32,
    pub troops: u64,
    pub gold: u64,
    /// How much land they have. Without any, they're out.
    pub tiles: u64,
    pub most_troops: u64,
    pub role: Role,
    /// Where they started.
    pub home: u32,
    /// The middle of their land.
    pub center: Option<u32>,
}

pub fn player(id: u32) -> Player {
    let ask = |what| raw::player(id, what);
    Player {
        id,
        troops: ask(0) as u64,
        gold: ask(1) as u64,
        tiles: ask(2) as u64,
        most_troops: ask(3) as u64,
        role: match ask(4) {
            0 => Role::Human,
            1 => Role::Nation,
            _ => Role::Tribe,
        },
        home: ask(5) as u32,
        center: u32::try_from(ask(6)).ok(),
    }
}

/// The players that still have land. Asking for hundreds of them costs time, so don't do it in every
/// tick if you can help it.
pub fn alive() -> impl Iterator<Item = Player> {
    (1..=players()).map(player).filter(|p| p.tiles > 0)
}

/// A tile. [`owner`], [`is_land`] and [`height`] say what's on it.
pub fn tile(at: u32) -> u32 {
    raw::tile(at)
}

/// Many tiles in a row at once, which is much faster.
pub fn tiles(from: u32, to: &mut [u32]) {
    // SAFETY: The game writes exactly this many.
    unsafe { raw::tiles(from, to.len() as u32, to.as_mut_ptr()) }
}

pub fn allied(a: u32, b: u32) -> bool {
    raw::allied(a, b) != 0
}

/// Whether a player's land borders on someone else's, or on free land with [`NOBODY`].
pub fn touches(player: u32, other: u32) -> bool {
    raw::touches(player, other) != 0
}

/// From 0 up to `sides`. Everyone in the match gets the same.
pub fn random(sides: u32) -> u32 {
    raw::random(sides)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// `more` is its level, `last` is 1 once it's built.
    Buildings,
    /// `more` is its number for orders, `last` its health.
    Warships,
    /// `more` is its number for orders, `last` its troops.
    Boats,
    /// `more` is its number, `last` the tile of the port it sails to.
    TradeShips,
    /// `at` is where it will land, `more` where it comes from, `last` the tick it lands.
    Nukes,
    Trains,
    /// `more` is who is attacked, `last` the troops. It has no `at`.
    Attacks,
}

/// Something on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thing {
    pub player: u32,
    pub at: Option<u32>,
    /// Which building, ship or nuke; see [`building`], [`ship`] and [`nuke`].
    pub kind: u32,
    pub more: i64,
    pub last: i64,
}

pub fn things(list: List) -> impl Iterator<Item = Thing> {
    let list = list as u32;
    (0..raw::count(list)).map(move |i| {
        let ask = |what| raw::thing(list, i, what);
        Thing {
            player: ask(0) as u32,
            at: u32::try_from(ask(1)).ok(),
            kind: ask(2) as u32,
            more: ask(3),
            last: ask(4),
        }
    })
}

fn find(list: u32, name: &str) -> Option<u32> {
    // SAFETY: The game only reads the text, as with all below.
    u32::try_from(unsafe { raw::find(list, name.as_ptr(), name.len()) }).ok()
}

/// The number of a building by its name in the rules, such as `"city"`.
pub fn building(name: &str) -> Option<u32> {
    find(0, name)
}

pub fn ship(name: &str) -> Option<u32> {
    find(1, name)
}

pub fn nuke(name: &str) -> Option<u32> {
    find(2, name)
}

pub fn action(name: &str) -> Option<u32> {
    find(3, name)
}

// --- What a mod can do ---

/// Adds troops as far as there's room, or takes them away.
pub fn give_troops(player: u32, troops: i64) {
    raw::give_troops(player, troops);
}

pub fn give_gold(player: u32, gold: i64) {
    raw::give_gold(player, gold);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Growth,
    MostTroops,
    Income,
    Attack,
    Defense,
    Speed,
}

/// Multiplies something about a player for a while.
pub fn boost(player: u32, stat: Stat, times: f64, seconds: f64) {
    raw::boost(player, stat as u32, times, seconds);
}

/// Starts a building for free near a tile. Whether there was room.
pub fn give_building(player: u32, building: u32, at: u32) -> bool {
    raw::give_building(player, building, at) != 0
}

/// Takes a building off the map. Whether there was one.
pub fn remove_building(at: u32) -> bool {
    raw::remove_building(at) != 0
}

/// Puts a warship on open water for free. Whether that was possible.
pub fn give_warship(player: u32, ship: u32, at: u32) -> bool {
    raw::give_warship(player, ship, at) != 0
}

/// Makes two players allies or ends that, without anyone being a traitor. Whether it changed.
pub fn set_allied(a: u32, b: u32, allied: bool) -> bool {
    raw::set_allied(a, b, allied.into()) != 0
}

/// Sets a nuke off on a tile at once. At most 20 in a tick.
pub fn strike(by: u32, nuke: u32, at: u32) -> bool {
    raw::strike(by, nuke, at) != 0
}

/// Gives a tile of land to a player, or to [`NOBODY`].
pub fn hand_over(at: u32, player: u32) -> bool {
    raw::hand_over(at, player) != 0
}

/// Ends the match.
pub fn win(player: u32) {
    raw::win(player);
}

/// What players do themselves. An order that isn't possible does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Attack { target: u32, troops: u64 },
    Retreat { target: u32 },
    Boat { to: u32, troops: u64 },
    Recall { boat: u32 },
    Build { building: u32, at: u32 },
    Upgrade { at: u32 },
    Demolish { at: u32 },
    Nuke { nuke: u32, at: u32 },
    Warship { ship: u32, at: u32 },
    MoveWarship { ship: u32, at: u32 },
    Ally { with: u32 },
    Refuse { from: u32 },
    Betray { ally: u32 },
    Give { to: u32, troops: u64, gold: u64 },
    Embargo { on: u32, stop: bool },
    Target { who: u32 },
    Act { action: u32, at: u32 },
}

impl Order {
    /// What the numbers of an order mean, as [`order`] writes them.
    pub fn from_numbers(what: u32, a: i64, b: i64, c: i64) -> Option<Self> {
        let n = |n: i64| n as u32;
        let big = |n: i64| n as u64;
        Some(match what {
            0 => Self::Attack { target: n(a), troops: big(b) },
            1 => Self::Retreat { target: n(a) },
            2 => Self::Boat { to: n(a), troops: big(b) },
            3 => Self::Recall { boat: n(a) },
            4 => Self::Build { building: n(a), at: n(b) },
            5 => Self::Upgrade { at: n(a) },
            6 => Self::Demolish { at: n(a) },
            7 => Self::Nuke { nuke: n(a), at: n(b) },
            8 => Self::Warship { ship: n(a), at: n(b) },
            9 => Self::MoveWarship { ship: n(a), at: n(b) },
            10 => Self::Ally { with: n(a) },
            11 => Self::Refuse { from: n(a) },
            12 => Self::Betray { ally: n(a) },
            13 => Self::Give { to: n(a), troops: big(b), gold: big(c) },
            14 => Self::Embargo { on: n(a), stop: b != 0 },
            15 => Self::Target { who: n(a) },
            16 => Self::Act { action: n(a), at: n(b) },
            _ => return None,
        })
    }
}

pub fn order(player: u32, order: Order) {
    let n = i64::from;
    let big = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    let (what, a, b, c) = match order {
        Order::Attack { target, troops } => (0, n(target), big(troops), 0),
        Order::Retreat { target } => (1, n(target), 0, 0),
        Order::Boat { to, troops } => (2, n(to), big(troops), 0),
        Order::Recall { boat } => (3, n(boat), 0, 0),
        Order::Build { building, at } => (4, n(building), n(at), 0),
        Order::Upgrade { at } => (5, n(at), 0, 0),
        Order::Demolish { at } => (6, n(at), 0, 0),
        Order::Nuke { nuke, at } => (7, n(nuke), n(at), 0),
        Order::Warship { ship, at } => (8, n(ship), n(at), 0),
        Order::MoveWarship { ship, at } => (9, n(ship), n(at), 0),
        Order::Ally { with } => (10, n(with), 0, 0),
        Order::Refuse { from } => (11, n(from), 0, 0),
        Order::Betray { ally } => (12, n(ally), 0, 0),
        Order::Give { to, troops, gold } => (13, n(to), big(troops), big(gold)),
        Order::Embargo { on, stop } => (14, n(on), stop.into(), 0),
        Order::Target { who } => (15, n(who), 0, 0),
        Order::Act { action, at } => (16, n(action), n(at), 0),
    };
    raw::order(what, player, a, b, c);
}

// --- What players see and hear ---

/// The name of a player for any text below. The game puts the right one in.
pub fn name(player: u32) -> String {
    format!("{{{player}}}")
}

/// Writes a line in the log of a player, or of everyone if that's [`NOBODY`].
pub fn say(player: u32, text: &str) {
    // SAFETY: See `find`.
    unsafe { raw::say(player, text.as_ptr(), text.len()) }
}

/// Plays one of the files in the mod's folder `sounds`, by its name without the ending.
pub fn sound(player: u32, name: &str) {
    // SAFETY: See `find`.
    unsafe { raw::sound(player, name.as_ptr(), name.len()) }
}

/// Puts an icon on the map for a player, or for everyone if that's [`NOBODY`].
pub fn mark(player: u32, at: u32, icon: &str, text: &str, seconds: f64) {
    // SAFETY: See `find`.
    unsafe {
        raw::mark(player, at, icon.as_ptr(), icon.len(), text.as_ptr(), text.len(), seconds);
    }
}

/// Writes to the terminal the game was started from.
pub fn log(text: &str) {
    // SAFETY: See `find`.
    unsafe { raw::log(text.as_ptr(), text.len()) }
}

/// What's in a panel. Each call adds a line; there can be 12.
#[derive(Default)]
#[must_use = "it only shows once you call `show`"]
pub struct Panel(());

impl Panel {
    pub fn new() -> Self {
        Self(())
    }

    pub fn text(self, text: &str) -> Self {
        // SAFETY: See `find`.
        unsafe { raw::panel_text(text.as_ptr(), text.len()) }
        self
    }

    pub fn value(self, name: &str, value: &str) -> Self {
        // SAFETY: See `find`.
        unsafe { raw::panel_value(name.as_ptr(), name.len(), value.as_ptr(), value.len()) }
        self
    }

    /// `full` is from 0 to 1.
    pub fn bar(self, name: &str, full: f64) -> Self {
        // SAFETY: See `find`.
        unsafe { raw::panel_bar(name.as_ptr(), name.len(), full) }
        self
    }

    /// The number comes back in [`Mod::press`].
    pub fn button(self, button: u32, name: &str) -> Self {
        // SAFETY: See `find`.
        unsafe { raw::panel_button(button, name.as_ptr(), name.len()) }
        self
    }

    /// Shows it to a player in place of the mod's last one. An empty one takes that away.
    pub fn show(self, player: u32, title: &str) {
        // SAFETY: See `find`.
        unsafe { raw::panel_show(player, title.as_ptr(), title.len()) }
    }
}
