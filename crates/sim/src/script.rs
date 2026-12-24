//! Mods written as code. Where that code comes from isn't the simulation's business: the game
//! hands it over as [`Script`]s.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::{Event, Order, World};

/// A mod's code. Whatever it does has to follow from the world alone, so that every machine ends
/// up with the same one: no clocks, no randomness from outside.
///
/// Whoever returns an error is turned off for the rest of the match, and the players hear why.
pub trait Script {
    fn name(&self) -> &str;

    /// At the first tick.
    fn start(&mut self, _world: &mut World) -> Result<(), String> {
        Ok(())
    }

    /// Before the players' orders are carried out: they can be changed, taken out and added to.
    fn orders(&mut self, _world: &mut World, _orders: &mut Vec<Order>) -> Result<(), String> {
        Ok(())
    }

    /// The orders of a computer player this tick, in place of what the game or a mod above would
    /// do; [`World::think`] is the game's own. `None` leaves the player to those.
    fn think(&mut self, _world: &World, _player: u32) -> Option<Vec<Order>> {
        None
    }

    /// Someone pressed a button on one of the mod's panels.
    fn press(&mut self, _world: &mut World, _player: u32, _button: u32) -> Result<(), String> {
        Ok(())
    }

    /// At the end of each tick, with all that happened in it.
    fn tick(&mut self, _world: &mut World, _events: &[Event]) -> Result<(), String> {
        Ok(())
    }
}

/// Makes a crash in a script an error like any other. [`native_mod`](crate::native_mod) wraps
/// scripts in this, because a crash can't leave the library it happens in.
pub struct Guarded<S> {
    script: S,
    crash: Option<String>,
}

impl<S: Script> Guarded<S> {
    pub fn new(script: S) -> Self {
        Self { script, crash: None }
    }

    fn run<T>(&mut self, run: impl FnOnce(&mut S) -> T) -> Result<T, String> {
        if let Some(why) = &self.crash {
            return Err(why.clone());
        }
        catch_unwind(AssertUnwindSafe(|| run(&mut self.script))).map_err(|crash| {
            let said = crash.downcast_ref::<String>().map(String::as_str);
            let said = said.or_else(|| crash.downcast_ref::<&str>().copied()).unwrap_or("no reason given");
            let why = format!("it crashed: {said}");
            self.crash = Some(why.clone());
            why
        })
    }
}

impl<S: Script> Script for Guarded<S> {
    fn name(&self) -> &str {
        catch_unwind(AssertUnwindSafe(|| self.script.name())).unwrap_or("A mod")
    }

    fn start(&mut self, world: &mut World) -> Result<(), String> {
        self.run(|s| s.start(world))?
    }

    fn orders(&mut self, world: &mut World, orders: &mut Vec<Order>) -> Result<(), String> {
        self.run(|s| s.orders(world, orders))?
    }

    fn think(&mut self, world: &World, player: u32) -> Option<Vec<Order>> {
        // The next hook tells.
        self.run(|s| s.think(world, player)).ok()?
    }

    fn press(&mut self, world: &mut World, player: u32, button: u32) -> Result<(), String> {
        self.run(|s| s.press(world, player, button))?
    }

    fn tick(&mut self, world: &mut World, events: &[Event]) -> Result<(), String> {
        self.run(|s| s.tick(world, events))?
    }
}

/// Makes a library a native mod. It takes what makes the [`Script`] for a new match:
/// `sim::native_mod!(MyMod::default());`
#[macro_export]
macro_rules! native_mod {
    ($script:expr) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn dreadfront_build() -> *const std::ffi::c_char {
            $crate::BUILD.as_ptr()
        }

        #[unsafe(no_mangle)]
        pub fn dreadfront_script() -> Result<Box<dyn $crate::Script>, String> {
            match std::panic::catch_unwind(|| $crate::Guarded::new($script)) {
                Ok(script) => Ok(Box::new(script)),
                Err(_) => Err("it crashed".into()),
            }
        }
    };
}

impl World {
    /// Lets every script do something, and turns off those that fail.
    pub(crate) fn run_scripts(
        &mut self,
        mut run: impl FnMut(&mut dyn Script, &mut Self, u8) -> Result<(), String>,
    ) {
        // The scripts get the whole world, so they can't be in it meanwhile.
        let mut scripts = std::mem::take(&mut self.scripts);
        for (i, slot) in scripts.iter_mut().enumerate() {
            let Some(script) = slot else { continue };
            self.running = i as u8;
            if let Err(why) = run(script.as_mut(), self, i as u8) {
                let text = format!("{} was turned off: {why}", script.name());
                self.say(tile::NOBODY, &text);
                self.panels.retain(|p| p.script != i as u8);
                *slot = None;
            }
        }
        self.scripts = scripts;
    }

    pub(crate) fn orders_of(&mut self, player: u32) -> Vec<Order> {
        if self.role(player) == crate::Role::Human || !self.is_player(player) {
            return Vec::new();
        }
        let mut scripts = std::mem::take(&mut self.scripts);
        // The lower mod wins, as everywhere.
        let theirs = scripts.iter_mut().enumerate().rev().find_map(|(i, slot)| {
            self.running = i as u8;
            slot.as_mut()?.think(self, player)
        });
        self.scripts = scripts;
        theirs.unwrap_or_else(|| self.think(player))
    }
}
