//! Plays through the real input handlers. Set `DREADFRONT_SHOTS` to a folder to keep the
//! pictures.

mod camera;
mod examples;
mod panels;
mod pictures;
use sim::{Difficulty, Role, World};
use spirv_std::glam::Vec2;
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::keyboard::KeyCode;

use crate::game::{Action, Game, ME};
use crate::ui::paint::Painter;

impl Game {
    fn move_to(&mut self, to: Vec2) {
        let position = PhysicalPosition::new(to.x as f64, to.y as f64);
        self.pointer(&WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position });
    }

    fn button(&mut self, button: MouseButton, state: ElementState) {
        self.pointer(&WindowEvent::MouseInput { device_id: DeviceId::dummy(), state, button });
    }

    fn click_at(&mut self, at: Vec2) {
        self.move_to(at);
        self.button(MouseButton::Left, ElementState::Pressed);
        self.button(MouseButton::Left, ElementState::Released);
    }

    fn wheel(&mut self, notches: f32) {
        self.pointer(&WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta: MouseScrollDelta::LineDelta(0.0, notches),
            phase: TouchPhase::Moved,
        });
    }

    fn tap(&mut self, key: KeyCode) {
        self.key(key, true);
        self.key(key, false);
    }

    /// Lays the panels out, as each frame does.
    fn paint(&mut self) {
        crate::ui::paint(&mut Painter::default(), self);
    }

    /// Clicks the button that does this, where it's drawn.
    fn press(&mut self, action: Action) {
        self.paint();
        let hit = self.hits.iter().find(|h| h.1 == action);
        let at = hit.unwrap_or_else(|| panic!("no button for {action:?}")).0.center();
        self.click_at(Vec2::new(at.x as f32, at.y as f32));
    }

    fn spot(&self, tile: u32) -> Vec2 {
        let p = self.pixel_of(self.middle_of(tile));
        Vec2::new(p.x as f32, p.y as f32)
    }

    fn run(&mut self, seconds: f64) {
        (0..(seconds * 20.0) as u32).for_each(|_| self.advance(0.05));
    }

    /// Looks at a tile from close by.
    fn look_at(&mut self, tile: u32, zoom: f32) {
        (self.center, self.zoom) = (self.middle_of(tile), zoom);
    }

    /// A match just after the player clicked where to start.
    fn playing() -> Self {
        Self::playing_with(sim::Rules::base())
    }

    fn playing_with(rules: std::rc::Rc<sim::Rules>) -> Self {
        let roles = [vec![Role::Human], vec![Role::Nation; 12], vec![Role::Tribe; 40]].concat();
        let world = World::new(rules, 768, 384, 9, Difficulty::Easy, &roles);
        let mut game = Self::with(world);
        game.paint();
        let home = room(&game.world, 60);
        game.look_at(home, 4.0);
        game.click_at(game.spot(home));
        game.run(0.2);
        assert!(game.me().alive(), "clicking free land starts the match");
        // Skip the flight there.
        game.run(4.0);
        game
    }

    fn rich(mut self) -> Self {
        self.world.players[ME as usize].gold = 200_000_000;
        self
    }

    fn home(&self) -> u32 {
        self.me().home
    }

    /// Settles the names after a jump in time.
    fn next_look(&mut self) {
        self.run(3.5);
    }
}

/// The first tile with free land all around, this many rows from the edges.
fn room(world: &World, margin: u32) -> u32 {
    let w = world.width;
    let free = |t: u32| {
        world.tiles.get(t as usize).is_some_and(|&t| tile::is_land(t) && tile::owner(t) == tile::NOBODY)
    };
    let open = |t: &u32| (0..15).all(|d| free(t + d) && free(t - d) && free(t + d * w) && free(t - d * w));
    (w * margin..w * (world.height - margin)).find(open).expect("room to start")
}
