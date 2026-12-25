use sim::{Difficulty, Kind, Order, Role, Weapon};
use spirv_std::glam::Vec2;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

use crate::game::{Action, Game, ME, Tool};
use crate::mods::Mods;

/// Draws a start, and a late match with everything in it.
#[test]
fn draws_the_game() {
    let (device, queue) = gpu();
    let mut screen =
        crate::canvas::Canvas::new(device.clone(), queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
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
        seen.sort_unstable();
        seen.dedup();
        assert!(seen.len() > 100, "{name}: only {} colors", seen.len());
        at(800, 888)
    };
    let mut game = Game::new(Mods::open(None), 7, Difficulty::Medium);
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
    // Kept weak, or they gang up on someone who attacks all of them.
    let weaken = |game: &mut Game| {
        game.world.players.iter_mut().filter(|p| p.role == Role::Nation).for_each(|p| p.troops = 0);
    };
    for _ in 0..60 {
        weaken(&mut game);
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
        let (kind, at) = (Kind(i as u8 % 6), mine[i * 7919 % mine.len()]);
        game.orders.push(Order::Build { player: ME, kind, at });
        game.run(0.1);
    }
    for _ in 0..35 {
        weaken(&mut game);
        game.run(1.0);
    }
    game.world.players.iter_mut().filter(|p| p.role == Role::Nation).for_each(|p| p.gold += 8_000_000);
    let foe = (0..game.world.tiles.len() as u32)
        .find(|&t| game.world.owner(t) > ME && game.world.owner(t) < 72)
        .expect("a nation still stands");
    game.orders.push(Order::Nuke { player: ME, weapon: Weapon::HYDROGEN, at: foe });
    game.run(1.0);
    let (x, y) = game.me().center().expect("alive");
    game.look_at(y * 2048 + x, 3.2);
    game.move_to(Vec2::new(900.0, 420.0));
    game.run(0.5);
    let bar = shot(&mut game, "near");
    assert!(bar.iter().all(|c| *c < 90), "the control panel is at the bottom, not {bar:?}");
    game.tool = Some(Tool::Nuke(Weapon::ATOM));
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
    let mut screen =
        crate::canvas::Canvas::new(device.clone(), queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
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
    let action = Action::Pick(Tool::Build(Kind::FACTORY));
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

#[test]
fn the_window_icon_decodes() {
    crate::app::icon();
}

fn gpu() -> (wgpu::Device, wgpu::Queue) {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance.request_adapter(&Default::default()).await.expect("a GPU");
        adapter.request_device(&Default::default()).await.unwrap()
    })
}

fn canvas(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// The canvas as RGBA bytes, also saved as `$DREADFRONT_SHOTS/<name>.ppm` if that's set.
fn pixels(device: &wgpu::Device, queue: &wgpu::Queue, canvas: &wgpu::Texture, name: &str) -> Vec<u8> {
    let (width, height) = (canvas.width(), canvas.height());
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: width as u64 * height as u64 * 4,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        canvas.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
        },
        canvas.size(),
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let pixels = buffer.get_mapped_range(..).unwrap().to_vec();
    if let Ok(dir) = std::env::var("DREADFRONT_SHOTS") {
        let mut ppm = format!("P6 {width} {height} 255\n").into_bytes();
        ppm.extend(pixels.chunks(4).flat_map(|p| &p[..3]));
        std::fs::write(format!("{dir}/{name}.ppm"), ppm).unwrap();
    }
    pixels
}
