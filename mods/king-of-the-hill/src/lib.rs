//! Whoever holds most of the hill in the middle of the map gathers time. Three minutes win.

use kit::{Mod, NOBODY, Panel, Role};

const RADIUS: i32 = 12;
const SECONDS_TO_WIN: u32 = 180;
const SHOW: u32 = 1;

#[derive(Default)]
struct Hill {
    middle: u32,
    tiles: Vec<u32>,
    /// Whoever has held it, and for how many seconds in all.
    held: Vec<(u32, u32)>,
    holder: u32,
}

/// The land around a tile.
fn land_around(at: u32) -> Vec<u32> {
    let (width, rows) = (kit::width() as i32, kit::rows() as i32);
    let (x, y) = (at as i32 % width, at as i32 / width);
    let mut land = Vec::new();
    for dy in -RADIUS..=RADIUS {
        for dx in -RADIUS..=RADIUS {
            let (x, y) = (x + dx, y + dy);
            let inside = (0..width).contains(&x) && (0..rows).contains(&y);
            if inside && dx * dx + dy * dy <= RADIUS * RADIUS {
                let at = (y * width + x) as u32;
                if kit::is_land(kit::tile(at)) {
                    land.push(at);
                }
            }
        }
    }
    land
}

impl Hill {
    fn mark(&self, player: u32, seconds: f64) {
        kit::mark(player, self.middle, "crown", "The hill", seconds);
    }

    /// Who has more than half of it.
    fn owner(&self) -> u32 {
        let mut shares: Vec<(u32, usize)> = Vec::new();
        for &at in &self.tiles {
            let owner = kit::owner(kit::tile(at));
            match shares.iter_mut().find(|s| s.0 == owner) {
                Some(share) => share.1 += 1,
                None => shares.push((owner, 1)),
            }
        }
        shares.iter().find(|s| s.1 * 2 > self.tiles.len()).map_or(NOBODY, |s| s.0)
    }
}

impl Mod for Hill {
    fn start(&mut self) {
        // Around the middle, in growing rings, until there's enough land for a hill.
        let (width, rows) = (kit::width(), kit::rows());
        for ring in 0..(rows / 2 / 16).min(24) {
            let near = |i: u32, middle: u32| middle + 16 * i - 16 * ring;
            for i in 0..=2 * ring {
                for j in 0..=2 * ring {
                    if i % (2 * ring).max(1) != 0 && j % (2 * ring).max(1) != 0 {
                        continue;
                    }
                    let at = near(j, rows / 2) * width + near(i, width / 2);
                    let tiles = land_around(at);
                    if kit::is_land(kit::tile(at)) && tiles.len() > self.tiles.len() + 20 {
                        (self.middle, self.tiles) = (at, tiles);
                    }
                }
            }
            if self.tiles.len() > 300 {
                break;
            }
        }
        self.mark(NOBODY, 30.0);
        kit::say(NOBODY, "Hold the hill in the middle of the map for three minutes");
    }

    fn tick(&mut self) {
        if !kit::tick().is_multiple_of(10) || self.tiles.is_empty() {
            return;
        }
        let owner = self.owner();
        if owner != self.holder {
            self.holder = owner;
            if owner != NOBODY {
                kit::say(NOBODY, &format!("{} took the hill", kit::name(owner)));
            }
        }
        if owner != NOBODY {
            let mine = self.held.iter().position(|h| h.0 == owner);
            let mine = mine.unwrap_or_else(|| {
                self.held.push((owner, 0));
                self.held.len() - 1
            });
            self.held[mine].1 += 1;
            if self.held[mine].1 >= SECONDS_TO_WIN {
                kit::win(owner);
            }
            self.held.sort_by_key(|h| std::cmp::Reverse(h.1));
        }
        for player in (1..=kit::players()).take(8).map(kit::player).filter(|p| p.role == Role::Human) {
            let holder = if owner == NOBODY { "Nobody".into() } else { kit::name(owner) };
            let mut panel = Panel::new().value("Holds it", &holder);
            for &(who, seconds) in self.held.iter().take(3) {
                let name = format!("{}, {seconds} s", kit::name(who));
                panel = panel.bar(&name, seconds as f64 / SECONDS_TO_WIN as f64);
            }
            panel.button(SHOW, "Show the hill").show(player.id, "King of the Hill");
        }
    }

    fn press(&mut self, player: u32, button: u32) {
        if button == SHOW {
            self.mark(player, 10.0);
        }
    }
}

kit::play!(Hill);
