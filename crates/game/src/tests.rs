//! Plays through the real input handlers. Set `DREADFRONT_SHOTS` to a folder to keep the
//! pictures.

use sim::{Difficulty, Kind, Order, Role, Weapon, World};
use spirv_std::glam::Vec2;
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::keyboard::KeyCode;

use crate::game::{Action, Game, ME, Tool};
use crate::paint::Painter;
use crate::render::tests::{canvas, gpu, pixels};

impl Game {
    fn move_to(&mut self, to: Vec2) {
        let position = PhysicalPosition::new(to.x as f64, to.y as f64);
        self.pointer(WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position });
    }

    fn button(&mut self, button: MouseButton, state: ElementState) {
        self.pointer(WindowEvent::MouseInput { device_id: DeviceId::dummy(), state, button });
    }

    fn click_at(&mut self, at: Vec2) {
        self.move_to(at);
        self.button(MouseButton::Left, ElementState::Pressed);
        self.button(MouseButton::Left, ElementState::Released);
    }

    fn wheel(&mut self, notches: f32) {
        self.pointer(WindowEvent::MouseWheel {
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
        crate::paint(&mut Painter::default(), self);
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
        let roles = [vec![Role::Human], vec![Role::Nation; 12], vec![Role::Tribe; 40]].concat();
        let world = World::new(768, 384, 9, Difficulty::Easy, &roles);
        let mut game = Self::with(world);
        game.paint();
        let open = |t: &u32| {
            let w = &game.world;
            let free = |t: u32| tile::is_land(w.tiles[t as usize]) && w.owner(t) == tile::NOBODY;
            (0..15).all(|d| free(t + d) && free(t - d) && free(t + d * 768) && free(t - d * 768))
        };
        let home = (768 * 60..768 * 320).find(open).expect("room to start");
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
}

#[test]
fn nothing_moves_until_the_player_starts() {
    let mut game = Game::new(3, Difficulty::Easy);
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

#[test]
fn the_slider_sets_the_share() {
    let mut game = Game::playing();
    game.press(Action::Slide);
    assert_eq!(game.share, 50);
    game.button(MouseButton::Left, ElementState::Pressed);
    game.move_to(Vec2::new(1590.0, 200.0));
    assert_eq!(game.share, 100);
    let center = game.center;
    game.button(MouseButton::Left, ElementState::Released);
    assert_eq!((game.center, game.orders.len()), (center, 0), "sliding doesn't touch the map");
}

#[test]
fn building_upgrading_and_reasons_why_not() {
    let mut game = Game::playing();
    let city = Tool::Build(Kind::City);
    game.press(Action::Pick(city));
    assert_eq!(game.tool, Some(city));
    let home = game.spot(game.home());
    game.world.players[ME as usize].gold = 0;
    game.click_at(home);
    assert_eq!(game.toast.expect("a reason").0, "Not enough gold");

    let mut game = game.rich();
    game.click_at(home);
    assert_eq!(game.tool, None);
    game.run(3.0);
    assert_eq!(game.me().finished[Kind::City as usize], 1);
    // Close to the first, it adds a level.
    game.tap(KeyCode::Digit1);
    game.paint();
    game.click_at(home);
    game.run(0.2);
    assert_eq!((game.world.buildings.len(), game.world.buildings[0].level), (1, 2));

    game.tap(KeyCode::Digit8);
    game.click_at(home);
    assert_eq!(game.toast.expect("a reason").0, "Needs a silo");
    game.tap(KeyCode::Escape);
    assert_eq!(game.tool, None);
}

#[test]
fn the_round_menu() {
    let mut game = Game::playing().rich();
    let home = game.spot(game.home());
    let open = |game: &mut Game| {
        game.paint();
        game.move_to(home);
        game.button(MouseButton::Right, ElementState::Pressed);
        assert!(game.menu.is_some());
        game.paint();
    };
    open(&mut game);
    // Left is "Build" on own land; a city is at the top of the next page.
    game.click_at(home - Vec2::new(65.0, 0.0));
    assert!(game.menu.is_some());
    game.click_at(home - Vec2::new(0.0, 65.0));
    assert!(game.menu.is_none());
    assert!(matches!(game.orders[..], [Order::Build { kind: Kind::City, .. }]));
    game.orders.clear();

    open(&mut game);
    game.click_at(home + Vec2::new(300.0, 0.0));
    assert!(game.menu.is_none() && game.orders.is_empty(), "a click outside only closes it");
    open(&mut game);
    game.tap(KeyCode::Escape);
    assert!(game.menu.is_none());
}

#[test]
fn alliances_by_card_and_key() {
    let mut game = Game::playing();
    let nation = (2..14).find(|&p| game.world.players[p as usize].alive()).unwrap();
    game.world.requests.push(sim::Request { from: nation, to: ME, expires: game.world.tick + 200 });
    game.run(0.4);
    game.press(Action::Order(Order::Ally { player: ME, with: nation }));
    game.run(0.2);
    assert!(game.world.allied(ME, nation));
    game.look_at(game.world.players[nation as usize].home, 8.0);
    game.paint();
    game.move_to(game.screen / 2.0);
    game.tap(KeyCode::KeyL);
    game.run(0.2);
    assert!(!game.world.allied(ME, nation) && game.world.is_traitor(ME));
}

/// The buttons on the panel of whoever was picked.
#[test]
fn deals_from_the_info_panel() {
    let mut game = Game::playing();
    let nation = (2..14).find(|&p| game.world.players[p as usize].alive()).unwrap();
    game.pinned = Some(nation);
    let embargo = |on, stop| Action::Order(Order::Embargo { player: ME, on, stop });
    game.press(embargo(nation, true));
    game.run(0.4);
    assert!(!game.world.trades(ME, nation) && game.pinned == Some(nation), "it stays open");
    game.press(embargo(nation, false));
    game.run(0.4);
    assert!(!game.world.has_embargo(ME, nation));
    game.press(Action::Order(Order::Target { player: ME, who: nation }));
    game.run(0.4);
    game.press(Action::Say("You marked a target just now"));
    assert!(game.toast.is_some());

    game.pinned = Some(ME);
    game.press(Action::TradeAll { stop: true });
    game.run(0.4);
    let banned =
        |game: &Game| (2..game.world.players.len() as u32).filter(|&p| game.world.has_embargo(ME, p)).count();
    let others = (2..game.world.players.len() as u32).filter(|&p| game.world.is_player(p)).count();
    assert!(banned(&game) >= others && others > 0);
    game.press(Action::TradeAll { stop: false });
    game.run(0.4);
    assert_eq!(banned(&game), 0);
    game.press(Action::Unpin);
    assert_eq!(game.pinned, None);
}

#[test]
fn losing_ends_the_match_and_a_new_one_can_start() {
    let mut game = Game::playing();
    let mine: Vec<u32> = (0..game.world.tiles.len() as u32).filter(|&t| game.world.owner(t) == ME).collect();
    game.world.nukes.push(sim::Nuke {
        player: 2,
        weapon: Weapon::Hydrogen,
        from: 0,
        to: mine[0],
        launched: game.world.tick,
        path: vec![(0.0, 0.0)],
        doomed: None,
    });
    game.run(0.3);
    assert!(!game.me().alive());
    game.paint();
    assert!(game.hits.iter().all(|h| h.1 != Action::NewGame), "a stray click doesn't restart");
    game.run(0.5);
    game.press(Action::Watch);
    assert!(game.watching);
    game.press(Action::NewGame);
    assert!(game.world.spawning() && !game.watching);
    let land = (0..game.world.tiles.len() as u32).find(|&t| tile::is_land(game.world.tiles[t as usize]));
    let land = game.spot(land.expect("some land"));
    game.click_at(land);
    assert!(game.orders.is_empty(), "a double click doesn't pick a start");
    game.run(0.5);
    game.click_at(land);
    assert!(matches!(game.orders[..], [Order::Spawn { .. }]));
}

#[test]
fn the_mouse_only_points_at_what_it_is_over() {
    let mut game = Game::playing();
    game.pointer(WindowEvent::CursorLeft { device_id: DeviceId::dummy() });
    assert_eq!(game.hover(), None, "it's outside the window");

    // The panel of the country under the mouse lies over that country, and stays.
    game.look_at(game.home(), 32.0);
    game.move_to(game.screen / 2.0);
    game.run(0.1);
    game.paint();
    let panel = game.hits.iter().find(|h| h.1 == Action::Nothing && h.0.y0 < 20.0 && h.0.width() > 400.0);
    let at = panel.expect("the panel").0.center();
    game.move_to(Vec2::new(at.x as f32, at.y as f32));
    for _ in 0..20 {
        game.advance(0.05);
        game.paint();
        assert_eq!(game.pointed.map(|p| p.0), Some(ME));
    }
}

#[test]
fn shift_and_the_wheel_change_the_share_by_how_far_it_turns() {
    let mut game = Game::playing();
    let before = game.share;
    game.key(KeyCode::ShiftLeft, true);
    game.wheel(0.0);
    assert_eq!(game.share, before);
    game.wheel(1.0);
    assert_eq!(game.share, before + 10);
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
    let spot = |game: &Game| game.glide(u32::MAX, game.world.boats[0].at());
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
}

/// Draws a start, and a late match with everything in it.
#[test]
fn draws_the_game() {
    let (device, queue) = gpu();
    let mut screen = crate::Canvas::new(device.clone(), queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    let mut shot = |game: &mut Game, name: &str| {
        let target = canvas(&device, (1600, 900));
        // Twice: the panels need to know what's under the mouse.
        for _ in 0..2 {
            screen.draw(game, 1.0, &target.create_view(&Default::default()));
        }
        let pixels = pixels(&device, &queue, &target, name);
        let at = |x: usize, y: usize| {
            let i = (y * 1600 + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let mut seen: Vec<_> = (0..90).flat_map(|y| (0..160).map(move |x| at(x * 10, y * 10))).collect();
        seen.sort();
        seen.dedup();
        assert!(seen.len() > 100, "{name}: only {} colors", seen.len());
        at(800, 888)
    };
    let mut game = Game::new(7, Difficulty::Medium);
    game.move_to(Vec2::new(800.0, 300.0));
    shot(&mut game, "start");

    let land = |t: &u32| {
        let w = &game.world;
        (0..12).all(|d| w.owner(t + d * 2048) == 0 && tile::is_land(w.tiles[(t + d) as usize]))
            && tile::is_land(w.tiles[(t + 2048 * 11) as usize])
    };
    let home = (2048 * 300..2048 * 900).find(land).expect("room to start");
    game.world.step(&[Order::Spawn { player: ME, at: home }]);
    game.run(1.0);
    for _ in 0..60 {
        game.world.players[ME as usize].troops = 2_000_000;
        let near: Vec<u32> = (0..12).filter(|&p| p != ME && game.world.touches(ME, p)).collect();
        game.orders.push(Order::Attack { player: ME, target: 0, troops: 100_000 });
        game.orders.extend(near.into_iter().map(|target| Order::Attack {
            player: ME,
            target,
            troops: 90_000,
        }));
        game.run(2.0);
    }
    let mut game = game.rich();
    let mine: Vec<u32> = (0..game.world.tiles.len() as u32).filter(|&t| game.world.owner(t) == ME).collect();
    for i in 0..40 {
        let (kind, at) = (Kind::ALL[i % 6], mine[i * 7919 % mine.len()]);
        game.orders.push(Order::Build { player: ME, kind, at });
        game.run(0.1);
    }
    game.run(35.0);
    game.world.players.iter_mut().filter(|p| p.role == Role::Nation).for_each(|p| p.gold += 8_000_000);
    let foe = (0..game.world.tiles.len() as u32)
        .find(|&t| game.world.owner(t) > ME && game.world.owner(t) < 72)
        .expect("a nation still stands");
    game.orders.push(Order::Nuke { player: ME, weapon: Weapon::Hydrogen, at: foe, flip: false });
    game.run(1.0);
    let (x, y) = game.me().center().expect("alive");
    game.look_at(y * 2048 + x, 3.2);
    game.move_to(Vec2::new(900.0, 420.0));
    game.run(0.5);
    let bar = shot(&mut game, "near");
    assert!(bar.iter().all(|c| *c < 90), "the control panel is at the bottom, not {bar:?}");
    game.tool = Some(Tool::Nuke(Weapon::Atom));
    game.look_at(y * 2048 + x, 8.0);
    shot(&mut game, "close");
    game.tool = None;
    (game.center, game.zoom) = (game.size() / 2.0, 0.78);
    game.next_look();
    shot(&mut game, "far");
    game.held.insert(KeyCode::Space);
    shot(&mut game, "relations");
    game.held.clear();
    let open = game.spot(foe);
    game.move_to(open);
    game.button(MouseButton::Right, ElementState::Pressed);
    game.move_to(open + Vec2::new(65.0, 0.0));
    shot(&mut game, "menu");
}

/// Draws the panels that only show up at certain moments.
#[test]
fn draws_the_panels() {
    let (device, queue) = gpu();
    let mut screen = crate::Canvas::new(device.clone(), queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    let mut shot = |game: &mut Game, name: &str| {
        let target = canvas(&device, (game.screen.x as u32, game.screen.y as u32));
        for _ in 0..2 {
            screen.draw(game, 1.0, &target.create_view(&Default::default()));
        }
        pixels(&device, &queue, &target, name);
    };
    let mut game = Game::playing();
    game.paint();
    game.click_at(game.spot(game.home() + 8));
    game.run(6.0);
    let foes: Vec<u32> = (2..54).filter(|&p| game.world.touches(ME, p)).collect();
    for target in foes {
        game.orders.push(Order::Attack { player: ME, target, troops: 9000 });
    }
    game.run(0.5);
    let nation = (2..14).find(|&p| game.world.players[p as usize].alive()).expect("a nation");
    game.world.requests.push(sim::Request { from: nation, to: ME, expires: game.world.tick + 150 });
    game.advance(0.0);
    game.zoom = 5.0;
    game.paint();
    let action = Action::Pick(Tool::Build(Kind::Factory));
    let button = game.hits.iter().find(|h| h.1 == action).expect("a factory button").0.center();
    game.move_to(Vec2::new(button.x as f32, button.y as f32));
    shot(&mut game, "panels");
    assert!(game.under_mouse() == Some(action), "the tooltip leaves its button free");
    game.pinned = Some(nation);
    game.look_at(game.home(), 5.0);
    game.move_to(Vec2::ZERO);
    game.resize(winit::dpi::PhysicalSize::new(1024, 680), 1.0);
    shot(&mut game, "narrow");
    game.orders.push(Order::Ally { player: ME, with: nation });
    game.run(0.2);
    shot(&mut game, "ally");
    game.pinned = Some(ME);
    shot(&mut game, "self");
    game.resize(winit::dpi::PhysicalSize::new(1600, 900), 1.0);
    game.pinned = None;
    game.world.winner = Some(ME);
    game.ended = Some(game.now - 1.0);
    game.world.players[ME as usize].tiles = game.world.land * 81 / 100;
    game.move_to(Vec2::new(800.0, 60.0));
    shot(&mut game, "end");
}

/// In windows of every size, no panel lies on another.
#[test]
fn panels_never_overlap() {
    let sizes = [(768, 560), (800, 600), (960, 640), (1100, 700), (1280, 720), (1400, 800), (1920, 1080)];
    for ((w, h), scale) in sizes.into_iter().flat_map(|size| [(size, 1), (size, 2)]) {
        let screen = winit::dpi::PhysicalSize::new(w * scale, h * scale);
        let mut start = Game::new(5, Difficulty::Medium);
        start.resize(screen, scale as f64);
        apart(&mut start, 2);

        let mut game = Game::playing();
        game.resize(screen, scale as f64);
        for from in 2..5 {
            game.world.requests.push(sim::Request { from, to: ME, expires: game.world.tick + 150 });
        }
        for id in 0..12 {
            let path = vec![game.home(); 30];
            game.world.boats.push(sim::Boat { id, path, player: ME, troops: 5000, home: false });
        }
        game.pinned = Some(2);
        for (leaderboard, message, watching) in
            [(true, true, false), (true, false, false), (false, true, false), (true, true, true)]
        {
            (game.leaderboard, game.paused, game.watching) = (leaderboard, message, watching);
            game.toast = message.then_some(("Not enough gold", game.now));
            apart(&mut game, 8);
        }
    }
}

/// Paints, then checks that at least so many panels are in the window and none lies on another.
fn apart(game: &mut Game, least: usize) {
    game.paint();
    let (w, h) = (game.screen.x as f64, game.screen.y as f64);
    let panels: Vec<_> = game.hits.iter().filter(|h| h.1 == Action::Nothing).map(|h| h.0).collect();
    assert!(panels.len() >= least, "{w}x{h}: only {} panels", panels.len());
    for (i, a) in panels.iter().enumerate() {
        let on = a.x0 >= 0.0 && a.y0 >= 0.0 && a.x1 <= w && a.y1 <= h;
        assert!(on, "{w}x{h}: {a:?} is outside");
        for b in &panels[i + 1..] {
            assert!(a.intersect(*b).area() < 1.0, "{w}x{h}: {a:?} lies on {b:?}");
        }
    }
}

impl Game {
    /// Settles the names after a jump in time.
    fn next_look(&mut self) {
        self.run(3.5);
    }
}

#[test]
fn the_window_icon_decodes() {
    crate::icon();
}
