mod game;
mod hud;
mod look;
mod menu;
mod overlay;
mod paint;
mod render;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::{Duration, Instant};

use game::Game;
use paint::Painter;
use render::Renderer;
use sim::Difficulty;
use vello::peniko::Color;
use vello::{AaConfig, AaSupport, RenderParams, RendererOptions};
use wgpu::CurrentSurfaceTexture as Frame;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

/// Draws a match onto any texture view: the map first, then everything Vello paints.
pub struct Canvas {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    map: Option<Renderer>,
    painter: Painter,
    vello: vello::Renderer,
    layer: Option<(wgpu::TextureView, (u32, u32))>,
    blitter: wgpu::util::TextureBlitter,
}

impl Canvas {
    /// `format` must not convert to sRGB: everything is drawn in sRGB already.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let options = RendererOptions {
            use_cpu: false,
            antialiasing_support: AaSupport::area_only(),
            num_init_threads: None,
            pipeline_cache: None,
        };
        Self {
            vello: vello::Renderer::new(&device, options).expect("vello's shaders compile"),
            blitter: wgpu::util::TextureBlitterBuilder::new(&device, format)
                .blend_state(wgpu::BlendState::ALPHA_BLENDING)
                .build(),
            painter: Painter::default(),
            map: None,
            layer: None,
            device,
            queue,
            format,
        }
    }

    pub fn draw(&mut self, game: &mut Game, dt: f32, to: &wgpu::TextureView) {
        if std::mem::take(&mut game.fresh) || self.map.is_none() {
            self.map = Some(Renderer::new(&self.device, self.format, &game.world));
        }
        let (view, paints) = (game.view(), look::paints(&game.world, game::ME));
        let map = self.map.as_mut().expect("made above");
        map.draw(&self.device, &self.queue, &mut game.world, &view, &paints, dt, to);

        paint(&mut self.painter, game);
        let size = (game.screen.x as u32, game.screen.y as u32);
        if self.layer.as_ref().is_none_or(|l| l.1 != size) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vello"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            self.layer = Some((texture.create_view(&Default::default()), size));
        }
        let layer = &self.layer.as_ref().expect("made above").0;
        let params = RenderParams {
            base_color: Color::TRANSPARENT,
            width: size.0,
            height: size.1,
            antialiasing_method: AaConfig::Area,
        };
        self.vello
            .render_to_texture(&self.device, &self.queue, &self.painter.scene, layer, &params)
            .expect("vello draws the scene");
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.blitter.copy(&self.device, &mut encoder, layer, to);
        self.queue.submit([encoder.finish()]);
    }
}

/// Paints everything over the map, and tells the game what can be clicked where.
pub fn paint(painter: &mut Painter, game: &mut Game) {
    painter.scene.reset();
    painter.hits.clear();
    overlay::draw(painter, game);
    hud::draw(painter, game);
    if let Some(menu) = &game.menu {
        menu.draw(painter, game);
    }
    std::mem::swap(&mut game.hits, &mut painter.hits);
}

struct Gpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    canvas: Canvas,
}

struct App {
    game: Game,
    gpu: Option<Gpu>,
    last: Instant,
}

impl App {
    fn redraw(&mut self) {
        let dt = self.last.elapsed();
        self.last = Instant::now();
        self.game.advance(dt.as_secs_f64());
        let Some(gpu) = &mut self.gpu else { return };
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

fn icon() -> winit::window::Icon {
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
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    self.game.key(key, event.state.is_pressed());
                }
            }
            event => self.game.pointer(event),
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}

fn main() {
    let seed = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs() as u32);
    let mut app = App { game: Game::new(seed, Difficulty::Easy), gpu: None, last: Instant::now() };
    EventLoop::new().expect("a desktop session").run_app(&mut app).expect("the event loop");
}
