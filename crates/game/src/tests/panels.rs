use std::fmt::Write;

use sim::{Difficulty, Kind, Order, Weapon};
use spirv_std::glam::Vec2;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceId, ElementState, MouseButton, WindowEvent};
use winit::keyboard::KeyCode;

use crate::game::{Action, Game, ME, Tool};
use crate::mods::Mods;
use crate::mods::tests::Folder;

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
    let city = Tool::Build(Kind::CITY);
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
    assert_eq!(game.me().finished[Kind::CITY.index()], 1);
    // Close to the first, it adds a level.
    game.tap(KeyCode::Digit1);
    game.paint();
    game.click_at(home);
    game.run(0.2);
    assert_eq!((game.world.buildings.len(), game.world.buildings[0].level), (1, 2));

    game.tap(KeyCode::Digit8);
    game.click_at(home);
    assert_eq!(game.toast.expect("a reason").0, "Needs a missile silo");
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
    assert!(matches!(game.orders[..], [Order::Build { kind: Kind::CITY, .. }]));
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
        weapon: Weapon::HYDROGEN,
        from: 0,
        to: mine[0],
        launched: game.world.tick,
        path: vec![(0.0, 0.0)],
        doomed: None,
        shot_by: 0,
        part: false,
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
fn the_clock_stops_while_the_result_is_up() {
    let mut game = Game::playing();
    game.world.winner = Some(ME);
    game.run(0.5);
    let end = game.world.tick;
    game.run(5.0);
    assert_eq!(game.world.tick, end);
    game.press(Action::Watch);
    game.run(1.0);
    assert!(game.world.tick > end, "it goes on when you keep playing");
}

#[test]
fn the_mouse_only_points_at_what_it_is_over() {
    let mut game = Game::playing();
    game.pointer(&WindowEvent::CursorLeft { device_id: DeviceId::dummy() });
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

/// In windows of every size, no panel lies on another.
#[test]
fn panels_never_overlap() {
    let sizes = [(768, 560), (800, 600), (960, 640), (1100, 700), (1280, 720), (1400, 800), (1920, 1080)];
    for ((w, h), scale) in sizes.into_iter().flat_map(|size| [(size, 1), (size, 2)]) {
        let screen = winit::dpi::PhysicalSize::new(w * scale, h * scale);
        let mut start = Game::new(Mods::open(None), 5, Difficulty::Medium);
        start.resize(screen, scale as f64);
        apart(&mut start, 1);
        assert!(start.hits.iter().all(|h| h.1 != Action::Leaderboard), "nobody to rank yet");

        for mut game in [Game::playing(), modded(20)] {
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
}

/// A match with a mod that adds so many of everything, with long names.
fn modded(count: usize) -> Game {
    let mut file = String::new();
    for i in 0..count {
        for (section, rest) in [
            ("buildings", "badge = { corners = 6, size = 1.0 }\nbuild_seconds = 2\nprice = 1000"),
            (
                "ships",
                "price = 9\nhealth = 9\ndamage = 9\nreload_seconds = 2\nsight = 9\npatrol = 9\nspeed = 1",
            ),
            ("nukes", "size = 2.2\nprice = 1000\nblast = { all = 12, half = 30, betrayal = 150 }"),
            ("actions", "price = 1000\ncooldown_seconds = 60\ndoes = [{ troops = 5000 }]"),
        ] {
            write!(file, "[{section}.new{i}]\nname = 'WWWWWWWWWWWWWWWWWWWWWW{i:02}'\n").expect("a string");
            write!(file, "about = '{}'\nicon = 'coin'\n{rest}\n", "W".repeat(80)).expect("a string");
        }
    }
    let mut stack = sim::Stack::default();
    stack.add(&file).expect("valid");
    Game::playing_with(stack.rules().expect("valid").into())
}

#[test]
fn what_mods_add_has_buttons() {
    let mut game = modded(1).rich();
    let before = game.me().gold;
    game.press(Action::Pick(Tool::Act(0)));
    game.run(0.2);
    assert!(before - game.me().gold > 0 && game.world.action_cooldown(ME, 0) > 500);
    game.press(Action::Pick(Tool::Act(0)));
    assert_eq!(game.toast.expect("a reason").0, "Not ready yet");
    let new = Tool::Build(Kind(6));
    game.press(Action::Pick(new));
    assert_eq!(game.tool, Some(new));
    game.click_at(game.spot(game.home()));
    game.run(0.2);
    assert_eq!(game.world.buildings[0].kind, Kind(6));
    assert!(game.hits.iter().all(|h| h.1 != Action::MoreTools), "both fit");

    // More than fit: every one has its turn.
    let mut game = modded(40);
    game.resize(PhysicalSize::new(1600, 900), 2.0);
    game.paint();
    let button = game.hits.iter().find(|h| h.1 == Action::Pick(new)).expect("a button").0.center();
    game.move_to(Vec2::new(button.x as f32, button.y as f32));
    game.paint();
    let inside = |r: &vello::kurbo::Rect| r.x0 >= 0.0 && r.x1 <= 1600.0;
    assert!(game.hits.iter().filter(|h| h.1 == Action::Nothing).all(|h| inside(&h.0)), "its tip fits");
    let mut seen = std::collections::HashSet::new();
    for _ in 0..40 {
        game.paint();
        seen.extend(game.hits.iter().filter_map(|h| match h.1 {
            Action::Pick(tool) => Some(format!("{tool:?}")),
            _ => None,
        }));
        game.press(Action::MoreTools);
    }
    assert_eq!(seen.len(), 10 + 160);
}

#[test]
fn the_cursor_is_a_hand_on_buttons() {
    let mut game = Game::playing();
    game.paint();
    let buttons: Vec<_> = game.hits.iter().filter(|h| h.1 != Action::Nothing).map(|h| h.0).collect();
    assert!(buttons.len() > 15, "the tools, the slider, the clock and the leaderboard");
    for area in buttons {
        game.move_to(Vec2::new(area.center().x as f32, area.center().y as f32));
        assert!(game.on_button(), "{area:?}");
    }
    let panel = game.hits.iter().find(|h| h.1 == Action::Nothing).expect("a panel").0;
    game.move_to(Vec2::new(panel.x0 as f32 + 1.0, panel.y0 as f32 + 1.0));
    assert!(!game.on_button(), "the edge of a panel does nothing");
    let home = game.spot(game.home());
    game.move_to(home);
    assert!(!game.on_button(), "the map isn't a button");

    // At your own land the round menu has Info at the top, and nothing to attack in the middle.
    game.button(MouseButton::Right, ElementState::Pressed);
    let middle = game.menu.as_ref().expect("open").at;
    let middle = Vec2::new(middle.x as f32, middle.y as f32);
    game.move_to(middle);
    assert!(!game.on_button());
    game.move_to(middle - Vec2::new(0.0, 65.0));
    assert!(game.on_button());
}

#[test]
fn mods_are_turned_on_in_the_list() {
    let folder = Folder::new("list");
    folder.add("a", "match.win_share = 60");
    folder.add("reinforcements", include_str!("../../../../mods/reinforcements/rules.toml"));
    let mut game = Game::new(folder.open(), 3, Difficulty::Easy);
    game.resize(PhysicalSize::new(1600, 900), 1.0);
    let map = game.world.tiles.clone();
    game.press(Action::Mods);
    assert!(game.on_button(), "the cursor is a hand");
    game.press(Action::SwitchMod(1));
    assert!(game.mods.list[1].on && game.world.rules.actions.len() == 1);
    assert_eq!(
        (game.mod_page, &game.world.tiles),
        (Some(0), &map),
        "the list stays open, the map is the same"
    );
    game.press(Action::RaiseMod(1));
    assert_eq!(game.mods.list[0].id, "reinforcements");
    folder.add("a", "match.win_share = 50");
    game.focus();
    game.press(Action::SwitchMod(1));
    assert_eq!(game.world.rules.game.win_share, 50, "changes to files are seen");
    game.tap(KeyCode::Escape);
    assert_eq!(game.mod_page, None);

    // A match keeps its rules, and the next one has those of the mods again.
    let home = (0..game.world.tiles.len() as u32)
        .find(|&t| tile::is_land(game.world.tiles[t as usize]) && game.world.owner(t) == tile::NOBODY);
    game.mod_page = Some(0);
    game.orders.push(Order::Spawn { player: ME, at: home.expect("free land") });
    game.run(0.2);
    assert_eq!(game.mod_page, None, "the list closes when the match starts");
    folder.add("a", "match.win_share = 40");
    game.focus();
    assert_eq!(game.world.rules.game.win_share, 50);
    let mut game = game.rich();
    let before = game.me().gold;
    game.press(Action::Pick(Tool::Act(0)));
    game.run(0.2);
    assert!(game.me().gold < before);
    game.act(Action::NewGame);
    assert_eq!((game.world.rules.game.win_share, game.world.rules.actions.len()), (40, 1));
}

#[test]
fn the_list_of_mods_fits() {
    let folder = Folder::new("fits");
    for i in 0..64 {
        folder.add(
            &format!("{i:02}{}", "W".repeat(60)),
            if i % 3 == 0 { "a = = 1" } else { "match.boats = 9" },
        );
    }
    for list in [folder.open(), Mods::open(None)] {
        let many = list.list.len();
        let mut game = Game::new(list, 3, Difficulty::Easy);
        for size in [(768, 560), (1600, 900)] {
            game.resize(PhysicalSize::new(size.0, size.1), 1.0);
            game.mod_page = Some(0);
            let mut seen = std::collections::HashSet::new();
            for page in 0..64 {
                game.mod_page = Some(page);
                apart(&mut game, 2);
                seen.extend(game.hits.iter().filter_map(|h| match h.1 {
                    Action::SwitchMod(i) => Some(i),
                    _ => None,
                }));
            }
            assert_eq!(seen.len(), many);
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

/// A match of rich nations at sea, stepped until this is so.
fn sea_match(until: impl Fn(&Game) -> bool) -> Game {
    let mut game = Game::new(Mods::open(None), 7, Difficulty::Hard);
    let free = |&t: &u32| tile::is_land(game.world.tiles[t as usize]) && game.world.owner(t) == tile::NOBODY;
    let home = (0..game.world.tiles.len() as u32).find(free).expect("free land");
    game.world.step(&[Order::Spawn { player: ME, at: home }]);
    for tick in 0..3000 {
        if tick % 300 == 0 {
            game.world.players.iter_mut().skip(2).for_each(|p| p.gold += 1_000_000);
        }
        game.world.step(&[]);
        if until(&game) {
            return game;
        }
    }
    panic!("it never happened");
}

#[test]
fn only_fights_get_a_ring() {
    let chased =
        |g: &Game| g.world.warships.iter().position(|s| g.world.trade.iter().any(|t| Some(t.id) == s.prey));
    let mut game = sea_match(|g| chased(g).is_some() && g.world.warships.len() > 1);
    let i = chased(&game).expect("just found");
    game.world.warships[i].player = ME;
    assert!(!game.in_my_fight(&game.world.warships[i]), "it only follows a trade ship");
    let other = game.world.warships.iter().find(|s| s.player != ME).expect("another").id;
    game.world.warships[i].prey = Some(other);
    assert!(game.in_my_fight(&game.world.warships[i]));
    game.world.warships[i].player = 3;
    assert_eq!(game.in_my_fight(&game.world.warships[i]), game.world.ship_owner(other) == Some(ME));
}

#[test]
fn shells_fly_from_ship_to_ship_nose_first() {
    let hot = |g: &Game| g.world.shells.iter().any(|s| s.lands > s.fired + 15);
    let mut game = sea_match(hot);
    game.run(1.0);
    let mut seen = std::collections::HashMap::new();
    let (mut frames, mut skids, mut landed) = (0, 0, 0);
    for _ in 0..3000 {
        game.advance(0.02);
        let partial = game.partial() as f32;
        for shell in &game.world.shells {
            let flight = &game.flights[&(shell.by, shell.fired)];
            let at = flight.at + flight.steps[1] * partial;
            let way = flight.steps[0].lerp(flight.steps[1], partial);
            let target = game.glide(shell.ship, shell.to);
            let last = seen.insert((shell.by, shell.fired), (at, shell.lands, at.distance(target)));
            if let Some((was, ..)) = last
                && at.distance(was) > 0.1
            {
                frames += 1;
                skids += (way.angle_to(at - was).abs() > 0.15) as u32;
            } else if last.is_none() && shell.fired == game.world.tick {
                let gun = game.glide(shell.by, shell.from);
                assert!(at.distance(gun) < 4.0, "it leaves from the ship: {at} and {gun}");
            }
        }
        let tick = game.world.tick;
        seen.retain(|_, (_, lands, far)| {
            if *lands == tick {
                assert!(*far < 2.0, "it hits what it's meant for, not {far} tiles away");
                landed += 1;
            }
            *lands > tick
        });
    }
    assert!(landed > 5, "{landed} shells");
    // Only when the target turns just before it hits.
    assert!(skids * 50 < frames, "it flies where it points, except in {skids} of {frames} frames");
}
