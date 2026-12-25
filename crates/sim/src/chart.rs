//! Finds ways over the ocean. Searching every tile takes tens of milliseconds, so this first
//! looks for a way through patches of water, then for the exact one along those.

use crate::units::Search;
use crate::{World, map};

/// Patches are the connected water in squares this wide.
const CELL: u32 = 4;
const LAND: u32 = u32::MAX;

/// Steps between two places on a grid where diagonal ones count as one.
fn apart(a: (u32, u32), b: (u32, u32)) -> u32 {
    a.0.abs_diff(b.0).max(a.1.abs_diff(b.1))
}

#[derive(Default)]
pub(crate) struct Chart {
    /// The patch each tile is in.
    patch: Vec<u32>,
    /// The patches next to each patch: patch `i`'s are at `starts[i]..starts[i + 1]`.
    next: Vec<u32>,
    starts: Vec<u32>,
    /// The square each patch is in.
    squares: Vec<(u32, u32)>,
    search: Search,
    /// Patches marked by the last search, by its number.
    marked: Vec<u32>,
    id: u32,
}

impl Chart {
    pub fn new(tiles: &[u32], width: u32) -> Self {
        let size = tiles.len() as u32;
        let mut patch = vec![LAND; tiles.len()];
        // Each patch's neighbors on its four sides.
        let mut sides: Vec<Vec<u32>> = Vec::new();
        let mut squares = Vec::new();
        let square = |t: u32| (t % width / CELL, t / width / CELL);
        let around =
            |t: u32| map::neighbors(t, width, size).filter(|&n| tiles[n as usize] & tile::OCEAN != 0);
        for start in 0..size {
            if tiles[start as usize] & tile::OCEAN == 0 || patch[start as usize] != LAND {
                continue;
            }
            let id = sides.len() as u32;
            sides.push(Vec::new());
            squares.push(square(start));
            patch[start as usize] = id;
            let mut open = vec![start];
            while let Some(at) = open.pop() {
                for n in around(at) {
                    let other = patch[n as usize];
                    if square(n) == square(at) {
                        if other == LAND {
                            patch[n as usize] = id;
                            open.push(n);
                        }
                    } else if other != LAND && !sides[id as usize].contains(&other) {
                        sides[id as usize].push(other);
                        sides[other as usize].push(id);
                    }
                }
            }
        }
        let (mut next, mut starts) = (Vec::new(), vec![0]);
        for (id, near) in sides.iter().enumerate() {
            next.extend(near);
            // Diagonally only through open water on both sides.
            for (i, &a) in near.iter().enumerate() {
                for &b in &near[i + 1..] {
                    let shared = sides[a as usize].iter().filter(|&&c| c != id as u32);
                    let diagonal = |c: u32| apart(squares[c as usize], squares[id]) <= 1;
                    next.extend(shared.filter(|&&c| sides[b as usize].contains(&c) && diagonal(c)));
                }
            }
            starts.push(next.len() as u32);
        }
        let count = sides.len();
        Self { patch, next, starts, squares, search: Search::new(count), marked: vec![0; count], id: 0 }
    }

    fn mark(&mut self, patches: impl Iterator<Item = u32>) {
        self.id += 1;
        patches.for_each(|p| self.marked[p as usize] = self.id);
    }

    fn near(&self, patch: u32) -> impl Iterator<Item = u32> {
        let i = patch as usize;
        self.next[self.starts[i] as usize..self.starts[i + 1] as usize].iter().copied()
    }

    /// The nearest marked patch's way back to `start`.
    fn find_marked(&mut self, start: u32) -> Option<Vec<u32>> {
        let mut search = std::mem::take(&mut self.search);
        let way = search.run(start, |p| self.near(p), |p| self.marked[p as usize] == self.id);
        self.search = search;
        way
    }
}

impl World {
    /// The way over water between two ocean tiles, from `to` back to `from`.
    pub(crate) fn sea_way(&mut self, from: u32, to: u32) -> Option<Vec<u32>> {
        // Most trips cross open water, where there's nothing to search for.
        if let Some(way) = self.straight(from, to) {
            return Some(way);
        }
        let mut chart = std::mem::take(&mut self.chart);
        let mut search = std::mem::take(&mut self.search);
        let width = self.width;
        let at = |t: u32| (t % width, t / width);
        let (start, goal) = (chart.patch[from as usize], chart.patch[to as usize]);
        let square = chart.squares[goal as usize];
        let mut patches = std::mem::take(&mut chart.search);
        let rough = patches.aim(
            start,
            |p| chart.near(p),
            |p| apart(chart.squares[p as usize], square),
            |p| p == goal,
        );
        chart.search = patches;
        let way = rough.and_then(|patches| {
            // Room on every side, to cut corners.
            let mut corridor = patches.clone();
            patches.iter().for_each(|&p| corridor.extend(chart.near(p)));
            chart.mark(corridor.into_iter());
            let inside = |n: &u32| chart.marked[chart.patch[*n as usize] as usize] == chart.id;
            let left = |t| apart(at(t), at(to));
            search.aim(from, |t| self.sea_steps(t).filter(inside), left, |t| t == to)
        });
        (self.chart, self.search) = (chart, search);
        way
    }

    /// The straight way, from `to` back to `from`, if it's all ocean. No way has fewer steps.
    fn straight(&self, from: u32, to: u32) -> Option<Vec<u32>> {
        let at = |t: u32| (i64::from(t % self.width), i64::from(t / self.width));
        let ((x, y), (tx, ty)) = (at(from), at(to));
        let (dx, dy) = (tx - x, ty - y);
        let steps = dx.abs().max(dy.abs());
        // The tile nearest the line after `i` steps.
        let along = |start: i64, d: i64, i: i64| start + (2 * i * d + steps).div_euclid(2 * steps.max(1));
        (0..=steps)
            .rev()
            .map(|i| {
                let t = (along(y, dy, i) as u32) * self.width + along(x, dx, i) as u32;
                (i == 0 || self.ocean(t)).then_some(t)
            })
            .collect()
    }

    /// The ocean tile next to the player's nearest coast by water.
    pub(crate) fn nearest_shore(&mut self, player: u32, from: u32) -> Option<u32> {
        let mut docks: Vec<u32> = self
            .edge(player)
            .flat_map(|t| self.neighbors(t))
            .filter(|&n| self.tiles[n as usize] & tile::OCEAN != 0)
            .collect();
        docks.sort_unstable();
        docks.dedup();
        let mut chart = std::mem::take(&mut self.chart);
        let start = chart.patch[from as usize];
        let patches: Vec<u32> = docks.iter().map(|&d| chart.patch[d as usize]).collect();
        chart.mark(patches.iter().copied());
        let found = chart.find_marked(start).map(|way| way[0]);
        self.chart = chart;
        let there = docks.iter().zip(patches).filter(|(_, p)| Some(*p) == found).map(|(d, _)| *d);
        there.min_by_key(|&d| (self.distance(d, from), d))
    }
}
