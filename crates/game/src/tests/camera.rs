use sim::{Difficulty, Order};
use spirv_std::glam::Vec2;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

use crate::game::{Action, Game, ME};

#[test]
fn nothing_moves_until_the_player_starts() {
    let mut game = Game::new(crate::mods::Mods::open(None), 3, Difficulty::Easy);
    game.run(2.0);
    assert_eq!(game.world.tick, 0);
    game.press(Action::Difficulty(Difficulty::Hard));
    assert_eq!(game.world.difficulty, Difficulty::Hard);
    let whole = game.size() * game.zoom;
    assert!(whole.x <= game.screen.x && whole.y <= game.screen.y, "the whole map fits");
}

#[test]
fn starting_flies_the_camera_home() {
    let game = Game::playing();
    assert_eq!(game.zoom, 8.0);
    assert!(game.center.distance(game.middle_of(game.home())) < 3.0);
    assert!(game.leaderboard);
}

#[test]
fn one_click_attacks_and_dragging_pans() {
    let mut game = Game::playing();
    game.paint();
    let next = game.spot(game.home() + 8);
    game.click_at(next);
    let sent = game.me().troops / 5;
    assert_eq!(game.orders, [Order::Attack { player: ME, target: tile::NOBODY, troops: sent }]);
    let before = game.me().tiles;
    game.run(2.0);
    assert!(game.me().tiles > before + 50, "{} tiles after {before}", game.me().tiles);

    let (center, from) = (game.center, Vec2::new(800.0, 300.0));
    game.move_to(from);
    game.button(MouseButton::Left, ElementState::Pressed);
    game.move_to(from + Vec2::new(4.0, 0.0));
    assert_eq!(game.center, center - Vec2::new(0.5, 0.0), "pans from the first pixel");
    game.move_to(from + Vec2::new(80.0, 0.0));
    game.button(MouseButton::Left, ElementState::Released);
    assert_eq!(game.center, center - Vec2::new(10.0, 0.0));
    assert!(game.orders.is_empty(), "a drag is not a click");
}

#[test]
fn the_wheel_zooms_at_the_mouse_and_shift_changes_the_share() {
    let mut game = Game::playing();
    game.move_to(Vec2::new(1000.0, 300.0));
    let (under, zoom) = (game.world_at(game.mouse), game.zoom);
    game.wheel(1.0);
    assert!((game.zoom / zoom - 1.2).abs() < 1e-3);
    assert!(game.world_at(game.mouse).distance(under) < 0.01);
    game.wheel(-1.0);
    assert!((game.zoom / zoom - 1.2 * 0.857).abs() < 1e-2);
    (0..9).for_each(|_| game.wheel(-100.0));
    assert_eq!(game.zoom, 0.2);

    game.key(KeyCode::ShiftLeft, true);
    game.wheel(0.0);
    assert_eq!(game.share, 20);
    game.wheel(1.0);
    assert_eq!((game.share, game.zoom), (30, 0.2));
    game.key(KeyCode::ShiftLeft, false);
    (0..5).for_each(|_| game.tap(KeyCode::KeyT));
    assert_eq!(game.share, 1);
    game.tap(KeyCode::KeyY);
    assert_eq!(game.share, 10);
}

#[test]
fn keys_move_the_camera() {
    let mut game = Game::playing();
    let (center, zoom) = (game.center, game.zoom);
    game.key(KeyCode::KeyD, true);
    game.advance(0.1);
    game.key(KeyCode::KeyD, false);
    assert!((game.center.x - center.x - 125.0 / 8.0).abs() < 0.01);
    game.key(KeyCode::KeyQ, true);
    game.advance(0.1);
    game.key(KeyCode::KeyQ, false);
    assert!(game.zoom < zoom);
}

/// Every frame moves a boat about as far as the one before, also around corners.
#[test]
fn boats_glide() {
    let mut game = Game::playing();
    let (w, start) = (game.world.width, 100 * game.world.width + 100);
    // Alternates between straight and diagonal steps.
    let mut path: Vec<u32> = (0..60).map(|i| start + i + i / 2 * w).collect();
    path.reverse();
    game.world.boats.push(sim::Boat { id: u32::MAX, path, player: ME, troops: 5000, home: false });
    game.run(0.4);
    // Nations have boats out too.
    let at = |game: &Game| game.world.boats.iter().find(|b| b.id == u32::MAX).expect("still sailing").at();
    let spot = |game: &Game| game.glide(u32::MAX, at(game));
    let mut last = spot(&game);
    for _ in 0..180 {
        game.advance(1.0 / 60.0);
        let now = spot(&game);
        // Ten tiles a second, each 1 to 1.4 long.
        let step = (now - last).length() * 6.0;
        assert!((0.95..1.45).contains(&step), "{step} tiles a tick");
        last = now;
    }
    game.paused = true;
    game.advance(1.0 / 60.0);
    assert_eq!(spot(&game), last, "it stays put when paused");

    let trail = &game.trails[&u32::MAX];
    assert!(trail.len() > 30 && trail.last() == Some(&at(&game)), "{trail:?}");
    game.paused = false;
    game.world.boats.clear();
    game.run(0.2);
    assert!(!game.trails.contains_key(&u32::MAX), "a trail goes with its boat");
}
