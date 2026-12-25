//! The numbers a match goes by, and what each building, ship and nuke can do. They're in files:
//! the base game's in `mods/base/rules.toml`, and those of any mods on top.

use std::ops::Index;
use std::rc::Rc;

use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer};
use toml::{Table, Value};

use crate::effects::{Aim, Effect, EventRules, When};
use crate::formula::{Formula, Var};
use crate::{Role, TICKS_PER_SECOND, World};

const BASE: &str = include_str!("../../../mods/base/rules.toml");
/// Nobody has more troops or gold than this, and nothing costs more, so that sums always fit.
pub(crate) const MOST: u64 = 1_000_000_000_000;
/// More take a tick too long, and too much of a graphics card's memory.
pub const MOST_TILES: u32 = 4_194_304;
/// What the tile of any building that mods added says: which it is stands in
/// [`World::buildings`]. A tile has only three bits for it.
const MODDED: u32 = 7;

macro_rules! index {
    ($(#[$doc:meta])* $name:ident: $field:ident, $of:ident { $($id:ident = $i:literal,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u8);

        impl $name {
            $(pub const $id: Self = Self($i);)*

            pub const fn index(self) -> usize {
                self.0 as usize
            }
        }

        impl Index<$name> for Rules {
            type Output = $of;

            fn index(&self, i: $name) -> &$of {
                &self.$field[i.index()]
            }
        }
    };
}

index! {
    /// A kind of building: its place in [`Rules::buildings`].
    Kind: buildings, BuildingRules { CITY = 0, PORT = 1, FACTORY = 2, POST = 3, SILO = 4, SAM = 5, }
}
index! {
    /// A kind of warship: its place in [`Rules::ships`].
    Ship: ships, ShipRules { WARSHIP = 0, }
}
index! {
    /// A kind of nuke: its place in [`Rules::nukes`].
    Weapon: nukes, NukeRules { ATOM = 0, HYDROGEN = 1, MIRV = 2, WARHEAD = 3, }
}

/// What the constants above stand for. The AI counts on them, so they always come first.
const BUILDINGS: [&str; 6] = ["city", "port", "factory", "post", "silo", "sam"];
const SHIPS: [&str; 1] = ["warship"];
const NUKES: [&str; 4] = ["atom", "hydrogen", "mirv", "warhead"];

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct Rules {
    #[serde(rename = "match")]
    pub game: MatchRules,
    pub map: MapRules,
    pub troops: TroopRules,
    pub gold: GoldRules,
    pub players: PlayerRules,
    pub terrain: TerrainRules,
    #[serde(skip)]
    pub buildings: Vec<BuildingRules>,
    #[serde(skip)]
    pub ships: Vec<ShipRules>,
    #[serde(skip)]
    pub nukes: Vec<NukeRules>,
    #[serde(skip)]
    pub actions: Vec<ActionRules>,
    #[serde(skip)]
    pub events: Vec<EventRules>,
    #[serde(skip)]
    pub ids: Ids,
}

/// What the files call everything in the lists of [`Rules`].
#[derive(Clone, Debug, Default)]
pub struct Ids {
    pub buildings: Vec<String>,
    pub ships: Vec<String>,
    pub nukes: Vec<String>,
    pub actions: Vec<String>,
}

/// The map the game makes, unless a mod brings a picture of one.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct MapRules {
    pub width: u32,
    pub height: u32,
    /// Raises the land, or sinks it.
    pub land: i32,
    /// How large continents are, in percent.
    pub continents: u32,
    pub nations: usize,
    pub tribes: usize,
    /// The same map every time, unless it's `false`.
    #[serde(default, deserialize_with = "unless_false")]
    pub seed: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct MatchRules {
    pub win_share: u64,
    pub time_limit_minutes: f64,
    pub truce_seconds: f64,
    pub building_gap: u32,
    pub demolition_seconds: f64,
    pub boats: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct TroopRules {
    pub most: Formula,
    pub growth: Formula,
    pub lost_in_retreat: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct GoldRules {
    pub trade_ship: Formula,
    pub train_at_own: u64,
    pub train_at_ally: u64,
    pub train_at_other: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct PlayerRules {
    pub human: RoleRules,
    pub nation: RoleRules,
    pub tribe: RoleRules,
}

/// By difficulty.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct RoleRules {
    #[serde(deserialize_with = "by_difficulty")]
    pub start_troops: [u64; 4],
    #[serde(deserialize_with = "by_difficulty")]
    pub most_troops: [f64; 4],
    #[serde(deserialize_with = "by_difficulty")]
    pub growth: [f64; 4],
    #[serde(deserialize_with = "by_difficulty")]
    pub gold_per_second: [u64; 4],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct TerrainRules {
    pub plains: Ground,
    pub highland: Ground,
    pub mountain: Ground,
}

/// What a tile costs whoever takes it, before the odds.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct Ground {
    pub losses: f64,
    pub time: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct BuildingRules {
    pub name: String,
    pub about: String,
    pub icon: String,
    pub badge: Badge,
    pub price: Formula,
    /// Counts the levels of these, too, as `owned`.
    #[serde(default)]
    shares_price_with: Vec<String>,
    /// This kind and those.
    #[serde(skip)]
    pub priced: Vec<Kind>,
    pub build_seconds: f64,
    #[serde(default, deserialize_with = "unless_false")]
    pub highest_level: Option<u32>,
    #[serde(default)]
    pub razed_when_taken: bool,
    /// Each level is room for this many more troops.
    #[serde(default)]
    pub holds_troops: u64,
    /// Each level earns its owner this much.
    #[serde(default)]
    pub gold_per_second: u64,
    /// Stands on a coast, trades with other harbors, and is where warships come from.
    #[serde(default)]
    pub harbor: bool,
    #[serde(default, deserialize_with = "unless_false")]
    pub sends_trains: Option<Rails>,
    /// Trains go here and bring gold.
    #[serde(default)]
    pub pays_trains: bool,
    #[serde(default, deserialize_with = "unless_false")]
    pub guards: Option<Guards>,
    /// Each level is a tube for nukes, or one that shoots them down.
    #[serde(default)]
    pub launches: bool,
    #[serde(default, deserialize_with = "unless_false")]
    pub intercepts: Option<Intercepts>,
    #[serde(default)]
    pub reload_seconds: f64,
}

/// The shape behind a building's icon: how many corners, 0 for a circle, and its size next to a
/// city's.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct Badge {
    pub corners: u32,
    pub size: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct Rails {
    pub radius: u32,
}

/// How many times the troops and time a tile nearby costs attackers.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct Guards {
    pub radius: u32,
    pub losses: f64,
    pub time: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct Intercepts {
    range: Formula,
    /// Worked out for the first levels: the AI asks for it all the time.
    #[serde(skip)]
    ranges: Vec<u32>,
}

impl Intercepts {
    fn range(&self, level: u32) -> u32 {
        self.range.whole(&[(Var::Level, level as f64)]).min(1000) as u32
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct ShipRules {
    pub name: String,
    pub about: String,
    pub icon: String,
    pub price: Formula,
    pub health: f64,
    pub damage: f64,
    pub reload_seconds: f64,
    pub sight: u32,
    pub patrol: u32,
    pub speed: usize,
    /// Takes trade ships.
    #[serde(default)]
    pub captures: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct NukeRules {
    pub name: String,
    pub about: String,
    /// What someone hears is coming.
    #[serde(default = "a_nuke")]
    pub warning: String,
    pub icon: String,
    /// In tiles, for drawing it.
    pub size: f64,
    #[serde(default)]
    pub price: Formula,
    #[serde(default = "yes")]
    pub sold: bool,
    #[serde(default)]
    pub blast: Blast,
    #[serde(default = "ten")]
    pub speed: f64,
    /// Each tile hit kills the share of its owner's troops that so many tiles hold,
    #[serde(default)]
    pub kills_share: f64,
    /// and up to this many of those at home.
    #[serde(default)]
    pub kills_most: f64,
    #[serde(default)]
    pub draws_fire: bool,
    #[serde(default, deserialize_with = "unless_false")]
    splits: Option<Written>,
    /// Splits into others over the target's land. Nothing can shoot it down before, and its own
    /// blast and speed don't matter.
    #[serde(skip)]
    pub split: Option<Split>,
}

/// How far everything is hit, how far half of it is, and the allied tiles hit that end an alliance.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct Blast {
    pub all: u32,
    pub half: u32,
    pub betrayal: u32,
}

/// `splits` as in the file, before the name is looked up.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
struct Written {
    into: String,
    count: usize,
    spread: u32,
    gap: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Split {
    pub into: Weapon,
    pub count: usize,
    pub spread: u32,
    pub gap: u32,
}

/// Something a player can buy at any time.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct ActionRules {
    pub name: String,
    pub about: String,
    pub icon: String,
    #[serde(default)]
    pub price: Formula,
    #[serde(default)]
    pub cooldown_seconds: f64,
    #[serde(default)]
    pub aim: Aim,
    pub does: Vec<Effect>,
}

fn a_nuke() -> String {
    "a nuke".into()
}

const fn yes() -> bool {
    true
}

const fn ten() -> f64 {
    10.0
}

/// `false` where something is taken away, else what the setting is.
fn unless_false<'de, D: Deserializer<'de>, T: DeserializeOwned>(from: D) -> Result<Option<T>, D::Error> {
    match Value::deserialize(from)? {
        Value::Boolean(false) => Ok(None),
        value => value.try_into().map(Some).map_err(D::Error::custom),
    }
}

fn by_difficulty<'de, D: Deserializer<'de>, T: Deserialize<'de> + Copy>(from: D) -> Result<[T; 4], D::Error> {
    #[derive(Deserialize)]
    #[serde(
        untagged,
        expecting = "expected a number, whole for troops and gold, or four: for Easy, Medium, Hard and Impossible"
    )]
    enum Either<T> {
        One(T),
        Each([T; 4]),
    }
    Ok(match Either::deserialize(from)? {
        Either::One(n) => [n; 4],
        Either::Each(each) => each,
    })
}

/// Seconds in ticks. There are ten in one, so shorter times are rounded.
pub fn ticks(seconds: f64) -> u32 {
    (seconds * TICKS_PER_SECOND as f64).round() as u32
}

impl Kind {
    /// What a tile with this building says.
    pub const fn on_tile(self) -> u32 {
        if self.0 < BUILDINGS.len() as u8 { self.0 as u32 + 1 } else { MODDED }
    }
}

impl World {
    /// The kind of building on the tile.
    pub fn kind_at(&self, at: u32) -> Option<Kind> {
        match tile::building(self.tiles[at as usize]) {
            0 => None,
            MODDED => self.building(at).map(|b| b.kind),
            kind => Some(Kind(kind as u8 - 1)),
        }
    }
}

impl BuildingRules {
    pub fn build_ticks(&self) -> u32 {
        ticks(self.build_seconds)
    }

    pub fn reload_ticks(&self) -> u32 {
        ticks(self.reload_seconds)
    }

    /// Whether trains stop at it.
    pub(crate) const fn is_station(&self) -> bool {
        self.pays_trains || self.sends_trains.is_some()
    }

    pub(crate) const fn has_tubes(&self) -> bool {
        self.launches || self.intercepts.is_some()
    }

    /// How far it can shoot nukes down, 0 if it can't.
    pub fn range(&self, level: u32) -> u32 {
        let Some(i) = &self.intercepts else { return 0 };
        i.ranges.get(level as usize).copied().unwrap_or_else(|| i.range(level))
    }
}

/// The rules as written, to put mods on top of.
#[derive(Clone)]
pub struct Stack(Table);

impl Default for Stack {
    fn default() -> Self {
        Self(BASE.parse().expect("the base game's file is valid"))
    }
}

impl Stack {
    /// Puts a mod's file on top. Also returns which of the settings below it replaced; those it
    /// only scaled aren't among them.
    pub fn add(&mut self, file: &str) -> Result<Vec<String>, String> {
        let mut replaced = Vec::new();
        let file: Table = file.parse().map_err(|e: toml::de::Error| e.to_string().trim_end().to_owned())?;
        merge(&mut self.0, file, "", &mut replaced);
        Ok(replaced)
    }

    pub fn rules(&self) -> Result<Rules, String> {
        Rules::read(self.0.clone())
    }
}

/// Puts `new` into `old`, table by table.
fn merge(old: &mut Table, new: Table, path: &str, replaced: &mut Vec<String>) {
    for (key, new) in new {
        let path = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
        match (old.get_mut(&key), new) {
            (Some(Value::Table(old)), Value::Table(new)) => merge(old, new, &path, replaced),
            (Some(before), new) => {
                if let Some(changed) = new.as_str().and_then(|by| change(before, by)) {
                    *before = changed;
                } else {
                    *before = new;
                    replaced.push(path);
                }
            }
            (None, new) => {
                old.insert(key, new);
            }
        }
    }
}

/// What "x0.5", "+50" or "-50" makes of a number or a formula.
fn change(before: &Value, by: &str) -> Option<Value> {
    let (sign, digits) = (by.chars().next()?, by.get(1..)?);
    let sign = if sign == 'x' { '*' } else { sign };
    if !matches!(sign, '*' | '+' | '-')
        || digits.contains(|c: char| !c.is_ascii_digit() && c != '.' && c != '_')
    {
        return None;
    }
    let amount: f64 = digits.replace('_', "").parse().ok()?;
    let apply = |n: f64| match sign {
        '*' => n * amount,
        '+' => n + amount,
        _ => n - amount,
    };
    Some(match before {
        // Whole numbers stay whole.
        Value::Integer(n) => Value::Integer(apply(*n as f64).round() as i64),
        Value::Float(n) => Value::Float(apply(*n)),
        // Names and the like are only ever replaced.
        Value::String(text) if Formula::read(text).is_ok() => {
            Value::String(format!("({text}) {sign} {digits}"))
        }
        Value::Array(each) => Value::Array(each.iter().map(|n| change(n, by)).collect::<Option<_>>()?),
        _ => return None,
    })
}

const WHOLE: &str = "expected a whole number, 0 or more";

type Listed<T> = (Vec<String>, Vec<T>);

/// Takes a table such as `buildings` out, in the order of the file.
fn list<T: DeserializeOwned>(table: &mut Table, section: &str, first: &[&str]) -> Result<Listed<T>, String> {
    let mut entries = match table.remove(section) {
        None => Table::new(),
        Some(Value::Table(entries)) => entries,
        Some(_) => return Err(format!("`{section}` has to be a table")),
    };
    // A mod can take out what another one added.
    entries.retain(|_, entry| *entry != Value::Boolean(false));
    if !first.iter().enumerate().all(|(i, id)| entries.keys().nth(i).is_some_and(|k| k == id)) {
        return Err(format!("the base game's {section} can be changed, but not removed"));
    }
    if entries.len() > 60 {
        return Err(format!("there are more than 60 {section}"));
    }
    let mut listed = (Vec::new(), Vec::new());
    for (id, entry) in entries {
        let read = entry.try_into().map_err(|e| format!("{section}.{id}: {}", plain(&e)))?;
        listed.0.push(id);
        listed.1.push(read);
    }
    Ok(listed)
}

/// The message of an error on one line, without the words of programmers.
fn plain(error: &toml::de::Error) -> String {
    let message = error.to_string().split_whitespace().collect::<Vec<_>>().join(" ");
    // What stands between backticks comes from the file.
    let parts = message.split('`').enumerate().map(|(i, part)| {
        let meanings = [
            ("unknown field", "unknown setting"),
            ("missing field", "missing setting"),
            ("invalid type: ", ""),
            ("invalid value: ", ""),
            ("floating point", "number"),
            ("integer", "number"),
            ("string \"", "\""),
            ("expected u64", WHOLE),
            ("expected u32", WHOLE),
            ("expected usize", WHOLE),
            ("expected f64", "expected a number"),
            ("expected a boolean", "expected true or false"),
            ("boolean ", ""),
            ("expected a string", "expected text in quotes"),
        ];
        let part = part.to_owned();
        if i % 2 == 1 { part } else { meanings.iter().fold(part, |part, (from, to)| part.replace(from, to)) }
    });
    parts.collect::<Vec<_>>().join("`")
}

/// Says what's wrong unless the number is in range.
pub(crate) fn within<T: Copy + PartialOrd + std::fmt::Display>(
    n: T,
    least: T,
    most: T,
    what: &str,
) -> Result<(), String> {
    // Written so that it also catches what isn't a number.
    if n >= least && n <= most {
        Ok(())
    } else {
        Err(format!("{what} is {n}, but has to be from {least} to {most}"))
    }
}

pub(crate) fn knows(formula: &Formula, vars: &[Var], what: &str) -> Result<(), String> {
    match formula.stranger(vars) {
        Some(name) => Err(format!("{what} can't use `{name}`")),
        None => Ok(()),
    }
}

fn words(text: &str, most: usize, what: &str) -> Result<(), String> {
    if text.is_empty() || text.chars().count() > most || text.contains(char::is_control) {
        return Err(format!("{what} has to be one line of 1 to {most} letters"));
    }
    Ok(())
}

impl Rules {
    pub(crate) fn role(&self, role: Role) -> &RoleRules {
        match role {
            Role::Human => &self.players.human,
            Role::Nation => &self.players.nation,
            Role::Tribe => &self.players.tribe,
        }
    }

    pub fn base() -> Rc<Self> {
        Rc::new(Stack::default().rules().expect("the base game's rules are valid"))
    }

    fn read(mut table: Table) -> Result<Self, String> {
        let (kinds, buildings) = list::<BuildingRules>(&mut table, "buildings", &BUILDINGS)?;
        let (ship_keys, ships) = list::<ShipRules>(&mut table, "ships", &SHIPS)?;
        let (weapons, nukes) = list::<NukeRules>(&mut table, "nukes", &NUKES)?;
        let (action_keys, mut actions) = list::<ActionRules>(&mut table, "actions", &[])?;
        let (event_keys, mut events) = list::<EventRules>(&mut table, "events", &[])?;
        for (does, id) in (actions
            .iter_mut()
            .zip(&action_keys)
            .map(|(a, id)| (&mut a.does, format!("actions.{id}"))))
        .chain(events.iter_mut().zip(&event_keys).map(|(e, id)| (&mut e.does, format!("events.{id}"))))
        {
            for effect in does {
                effect.resolve(&kinds, &weapons).map_err(|why| format!("{id}: {why}"))?;
            }
        }
        let ids = Ids { buildings: kinds, ships: ship_keys, nukes: weapons, actions: action_keys };
        for (e, id) in events.iter_mut().zip(&event_keys) {
            e.resolve(&ids).map_err(|why| format!("events.{id}: {why}"))?;
        }
        let Ids { buildings: kinds, ships: ship_keys, nukes: weapons, actions: action_keys } = &ids;
        const REST: [&str; 6] = ["match", "map", "troops", "gold", "players", "terrain"];
        if let Some(unknown) = table.keys().find(|k| !REST.contains(&k.as_str())) {
            let known =
                [&REST[..], &["buildings", "ships", "nukes", "actions", "events"]].concat().join(", ");
            return Err(format!("unknown table `{unknown}`, expected one of {known}"));
        }
        let mut rules: Self = table.try_into().map_err(|e| plain(&e))?;
        (rules.buildings, rules.ships, rules.nukes, rules.actions) = (buildings, ships, nukes, actions);
        rules.events = events;

        for (i, b) in rules.buildings.iter_mut().enumerate() {
            b.priced = vec![Kind(i as u8)];
            for other in &b.shares_price_with {
                let Some(other) = kinds.iter().position(|k| k == other) else {
                    return Err(format!("buildings.{}: there is no building `{other}`", kinds[i]));
                };
                let other = Kind(other as u8);
                if !b.priced.contains(&other) {
                    b.priced.push(other);
                }
            }
        }
        for (i, n) in rules.nukes.iter_mut().enumerate() {
            let Some(s) = &n.splits else { continue };
            let Some(into) = weapons.iter().position(|w| *w == s.into) else {
                return Err(format!("nukes.{}: there is no nuke `{}`", weapons[i], s.into));
            };
            n.split = Some(Split { into: Weapon(into as u8), count: s.count, spread: s.spread, gap: s.gap });
        }
        rules.check()?;
        for (b, id) in rules.buildings.iter().zip(kinds) {
            b.check().map_err(|why| format!("buildings.{id}: {why}"))?;
        }
        for i in rules.buildings.iter_mut().filter_map(|b| b.intercepts.as_mut()) {
            i.ranges = (0..50).map(|level| i.range(level)).collect();
        }
        for (s, id) in rules.ships.iter().zip(ship_keys) {
            s.check().map_err(|why| format!("ships.{id}: {why}"))?;
        }
        for (n, id) in rules.nukes.iter().zip(weapons) {
            n.check(&rules.nukes).map_err(|why| format!("nukes.{id}: {why}"))?;
        }
        for (a, id) in rules.actions.iter().zip(action_keys) {
            a.check().map_err(|why| format!("actions.{id}: {why}"))?;
        }
        for (e, id) in rules.events.iter().zip(&event_keys) {
            e.check().map_err(|why| format!("events.{id}: {why}"))?;
        }
        rules.ids = ids;
        Ok(rules)
    }

    /// Mods are written by strangers: whatever is in them, a match must neither hang nor crash.
    fn check(&self) -> Result<(), String> {
        within(self.game.win_share, 1, 99, "match.win_share")?;
        within(self.game.time_limit_minutes, 1.0, 10_000.0, "match.time_limit_minutes")?;
        within(self.game.truce_seconds, 0.0, 36_000.0, "match.truce_seconds")?;
        // shortcut: with thousands of free buildings, ticks take nations that plan up to a second.
        // Make `bombard` faster if mods get there.
        within(self.game.building_gap, 10, 100, "match.building_gap")?;
        within(self.game.demolition_seconds, 0.1, 3600.0, "match.demolition_seconds")?;
        within(self.game.boats, 0, 100, "match.boats")?;
        let map = &self.map;
        within(map.width, 128, 4096, "map.width")?;
        within(map.height, 128, 4096, "map.height")?;
        within(map.width * map.height, 0, MOST_TILES, "map.width times map.height")?;
        within(map.land, -40, 40, "map.land")?;
        within(map.continents, 25, 400, "map.continents")?;
        within(map.nations, 0, 200, "map.nations")?;
        within(map.tribes, 0, 1000, "map.tribes")?;
        within(self.troops.lost_in_retreat, 0.0, 1.0, "troops.lost_in_retreat")?;
        knows(&self.troops.most, &[Var::Tiles], "troops.most")?;
        knows(&self.troops.growth, &[Var::Tiles, Var::Troops, Var::Most], "troops.growth")?;
        knows(&self.gold.trade_ship, &[Var::Distance], "gold.trade_ship")?;
        within(self.gold.train_at_own, 0, MOST, "gold.train_at_own")?;
        within(self.gold.train_at_ally, 0, MOST, "gold.train_at_ally")?;
        within(self.gold.train_at_other, 0, MOST, "gold.train_at_other")?;
        let PlayerRules { human, nation, tribe } = &self.players;
        for (role, name) in [(human, "human"), (nation, "nation"), (tribe, "tribe")] {
            for i in 0..4 {
                within(role.start_troops[i], 1, MOST, &format!("players.{name}.start_troops"))?;
                within(role.most_troops[i], 0.001, 1000.0, &format!("players.{name}.most_troops"))?;
                within(role.growth[i], 0.0, 1000.0, &format!("players.{name}.growth"))?;
                within(role.gold_per_second[i], 0, MOST, &format!("players.{name}.gold_per_second"))?;
            }
        }
        let TerrainRules { plains, highland, mountain } = &self.terrain;
        for (ground, name) in [(plains, "plains"), (highland, "highland"), (mountain, "mountain")] {
            within(ground.losses, 0.0, 1e6, &format!("terrain.{name}.losses"))?;
            within(ground.time, 0.1, 1e6, &format!("terrain.{name}.time"))?;
        }
        Ok(())
    }
}

impl BuildingRules {
    fn check(&self) -> Result<(), String> {
        words(&self.name, 24, "name")?;
        words(&self.about, 80, "about")?;
        knows(&self.price, &[Var::Owned], "price")?;
        within(self.build_seconds, 0.0, 3600.0, "build_seconds")?;
        within(self.highest_level.unwrap_or(1), 1, 1000, "highest_level")?;
        within(self.holds_troops, 0, MOST, "holds_troops")?;
        within(self.gold_per_second, 0, MOST, "gold_per_second")?;
        if self.badge.corners != 0 {
            within(self.badge.corners, 3, 12, "badge.corners")?;
        }
        within(self.badge.size, 0.5, 2.0, "badge.size")?;
        if let Some(rails) = self.sends_trains {
            within(rails.radius, 15, 200, "sends_trains.radius")?;
        }
        if let Some(guards) = self.guards {
            within(guards.radius, 1, 100, "guards.radius")?;
            within(guards.losses, 0.0, 1000.0, "guards.losses")?;
            within(guards.time, 0.01, 1000.0, "guards.time")?;
        }
        if let Some(i) = &self.intercepts {
            knows(&i.range, &[Var::Level], "intercepts.range")?;
        }
        if self.has_tubes() {
            within(self.reload_seconds, 0.1, 3600.0, "reload_seconds")?;
        }
        Ok(())
    }
}

impl ShipRules {
    fn check(&self) -> Result<(), String> {
        words(&self.name, 24, "name")?;
        words(&self.about, 80, "about")?;
        knows(&self.price, &[Var::Owned], "price")?;
        within(self.health, 1.0, 1e9, "health")?;
        within(self.damage, 0.0, 1e9, "damage")?;
        within(self.reload_seconds, 0.1, 3600.0, "reload_seconds")?;
        within(self.sight, 1, 500, "sight")?;
        within(self.patrol, 1, 500, "patrol")?;
        within(self.speed, 1, 10, "speed")
    }
}

impl NukeRules {
    fn check(&self, all: &[Self]) -> Result<(), String> {
        words(&self.name, 24, "name")?;
        words(&self.about, 80, "about")?;
        words(&self.warning, 24, "warning")?;
        knows(&self.price, &[Var::Launched], "price")?;
        within(self.size, 0.5, 10.0, "size")?;
        within(self.blast.half, 0, 200, "blast.half")?;
        within(self.blast.all, 0, self.blast.half, "blast.all")?;
        within(self.blast.betrayal, 0, 1_000_000, "blast.betrayal")?;
        within(self.speed, 3.0, 100.0, "speed")?;
        within(self.kills_share, 0.0, 1e6, "kills_share")?;
        within(self.kills_most, 0.0, MOST as f64, "kills_most")?;
        if let Some(split) = self.split {
            within(split.count, 1, 1000, "splits.count")?;
            within(split.spread, 1, 5000, "splits.spread")?;
            within(split.gap, 0, 5000, "splits.gap")?;
            let part = &all[split.into.index()];
            if part.split.is_some() {
                return Err("splits.into names a nuke that also splits".into());
            }
            // All of them land within a second or two.
            let most = (2_000_000 / part.blast.half.pow(2).max(1) as usize).min(1000);
            if split.count > most {
                let half = part.blast.half;
                return Err(format!(
                    "splits.count is {}, but with a blast.half of {half} it can be {most} at most",
                    split.count
                ));
            }
        }
        Ok(())
    }
}

fn effects(does: &[Effect], target: bool, place: bool) -> Result<(), String> {
    if does.len() > 10 {
        return Err(format!("does has {} effects, but can have 10", does.len()));
    }
    does.iter().try_for_each(|e| e.check(target, place))
}

impl EventRules {
    fn check(&self) -> Result<(), String> {
        if self.when == When::Timer {
            within(self.seconds, 1.0, 36_000.0, "seconds")?;
        } else if self.seconds != 0.0 {
            return Err("seconds is only for `when = \"timer\"`".into());
        }
        let everyone = matches!(self.when, When::Start | When::Timer);
        if everyone && self.does.iter().any(|e| e.to.is_group()) {
            return Err("this happens for each player anyway, so does.to has to be \"self\"".into());
        }
        if self.does.is_empty() {
            return Err("does has no effects".into());
        }
        effects(&self.does, self.when.has_target(), self.when.has_place())
    }
}

impl ActionRules {
    fn check(&self) -> Result<(), String> {
        words(&self.name, 24, "name")?;
        words(&self.about, 80, "about")?;
        knows(&self.price, &[Var::Used], "price")?;
        within(self.cooldown_seconds, 0.0, 36_000.0, "cooldown_seconds")?;
        let aimed = self.aim != Aim::Nothing;
        effects(&self.does, aimed && self.aim != Aim::Own, aimed)
    }

    pub fn cooldown_ticks(&self) -> u32 {
        ticks(self.cooldown_seconds)
    }
}
