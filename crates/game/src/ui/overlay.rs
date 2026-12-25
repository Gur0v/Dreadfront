//! Everything on the map itself: buildings, ships, trains, nukes, names and front lines.

use std::f64::consts::{PI, TAU};

use sim::{Kind, Role, TRAIN_SPEED, World, arc};
use spirv_std::glam::Vec2;
use vello::kurbo::{Affine, BezPath, Circle, Point, Rect, Shape};
use vello::peniko::Color;

use crate::game::{Game, ME, Tool};
use crate::ui::paint::{
    ALLIED, BLACK, CENTER, GOLD, HOSTILE, INK, Icon, MUTED, OURS, PANEL, Painter, WARNING, WHITE, rgb, short,
    troops,
};

/// A shape with `sides` corners, one of them at the top; 0 for a circle.
fn badge(at: Point, radius: f64, sides: u32) -> BezPath {
    if sides == 0 {
        return Circle::new(at, radius).to_path(0.1);
    }
    let turn = if sides.is_multiple_of(2) { PI / sides as f64 } else { 0.0 };
    let mut path = BezPath::new();
    for i in 0..sides {
        let angle = i as f64 * TAU / sides as f64 - PI / 2.0 + turn;
        let corner = at + vello::kurbo::Vec2::new(angle.cos(), angle.sin()) * radius;
        if i == 0 { path.move_to(corner) } else { path.line_to(corner) }
    }
    path.close_path();
    path
}

/// The outlines of trains.
const OUTLINE: Color = rgb(0x1c1917);

struct Map<'a> {
    p: &'a mut Painter,
    game: &'a Game,
    world: &'a World,
    zoom: f64,
    s: f64,
    screen: Rect,
}

pub fn draw(p: &mut Painter, game: &Game) {
    let screen = Rect::new(0.0, 0.0, game.screen.x as f64, game.screen.y as f64);
    let mut map = Map { p, game, world: &game.world, zoom: game.zoom as f64, s: game.scale, screen };
    map.rails();
    map.boats();
    // Under the ships, so that they come out of the gun and vanish in the hull.
    map.shells();
    map.warships();
    map.buildings();
    map.ranges();
    map.nukes();
    map.blasts();
    map.names();
    map.fronts();
    map.markers();
    map.floats();
    map.ghost();
}

impl Map<'_> {
    fn at(&self, tile: u32) -> Point {
        self.game.pixel_of(self.game.middle_of(tile))
    }

    /// The color of what's mine, an ally's or a stranger's.
    fn side(&self, player: u32) -> Color {
        match player {
            ME => OURS,
            _ if self.world.allied(player, ME) => ALLIED,
            _ => HOSTILE,
        }
    }

    fn visible(&self, at: Point, margin: f64) -> bool {
        self.screen.inflate(margin, margin).contains(at)
    }

    /// The outline of tiles as one line; every `skip`th tile is enough from afar.
    fn line(&self, tiles: impl Iterator<Item = u32>) -> BezPath {
        let skip = (1.5 / self.zoom).ceil() as usize;
        let mut path = BezPath::new();
        let mut last = None;
        for (i, tile) in tiles.enumerate() {
            last = Some(tile);
            if i == 0 {
                path.move_to(self.at(tile));
            } else if i.is_multiple_of(skip) {
                path.line_to(self.at(tile));
                last = None;
            }
        }
        if let Some(tile) = last {
            path.line_to(self.at(tile));
        }
        path
    }

    fn rails(&mut self) {
        let fade = ((self.zoom - 1.5) / 1.5).clamp(0.0, 1.0) as f32;
        if fade > 0.0 {
            for rail in &self.world.rails {
                let ends = [self.at(rail.a), self.at(rail.b)];
                if !ends.iter().any(|&e| self.visible(e, 100.0 * self.zoom)) {
                    continue;
                }
                let line = self.line(rail.track.iter().copied());
                self.p.stroke(0.9 * self.zoom, rgb(0x57534e).with_alpha(0.7 * fade), &line);
                let ties = self.zoom.max(2.0);
                self.p.dashes(0.5 * self.zoom, ties, 0.0, rgb(0xd6d3d1).with_alpha(0.8 * fade), &line);
            }
        }
        for train in &self.world.trains {
            self.train(train);
        }
    }

    /// Where a track is, so many tiles along it.
    fn along(&self, tiles: &[u32], at: f64) -> Point {
        let at = at.clamp(0.0, (tiles.len() - 1) as f64);
        self.at(tiles[at.floor() as usize]).lerp(self.at(tiles[at.ceil() as usize]), at.fract())
    }

    /// An engine with its cab at the back, and two wagons, seen from above.
    fn train(&mut self, train: &sim::Train) {
        const WAGONS: usize = 2;
        /// Everything below is in tiles before this.
        const SIZE: f64 = 0.8;
        /// From the middle of the engine to that of the first wagon, and on to the next.
        const BEHIND: f64 = 5.05;
        const APART: f64 = 3.65;
        const RIM: f64 = 0.24;
        let along = |at: f64| self.along(&train.path, at);
        let gone = (train.step as f64 - TRAIN_SPEED * (1.0 - self.game.partial())).max(0.0);
        if !self.visible(along(gone), 16.0 * self.zoom) {
            return;
        }
        let (body, roof) = {
            let looks = &self.game.looks;
            (looks.dark(self.world, train.player), looks.color(self.world, train.player))
        };
        let part = |car: Affine, x: std::ops::Range<f64>, half: f64, nose: f64| {
            let mut path = BezPath::new();
            path.move_to((x.start, -half));
            path.line_to((x.end - nose, -half));
            path.line_to((x.end, -half * (1.0 - nose * 0.65)));
            path.line_to((x.end, half * (1.0 - nose * 0.65)));
            path.line_to((x.end - nose, half));
            path.line_to((x.start, half));
            path.close_path();
            path.apply_affine(car);
            path
        };
        // Each car stands on two axles, so that it stays on the track in bends.
        let size = SIZE * self.zoom;
        let front = gone + 1.8 * SIZE;
        let (mut at, mut here, mut way) = (front, along(front), 0.0);
        let mut axle = |behind: f64| {
            while way < behind * size {
                // Those further back are still in the station.
                if at <= 0.0 {
                    return None;
                }
                at -= 0.25;
                let next = along(at);
                way += here.distance(next);
                here = next;
            }
            Some(here)
        };
        let mut car = |middle: f64, half: f64| {
            let (front, back) = (axle(1.8 + middle - half)?, axle(1.8 + middle + half)?);
            let turn = (front - back).atan2();
            let at = back.midpoint(front).to_vec2();
            Some(Affine::translate(at) * Affine::rotate(turn) * Affine::scale(size))
        };
        let engine = car(0.0, 1.8);
        let wagons: Vec<_> = (0..WAGONS).map_while(|i| car(BEHIND + APART * i as f64, 1.1)).collect();
        for wagon in wagons.into_iter().rev() {
            self.p.fill(OUTLINE, &part(wagon, -1.6..1.6, 1.05, 0.0));
            self.p.fill(body, &part(wagon, RIM - 1.6..1.6 - RIM, 1.05 - RIM, 0.0));
        }
        if let Some(engine) = engine {
            self.p.fill(OUTLINE, &part(engine, -1.2..3.0, 1.0, 0.9));
            self.p.fill(body, &part(engine, RIM - 1.2..3.0 - RIM, 1.0 - RIM, 0.75));
            self.p.fill(OUTLINE, &part(engine, -2.95..-0.95, 1.3, 0.0));
            self.p.fill(roof, &part(engine, RIM - 2.95..-0.95 - RIM, 1.3 - RIM, 0.0));
            self.p.disc(OUTLINE, engine * Point::new(1.55, 0.0), 0.36 * size);
        }
    }

    fn ship(&mut self, at: Point, tiles: f64, icon: Icon, color: Color) {
        let size = tiles / 2.0 * self.zoom;
        if self.visible(at, size) {
            // From afar it's a dot, as its shape would only be a smudge.
            if size < 5.0 * self.s {
                self.p.disc(BLACK.with_alpha(0.6), at, 2.2 * self.s);
                return self.p.disc(color, at, 1.4 * self.s);
            }
            let rim = (size * 0.12).max(self.s);
            self.p.rimmed(icon, at, size, color, Some((rim, BLACK.with_alpha(0.85))));
        }
    }

    fn boats(&mut self) {
        let width = self.zoom.clamp(1.0, 2.5 * self.s);
        for boat in &self.world.boats {
            // The boat is drawn a little behind its tile.
            let Some([past @ .., _, _]) = self.game.trails.get(&boat.id).map(Vec::as_slice) else { continue };
            if !past.is_empty() {
                let mut trail = self.line(past.iter().copied());
                trail.line_to(self.game.pixel_of(self.game.glide(boat.id, boat.at())));
                self.p.stroke(width, self.game.looks.color(self.world, boat.player).with_alpha(0.7), &trail);
            }
        }
        for ship in &self.world.trade {
            let at = self.game.pixel_of(self.game.glide(ship.id, ship.at()));
            self.ship(at, 5.0, Icon::Boat, self.game.looks.color(self.world, ship.player));
        }
        for boat in &self.world.boats {
            let color = self.game.looks.color(self.world, boat.player);
            let at = self.game.pixel_of(self.game.glide(boat.id, boat.at()));
            if boat.player == ME {
                let mut way = self.line(boat.path.iter().rev().copied());
                way.move_to(at);
                way.line_to(self.at(boat.at()));
                // Fainter than the trail, to tell what's done from what's left.
                self.p.stroke(width, color.with_alpha(0.35), &way);
                let (to, turn) = (self.at(boat.path[0]), self.game.now * 20.0);
                self.p.dashes(2.0 * self.s, 6.0 * self.s, turn, HOSTILE, &Circle::new(to, 15.0 * self.s));
                self.p.dashes(2.0 * self.s, 6.0 * self.s, -turn, HOSTILE, &Circle::new(to, 9.0 * self.s));
            }
            self.ship(at, 5.0, Icon::Boat, color);
            if self.zoom > 2.0 && self.visible(at, 0.0) {
                let size = (2.2 * self.zoom).clamp(9.0, 16.0) * self.s;
                let below = (at.x, at.y + 3.5 * self.zoom + size / 2.0);
                self.p.outlined(
                    &troops(boat.troops),
                    size,
                    below,
                    CENTER,
                    WHITE,
                    Some((1.5 * self.s, BLACK)),
                );
            }
        }
    }

    fn warships(&mut self) {
        for ship in &self.world.warships {
            let at = self.game.pixel_of(self.game.glide(ship.id, ship.at));
            let picked = self.game.fleet.contains(&ship.id);
            self.ship(
                at,
                11.0,
                Tool::Warship(ship.kind).words(&self.world.rules).2,
                self.game.looks.color(self.world, ship.player),
            );
            if picked || self.game.in_my_fight(ship) {
                let ring = Circle::new(at, (7.0 * self.zoom).max(12.0 * self.s));
                let color = if picked { WHITE } else { HOSTILE };
                self.p.dashes(2.0 * self.s, 6.0 * self.s, self.game.now * 15.0, color, &ring);
            }
            let health = ship.health / self.world.max_health(ship);
            if health < 1.0 && self.zoom > 1.0 {
                let color = match health {
                    h if h < 0.33 => HOSTILE,
                    h if h < 0.67 => WARNING,
                    _ => ALLIED,
                };
                self.meter((at.x, at.y - 6.0 * self.zoom), 11.0, health, color);
            }
            // Its rank, in chevrons under the hull.
            for i in 0..ship.stripes {
                let x = at.x + (i as f64 - (ship.stripes - 1) as f64 / 2.0) * 4.2 * self.zoom;
                let (y, wide, high) = (at.y + 6.5 * self.zoom, 1.1 * self.zoom, 0.9 * self.zoom);
                let mut chevron = BezPath::new();
                chevron.move_to((x - wide, y + high));
                chevron.line_to((x, y));
                chevron.line_to((x + wide, y + high));
                self.p.stroke(1.4 * self.zoom, BLACK, &chevron);
                self.p.stroke(0.7 * self.zoom, WHITE, &chevron);
            }
        }
    }

    fn shells(&mut self) {
        for shell in &self.world.shells {
            let Some(flight) = self.game.flights.get(&(shell.by, shell.fired)) else { continue };
            let partial = self.game.partial() as f32;
            let [last, step] = flight.steps;
            let at = self.game.pixel_of(flight.at + step * partial);
            if self.visible(at, 10.0 * self.zoom) {
                let way = last.lerp(step, partial);
                self.bullet(at, way.y.atan2(way.x) as f64, self.game.looks.color(self.world, shell.player));
            }
        }
    }

    /// A flat back and a pointed nose, turned the way it flies, in the color of whoever fired it.
    fn bullet(&mut self, at: Point, turn: f64, color: Color) {
        let size = (0.6 * self.zoom).max(1.2 * self.s);
        let mut path = BezPath::new();
        path.move_to((-1.8, -0.7));
        path.line_to((0.3, -0.7));
        path.quad_to((1.4, -0.6), (2.0, 0.0));
        path.quad_to((1.4, 0.6), (0.3, 0.7));
        path.line_to((-1.8, 0.7));
        path.close_path();
        let place = Affine::translate(at.to_vec2()) * Affine::rotate(turn) * Affine::scale(size);
        path.apply_affine(place);
        // A streak that thins out behind it.
        for (long, alpha) in [(11.0, 0.2), (7.0, 0.3)] {
            let mut streak = BezPath::new();
            streak.move_to((-1.0, -0.6));
            streak.line_to((-long, 0.0));
            streak.line_to((-1.0, 0.6));
            streak.close_path();
            streak.apply_affine(place);
            self.p.fill(WHITE.with_alpha(alpha), &streak);
        }
        self.p.stroke(0.8 * size, BLACK, &path);
        self.p.fill(color, &path);
    }

    /// A bar, its width in tiles.
    fn meter(&mut self, at: (f64, f64), width: f64, full: f64, color: Color) {
        let (w, h) = (width * self.zoom, (1.5 * self.zoom).clamp(3.0 * self.s, 8.0 * self.s));
        let frame = Rect::new(at.0 - w / 2.0, at.1 - h / 2.0, at.0 + w / 2.0, at.1 + h / 2.0);
        self.p.fill(BLACK, &frame);
        let inner = frame.inset(-self.s);
        self.p.fill(color, &Rect { x1: inner.x0 + inner.width() * full.clamp(0.0, 1.0), ..inner });
    }

    /// The size of a badge's box: it grows with the map, except in the middle. 0 from afar, where
    /// buildings are only dots.
    fn badge_size(&self) -> f64 {
        match self.zoom {
            z if z < 1.2 => 0.0,
            z if z < 3.0 => 20.0 * z,
            z if z < 7.0 => 60.0,
            z => 60.0 * z / 7.0,
        }
    }

    /// Draws a building's badge in the colors of its middle, rim and icon. Returns its radius
    /// and outline.
    fn emblem(&mut self, kind: Kind, at: Point, box_size: f64, colors: [Color; 3]) -> (f64, BezPath) {
        let sim::Badge { corners: sides, size: scale } = self.world.rules[kind].badge;
        let r = box_size * 0.3 * self.s * scale;
        let badge = badge(at, r, sides);
        self.p.fill(colors[0], &badge);
        self.p.stroke(r * 0.12, colors[1], &badge);
        let (low, glyph) = if sides == 3 { (r * 0.04, 0.46) } else { (0.0, 0.56) };
        self.p.icon(
            Tool::Build(kind).words(&self.world.rules).2,
            (at.x, at.y + low),
            r * glyph / scale.sqrt(),
            colors[2],
        );
        (r, badge)
    }

    fn buildings(&mut self) {
        let box_size = self.badge_size();
        let pointed = match self.game.under_mouse() {
            Some(crate::game::Action::Pick(Tool::Build(kind))) => Some(kind),
            _ => None,
        };
        for b in &self.world.buildings {
            let at = self.at(b.at);
            if !self.visible(at, 40.0 * self.s * (self.zoom / 7.0).max(1.0)) {
                continue;
            }
            let owner = self.world.owner(b.at);
            let fade = match pointed {
                Some(kind) => {
                    if kind == b.kind {
                        1.0
                    } else {
                        0.3
                    }
                }
                None if box_size == 0.0 && owner != ME => 0.6,
                None if box_size > 0.0 && self.under_name(owner, at) => 0.35,
                None => 1.0,
            };
            let ready = b.done <= self.world.tick;
            let color = if ready {
                self.game.looks.dark(self.world, owner)
            } else if box_size == 0.0 {
                MUTED
            } else {
                rgb(0xc6c6c6)
            }
            .with_alpha(fade);
            if box_size == 0.0 {
                let r = 2.0 + 1.5 * self.zoom;
                self.p.disc(rgb(0x111111).with_alpha(fade), at, r * self.s);
                self.p.disc(color, at, (r - 1.0) * self.s);
                continue;
            }
            let rim = if pointed == Some(b.kind) { WHITE } else { rgb(0x111111).with_alpha(fade) };
            let ink = if ready { WHITE } else { PANEL }.with_alpha(fade);
            let (r, badge) = self.emblem(b.kind, at, box_size, [color, rim, ink]);
            if b.level > 1 {
                let level = b.level.to_string();
                let above = (at.x, at.y - r - 6.0 * self.s);
                self.p.outlined(&level, 14.0 * self.s, above, CENTER, WHITE, Some((1.5 * self.s, BLACK)));
            }
            let part = |left: u32, whole: u32| 1.0 - left as f64 / whole as f64;
            let (tick, rules) = (self.world.tick, &self.world.rules);
            let progress = if !ready {
                Some(part(b.done - tick, rules[b.kind].build_ticks()))
            } else if let Some(gone) = b.gone {
                Some(1.0 - part(gone.saturating_sub(tick), sim::ticks(rules.game.demolition_seconds)))
            } else {
                let next = b.tubes.iter().min().filter(|t| **t > tick);
                let reload = rules[b.kind].reload_ticks();
                next.map(|t| part((t - tick).min(reload), reload))
            };
            if let Some(progress) = progress {
                let under = badge.bounding_box().y1 + 6.0 * self.s;
                self.meter((at.x, under), (2.0 * r / self.zoom).max(8.0), progress, WHITE);
            }
            if b.gone.is_some() {
                let rim = Some((1.5 * self.s, BLACK.with_alpha(0.85)));
                self.p.rimmed(Icon::Cross, at, r * 0.8, HOSTILE, rim);
            }
        }
    }

    /// How far SAMs reach, while that matters.
    fn ranges(&mut self) {
        let Some(tool) = self.game.tool else { return };
        let rules = &self.world.rules;
        let relevant = match tool {
            Tool::Build(kind) => {
                rules[kind].holds_troops > 0 || rules[kind].launches || rules[kind].intercepts.is_some()
            }
            Tool::Nuke(_) => true,
            _ => false,
        };
        if !relevant {
            return;
        }
        for b in self.world.buildings.iter().filter(|b| rules[b.kind].intercepts.is_some()) {
            let owner = self.world.owner(b.at);
            let color = self.side(owner);
            let ring = Circle::new(self.at(b.at), rules[b.kind].range(b.level) as f64 * self.zoom);
            self.p.dashes(2.0 * self.s, 10.0 * self.s, self.game.now * 12.0, color, &ring);
        }
    }

    /// Something that flies `way`: from afar only a dot.
    fn missile(&mut self, icon: Icon, at: Point, size: f64, way: vello::kurbo::Vec2, color: Color) {
        if size < 5.0 * self.s {
            self.p.disc(BLACK, at, size * 0.75);
            self.p.disc(color, at, size * 0.55);
        } else if self.visible(at, size) {
            // The icons point down.
            let turn = way.atan2() - std::f64::consts::FRAC_PI_2;
            let rim = (size * 0.12).max(self.s);
            self.p.turned(icon, at, size, turn, color, Some((rim, BLACK.with_alpha(0.85))));
        }
    }

    fn nukes(&mut self) {
        let partial = self.game.partial();
        for nuke in &self.world.nukes {
            let color = self.game.looks.color(self.world, nuke.player);
            let rules = &self.world.rules[nuke.weapon];
            let part = nuke.part;
            let step = (self.world.tick - nuke.launched) as usize;
            let pixel = |p: (f32, f32)| self.game.pixel_of(Vec2::new(p.0, p.1));
            // Those start where that happened, in the air.
            let start = if part { pixel(nuke.path[0]) } else { self.at(nuke.from) };
            let point =
                |i: usize| if i == 0 { start } else { pixel(nuke.path[(i - 1).min(nuke.path.len() - 1)]) };
            let at = point(step).lerp(point(step + 1), partial);
            if !part {
                let mut trail = BezPath::new();
                trail.move_to(start);
                (1..=step).for_each(|i| trail.line_to(point(i)));
                trail.line_to(at);
                self.p.stroke(self.zoom.clamp(1.5, 3.0 * self.s), color.with_alpha(0.8), &trail);
            }
            // From afar, bigger ones still look bigger.
            let least = if part { 3.0 } else { 3.1 + 1.78 * rules.size };
            let size = (rules.size * self.zoom).max(least * self.s);
            let icon = Icon::named(&rules.icon);
            let (now, next) = (point(step + 1) - point(step), point(step + 2) - point(step + 1));
            self.missile(icon, at, size, now.lerp(next, partial), color);
            if part || rules.split.is_some() {
                continue;
            }
            let danger = self.side(nuke.player);
            let pulse = 0.6 + 0.4 * (self.game.now * 6.0).sin() as f32;
            let ring = Circle::new(self.at(nuke.to), rules.blast.half as f64 * self.zoom);
            self.p.fill(danger.with_alpha(0.1), &ring);
            self.p.dashes(2.5 * self.s, 12.0 * self.s, self.game.now * 25.0, danger.with_alpha(pulse), &ring);
        }
        for i in &self.world.interceptors {
            let t = ((self.world.tick - i.launched) as f64 + partial) / (i.lands - i.launched).max(1) as f64;
            let from = self.at(i.from);
            let at = from.lerp(self.game.pixel_of(Vec2::new(i.to.0, i.to.1)), t.min(1.0));
            self.p.stroke(
                self.zoom.clamp(1.0, 2.0 * self.s),
                WHITE.with_alpha(0.5),
                &vello::kurbo::Line::new(from, at),
            );
            self.missile(Icon::Missile, at, (1.5 * self.zoom).max(3.0 * self.s), at - from, WHITE);
        }
    }

    fn blasts(&mut self) {
        for blast in &self.game.blasts {
            let (at, age) = (self.game.pixel_of(blast.at), self.game.now - blast.born);
            let (reach, long) = match blast.weapon {
                Some(weapon) => ((1.6 * self.world.rules[weapon].blast.half as f64).max(70.0), 1.5),
                None => (14.0, 0.8),
            };
            if !self.visible(at, reach * self.zoom) || age >= long {
                continue;
            }
            let t = age / long;
            let fire = (1.0 - age / 0.63).max(0.0);
            let hot = if blast.weapon.is_some() { reach * 0.45 } else { 5.0 } * self.zoom;
            let grow = 0.4 + 0.6 * (age / 0.3).min(1.0);
            for (size, color) in [(1.0, WARNING), (0.75, GOLD), (0.45, WHITE)] {
                self.p.disc(color.with_alpha(0.8 * fire as f32), at, hot * size * grow);
            }
            let ring = Circle::new(at, reach * t.sqrt() * self.zoom);
            self.p.stroke((3.0 * self.s).max(self.zoom), WHITE.with_alpha(1.0 - t as f32), &ring);
        }
    }

    /// Where a player's name is and how big, if there's room for it or it has to be there.
    fn name(&self, id: u32, forced: bool) -> Option<(Point, f64)> {
        let label = self.game.labels.get(id as usize).filter(|l| l.size > 0.0)?;
        let (size, s) = (label.size as f64 * self.zoom, self.s);
        let least = if forced { 12.0 } else { 9.0 };
        (forced || size >= 5.0 * s).then(|| (self.game.pixel_of(label.at), size.clamp(least * s, 56.0 * s)))
    }

    /// Whether this would hide the owner's name or troops.
    fn under_name(&self, owner: u32, at: Point) -> bool {
        self.name(owner, owner == ME).is_some_and(|(name, size)| {
            let off = at - name;
            off.x.abs() < 1.5 * size && (-0.8..1.6).contains(&(off.y / size))
        })
    }

    fn names(&mut self) {
        let hovered = self.game.hover().map(|t| self.world.owner(t));
        // A tie goes to the lower number, as on the leaderboard.
        let leader = (1..self.world.players.len() as u32)
            .max_by_key(|&p| (self.world.players[p as usize].tiles, std::cmp::Reverse(p)));
        // Yours and the one under the mouse are always there, on top of the others.
        let mut ids: Vec<u32> = (1..self.game.labels.len() as u32).collect();
        ids.sort_by_key(|&id| (id == ME, hovered == Some(id)));
        for id in ids {
            let player = &self.world.players[id as usize];
            let Some((at, size)) = self.name(id, hovered == Some(id) || id == ME) else { continue };
            if !player.alive() {
                continue;
            }
            if !self.visible(at, size * 8.0) {
                continue;
            }
            let ink = match player.role {
                Role::Human => BLACK,
                Role::Nation => rgb(0x262626),
                Role::Tribe => rgb(0x474747),
            };
            let halo = self.game.looks.halo(self.world, id);
            let width = (size * 0.08).clamp(1.2 * self.s, 3.0 * self.s);
            let line = Some((width, halo));
            if hovered == Some(id) {
                let glow = Some((width + 3.0 * self.s, WHITE.with_alpha(0.7)));
                self.p.outlined(&self.game.looks.name(self.world, id, ME), size, at, CENTER, ink, glow);
            }
            self.p.outlined(&self.game.looks.name(self.world, id, ME), size, at, CENTER, ink, line);
            let small = (size * 0.6).max(9.0 * self.s);
            let below = (at.x, at.y + size * 0.6 + small * 0.6);
            self.p.outlined(&troops(player.troops), small, below, CENTER, ink, line);

            let mut icons = Vec::new();
            let blink = |left: u32| left > 300 || (self.game.now * 3.0).fract() < 0.6;
            if leader == Some(id) && self.world.tick > 0 {
                icons.push((Icon::Crown, WHITE));
            }
            if self.world.is_traitor(id) && blink((player.traitor_until - self.world.tick) * 2) {
                icons.push((Icon::Broken, HOSTILE));
            }
            if self.world.alliance(id, ME).is_some_and(|a| blink(a.ends - self.world.tick)) {
                icons.push((Icon::Ally, ALLIED));
            }
            if self.world.targets.iter().any(|(by, t)| t.0 == id && (*by == ME || self.world.allied(*by, ME)))
            {
                icons.push((Icon::Target, HOSTILE));
            }
            if self.world.nukes.iter().any(|n| n.player == id && self.world.owner(n.to) == ME) {
                icons.push((Icon::Atom, HOSTILE));
            }
            let step = size * 1.1;
            let left = at.x - step * (icons.len() as f64 - 1.0) / 2.0;
            for (i, (icon, color)) in icons.into_iter().enumerate() {
                let spot = (left + step * i as f64, at.y - size * 1.15);
                let rim = Some(((size * 0.05).max(1.0), BLACK.with_alpha(0.85)));
                self.p.rimmed(icon, spot, size * 0.46, color, rim);
            }
        }
    }

    fn fronts(&mut self) {
        for a in self.world.attacks.iter().filter(|a| a.player == ME || a.target == ME) {
            if a.player != ME && self.world.role(a.player) == Role::Tribe {
                continue;
            }
            let Some(&at) = self.game.fronts.get(&(a.player, a.target)) else { continue };
            let color = if a.player == ME { OURS } else { HOSTILE };
            let mut at = self.game.pixel_of(at);
            // Below the name and the count, not on them.
            for id in [a.player, a.target].into_iter().filter(|&p| p != tile::NOBODY) {
                if let Some((name, size)) = self.name(id, id == ME) {
                    let off = at - name;
                    if off.x.abs() < 1.8 * size && (-0.9..1.8).contains(&(off.y / size)) {
                        at.y = name.y + 1.8 * size + 8.0 * self.s;
                    }
                }
            }
            self.p.tag(&troops(a.troops as u64), 13.0 * self.s, at, color, self.s);
        }
    }

    /// What mods put on the map.
    fn markers(&mut self) {
        for marker in self.world.markers.iter().filter(|m| [tile::NOBODY, ME].contains(&m.player)) {
            let (at, s) = (self.at(marker.at), self.s);
            if !self.visible(at, 200.0 * s) {
                continue;
            }
            self.p.disc(INK, at, 14.0 * s);
            self.p.disc(PANEL, at, 12.5 * s);
            self.p.icon(Icon::named(&marker.icon), at, 7.0 * s, INK);
            if !marker.text.is_empty() {
                let text = self.game.looks.named(&marker.text, self.world, ME);
                self.p.tag(&text, 12.0 * s, (at.x, at.y + 26.0 * s), INK, s);
            }
        }
    }

    fn floats(&mut self) {
        for f in &self.game.floats {
            let age = self.game.now - f.born;
            let at = self.game.pixel_of(f.at);
            let long = if f.battle { 2.5 } else { 1.5 };
            let fade = (1.0 - age / long) as f32;
            if f.battle {
                let size = 14.0 * self.s;
                let rim = Some((1.5 * self.s, BLACK.with_alpha(fade)));
                self.p.rimmed(Icon::Swords, at, size, WHITE.with_alpha(fade), rim);
                let below = (at.x, at.y + (8.0 * self.zoom).max(26.0 * self.s));
                let line = Some((2.0 * self.s, BLACK.with_alpha(fade)));
                self.p.outlined(&f.text, 18.0 * self.s, below, CENTER, GOLD.with_alpha(fade), line);
            } else if self.zoom >= 0.3 {
                let size = (6.0 * self.zoom).clamp(10.0 * self.s, 22.0 * self.s);
                let up = (at.x, at.y - (4.0 + 3.0 * age) * self.zoom);
                let line = Some((1.5 * self.s, BLACK.with_alpha(fade)));
                self.p.outlined(&f.text, size, up, CENTER, WHITE.with_alpha(fade), line);
            }
        }
    }

    /// Where the picked tool would act, its range, its price, and why it can't.
    fn ghost(&mut self) {
        let (Some(tool), Some(hover)) = (self.game.tool, self.game.hover()) else { return };
        let new = self.game.held.contains(&winit::keyboard::KeyCode::KeyH);
        let placed = tool.place(self.game, hover, new);
        let (site, ok) = placed.as_ref().map_or((hover, false), |p| (p.1, true));
        let upgrade = matches!(placed, Ok((sim::Order::Upgrade { .. }, _)));
        let (at, s) = (self.at(site), self.s);
        let color = match ok {
            _ if upgrade => OURS,
            true => WHITE,
            false => HOSTILE,
        };
        let range = match tool {
            Tool::Build(kind) => {
                let rules = &self.world.rules[kind];
                let rails = rules.sends_trains.map_or(0, |r| r.radius);
                rails.max(rules.guards.map_or(0, |g| g.radius)).max(rules.range(1))
            }
            Tool::Nuke(weapon) => self.world.rules[weapon].blast.half,
            Tool::Act(action) => {
                let blasts = self.world.rules.actions[action as usize].does.iter().filter_map(|e| e.weapon);
                blasts.map(|w| self.world.rules[w].blast.half).max().unwrap_or(0)
            }
            Tool::Warship(_) => 0,
        };
        let mut paint = color;
        if let Tool::Nuke(weapon) = tool {
            if ok && !self.world.blast_betrays(ME, site, self.world.rules[weapon].blast).is_empty() {
                paint = WARNING;
            }
            if let Ok(silo) = self.world.can_nuke(ME, weapon, site) {
                let (from, to) = (self.game.middle_of(silo), self.game.middle_of(site));
                let double = |v: Vec2| (v.x as f64, v.y as f64);
                let mut path = BezPath::new();
                path.move_to(self.game.pixel_of(from));
                for p in arc(double(from), double(to), 2.0) {
                    path.line_to(self.game.pixel_of(Vec2::new(p.0, p.1)));
                }
                self.p.stroke(4.5 * s, BLACK.with_alpha(0.45), &path);
                self.p.dashes(2.5 * s, 10.0 * s, 0.0, WHITE, &path);
            }
        }
        if range > 0 {
            let ring = Circle::new(at, range as f64 * self.zoom);
            self.p.fill(paint.with_alpha(0.08), &ring);
            self.p.stroke(2.0 * s, paint.with_alpha(0.8), &ring);
        }
        let mut low = 18.0 * s;
        if let Tool::Build(kind) = tool {
            let fill = if ok && !upgrade { self.game.looks.dark(self.world, ME) } else { color };
            let colors = [fill.with_alpha(0.7), BLACK.with_alpha(0.6), WHITE];
            // As large as it will be, though never just a dot.
            let (r, _) = self.emblem(kind, at, self.badge_size().max(24.0), colors);
            low = low.max(r);
        } else {
            let icon = tool.words(&self.world.rules).2;
            self.p.rimmed(icon, at, 9.0 * s, WHITE, Some((1.5 * s, BLACK.with_alpha(0.85))));
        }
        let price = tool.price(self.world);
        let ink = match ok {
            true => GOLD,
            false if self.game.me().gold < price => HOSTILE,
            false => MUTED,
        };
        let below = Point::new(at.x, at.y + low + 16.0 * s);
        self.p.tag(&short(price), 14.0 * s, below, ink, s);
        if let Err(why) = placed {
            self.p.tag(why, 13.0 * s, (below.x, below.y + 24.0 * s), INK, s);
        }
    }
}
