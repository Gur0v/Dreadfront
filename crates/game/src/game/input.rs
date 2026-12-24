//! What the mouse and the keys do.

use sim::{Aim, Difficulty, Order, Role};
use spirv_std::glam::Vec2;
use vello::kurbo::Rect;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::KeyCode;

use crate::ui::menu::{Do, Menu};

use super::{Game, ME, SPEEDS, Tool};

/// Pixels the mouse may move during a click before it counts as a drag.
const DRAG_START: f32 = 10.0;

/// What clicking a part of the screen does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Nothing,
    Slide,
    Pick(Tool),
    Order(Order),
    Go(Vec2),
    Strike(u32),
    /// Stops trade with everyone, or starts it again.
    TradeAll {
        stop: bool,
    },
    /// Says why something isn't possible.
    Say(&'static str),
    Unpin,
    Leaderboard,
    Pause,
    Speed,
    Difficulty(Difficulty),
    /// Shows the next of the buttons that mods add.
    MoreTools,
    /// Opens the list of mods, or closes it.
    Mods,
    CloseMods,
    ModPage(usize),
    /// Turns a mod on or off, by its place in the list.
    SwitchMod(usize),
    /// Turns on a mod that's a program of its own, or doesn't.
    TrustMod(usize),
    Distrust,
    /// Moves it above the one before.
    RaiseMod(usize),
    NewGame,
    Watch,
}

pub(super) struct Press {
    pub(super) at: Vec2,
    /// What was under the mouse.
    pub(super) on: Option<Action>,
}

impl Game {
    /// Whether the cursor is a hand: on everything a click does something on, except the map.
    pub fn on_button(&self) -> bool {
        if let Some(menu) = &self.menu {
            return menu.click(self).is_some_and(|does| does != Do::Ignore);
        }
        // What was pressed counts until it's let go, wherever the mouse is dragged.
        let on = self.press.as_ref().map_or_else(|| self.under_mouse(), |press| press.on);
        on.is_some_and(|action| action != Action::Nothing)
    }

    /// What's under the mouse on the screen itself.
    pub fn under_mouse(&self) -> Option<Action> {
        let at = self.mouse_point();
        self.hits.iter().rev().find(|(rect, _): &&(Rect, _)| rect.contains(at)).map(|h| h.1)
    }

    /// The tile under the mouse, unless a panel is.
    pub fn hover(&self) -> Option<u32> {
        let at = self.world_at(self.mouse).floor();
        // It's at -1 while outside the window.
        let on_map =
            self.mouse.cmpge(Vec2::ZERO).all() && at.cmpge(Vec2::ZERO).all() && at.cmplt(self.size()).all();
        (on_map && self.under_mouse().is_none() && self.menu.is_none())
            .then(|| at.y as u32 * self.world.width + at.x as u32)
    }

    /// The mouse button went down on this and is still down.
    pub fn pressing(&self, action: Action) -> bool {
        self.press.as_ref().is_some_and(|p| p.on == Some(action))
    }

    pub(super) fn shift(&self) -> bool {
        self.held.contains(&KeyCode::ShiftLeft) || self.held.contains(&KeyCode::ShiftRight)
    }

    pub fn pointer(&mut self, event: &WindowEvent) {
        match *event {
            WindowEvent::CursorMoved { position, .. } => {
                let mouse = Vec2::new(position.x as f32, position.y as f32);
                let step = mouse - self.mouse;
                self.mouse = mouse;
                let Some(press) = &self.press else { return };
                self.moved = self.moved.max((mouse - press.at).abs().element_sum());
                match press.on {
                    Some(Action::Slide) => self.slide(),
                    None if self.menu.is_none() => {
                        self.fly = None;
                        self.center = (self.center - step / self.zoom).clamp(Vec2::ZERO, self.size());
                    }
                    _ => {}
                }
            }
            // Nothing stays lit up.
            WindowEvent::CursorLeft { .. } if self.press.is_none() => self.mouse = Vec2::splat(-1.0),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                self.press = Some(Press { at: self.mouse, on: self.under_mouse() });
                self.moved = 0.0;
                if self.under_mouse() == Some(Action::Slide) {
                    self.slide();
                }
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                let Some(press) = self.press.take() else { return };
                if self.moved < DRAG_START {
                    self.click(press.on);
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                if self.menu.take().is_some() {
                    return;
                }
                if self.tool.take().is_some() || !std::mem::take(&mut self.fleet).is_empty() {
                    return;
                }
                if let Some(tile) = self.hover().filter(|_| self.me().alive()) {
                    self.menu = Some(Menu::new(self.mouse_point(), tile, self.screen, self.panel_scale()));
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Middle, .. } => {
                self.upgrade_near_mouse();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let up = match delta {
                    // Some systems turn the wheel sideways while shift is down.
                    MouseScrollDelta::LineDelta(x, y) => {
                        (if y == 0.0 && self.shift() { x } else { y }) * 100.0
                    }
                    MouseScrollDelta::PixelDelta(d) => d.y as f32,
                };
                if self.shift() {
                    // Even the slowest turn counts.
                    self.change_share(((up / 10.0).abs().ceil() * up.signum()) as i32);
                } else if up.abs() >= 2.0 {
                    (self.fly, self.menu) = (None, None);
                    self.zoom_by(1.0 / (1.0 - up.clamp(-500.0, 500.0) / 600.0), self.mouse);
                }
            }
            _ => {}
        }
    }

    pub(super) fn slide(&mut self) {
        let track = self.hits.iter().find(|h| h.1 == Action::Slide);
        let Some((track, _)) = track else { return };
        // The knob sticks out at both ends.
        let knob = crate::ui::hud::KNOB * self.panel_scale();
        let share = (self.mouse.x as f64 - track.x0 - knob) / (track.width() - 2.0 * knob);
        self.share = (share * 100.0).round().clamp(1.0, 100.0) as u32;
    }

    pub(super) fn change_share(&mut self, by: i32) {
        // From 1%, the first step up lands on 10%.
        let from = if self.share == 1 && by > 0 { 0 } else { self.share as i32 };
        self.share = (from + by).clamp(1, 100) as u32;
    }

    pub(super) fn click(&mut self, on: Option<Action>) {
        if let Some(menu) = self.menu.take() {
            match menu.click(self) {
                Some(Do::Open(page)) => self.menu = Some(menu.open(page)),
                Some(Do::Order(order)) => self.orders.push(order),
                Some(Do::Info(who)) => self.pinned = Some(who),
                Some(Do::Ignore) => self.menu = Some(menu),
                None => {}
            }
            return;
        }
        if let Some(action) = on {
            return self.act(action);
        }
        self.pinned = None;
        let Some(at) = self.hover() else { return };
        if self.world.spawning() {
            // The second half of a double click on "New game" doesn't pick a start.
            if self.now - self.born > 0.4 {
                self.orders.push(Order::Spawn { player: ME, at });
            }
            return;
        }
        if !self.me().alive() {
            return;
        }
        if self.tool.is_some() {
            return self.place(at);
        }
        if !self.fleet.is_empty() {
            let ships = std::mem::take(&mut self.fleet);
            self.orders.extend(ships.into_iter().map(|ship| Order::MoveWarship { player: ME, ship, at }));
            return;
        }
        let near = |s: &&sim::Warship| s.player == ME && self.world.distance(s.at, at) <= 6 * 6;
        if let Some(ship) = self.world.warships.iter().find(near) {
            return self.fleet.push(ship.id);
        }
        let held = |k| self.held.contains(&k);
        if held(KeyCode::ControlLeft) || held(KeyCode::ControlRight) {
            let menu = Menu::new(self.mouse_point(), at, self.screen, self.panel_scale());
            return self.menu = Some(menu.open(crate::ui::menu::Page::Build));
        }
        if tile::is_land(self.world.tiles[at as usize]) && self.world.owner(at) != ME {
            self.strike(at);
        }
    }

    /// Attacks the owner of the tile, over land if possible, else by boat.
    pub(super) fn strike(&mut self, at: u32) {
        let target = self.world.owner(at);
        if let Err(why) = self.world.can_attack(ME, target) {
            return self.say(why);
        }
        if self.world.in_reach(ME, at) {
            self.orders.push(Order::Attack { player: ME, target, troops: self.sends() });
        } else {
            self.sail(at);
        }
    }

    pub(super) fn sail(&mut self, to: u32) {
        match self.world.can_sail(ME, to) {
            Ok(()) => self.orders.push(Order::Boat { player: ME, to, troops: self.sends() }),
            Err(why) => self.say(why),
        }
    }

    pub(super) fn place(&mut self, at: u32) {
        let Some(tool) = self.tool else { return };
        match tool.place(self, at, self.held.contains(&KeyCode::KeyH)) {
            Ok((order, _)) => {
                // Bombs stay picked for the next one.
                if !matches!(tool, Tool::Nuke(w) if self.world.rules[w].split.is_none()) {
                    self.tool = None;
                }
                self.orders.push(order);
            }
            Err(why) => self.say(why),
        }
    }

    pub(super) fn upgrade_near_mouse(&mut self) {
        let Some(at) = self.hover() else { return };
        let mine = self.world.buildings.iter().filter(|b| self.world.owner(b.at) == ME);
        let able = mine.filter(|b| self.world.can_upgrade(ME, b.at).is_ok());
        let near = able.min_by_key(|b| self.world.distance(b.at, at));
        let reach = self.world.rules.game.building_gap.pow(2);
        if let Some(b) = near.filter(|b| self.world.distance(b.at, at) <= reach) {
            self.orders.push(Order::Upgrade { player: ME, at: b.at });
        }
    }

    pub fn act(&mut self, action: Action) {
        match action {
            Action::Nothing | Action::Slide => {}
            Action::Pick(tool) => self.pick(tool),
            Action::Order(order) => self.orders.push(order),
            Action::Go(to) => self.fly = Some(to),
            Action::Strike(target) => self.hit_back(target),
            Action::TradeAll { stop } => {
                let others = (1..self.world.players.len() as u32)
                    .filter(|&p| self.world.is_player(p) && p != ME)
                    // Bans after an attack end by themselves; these don't.
                    .filter(|&p| {
                        let ban = self.world.embargoes.get(&(ME, p));
                        if stop { ban != Some(&u32::MAX) } else { ban.is_some() }
                    });
                self.orders.extend(others.map(|on| Order::Embargo { player: ME, on, stop }));
            }
            Action::Say(why) => self.say(why),
            Action::Unpin => self.pinned = None,
            Action::Leaderboard => self.leaderboard ^= true,
            Action::Pause => self.paused ^= true,
            Action::Speed => self.speed = (self.speed + 1) % SPEEDS.len(),
            Action::Watch => (self.watching, self.ended) = (true, None),
            Action::MoreTools => self.shelf += 1,
            Action::Mods => {
                self.mod_page = if self.mod_page.is_some() { None } else { Some(0) };
                self.asking = None;
            }
            Action::CloseMods => (self.mod_page, self.asking) = (None, None),
            Action::ModPage(page) => self.mod_page = Some(page),
            Action::SwitchMod(i) => {
                let Some((id, on)) = self.mods.list.get(i).map(|m| (m.id.clone(), m.on)) else { return };
                if !on && self.mods.list[i].needs_trust() {
                    return self.asking = Some(i);
                }
                self.mods.switch(&id, !on);
                self.set_up(self.seed, self.world.difficulty);
            }
            Action::TrustMod(i) => {
                let Some(id) = self.mods.list.get(i).map(|m| m.id.clone()) else { return };
                self.mods.trust(&id);
                self.set_up(self.seed, self.world.difficulty);
            }
            Action::Distrust => self.asking = None,
            Action::RaiseMod(i) => {
                let Some(id) = self.mods.list.get(i).map(|m| m.id.clone()) else { return };
                self.mods.raise(&id);
                self.set_up(self.seed, self.world.difficulty);
            }
            Action::NewGame => self.restart(self.world.difficulty),
            Action::Difficulty(difficulty) => self.restart(difficulty),
        }
    }

    /// Picks what to place, or puts it back. Actions that need no aim happen at once.
    pub(super) fn pick(&mut self, tool: Tool) {
        if let Tool::Act(action) = tool {
            match self.world.can_act(ME, action) {
                Ok(()) if self.world.rules.actions[action as usize].aim == Aim::Nothing => {
                    return self.orders.push(Order::Act { player: ME, action, at: 0 });
                }
                Ok(()) => {}
                Err(why) => return self.say(why),
            }
        }
        let ready = self.me().alive() && self.tool != Some(tool);
        self.tool = ready.then_some(tool);
        self.menu = None;
    }

    pub(super) fn hit_back(&mut self, target: u32) {
        if self.world.can_attack(ME, target).is_ok() {
            self.orders.push(Order::Attack { player: ME, target, troops: self.sends() });
        }
    }

    pub fn key(&mut self, key: KeyCode, pressed: bool) {
        if !pressed {
            self.held.remove(&key);
            return;
        }
        if !self.held.insert(key) {
            return;
        }
        let digits = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
            KeyCode::Digit0,
        ];
        if let Some(i) = digits.iter().position(|d| *d == key) {
            return self.pick(Tool::ALL[i]);
        }
        match key {
            KeyCode::KeyT => return self.change_share(-10),
            KeyCode::KeyY => return self.change_share(10),
            KeyCode::KeyM => return self.muted ^= true,
            KeyCode::KeyP => return self.paused ^= true,
            KeyCode::Comma => return self.speed = self.speed.saturating_sub(1),
            KeyCode::Period => return self.speed = (self.speed + 1).min(SPEEDS.len() - 1),
            KeyCode::KeyC if self.me().alive() => {
                let (x, y) = self.me().center().expect("alive");
                return self.fly = Some(Vec2::new(x as f32, y as f32));
            }
            KeyCode::KeyX => {
                let mine = self.world.warships.iter().filter(|s| s.player == ME);
                return self.fleet = mine.map(|s| s.id).collect();
            }
            KeyCode::KeyR if self.shift() => {
                let foe = self
                    .world
                    .attacks
                    .iter()
                    .rev()
                    .find(|a| a.target == ME && self.world.role(a.player) != Role::Tribe);
                if let Some(target) = foe.map(|a| a.player) {
                    self.hit_back(target);
                }
                return;
            }
            KeyCode::Escape if self.mod_page.is_some() => {
                return (self.mod_page, self.asking) = (None, None);
            }
            KeyCode::Escape => {
                // The topmost thing goes first.
                if self.tool.take().is_none() && self.menu.take().is_none() {
                    self.fleet.clear();
                    self.pinned = None;
                }
                return;
            }
            _ => {}
        }
        let Some(at) = self.hover().filter(|_| self.me().alive()) else { return };
        let who = self.world.owner(at);
        let someone = who != tile::NOBODY && who != ME;
        match key {
            KeyCode::KeyB if who != ME => self.sail(at),
            KeyCode::KeyG if who != ME => self.strike(at),
            KeyCode::Enter => self.place(at),
            KeyCode::KeyK if someone => match self.world.can_ally(ME, who) {
                Ok(()) => self.orders.push(Order::Ally { player: ME, with: who }),
                Err(why) => self.say(why),
            },
            KeyCode::KeyL if someone => self.orders.push(Order::Betray { player: ME, ally: who }),
            KeyCode::KeyN if someone => match self.world.can_target(ME, who) {
                Ok(()) => self.orders.push(Order::Target { player: ME, who }),
                Err(why) => self.say(why),
            },
            KeyCode::KeyJ | KeyCode::KeyO if someone => match self.world.can_give(ME, who) {
                Ok(()) => {
                    let (troops, gold) = if key == KeyCode::KeyJ {
                        (self.me().troops / 3, 0)
                    } else {
                        (0, self.me().gold / 3)
                    };
                    self.orders.push(Order::Give { player: ME, to: who, troops, gold });
                }
                Err(why) => self.say(why),
            },
            _ => {}
        }
    }
}
