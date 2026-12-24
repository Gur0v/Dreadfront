mod app;
mod canvas;
mod code;
mod content;
mod game;
mod mods;
mod render;
mod sound;
#[cfg(test)]
mod tests;
mod ui;
use sim::Difficulty;
use winit::event_loop::EventLoop;

use app::App;
use game::Game;
use mods::Mods;

fn main() {
    let seed = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs() as u32);
    let mut app = App::new(Game::new(Mods::open(Mods::folder()), seed, Difficulty::Easy));
    EventLoop::new().expect("a desktop session").run_app(&mut app).expect("the event loop");
}
