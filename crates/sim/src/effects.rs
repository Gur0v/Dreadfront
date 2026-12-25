//! What mods can make happen in a match. Their text files and their code use the same things.

use serde::Deserialize;

use crate::formula::{Formula, Var};
use crate::rules::{ActionRules, Ids, MOST, knows, within};
use crate::{Event, Kind, Ship, TICKS_PER_SECOND, Weapon, World, ticks};

/// Blasts that mods set off for free, in one tick.
const MOST_BLASTS: u32 = 20;
/// Effects on several players at once, in one tick, each player counted.
const MOST_SHARED: u32 = 20_000;
/// With so many warships at sea, mods can't add any.
const MOST_WARSHIPS: usize = 1000;
/// With so many nukes in the air, mods can't add any that split.
const MOST_PARTS: usize = 2000;
/// Each player's boosts at once.
const MOST_BOOSTS: usize = 100;
/// Messages nobody has read yet, and markers on the map.
const MOST_SHOWN: usize = 200;

/// Of a panel.
pub const MOST_LINES: usize = 12;

/// What a boost changes, as so many times what it would be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stat {
    /// How fast troops grow.
    Growth,
    /// How many troops there's room for.
    MostTroops,
    /// Gold from land, trade ships and trains.
    Income,
    /// How many tiles the same losses take.
    Attack,
    /// What a tile costs whoever takes it.
    Defense,
    /// How fast attacks move.
    Speed,
}

impl Stat {
    pub const ALL: [Self; 6] =
        [Self::Growth, Self::MostTroops, Self::Income, Self::Attack, Self::Defense, Self::Speed];
}

#[derive(Clone, Copy, Debug)]
pub struct Boost {
    pub stat: Stat,
    pub times: f64,
    /// The tick it ends.
    pub until: u32,
}

/// Whom an effect is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Whom {
    /// Whoever used the action or did what happened.
    #[default]
    #[serde(rename = "self")]
    Doer,
    /// The other side of it.
    Target,
    /// Everyone allied with the first.
    Allies,
    /// Everyone but the first.
    Others,
    Everyone,
}

/// What an action needs a click on the map for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aim {
    /// Happens at once.
    #[default]
    Nothing,
    /// Any place on the map.
    Spot,
    /// The player's own land.
    Own,
    /// The land of someone else who isn't an ally.
    Enemy,
    Ally,
}

/// What a rule waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// For everyone, as the match begins.
    Start,
    /// For everyone, over and over.
    Timer,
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
    /// Someone bought an action.
    Action,
    AllianceEnded,
}

/// What happened in a match, as mods hear of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Happened {
    pub when: When,
    /// Who did it, and to whom. [`tile::NOBODY`] if there is no one.
    pub by: u32,
    pub target: u32,
    pub at: Option<u32>,
    /// The kind of building, nuke or action, or the troops or gold.
    pub what: u64,
}

impl When {
    /// Whether there's someone on the other side of it.
    pub(crate) const fn has_target(self) -> bool {
        !matches!(self, Self::Start | Self::Timer | Self::BuildingStarted)
    }

    pub(crate) const fn has_place(self) -> bool {
        matches!(
            self,
            Self::Launch
                | Self::Blast
                | Self::Intercept
                | Self::ShipSunk
                | Self::BuildingStarted
                | Self::BuildingLost
                | Self::BuildingTaken
        )
    }
}

/// `[events.*]`
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct EventRules {
    pub when: When,
    /// Between two times of a timer.
    #[serde(default)]
    pub seconds: f64,
    /// Only for this building, nuke or action, by its name.
    #[serde(default)]
    of: Option<String>,
    #[serde(skip)]
    pub only: Option<u64>,
    pub does: Vec<Effect>,
}

/// One table in `does`: everything it names happens, in this order.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, expecting = "a table")]
pub struct Effect {
    pub to: Whom,
    /// Nothing happens where this is 0.
    #[serde(rename = "if")]
    condition: Option<Formula>,
    /// From 0 to 1.
    chance: Option<f64>,
    pub troops: Formula,
    pub gold: Formula,
    pub boost: Option<BoostRules>,
    build: Option<String>,
    #[serde(skip)]
    pub kind: Option<Kind>,
    blast: Option<String>,
    #[serde(skip)]
    pub weapon: Option<Weapon>,
    pub mark: Option<MarkRules>,
    pub say: Option<String>,
    /// The name of a sound in the mod's folder.
    pub sound: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct BoostRules {
    pub what: Stat,
    pub times: f64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, expecting = "a table")]
pub struct MarkRules {
    pub icon: String,
    #[serde(default)]
    pub text: String,
    pub seconds: f64,
}

/// Something mods put on the map for a while.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub at: u32,
    pub icon: String,
    pub text: String,
    /// Who sees it. Everyone, if it's [`tile::NOBODY`].
    pub player: u32,
    pub until: u32,
}

/// A message to a player, or to everyone if that's [`tile::NOBODY`]. In all texts that mods show,
/// `{7}` stands for the name of player 7.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub to: u32,
    pub text: String,
}

/// What a mod's code shows a player beside the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// The mod's place in [`World::scripts`], and whose screen it's on.
    pub script: u8,
    pub player: u32,
    pub title: String,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Text(String),
    /// A name on the left and what it is on the right.
    Value(String, String),
    /// How full it is, from 0 to 1.
    Bar(String, f64),
    /// Its number comes back in [`Order::Press`](crate::Order::Press).
    Button(u32, String),
}

/// One line without control characters, cut to a length.
fn line(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(most).collect()
}

/// What a formula in an effect can ask for.
const KNOWN: [Var; 6] = [Var::Most, Var::Troops, Var::Gold, Var::Tiles, Var::Land, Var::Time];

impl EventRules {
    /// Looks up what it's only for.
    pub(crate) fn resolve(&mut self, ids: &Ids) -> Result<(), String> {
        let Some(of) = &self.of else { return Ok(()) };
        let list = match self.when {
            When::Launch | When::Blast => &ids.nukes,
            When::BuildingStarted | When::BuildingLost | When::BuildingTaken => &ids.buildings,
            When::Action => &ids.actions,
            _ => return Err("of is only for events with a building, a nuke or an action".into()),
        };
        let place = list.iter().position(|id| id == of);
        self.only = Some(place.ok_or_else(|| format!("there is no `{of}` for `of`"))? as u64);
        Ok(())
    }
}

impl Effect {
    /// Looks up the names of buildings and nukes.
    pub(crate) fn resolve(&mut self, buildings: &[String], nukes: &[String]) -> Result<(), String> {
        let find = |name: &Option<String>, list: &[String], what: &str| {
            let Some(name) = name else { return Ok(None) };
            let place = list.iter().position(|l| l == name);
            place.map(|i| Some(i as u8)).ok_or_else(|| format!("there is no {what} `{name}`"))
        };
        self.kind = find(&self.build, buildings, "building")?.map(Kind);
        self.weapon = find(&self.blast, nukes, "nuke")?.map(Weapon);
        Ok(())
    }

    pub(crate) const fn needs_place(&self) -> bool {
        self.build.is_some() || self.blast.is_some() || self.mark.is_some()
    }

    /// Checks one effect of something that may have a target and a place.
    pub(crate) fn check(&self, target: bool, place: bool) -> Result<(), String> {
        knows(&self.troops, &KNOWN, "does.troops")?;
        knows(&self.gold, &KNOWN, "does.gold")?;
        if let Some(condition) = &self.condition {
            knows(condition, &KNOWN, "does.if")?;
        }
        within(self.chance.unwrap_or(1.0), 0.0, 1.0, "does.chance")?;
        if self.to == Whom::Target && !target {
            return Err("does.to can't be \"target\" here: there is no one on the other side".into());
        }
        if self.to.is_group() && self.needs_place() {
            return Err("does can't use build, blast or mark for several players at once".into());
        }
        if self.needs_place() && !place {
            return Err("does can't use build, blast or mark here: there is no place for them".into());
        }
        if let Some(boost) = self.boost {
            within(boost.times, 0.01, 100.0, "does.boost.times")?;
            within(boost.seconds, 0.1, 36_000.0, "does.boost.seconds")?;
        }
        if let Some(mark) = &self.mark {
            within(mark.seconds, 0.1, 3600.0, "does.mark.seconds")?;
        }
        let texts = [self.say.as_deref(), self.mark.as_ref().map(|m| &*m.text)];
        if texts.into_iter().flatten().any(|t| t.chars().count() > 80 || t.contains(char::is_control)) {
            return Err("does.say and does.mark.text have to be one line of up to 80 letters".into());
        }
        let changes = self.troops.is_set() || self.gold.is_set() || self.boost.is_some();
        let anything = changes || self.say.is_some() || self.sound.is_some();
        if !anything && !self.needs_place() {
            return Err("does has an effect that does nothing".into());
        }
        Ok(())
    }
}

impl Whom {
    pub(crate) const fn is_group(self) -> bool {
        matches!(self, Self::Allies | Self::Others | Self::Everyone)
    }
}

impl ActionRules {
    /// Whether all it ever does is to give its buyer troops.
    fn only_troops(&self) -> bool {
        // Without any effects, it's for a mod's code.
        !self.does.is_empty()
            && self.does.iter().all(|e| {
                e.to == Whom::Doer
                    && e.troops.is_set()
                    && !e.gold.is_set()
                    && e.boost.is_none()
                    && !e.needs_place()
            })
    }
}

impl World {
    pub fn action_price(&self, player: u32, action: u8) -> u64 {
        let used = self.players[player as usize].acted[action as usize].0;
        self.rules.actions[action as usize].price.whole(&[(Var::Used, used as f64)])
    }

    /// Ticks until the player can buy the action again.
    pub fn action_cooldown(&self, player: u32, action: u8) -> u32 {
        self.players[player as usize].acted[action as usize].1.saturating_sub(self.tick)
    }

    /// Why the player can't buy an action, if they can't.
    pub fn can_act(&self, player: u32, action: u8) -> Result<(), &'static str> {
        let Some(rules) = self.rules.actions.get(action as usize).filter(|_| self.is_player(player)) else {
            return Err("Not possible");
        };
        if self.action_cooldown(player, action) > 0 {
            return Err("Not ready yet");
        }
        let me = &self.players[player as usize];
        if me.gold < self.action_price(player, action) {
            return Err("Not enough gold");
        }
        if rules.only_troops() && me.troops >= self.max_troops(player) {
            return Err("You have no room for more troops");
        }
        Ok(())
    }

    /// Why the player can't aim an action there, if they can't.
    pub fn can_aim(&self, player: u32, action: u8, at: u32) -> Result<(), &'static str> {
        self.can_act(player, action)?;
        let rules = &self.rules.actions[action as usize];
        if rules.aim == Aim::Nothing {
            return Ok(());
        }
        let Some(&tile) = self.tiles.get(at as usize) else { return Err("Not possible") };
        let owner = tile::owner(tile);
        let someone = owner != tile::NOBODY && owner != player;
        match rules.aim {
            Aim::Own if owner != player => return Err("Not your land"),
            Aim::Enemy if !someone => return Err("Needs someone's land"),
            Aim::Enemy if self.allied(player, owner) => return Err("They're your ally"),
            Aim::Ally if !someone || !self.allied(player, owner) => return Err("Needs an ally's land"),
            _ => {}
        }
        for effect in &rules.does {
            let Some(kind) = effect.kind else { continue };
            let builder = if effect.to == Whom::Doer { player } else { owner };
            if !self.is_player(builder) {
                return Err("Needs someone's land");
            }
            self.place_for(builder, kind, at)?;
        }
        Ok(())
    }

    pub(crate) fn act(&mut self, player: u32, action: u8, at: u32) {
        if self.can_aim(player, action, at).is_err() {
            return;
        }
        let rules = self.rules.clone();
        let rules = &rules.actions[action as usize];
        let price = self.action_price(player, action);
        let p = &mut self.players[player as usize];
        p.gold -= price;
        let used = p.acted[action as usize].0;
        p.acted[action as usize] = (used + 1, self.tick + rules.cooldown_ticks());
        let place = (rules.aim != Aim::Nothing).then_some(at);
        let target = place.map_or(tile::NOBODY, |at| self.owner(at));
        self.events.push(Event::Acted { by: player, action, at: place });
        rules.does.iter().for_each(|e| self.affect(e, player, target, place));
    }

    /// Makes an effect happen for everyone it's for.
    fn affect(&mut self, effect: &Effect, doer: u32, target: u32, place: Option<u32>) {
        let everyone = 1..self.players.len() as u32;
        let group: Vec<u32> = match effect.to {
            Whom::Doer => return self.affect_one(effect, doer, doer, target, place),
            Whom::Target => return self.affect_one(effect, target, doer, target, place),
            // One mod could otherwise keep a tick busy for seconds.
            _ if self.shared >= MOST_SHARED => return,
            Whom::Allies => self.allies(doer).collect(),
            Whom::Others => everyone.filter(|&p| p != doer).collect(),
            Whom::Everyone => everyone.collect(),
        };
        for player in group {
            if self.shared >= MOST_SHARED {
                return;
            }
            self.shared += 1;
            if self.is_player(player) {
                self.affect_one(effect, player, doer, target, None);
            }
        }
    }

    /// Makes an effect happen, except for whoever isn't there anymore.
    fn affect_one(&mut self, effect: &Effect, player: u32, doer: u32, target: u32, place: Option<u32>) {
        if let Some(chance) = effect.chance {
            self.dice += 1;
            // Another salt than those of `random` and the rest of the game.
            if self.roll(0, self.dice ^ 0x6469_6365, 1_000_000) as f64 >= chance * 1e6 {
                return;
            }
        }
        let alive = self.is_player(player);
        let needs_vars = effect.troops.is_set() || effect.gold.is_set() || effect.condition.is_some();
        let (mut troops, mut gold) = (0, 0);
        if needs_vars {
            // Whoever is out has nothing.
            let p = &self.players[player as usize];
            let vars = [
                (Var::Most, if alive { self.max_troops(player) as f64 } else { 0.0 }),
                (Var::Troops, p.troops as f64),
                (Var::Gold, p.gold as f64),
                (Var::Tiles, p.tiles as f64),
                (Var::Land, self.land as f64),
                (Var::Time, self.tick as f64 / TICKS_PER_SECOND as f64),
            ];
            if effect.condition.as_ref().is_some_and(|c| c.eval(&vars) == 0.0) {
                return;
            }
            let amount = |formula: &Formula| formula.eval(&vars).clamp(-(MOST as f64), MOST as f64) as i64;
            (troops, gold) = (amount(&effect.troops), amount(&effect.gold));
        }
        if alive {
            self.give_troops(player, troops);
            self.give_gold(player, gold);
            if let Some(b) = effect.boost {
                self.boost(player, b.what, b.times, ticks(b.seconds));
            }
        }
        if let Some(at) = place {
            if let Some(kind) = effect.kind {
                self.give_building(player, kind, at);
            }
            if let Some(weapon) = effect.weapon {
                self.strike(doer, weapon, at);
            }
        }
        let named = |text: &str| {
            text.replace("{self}", &format!("{{{doer}}}")).replace("{target}", &format!("{{{target}}}"))
        };
        if let (Some(at), Some(mark)) = (place, &effect.mark) {
            self.mark(tile::NOBODY, at, &mark.icon, &named(&mark.text), ticks(mark.seconds));
        }
        // Whoever is out still hears about it.
        let there = player != tile::NOBODY;
        if let Some(sound) = effect.sound.as_ref().filter(|_| there) {
            self.play(player, sound);
        }
        if let Some(text) = effect.say.as_ref().filter(|_| there) {
            self.say(player, &named(text));
        }
    }

    /// Follows the rules for all that happened. What they set off themselves starts no other rule
    /// in this tick. Only the parts of nukes that split do later, and [`World::strike`] limits those.
    pub(crate) fn follow_events(&mut self, events: &[Event]) {
        let rules = self.rules.clone();
        let happened: Vec<_> = events.iter().filter_map(|e| self.happened(e)).collect();
        for rule in &rules.events {
            let everyone = match rule.when {
                When::Start => self.tick == 1,
                When::Timer => self.tick.is_multiple_of(ticks(rule.seconds).max(1)),
                _ => false,
            };
            if everyone {
                for player in 1..self.players.len() as u32 {
                    if self.is_player(player) {
                        rule.does.iter().for_each(|e| self.affect(e, player, tile::NOBODY, None));
                    }
                }
            }
            for h in &happened {
                if h.when == rule.when && rule.only.is_none_or(|only| only == h.what) {
                    rule.does.iter().for_each(|e| self.affect(e, h.by, h.target, h.at));
                }
            }
        }
    }

    /// An event as mods hear of it, if they do.
    pub fn happened(&self, event: &Event) -> Option<Happened> {
        let nobody = tile::NOBODY;
        let (when, by, target, at, what) = match *event {
            Event::Attacked { by, target, troops } => (When::Attack, by, target, None, troops),
            Event::Conquered { winner, loser, gold } => (When::Conquest, winner, loser, None, gold),
            Event::Launched { by, weapon, at } => {
                (When::Launch, by, self.owner(at), Some(at), weapon.0 as u64)
            }
            Event::Blast { by, of, weapon, at } => (When::Blast, by, of, Some(at), weapon.0 as u64),
            Event::Intercepted { at, by, of } => (When::Intercept, by, of, Some(at), 0),
            Event::ShipLost { at, by, of } => (When::ShipSunk, by, of, Some(at), 0),
            Event::BuildingStarted { by, kind, at } => {
                (When::BuildingStarted, by, nobody, Some(at), kind.0 as u64)
            }
            Event::BuildingLost { kind, at, by, of } => (When::BuildingLost, by, of, Some(at), kind.0 as u64),
            Event::BuildingTaken { kind, at, by, of } => {
                (When::BuildingTaken, by, of, Some(at), kind.0 as u64)
            }
            Event::Allied { a, b } => (When::Alliance, a, b, None, 0),
            Event::Betrayed { by, ally } => (When::Betrayal, by, ally, None, 0),
            Event::Gift { from, to, .. } => (When::Gift, from, to, None, 0),
            Event::Acted { by, action, at } => {
                (When::Action, by, at.map_or(nobody, |at| self.owner(at)), at, action as u64)
            }
            Event::Expired { a, b } => (When::AllianceEnded, a, b, None, 0),
            _ => return None,
        };
        Some(Happened { when, by, target, at, what })
    }

    // --- The effects themselves ---

    /// Adds troops as far as there's room, or takes them away.
    pub fn give_troops(&mut self, player: u32, troops: i64) {
        if troops == 0 || !self.is_player(player) {
            return;
        }
        let room = self.max_troops(player);
        let p = &mut self.players[player as usize];
        p.troops = if troops < 0 {
            p.troops.saturating_sub(troops.unsigned_abs())
        } else {
            p.troops + troops.unsigned_abs().min(room.saturating_sub(p.troops))
        };
    }

    /// Adds gold, or takes it away.
    pub fn give_gold(&mut self, player: u32, gold: i64) {
        if !self.is_player(player) {
            return;
        }
        let p = &mut self.players[player as usize];
        if gold < 0 {
            p.gold = p.gold.saturating_sub(gold.unsigned_abs());
        } else {
            p.gain(gold.unsigned_abs().min(MOST));
        }
    }

    /// Multiplies something about a player for a while. Several boosts of the same thing add up to
    /// their product.
    pub fn boost(&mut self, player: u32, stat: Stat, times: f64, ticks: u32) {
        if times.is_nan() || !self.is_player(player) {
            return;
        }
        let boosts = &mut self.players[player as usize].boosts;
        if boosts.len() < MOST_BOOSTS {
            let until = self.tick.saturating_add(ticks);
            boosts.push(Boost { stat, times: times.clamp(0.01, 100.0), until });
        }
    }

    /// How many times what it would be something about a player is.
    pub fn boosted(&self, player: u32, stat: Stat) -> f64 {
        let boosts = &self.players[player as usize].boosts;
        boosts.iter().filter(|b| b.stat == stat).fold(1.0, |times, b| times * b.times).clamp(0.01, 100.0)
    }

    /// Starts a building for free, as near to the tile as there's room. Whether there was any.
    pub fn give_building(&mut self, player: u32, kind: Kind, at: u32) -> bool {
        let known = kind.index() < self.rules.buildings.len() && (at as usize) < self.tiles.len();
        if !known || !self.is_player(player) {
            return false;
        }
        let Ok(at) = self.place_for(player, kind, at) else { return false };
        self.found(player, kind, at);
        true
    }

    /// Takes a building off the map. Whether there was one.
    pub fn remove_building(&mut self, at: u32) -> bool {
        !self.raze(|b| b.at == at).is_empty()
    }

    /// Puts a warship on open water for free. Whether that's possible.
    pub fn give_warship(&mut self, player: u32, kind: Ship, at: u32) -> bool {
        let possible = kind.index() < self.rules.ships.len()
            && self.is_player(player)
            && self.tiles.get(at as usize).is_some_and(|t| t & tile::OCEAN != 0)
            && self.warships.len() < MOST_WARSHIPS;
        if possible {
            self.add_warship(player, kind, at, at);
        }
        possible
    }

    /// Makes two players allies or ends that, without anyone being a traitor. Whether it changed.
    pub fn set_allied(&mut self, a: u32, b: u32, allied: bool) -> bool {
        if !self.is_player(a) || !self.is_player(b) || a == b || self.allied(a, b) == allied {
            return false;
        }
        if allied {
            self.unite(a, b);
        } else {
            self.part(a, b);
        }
        true
    }

    /// Sets a nuke off on a tile without a launch. SAMs can't stop it.
    pub fn strike(&mut self, by: u32, weapon: Weapon, at: u32) -> bool {
        let known = weapon.index() < self.rules.nukes.len()
            && (at as usize) < self.tiles.len()
            && (by as usize) < self.players.len();
        if !known || self.strikes >= MOST_BLASTS {
            return false;
        }
        let split = self.rules[weapon].split;
        if split.is_some() && self.nukes.len() >= MOST_PARTS {
            return false;
        }
        self.strikes += 1;
        match split {
            Some(split) => self.split(by, at, split),
            None => self.detonate(by, weapon, at),
        }
        true
    }

    /// Hands a tile of land over, to nobody if that's [`tile::NOBODY`]. Whether that's possible.
    pub fn hand_over(&mut self, at: u32, player: u32) -> bool {
        let land = self.tiles.get(at as usize).is_some_and(|&t| tile::is_land(t));
        if !land || player as usize >= self.players.len() {
            return false;
        }
        self.take(at, player);
        true
    }

    /// Plays one of the sounds that mods bring.
    pub fn play(&mut self, to: u32, sound: &str) {
        if self.sounds.len() < MOST_SHOWN {
            self.sounds.push((to, line(sound, 64)));
        }
    }

    /// A number from 0 up to `sides`, the same on every machine; another one for each `salt`.
    pub fn random(&self, salt: u32, sides: u32) -> u32 {
        self.roll(self.running as u32 + 1, salt ^ 0x6d6f_6473, sides)
    }

    /// Writes a line for a player, or for everyone if that's [`tile::NOBODY`].
    pub fn say(&mut self, to: u32, text: &str) {
        if self.messages.len() >= MOST_SHOWN {
            self.messages.remove(0);
        }
        self.messages.push(Message { to, text: line(text, 120) });
    }

    /// Puts an icon on the map for a while, in place of any other the player sees on that tile.
    pub fn mark(&mut self, player: u32, at: u32, icon: &str, text: &str, ticks: u32) {
        if at as usize >= self.tiles.len() {
            return;
        }
        self.markers.retain(|m| m.at != at || m.player != player);
        if self.markers.len() >= MOST_SHOWN {
            self.markers.remove(0);
        }
        let (icon, text) = (line(icon, 64), line(text, 80));
        self.markers.push(Marker { at, icon, text, player, until: self.tick.saturating_add(ticks) });
    }

    /// Shows a player the panel of the mod that's running, in place of its last one. Without any
    /// lines, it goes away.
    pub fn show_panel(&mut self, player: u32, title: &str, lines: &[Line]) {
        let script = self.running;
        self.panels.retain(|p| p.script != script || p.player != player);
        if lines.is_empty() || !self.is_player(player) {
            return;
        }
        let lines = lines.iter().take(MOST_LINES).map(|l| match l {
            Line::Text(text) => Line::Text(line(text, 60)),
            Line::Value(name, value) => Line::Value(line(name, 40), line(value, 24)),
            Line::Bar(name, full) => {
                Line::Bar(line(name, 40), if full.is_nan() { 0.0 } else { full.clamp(0.0, 1.0) })
            }
            Line::Button(id, name) => Line::Button(*id, line(name, 32)),
        });
        self.panels.push(Panel { script, player, title: line(title, 32), lines: lines.collect() });
    }

    /// Ends the match in someone's favor.
    pub fn win(&mut self, player: u32) {
        if self.winner.is_none() && player != tile::NOBODY && (player as usize) < self.players.len() {
            self.winner = Some(player);
            self.events.push(Event::Won { player });
        }
    }

    /// Ends what has run out.
    pub(crate) fn expire_effects(&mut self) {
        let tick = self.tick;
        (self.strikes, self.shared, self.dice) = (0, 0, 0);
        self.markers.retain(|m| tick < m.until);
    }
}
