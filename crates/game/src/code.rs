//! Runs the WebAssembly in mods. It can only reach the match through the functions below, gets so
//! much work done in a tick, and does the same on every machine.

use sim::{Difficulty, Event, Kind, Line, Order, Role, Rules, Script, Ship, Stat, Weapon, World};
use wasmi::errors::ErrorKind;
use wasmi::{
    Caller, Config, Engine, Error, Instance, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder,
    TrapCode, WasmParams,
};

const MOST_MEMORY: usize = 64 * 1024 * 1024;
/// What a script can do in a tick, about one for each instruction: some 10 milliseconds.
const FUEL: u64 = 5_000_000;
/// The same before the match begins.
const START_FUEL: u64 = 100_000_000;
const MOST_TEXT: u32 = 1000;

/// A mod's code, checked and ready to run.
#[derive(Clone)]
pub struct Code(Module);

/// What the functions work on.
struct Host {
    /// The match while the code runs, else an empty one.
    world: World,
    memory: Option<Memory>,
    limits: StoreLimits,
    /// Of the panel it's writing.
    lines: Vec<Line>,
    rolls: u32,
}

struct Running {
    name: String,
    store: Store<Host>,
    instance: Instance,
    /// The tick it last got fuel.
    fueled: u32,
}

impl Code {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let module = Module::new(&Engine::new(&config), bytes).map_err(|e| e.to_string())?;
        let code = Self(module);
        let running = code.run("it")?;
        let has = |name| running.instance.get_func(&running.store, name).is_some();
        if ["start", "tick", "event", "press"].into_iter().any(has) {
            Ok(code)
        } else {
            Err("it has none of the functions `start`, `tick`, `event` and `press`".into())
        }
    }

    /// Starts it over, for a new match.
    pub fn script(&self, name: &str) -> Result<Box<dyn Script>, String> {
        Ok(Box::new(self.run(name)?))
    }

    fn run(&self, name: &str) -> Result<Running, String> {
        let limits = StoreLimitsBuilder::new().memory_size(MOST_MEMORY).table_elements(100_000).memories(1);
        let nowhere = World::on_map(Rules::base(), 32, vec![0; 32 * 32], 0, Difficulty::Easy, &[]);
        let host = Host { world: nowhere, memory: None, limits: limits.build(), lines: Vec::new(), rolls: 0 };
        let mut store = Store::new(self.0.engine(), host);
        store.limiter(|host| &mut host.limits);
        store.set_fuel(START_FUEL).map_err(|e| why(&e))?;
        let mut linker = Linker::new(self.0.engine());
        link(&mut linker).map_err(|e| why(&e))?;
        let instance = linker.instantiate_and_start(&mut store, &self.0).map_err(|e| why(&e))?;
        store.data_mut().memory = instance.get_memory(&store, "memory");
        Ok(Running { name: name.into(), store, instance, fueled: 0 })
    }
}

/// What went wrong, for players and whoever wrote the mod.
fn why(error: &Error) -> String {
    match error.as_trap_code() {
        Some(TrapCode::OutOfFuel) => "it took too long".into(),
        Some(TrapCode::UnreachableCodeReached) => "it crashed".into(),
        Some(code) => format!("it crashed: {code}"),
        None if matches!(error.kind(), ErrorKind::Fuel(_)) => "it took too long".into(),
        None => error.to_string(),
    }
}

impl Running {
    /// Calls one of its functions, if it has that one.
    fn call<P: WasmParams>(&mut self, world: &mut World, name: &str, params: P) -> Result<(), String> {
        let Some(function) = self.instance.get_func(&self.store, name) else { return Ok(()) };
        let function = function
            .typed::<P, ()>(&self.store)
            .map_err(|_| format!("its function `{name}` doesn't take or give what it should"))?;
        if self.fueled != world.tick {
            self.fueled = world.tick;
            self.store.data_mut().rolls = 0;
            let fuel = if world.tick == 1 { START_FUEL } else { FUEL };
            self.store.set_fuel(fuel).map_err(|e| why(&e))?;
        }
        std::mem::swap(world, &mut self.store.data_mut().world);
        let ran = function.call(&mut self.store, params);
        // Also after a crash: the match goes on.
        std::mem::swap(world, &mut self.store.data_mut().world);
        ran.map_err(|e| why(&e))
    }
}

impl Script for Running {
    fn name(&self) -> &str {
        &self.name
    }

    fn start(&mut self, world: &mut World) -> Result<(), String> {
        self.call(world, "start", ())
    }

    fn press(&mut self, world: &mut World, player: u32, button: u32) -> Result<(), String> {
        self.call(world, "press", (player, button))
    }

    fn tick(&mut self, world: &mut World, events: &[Event]) -> Result<(), String> {
        if self.instance.get_func(&self.store, "event").is_some() {
            for (when, by, target, at) in events.iter().filter_map(|e| world.sides(e)).collect::<Vec<_>>() {
                let at = at.map_or(-1, |at| at as i32);
                self.call(world, "event", (when as i32, by, target, at))?;
            }
        }
        self.call(world, "tick", ())
    }
}

type Game<'a> = Caller<'a, Host>;

/// Takes fuel for work that the instructions don't show.
fn charge(game: &mut Game, work: u64) -> Result<(), Error> {
    let left = game.get_fuel()?.checked_sub(work).ok_or(TrapCode::OutOfFuel)?;
    game.set_fuel(left)
}

/// A text in the code's memory.
fn text(game: &mut Game, at: u32, len: u32) -> Result<String, Error> {
    charge(game, 100 + len as u64)?;
    let memory = game.data().memory.ok_or_else(|| Error::new("it doesn't export its memory"))?;
    let end = at.checked_add(len.min(MOST_TEXT)).map(|end| end as usize);
    let bytes = end.and_then(|end| memory.data(&*game).get(at as usize..end));
    let bytes = bytes.ok_or_else(|| Error::new("it gave a text outside its memory"))?;
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

/// One thing about a player, 0 for whatever isn't there.
fn about_player(world: &World, id: u32, what: u32) -> i64 {
    let Some(p) = world.players.get(id as usize).filter(|_| id != tile::NOBODY) else { return 0 };
    match what {
        0 => p.troops as i64,
        1 => p.gold as i64,
        2 => p.tiles as i64,
        3 => world.max_troops(id) as i64,
        4 => match p.role {
            Role::Human => 0,
            Role::Nation => 1,
            Role::Tribe => 2,
        },
        5 => p.home as i64,
        6 => p.center().map_or(-1, |(x, y)| (y * world.width + x) as i64),
        7 => world.troops_away(id) as i64,
        _ => 0,
    }
}

/// How many buildings, warships, boats, trade ships, nukes, trains or attacks there are.
fn count(world: &World, list: u32) -> usize {
    match list {
        0 => world.buildings.len(),
        1 => world.warships.len(),
        2 => world.boats.len(),
        3 => world.trade.len(),
        4 => world.nukes.len(),
        5 => world.trains.len(),
        6 => world.attacks.len(),
        _ => 0,
    }
}

/// One thing about one of those: whose it is, where, its kind, then what differs.
fn about_thing(world: &World, list: u32, i: u32, what: u32) -> i64 {
    let i = i as usize;
    if i >= count(world, list) {
        return -1;
    }
    let known: [i64; 5] = match list {
        0 => {
            let b = &world.buildings[i];
            let ready = b.done <= world.tick;
            [world.owner(b.at) as i64, b.at as i64, b.kind.0 as i64, b.level as i64, ready as i64]
        }
        1 => {
            let s = &world.warships[i];
            [s.player as i64, s.at as i64, s.kind.0 as i64, s.id as i64, s.health as i64]
        }
        2 => {
            let b = &world.boats[i];
            [b.player as i64, b.at() as i64, 0, b.id as i64, b.troops as i64]
        }
        3 => {
            let t = &world.trade[i];
            [t.player as i64, t.at() as i64, 0, t.id as i64, t.to as i64]
        }
        4 => {
            let n = &world.nukes[i];
            [n.player as i64, n.to as i64, n.weapon.0 as i64, n.from as i64, n.lands() as i64]
        }
        5 => [world.trains[i].player as i64, world.trains[i].at() as i64, 0, 0, 0],
        _ => {
            let a = &world.attacks[i];
            [a.player as i64, -1, 0, a.target as i64, a.troops as i64]
        }
    };
    known.get(what as usize).copied().unwrap_or(-1)
}

fn order(what: u32, player: u32, a: i64, b: i64, c: i64) -> Option<Order> {
    let small = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
    let place = |n: i64| u8::try_from(n).unwrap_or(u8::MAX);
    let amount = |n: i64| u64::try_from(n).unwrap_or(0);
    Some(match what {
        0 => Order::Attack { player, target: small(a), troops: amount(b) },
        1 => Order::Retreat { player, target: small(a) },
        2 => Order::Boat { player, to: small(a), troops: amount(b) },
        3 => Order::Recall { player, boat: small(a) },
        4 => Order::Build { player, kind: Kind(place(a)), at: small(b) },
        5 => Order::Upgrade { player, at: small(a) },
        6 => Order::Demolish { player, at: small(a) },
        7 => Order::Nuke { player, weapon: Weapon(place(a)), at: small(b) },
        8 => Order::Warship { player, kind: Ship(place(a)), at: small(b) },
        9 => Order::MoveWarship { player, ship: small(a), at: small(b) },
        10 => Order::Ally { player, with: small(a) },
        11 => Order::Refuse { player, from: small(a) },
        12 => Order::Betray { player, ally: small(a) },
        13 => Order::Give { player, to: small(a), troops: amount(b), gold: amount(c) },
        14 => Order::Embargo { player, on: small(a), stop: b != 0 },
        15 => Order::Target { player, who: small(a) },
        16 => Order::Act { player, action: place(a), at: small(b) },
        _ => return None,
    })
}

const NAMES: &str = "game";

fn link(to: &mut Linker<Host>) -> Result<(), Error> {
    // --- What there is ---
    to.func_wrap(NAMES, "tick", |game: Game| game.data().world.tick)?;
    to.func_wrap(NAMES, "width", |game: Game| game.data().world.width)?;
    to.func_wrap(NAMES, "height", |game: Game| game.data().world.height)?;
    to.func_wrap(NAMES, "players", |game: Game| game.data().world.players.len() as u32 - 1)?;
    to.func_wrap(NAMES, "player", |mut game: Game, id: u32, what: u32| {
        charge(&mut game, if what == 7 { 1000 } else { 100 })?;
        Ok::<_, Error>(about_player(&game.data().world, id, what))
    })?;
    to.func_wrap(NAMES, "tile", |game: Game, at: u32| {
        game.data().world.tiles.get(at as usize).copied().unwrap_or_default()
    })?;
    to.func_wrap(NAMES, "tiles", |mut game: Game, from: u32, len: u32, to: u32| {
        charge(&mut game, 100 + len as u64 / 4)?;
        let memory = game.data().memory.ok_or_else(|| Error::new("it doesn't export its memory"))?;
        let (memory, host) = memory.data_and_store_mut(&mut game);
        let (from, len, to) = (from as usize, len as usize, to as usize);
        let wrong = || Error::new("it asked for tiles outside the map or its memory");
        let tiles = host.world.tiles.get(from..from + len).ok_or_else(wrong)?;
        let room = memory.get_mut(to..to + 4 * len).ok_or_else(wrong)?;
        for (to, tile) in room.as_chunks_mut::<4>().0.iter_mut().zip(tiles) {
            to.copy_from_slice(&tile.to_le_bytes());
        }
        Ok(())
    })?;
    to.func_wrap(NAMES, "count", |game: Game, list: u32| count(&game.data().world, list) as u32)?;
    to.func_wrap(NAMES, "thing", |game: Game, list: u32, i: u32, what: u32| {
        about_thing(&game.data().world, list, i, what)
    })?;
    to.func_wrap(NAMES, "allied", |game: Game, a: u32, b: u32| game.data().world.allied(a, b) as u32)?;
    to.func_wrap(NAMES, "find", |mut game: Game, list: u32, at: u32, len: u32| {
        let name = text(&mut game, at, len)?;
        let ids = &game.data().world.rules.ids;
        let ids = match list {
            0 => &ids.buildings,
            1 => &ids.ships,
            2 => &ids.nukes,
            _ => &ids.actions,
        };
        Ok::<_, Error>(ids.iter().position(|id| *id == name).map_or(-1, |i| i as i32))
    })?;
    to.func_wrap(NAMES, "random", |mut game: Game, sides: u32| {
        let host = game.data_mut();
        host.rolls += 1;
        host.world.random(host.rolls, sides)
    })?;

    // --- What happens ---
    to.func_wrap(NAMES, "give_troops", |mut game: Game, player: u32, troops: i64| {
        charge(&mut game, 100)?;
        game.data_mut().world.give_troops(player, troops);
        Ok::<_, Error>(())
    })?;
    to.func_wrap(NAMES, "give_gold", |mut game: Game, player: u32, gold: i64| {
        game.data_mut().world.give_gold(player, gold);
    })?;
    to.func_wrap(NAMES, "boost", |mut game: Game, player: u32, stat: u32, times: f64, seconds: f64| {
        charge(&mut game, 100)?;
        if let Some(&stat) = Stat::ALL.get(stat as usize) {
            game.data_mut().world.boost(player, stat, times, sim::ticks(seconds));
        }
        Ok::<_, Error>(())
    })?;
    to.func_wrap(NAMES, "give_building", |mut game: Game, player: u32, kind: u32, at: u32| {
        charge(&mut game, 50_000)?;
        let kind = Kind(u8::try_from(kind).unwrap_or(u8::MAX));
        Ok::<_, Error>(game.data_mut().world.give_building(player, kind, at) as u32)
    })?;
    to.func_wrap(NAMES, "strike", |mut game: Game, by: u32, weapon: u32, at: u32| {
        charge(&mut game, 200_000)?;
        let weapon = Weapon(u8::try_from(weapon).unwrap_or(u8::MAX));
        Ok::<_, Error>(game.data_mut().world.strike(by, weapon, at) as u32)
    })?;
    to.func_wrap(NAMES, "hand_over", |mut game: Game, at: u32, player: u32| {
        // What a building guards is worked out anew.
        let world = &game.data().world;
        let guards = world.building(at).and_then(|b| world.rules[b.kind].guards);
        let around = guards.map_or(0, |g| 4 * g.radius as u64 * g.radius as u64);
        charge(&mut game, 200 + around)?;
        Ok::<_, Error>(game.data_mut().world.hand_over(at, player) as u32)
    })?;
    to.func_wrap(NAMES, "order", |mut game: Game, what: u32, player: u32, a: i64, b: i64, c: i64| {
        let order = order(what, player, a, b, c);
        // Finding a beach can mean looking at a whole continent.
        let boat = matches!(order, Some(Order::Boat { .. }));
        let search = if boat { game.data().world.tiles.len() as u64 / 4 } else { 0 };
        charge(&mut game, 50_000 + search)?;
        if let Some(order) = order {
            game.data_mut().world.apply(order);
        }
        Ok::<_, Error>(())
    })?;
    to.func_wrap(NAMES, "win", |mut game: Game, player: u32| game.data_mut().world.win(player))?;

    // --- What players see and hear ---
    to.func_wrap(NAMES, "say", |mut game: Game, player: u32, at: u32, len: u32| {
        let text = text(&mut game, at, len)?;
        game.data_mut().world.say(player, &text);
        Ok::<_, Error>(())
    })?;
    to.func_wrap(NAMES, "sound", |mut game: Game, player: u32, at: u32, len: u32| {
        let name = text(&mut game, at, len)?;
        game.data_mut().world.play(player, &name);
        Ok::<_, Error>(())
    })?;
    to.func_wrap(
        NAMES,
        "mark",
        |mut game: Game,
         player: u32,
         at: u32,
         icon: u32,
         icon_len: u32,
         words: u32,
         len: u32,
         seconds: f64| {
            let (icon, words) = (text(&mut game, icon, icon_len)?, text(&mut game, words, len)?);
            game.data_mut().world.mark(player, at, &icon, &words, sim::ticks(seconds));
            Ok::<_, Error>(())
        },
    )?;
    to.func_wrap(NAMES, "panel_text", |mut game: Game, at: u32, len: u32| {
        let text = text(&mut game, at, len)?;
        game.data_mut().add(Line::Text(text));
        Ok::<_, Error>(())
    })?;
    to.func_wrap(NAMES, "panel_value", |mut game: Game, at: u32, len: u32, value: u32, value_len: u32| {
        let (name, value) = (text(&mut game, at, len)?, text(&mut game, value, value_len)?);
        game.data_mut().add(Line::Value(name, value));
        Ok::<_, Error>(())
    })?;
    to.func_wrap(NAMES, "panel_bar", |mut game: Game, at: u32, len: u32, full: f64| {
        let name = text(&mut game, at, len)?;
        game.data_mut().add(Line::Bar(name, full));
        Ok::<_, Error>(())
    })?;
    to.func_wrap(NAMES, "panel_button", |mut game: Game, button: u32, at: u32, len: u32| {
        let name = text(&mut game, at, len)?;
        game.data_mut().add(Line::Button(button, name));
        Ok::<_, Error>(())
    })?;
    to.func_wrap(NAMES, "panel_show", |mut game: Game, player: u32, at: u32, len: u32| {
        let title = text(&mut game, at, len)?;
        let host = game.data_mut();
        let lines = std::mem::take(&mut host.lines);
        host.world.show_panel(player, &title, &lines);
        Ok::<_, Error>(())
    })?;
    // For whoever writes the mod.
    to.func_wrap(NAMES, "log", |mut game: Game, at: u32, len: u32| {
        // Terminals obey control characters.
        let text = text(&mut game, at, len)?.replace(|c: char| c.is_control() && c != '\n', "");
        eprintln!("{text}");
        Ok::<_, Error>(())
    })?;
    Ok(())
}

impl Host {
    fn add(&mut self, line: Line) {
        if self.lines.len() < 20 {
            self.lines.push(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn war() -> World {
        World::new(Rules::base(), 512, 256, 3, Difficulty::Easy, &[Role::Tribe; 3])
    }

    /// A module with these functions, some imports and a page of memory.
    fn code(functions: &str) -> Result<Code, String> {
        let imports = [
            "\"give_gold\" (func $gold (param i32 i64))",
            "\"player\" (func $player (param i32 i32) (result i64))",
            "\"hand_over\" (func $hand (param i32 i32) (result i32))",
            "\"say\" (func $say (param i32 i32 i32))",
            "\"panel_button\" (func $button (param i32 i32 i32))",
            "\"panel_show\" (func $show (param i32 i32 i32))",
        ];
        let imports = imports.map(|i| format!("(import \"game\" {i})")).concat();
        Code::read(
            format!(
                "(module {imports} (memory (export \"memory\") 1) (data (i32.const 0) \"hello\") {functions})"
            )
            .as_bytes(),
        )
    }

    fn play(functions: &str) -> World {
        let mut world = war();
        world.scripts = vec![Some(code(functions).unwrap().script("Test").unwrap())];
        world.step(&[]);
        world
    }

    #[test]
    fn code_changes_the_match_and_hears_buttons() {
        let mut world = play(
            "(func (export \"start\") (call $gold (i32.const 1) (i64.const 1000000)))
             (func (export \"tick\") (call $button (i32.const 9) (i32.const 0) (i32.const 5))
                (call $show (i32.const 1) (i32.const 0) (i32.const 5)))
             (func (export \"press\") (param i32 i32)
                (call $say (local.get 0) (i32.const 0) (i32.const 4))
                (call $gold (local.get 0) (i64.sub (i64.const 0) (call $player (local.get 0) (i32.const 1)))))",
        );
        assert!(
            world.players[1].gold >= 1_000_000,
            "{} {:?} {:?}",
            world.land,
            world.players[1],
            world.messages
        );
        assert_eq!(world.panels[0].lines, [Line::Button(9, "hello".into())]);
        world.step(&[Order::Press { player: 1, script: 0, button: 9 }]);
        assert_eq!((world.players[1].gold, &*world.messages[0].text), (0, "hell"));
    }

    #[test]
    fn code_that_fails_is_turned_off_and_the_match_goes_on() {
        for (body, said) in [
            ("(loop $l (br $l))", "it took too long"),
            ("(unreachable)", "it crashed"),
            ("(call $say (i32.const 0) (i32.const 65530) (i32.const 100))", "outside its memory"),
            ("(loop $l (drop (call $hand (i32.const 5000) (i32.const 1))) (br $l))", "it took too long"),
        ] {
            let mut world = play(&format!("(func (export \"tick\") {body})"));
            assert!(
                world.scripts[0].is_none() && world.messages[0].text.contains(said),
                "{:?}",
                world.messages
            );
            assert_eq!(world.players.len(), 4, "the match is back from the script");
            world.step(&[]);
            assert_eq!(world.tick, 2);
        }
    }

    #[test]
    fn code_that_cannot_run_says_why() {
        for (functions, said) in [
            ("", "none of the functions"),
            ("(import \"wasi\" \"open\" (func))", ""),
            ("(func $f (loop $l (br $l))) (start $f)", "took too long"),
        ] {
            let error = code(functions).err().expect(functions);
            assert!(error.contains(said), "{error}");
        }
        assert!(Code::read(b"(module (memory (export \"memory\") 2000) (func (export \"tick\")))").is_err());
    }
}
