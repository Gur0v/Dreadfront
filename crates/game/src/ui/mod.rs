//! Everything drawn over the map.

pub mod hud;
pub mod look;
pub mod menu;
pub mod overlay;
pub mod paint;
use crate::game::Game;
use paint::Painter;

/// Paints everything over the map, and tells the game what can be clicked where.
pub fn paint(painter: &mut Painter, game: &mut Game) {
    painter.scene.reset();
    painter.hits.clear();
    painter.looks = game.looks.clone();
    overlay::draw(painter, game);
    hud::draw(painter, game);
    if let Some(menu) = &game.menu {
        menu.draw(painter, game);
    }
    std::mem::swap(&mut game.hits, &mut painter.hits);
}
