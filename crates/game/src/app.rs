//! The window, and what happens in it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use wgpu::CurrentSurfaceTexture as Frame;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::PhysicalKey;
use winit::window::{CursorIcon, Window, WindowId};

use crate::canvas::Canvas;
use crate::game::Game;
use crate::sound::Speaker;

struct Gpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    canvas: Canvas,
}

pub struct App {
    game: Game,
    speaker: Speaker,
    gpu: Option<Gpu>,
    /// Whether the cursor is a hand.
    hand: bool,
    last: Instant,
}

impl App {
    fn redraw(&mut self) {
        let dt = self.last.elapsed();
        self.last = Instant::now();
        self.game.advance(dt.as_secs_f64());
        for name in std::mem::take(&mut self.game.heard) {
            if let Some(sound) = self.game.looks.sounds.get(&name).filter(|_| !self.game.muted) {
                self.speaker.play(&name, sound);
            }
        }
        let Some(gpu) = &mut self.gpu else { return };
        let hand = self.game.on_button();
        if hand != self.hand {
            self.hand = hand;
            gpu.window.set_cursor(if hand { CursorIcon::Pointer } else { CursorIcon::Default });
        }
        let frame = match gpu.surface.get_current_texture() {
            Frame::Success(frame) => frame,
            Frame::Timeout | Frame::Occluded => {
                // Nobody draws the changes while the window is hidden; keep each once.
                let world = &mut self.game.world;
                if world.changed.len() > world.tiles.len() {
                    world.changed.sort_unstable();
                    world.changed.dedup();
                }
                return std::thread::sleep(Duration::from_millis(50));
            }
            Frame::Suboptimal(frame) => {
                drop(frame);
                return gpu.surface.configure(&gpu.canvas.device, &gpu.config);
            }
            Frame::Outdated | Frame::Lost => return gpu.surface.configure(&gpu.canvas.device, &gpu.config),
            Frame::Validation => unreachable!("no error scope is open, so wgpu panics first"),
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(gpu.canvas.format),
            ..Default::default()
        });
        gpu.canvas.draw(&mut self.game, dt.as_secs_f32(), &view);
        gpu.window.pre_present_notify();
        gpu.canvas.queue.present(frame);
    }
}

pub fn icon() -> winit::window::Icon {
    let file = std::io::Cursor::new(include_bytes!("../../../assets/icon.png"));
    let mut image = png::Decoder::new(file).read_info().expect("a valid image");
    let mut pixels = vec![0; image.output_buffer_size().expect("it's small")];
    let info = image.next_frame(&mut pixels).expect("a valid image");
    winit::window::Icon::from_rgba(pixels, info.width, info.height).expect("four bytes per pixel")
}

async fn open(event_loop: &ActiveEventLoop) -> Gpu {
    let attributes = Window::default_attributes()
        .with_title("Dreadfront")
        .with_inner_size(PhysicalSize::new(1600, 900))
        .with_min_inner_size(LogicalSize::new(768, 560))
        .with_window_icon(Some(icon()));
    // Wayland takes the icon from the desktop file of this name.
    #[cfg(target_os = "linux")]
    let attributes = winit::platform::wayland::WindowAttributesExtWayland::with_name(
        attributes,
        "dreadfront",
        "dreadfront",
    );
    let window = Arc::new(event_loop.create_window(attributes).expect("a window"));
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(
        event_loop.owned_display_handle(),
    )));
    let surface = instance.create_surface(window.clone()).expect("a surface to draw on");
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        })
        .await
        .expect("a GPU that can draw to the window");
    let (device, queue) = adapter.request_device(&Default::default()).await.expect("a GPU device");
    let size = window.inner_size();
    let mut config = surface
        .get_default_config(&adapter, size.width.max(1), size.height.max(1))
        .expect("a surface format");
    let format = config.format.remove_srgb_suffix();
    config.view_formats = vec![format];
    surface.configure(&device, &config);
    Gpu { window, surface, config, canvas: Canvas::new(device, queue, format) }
}

impl App {
    pub fn new(game: Game) -> Self {
        Self { game, speaker: Speaker::default(), gpu: None, hand: false, last: Instant::now() }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_none() {
            let gpu = pollster::block_on(open(event_loop));
            self.game.resize(gpu.window.inner_size(), gpu.window.scale_factor());
            self.gpu = Some(gpu);
            self.last = Instant::now();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Resized(size) => {
                self.game.resize(size, self.game.scale);
                let Some(gpu) = &mut self.gpu else { return };
                (gpu.config.width, gpu.config.height) = (size.width.max(1), size.height.max(1));
                gpu.surface.configure(&gpu.canvas.device, &gpu.config);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => self.game.scale = scale_factor,
            WindowEvent::Focused(false) => self.game.held.clear(),
            WindowEvent::Focused(true) => self.game.focus(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    self.game.key(key, event.state.is_pressed());
                }
            }
            event => self.game.pointer(&event),
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}
