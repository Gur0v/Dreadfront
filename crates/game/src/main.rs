mod render;

use std::sync::Arc;
use std::time::{Duration, Instant};

use render::Renderer;
use shaders::View;
use sim::{Order, World};
use spirv_std::glam::{UVec2, Vec2};
use wgpu::CurrentSurfaceTexture as Frame;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

const MAP: UVec2 = UVec2::new(2048, 1024);
const TICK: Duration = Duration::from_millis(50);
const ME: u32 = 1;
const BOTS: std::ops::RangeInclusive<u32> = 2..=40;
/// Share of the army each click sends.
const ATTACK_PERCENT: u32 = 25;
/// Pixels the mouse may move during a click before it counts as a drag.
const DRAG_START: f32 = 6.0;

struct Gpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
}

struct App {
    world: World,
    orders: Vec<Order>,
    gpu: Option<Gpu>,
    started: Instant,
    next_tick: Instant,
    center: Vec2,
    zoom: f32,
    mouse: Vec2,
    pressed_at: Option<Vec2>,
    dragging: bool,
}

impl App {
    fn new() -> Self {
        let seed = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs() as u32);
        Self {
            world: World::new(MAP.x, MAP.y, *BOTS.end(), seed),
            orders: Vec::new(),
            gpu: None,
            started: Instant::now(),
            next_tick: Instant::now(),
            center: MAP.as_vec2() / 2.0,
            zoom: 1.0,
            mouse: Vec2::ZERO,
            pressed_at: None,
            dragging: false,
        }
    }

    fn screen(&self) -> Vec2 {
        self.gpu.as_ref().map_or(Vec2::ONE, |g| Vec2::new(g.config.width as f32, g.config.height as f32))
    }

    fn world_at(&self, pixel: Vec2) -> Vec2 {
        self.center + (pixel - self.screen() / 2.0) / self.zoom
    }

    fn click(&mut self) {
        let at = self.world_at(self.mouse).floor();
        if at.cmplt(Vec2::ZERO).any() || at.cmpge(MAP.as_vec2()).any() {
            return;
        }
        let at = at.y as u32 * MAP.x + at.x as u32;
        self.orders.push(if self.world.players[ME as usize].alive() {
            let target = tile::owner(self.world.tiles[at as usize]);
            Order::Attack { player: ME, target, percent: ATTACK_PERCENT }
        } else {
            Order::Spawn { player: ME, at }
        });
    }

    fn zoom_by(&mut self, factor: f32) {
        // Keep what's under the mouse where it is.
        let under = self.world_at(self.mouse);
        self.zoom = (self.zoom * factor).clamp(0.25, 40.0);
        self.center += under - self.world_at(self.mouse);
    }

    fn tick(&mut self) {
        let now = Instant::now();
        // After a long stall, slow down instead of racing to catch up.
        self.next_tick = self.next_tick.max(now - TICK * 5);
        while self.next_tick <= now {
            self.next_tick += TICK;
            let mut orders = std::mem::take(&mut self.orders);
            orders.extend(self.world.bot_orders(BOTS));
            self.world.step(&orders);
        }
    }

    fn redraw(&mut self) {
        self.tick();
        let screen = self.screen();
        let Some(gpu) = &mut self.gpu else { return };
        let me = &self.world.players[ME as usize];
        gpu.window.set_title(&if me.alive() {
            format!("Dreadfront | {} / {} troops | {} tiles", me.troops, me.max_troops(), me.tiles)
        } else if me.troops > 0 {
            "Dreadfront | you were conquered".into()
        } else {
            "Dreadfront | click free land to spawn".into()
        });
        let frame = match gpu.surface.get_current_texture() {
            Frame::Success(frame) => frame,
            Frame::Timeout | Frame::Occluded => return std::thread::sleep(TICK),
            Frame::Suboptimal(frame) => {
                drop(frame);
                return gpu.surface.configure(&gpu.device, &gpu.config);
            }
            Frame::Outdated | Frame::Lost => return gpu.surface.configure(&gpu.device, &gpu.config),
            Frame::Validation => unreachable!("no error scope is open, so wgpu panics first"),
        };
        let view = View {
            center: self.center,
            screen,
            map: MAP,
            zoom: self.zoom,
            time: self.started.elapsed().as_secs_f32(),
        };
        let target = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(gpu.config.view_formats[0]),
            ..Default::default()
        });
        gpu.renderer.draw(&gpu.device, &gpu.queue, &mut self.world, &view, &target);
        gpu.window.pre_present_notify();
        gpu.queue.present(frame);
    }
}

async fn open(event_loop: &ActiveEventLoop, world: &World) -> Gpu {
    let attributes =
        Window::default_attributes().with_title("Dreadfront").with_inner_size(PhysicalSize::new(1600, 900));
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
    // The shaders output linear light.
    config.view_formats = vec![config.format.add_srgb_suffix()];
    surface.configure(&device, &config);
    let renderer = Renderer::new(&device, config.view_formats[0], world);
    Gpu { window, surface, config, device, queue, renderer }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_none() {
            self.gpu = Some(pollster::block_on(open(event_loop, &self.world)));
            self.next_tick = Instant::now();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Resized(size) => {
                let Some(gpu) = &mut self.gpu else { return };
                (gpu.config.width, gpu.config.height) = (size.width.max(1), size.height.max(1));
                gpu.surface.configure(&gpu.device, &gpu.config);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let mouse = Vec2::new(position.x as f32, position.y as f32);
                if let Some(start) = self.pressed_at {
                    self.dragging |= mouse.distance(start) > DRAG_START;
                    if self.dragging {
                        self.center -= (mouse - self.mouse) / self.zoom;
                    }
                }
                self.mouse = mouse;
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => match state {
                ElementState::Pressed => {
                    self.pressed_at = Some(self.mouse);
                    self.dragging = false;
                }
                ElementState::Released => {
                    if self.pressed_at.take().is_some() && !self.dragging {
                        self.click();
                    }
                }
            },
            WindowEvent::MouseWheel { delta, .. } => self.zoom_by(match delta {
                MouseScrollDelta::LineDelta(_, y) => 1.2f32.powf(y),
                MouseScrollDelta::PixelDelta(d) => 1.003f32.powf(d.y as f32),
            }),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}

fn main() {
    EventLoop::new().expect("a desktop session").run_app(&mut App::new()).expect("the event loop");
}
