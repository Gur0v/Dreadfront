mod app;
mod canvas;
mod game;
mod render;
#[cfg(test)]
mod tests;
mod ui;
use sim::Difficulty;
use winit::event_loop::EventLoop;

use app::App;
use game::Game;

fn main() {
    let seed = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs() as u32);
    let mut app = App::new(Game::new(seed, Difficulty::Easy));
    EventLoop::new().expect("a desktop session").run_app(&mut app).expect("the event loop");
}
