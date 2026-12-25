//! What part of the map shows, and where things are on the screen.

use shaders::View;
use spirv_std::glam::{UVec2, Vec2};
use vello::kurbo::Point;
use winit::dpi::PhysicalSize;
use winit::keyboard::KeyCode;

use super::{Flight, Game};

/// How far the keys move the view, in pixels a second.
const PAN: f32 = 1250.0;

const ZOOM: std::ops::RangeInclusive<f32> = 0.2..=20.0;

impl Game {
    /// Shows the whole map in the middle of the room above the title. Its frame is 8 pixels wide.
    pub(super) fn fit(&mut self) {
        let s = self.panel_scale() as f32;
        let (top, bottom) = (56.0 * s, (crate::ui::hud::TITLE as f32 + 64.0) * s);
        let room = self.screen - Vec2::new(48.0 * s, top + bottom);
        self.zoom = (room / self.size()).min_element().clamp(*ZOOM.start(), *ZOOM.end());
        self.center = self.size() / 2.0 + Vec2::new(0.0, (bottom - top) / 2.0 / self.zoom);
    }

    /// Window pixels for each pixel of the panels. They shrink in small windows.
    pub fn panel_scale(&self) -> f64 {
        self.scale.min(self.screen.x as f64 / 768.0).min(self.screen.y as f64 / 560.0)
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(self.world.width as f32, self.world.height as f32)
    }

    pub fn resize(&mut self, size: PhysicalSize<u32>, scale: f64) {
        self.screen = Vec2::new(size.width.max(1) as f32, size.height.max(1) as f32);
        self.scale = scale;
        if self.world.spawning() {
            self.fit();
        }
    }

    pub fn view(&self) -> View {
        let [water, shore, plains, highland, mountain] = self.looks.ground();
        View {
            center: self.center,
            screen: self.screen,
            map: UVec2::new(self.world.width, self.world.height),
            zoom: self.zoom,
            time: self.now as f32,
            hover: self.hover().map_or(0, |t| self.world.owner(t)),
            relations: self.held.contains(&KeyCode::Space) as u32,
            scale: self.panel_scale() as f32,
            pad: 0,
            water,
            shore,
            plains,
            highland,
            mountain,
        }
    }

    pub fn world_at(&self, pixel: Vec2) -> Vec2 {
        self.center + (pixel - self.screen / 2.0) / self.zoom
    }

    pub fn pixel_of(&self, world: Vec2) -> Point {
        let p = (world - self.center) * self.zoom + self.screen / 2.0;
        Point::new(p.x as f64, p.y as f64)
    }

    pub fn middle_of(&self, tile: u32) -> Vec2 {
        Vec2::new((tile % self.world.width) as f32 + 0.5, (tile / self.world.width) as f32 + 0.5)
    }

    pub fn mouse_point(&self) -> Point {
        Point::new(self.mouse.x as f64, self.mouse.y as f64)
    }

    /// Where to draw a ship. It cuts the corners between the last tiles it was on, so that it glides
    /// instead of hopping from tile to tile.
    pub fn glide(&self, ship: u32, at: u32) -> Vec2 {
        let Some([a, b, c]) = self.wakes.get(&ship) else { return self.middle_of(at) };
        let t = self.partial() as f32;
        // A quadratic B-spline.
        a.midpoint(*b).lerp(*b, t).lerp(b.lerp(b.midpoint(*c), t), t)
    }

    /// Notes where the ships are after a tick.
    pub(super) fn follow_ships(&mut self) {
        let world = &self.world;
        let boats = world.boats.iter().map(|b| (b.id, b.at()));
        let trade = world.trade.iter().map(|t| (t.id, t.at()));
        let ships = boats.chain(trade).chain(world.warships.iter().map(|s| (s.id, s.at)));
        let wake = |(id, at)| {
            let now = self.middle_of(at);
            let [_, a, b] = self.wakes.get(&id).copied().unwrap_or([now; 3]);
            (id, [a, b, now])
        };
        self.wakes = ships.map(wake).collect();
        let mut trails = std::mem::take(&mut self.trails);
        let trail = |b: &sim::Boat| {
            let mut trail = trails.remove(&b.id).unwrap_or_default();
            trail.push(b.at());
            (b.id, trail)
        };
        self.trails = self.world.boats.iter().map(trail).collect();
    }

    /// Flies the shells on by a tick. They aim at where their target will be, so they fly straight as
    /// long as it does, and meet it where it's drawn.
    pub(super) fn follow_shells(&mut self) {
        let mut flights = std::mem::take(&mut self.flights);
        let fly = |shell: &sim::Shell| {
            let key = (shell.by, shell.fired);
            // A ship ends this tick halfway to its tile, see `glide`.
            let (target, moved) = self
                .wakes
                .get(&shell.ship)
                .map_or((self.middle_of(shell.to), Vec2::ZERO), |[a, b, c]| (b.midpoint(*c), (c - a) / 2.0));
            let flight = flights.remove(&key);
            let (at, last, drift) = match flight {
                Some(f) => (f.at + f.steps[1], Some(f.steps[1]), f.drift.lerp(moved, 0.2)),
                None => (self.glide_start(shell), None, moved),
            };
            let left = shell.lands.saturating_sub(self.world.tick).max(1) as f32;
            let step = (target + drift * (left - 1.0) - at) / left;
            (key, Flight { at, steps: [last.unwrap_or(step), step], drift })
        };
        self.flights = self.world.shells.iter().map(fly).collect();
    }

    /// Where the ship that fired a shell is drawn at the start of a tick.
    fn glide_start(&self, shell: &sim::Shell) -> Vec2 {
        self.wakes.get(&shell.by).map_or_else(|| self.middle_of(shell.from), |[a, b, _]| a.midpoint(*b))
    }

    pub(super) fn move_camera(&mut self, dt: f32) {
        let held = |keys: [KeyCode; 2]| keys.iter().any(|k| self.held.contains(k)) as u32 as f32;
        let x = held([KeyCode::KeyD, KeyCode::ArrowRight]) - held([KeyCode::KeyA, KeyCode::ArrowLeft]);
        let y = held([KeyCode::KeyS, KeyCode::ArrowDown]) - held([KeyCode::KeyW, KeyCode::ArrowUp]);
        let zoom = held([KeyCode::KeyE, KeyCode::Equal]) - held([KeyCode::KeyQ, KeyCode::Minus]);
        // Shift gives these keys other meanings.
        let pan = if self.shift() { Vec2::ZERO } else { Vec2::new(x, y) };
        if pan != Vec2::ZERO || zoom != 0.0 {
            (self.fly, self.menu) = (None, None);
            self.center += pan * PAN * dt / self.zoom;
            self.zoom_by((zoom * dt * 4.0).exp(), self.screen / 2.0);
        }
        if let Some(to) = self.fly {
            let step = (to - self.center) * (1.0 - (-3.5 * dt).exp());
            self.center += step.clamp_length_max(940.0 * dt);
            if self.center.distance(to) < 2.0 {
                self.fly = None;
            }
        }
        self.center = self.center.clamp(Vec2::ZERO, self.size());
    }

    pub(super) fn zoom_by(&mut self, factor: f32, around: Vec2) {
        // Keep what's there where it is.
        let under = self.world_at(around);
        self.zoom = (self.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
        self.center = (self.center + under - self.world_at(around)).clamp(Vec2::ZERO, self.size());
    }
}
