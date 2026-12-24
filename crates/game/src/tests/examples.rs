//! The mods in the folder `mods`, and what else mods bring to the screen.

use sim::{Difficulty, Line, Order};
use spirv_std::glam::Vec2;
use winit::dpi::PhysicalSize;
use winit::keyboard::KeyCode;

use crate::game::{Action, Game, ME, Tool};
use crate::mods::Mods;
use crate::mods::tests::Folder;

/// A match with these mods, with the player on the first land there's room on.
fn start(mods: Mods) -> Game {
    let mut game = Game::new(mods, 3, Difficulty::Easy);
    game.resize(PhysicalSize::new(1600, 900), 1.0);
    let world = &game.world;
    let width = world.width;
    let free = |t: u32| {
        world.tiles.get(t as usize).is_some_and(|&t| tile::is_land(t) && tile::owner(t) == tile::NOBODY)
    };
    let room =
        |t: &u32| (0..15).all(|d| free(t + d) && free(t - d) && free(t + d * width) && free(t - d * width));
    let home = (width * 20..width * (world.height - 20)).find(room).expect("room to start");
    game.orders.push(Order::Spawn { player: ME, at: home });
    game.run(0.3);
    assert!(game.me().alive());
    game.run(4.0);
    game
}

#[test]
fn king_of_the_hill() {
    let (_folder, mods) = Folder::example("king-of-the-hill");
    let mut game = start(mods);
    assert!(game.log.iter().any(|l| l.text.contains("Hold the hill")), "{:?}", game.world.messages);
    game.run(28.0);
    assert!(game.world.markers.is_empty(), "the first one is gone");

    game.paint();
    let show = game.world.panels[0].lines.iter().find_map(|l| match l {
        Line::Button(button, _) => Some(Order::Press { player: ME, script: 0, button: *button }),
        _ => None,
    });
    game.press(Action::Order(show.expect("a button")));
    assert!(game.on_button(), "the cursor is a hand");
    game.run(0.3);
    let hill = game.world.markers[0].at;
    assert!(tile::is_land(game.world.tiles[hill as usize]));

    let width = game.world.width;
    for dy in 0..29 {
        for dx in 0..29 {
            game.world.hand_over(hill - 14 * width - 14 + dy * width + dx, ME);
        }
    }
    game.run(3.0);
    let lines = &game.world.panels[0].lines;
    assert_eq!(lines[0], Line::Value("Holds it".into(), "{1}".into()));
    assert!(matches!(&lines[1], Line::Bar(..)), "{lines:?}");
    game.run(190.0);
    assert!(game.world.scripts[0].is_some(), "it still runs");
    assert!(game.world.winner.is_some(), "three minutes are enough: {:?}", game.world.panels[0].lines);
}

#[test]
fn archipelago() {
    let (_folder, mods) = Folder::example("archipelago");
    let game = start(mods);
    assert_eq!((game.world.width, game.world.height), (1536, 768));
    let nation = (2..42).find(|&p| game.world.is_player(p)).expect("nations");
    let names =
        ["Coral League", "Saltmarsh", "Port Ember", "The Lagoons", "Tidewatch", "Palmyra", "Free Keys"];
    let given =
        (2..42).map(|p| game.looks.name(&game.world, p, ME)).filter(|n| names.contains(&&**n)).count();
    assert_eq!(given, names.len(), "each name once");

    let mut game = game.rich();
    game.press(Action::Pick(Tool::Act(0)));
    assert_eq!(game.tool, Some(Tool::Act(0)), "it needs a place");
    let there = game.world.players[nation as usize].home;
    game.look_at(there, 8.0);
    let spot = Vec2::new(800.0, 450.0);
    game.click_at(spot);
    game.run(0.2);
    assert!(game.world.boosted(nation, sim::Stat::Growth) < 1.0, "{:?}", game.toast);
    assert_eq!((&*game.world.markers[0].icon, game.tool), ("storm", None));
    let before = game.me().gold;
    while game.world.tick < 600 {
        // Nobody conquers the player meanwhile.
        game.world.players[ME as usize].troops = 10_000_000;
        game.run(0.1);
    }
    let me = game.me();
    assert!(me.gold > before + 100, "fishing pays: {before}, {}, {} tiles", me.gold, me.tiles);
}

#[test]
fn pictures_sounds_and_clashes() {
    let folder = Folder::new("pictures");
    let mut picture = Vec::new();
    let mut png = png::Encoder::new(&mut picture, 256, 128);
    png.set_color(png::ColorType::Rgb);
    // Water on the left, land on the right.
    let pixels: Vec<u8> =
        (0..256 * 128).flat_map(|i| if i % 256 < 128 { [30, 80, 200] } else { [110, 160, 80] }).collect();
    png.write_header().unwrap().write_image_data(&pixels).unwrap();
    // A tenth of a second at 8 kHz.
    let size = 800u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data");
    wav.extend(size.to_le_bytes());
    wav.extend([128; 800]);
    for id in ["a", "b"] {
        folder.add(id, "map = { nations = 3, tribes = 5 }");
        folder.put(&format!("{id}/map.png"), &picture);
        folder.put(&format!("{id}/sounds/horn.wav"), &wav);
        folder.put(&format!("{id}/looks.toml"), "colors.water = '#112233'\nsounds.start = 'horn'");
    }
    let mut mods = folder.open();
    mods.switch("a", true);
    mods.switch("b", true);
    let clashes = mods.list[1].clashes.join("\n");
    for what in ["the map", "the sound horn", "the color of water", "the sound for start", "map.nations"] {
        assert!(clashes.contains(what), "{what}: {clashes}");
    }
    let game = start(mods);
    assert_eq!((game.world.width, game.world.height, game.world.players.len()), (256, 128, 10));
    assert!(
        !tile::is_land(game.world.tiles[64 * 256 + 60]) && tile::is_land(game.world.tiles[64 * 256 + 200])
    );
    assert!(game.heard.iter().any(|s| s == "horn"), "{:?}", game.heard);
}

#[test]
fn programs_ask_for_trust_first() {
    let folder = Folder::new("trust");
    folder.add("tool", "");
    folder.put(&format!("tool/{}", native::Native::file()), "not a library");
    let mut game = Game::new(folder.open(), 3, Difficulty::Easy);
    game.resize(PhysicalSize::new(1600, 900), 1.0);
    game.press(Action::Mods);
    for answer in [Action::Distrust, Action::TrustMod(0)] {
        game.press(Action::SwitchMod(0));
        assert!(!game.mods.list[0].on, "it asks first");
        assert!(game.mods.list[0].error.is_none(), "and hasn't touched it");
        game.press(answer);
        assert_eq!(game.asking, None);
    }
    assert!(game.mods.list[0].on && game.mods.list[0].error.is_some(), "it tried to load it");
    assert!(folder.open().list[0].on, "the answer is kept");

    folder.put(&format!("tool/{}", native::Native::file()), "another one");
    let mods = folder.open();
    assert!(!mods.list[0].on && mods.list[0].needs_trust(), "another library has to be trusted anew");
    let mut game = Game::new(mods, 3, Difficulty::Easy);
    game.resize(PhysicalSize::new(1600, 900), 1.0);
    game.press(Action::Mods);
    game.press(Action::SwitchMod(0));
    game.tap(KeyCode::Escape);
    assert_eq!((game.mod_page, game.asking), (None, None), "Esc is a no");
}

#[test]
fn what_the_docs_show_works() {
    let folder = Folder::new("docs");
    let mut count = 0;
    for text in
        [include_str!("../../../../docs/modding.md"), include_str!("../../../../docs/modding-reference.md")]
    {
        for block in text.split("```toml\n").skip(1).map(|t| t.split("```").next().unwrap()) {
            // The one in the first list is indented, and mod.toml is in the way of its own test.
            if block.trim_start().starts_with("name =") {
                continue;
            }
            let id = format!("{count}");
            let looks = block.starts_with("[names]");
            let block = block.replace("launch = \"horn\"", "");
            folder.add(&id, if looks { "" } else { &block });
            if looks {
                folder.put(&format!("{id}/looks.toml"), &block);
            }
            count += 1;
        }
    }
    let mods = folder.open();
    assert!(count > 8 && mods.list.len() == count, "{count}");
    for m in &mods.list {
        assert_eq!(m.error, None, "example {}", m.id);
    }
}
