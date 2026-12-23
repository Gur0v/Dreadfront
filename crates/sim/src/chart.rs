//! Finds ways over the ocean. Searching every tile takes tens of milliseconds, so this first
//! looks for a way through patches of water, then for the exact one along those.

use crate::World;
use crate::units::Search;

/// Patches are the connected water in squares this wide.
const CELL: u32 = 4;
const LAND: u32 = u32::MAX;

#[derive(Default)]
pub(crate) struct Chart {
    /// The patch each tile is in.
    patch: Vec<u32>,
    /// The patches next to each patch: patch `i`'s are at `starts[i]..starts[i + 1]`.
    next: Vec<u32>,
    starts: Vec<u32>,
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
        let square = |t: u32| (t % width / CELL, t / width / CELL);
        let around = |t: u32| {
            let x = t % width;
            let sides = [
                (x > 0).then(|| t - 1),
                (x + 1 < width).then_some(t + 1),
                (t >= width).then(|| t - width),
                (t + width < size).then_some(t + width),
            ];
            sides.into_iter().flatten().filter(|&n| tiles[n as usize] & tile::OCEAN != 0)
        };
        for start in 0..size {
            if tiles[start as usize] & tile::OCEAN == 0 || patch[start as usize] != LAND {
                continue;
            }
            let id = sides.len() as u32;
            sides.push(Vec::new());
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
                    next.extend(shared.filter(|c| sides[b as usize].contains(c)));
                }
            }
            starts.push(next.len() as u32);
        }
        let count = sides.len();
        Self { patch, next, starts, search: Search::new(count), marked: vec![0; count], id: 0 }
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
        let mut chart = std::mem::take(&mut self.chart);
        let mut search = std::mem::take(&mut self.search);
        chart.mark(std::iter::once(chart.patch[to as usize]));
        let way = chart.find_marked(chart.patch[from as usize]).and_then(|patches| {
            // Room on every side, to cut corners.
            let mut corridor = patches.clone();
            patches.iter().for_each(|&p| corridor.extend(chart.near(p)));
            chart.mark(corridor.into_iter());
            let inside = |n: &u32| chart.marked[chart.patch[*n as usize] as usize] == chart.id;
            search.run(from, |t| self.sea_steps(t).filter(inside), |t| t == to)
        });
        (self.chart, self.search) = (chart, search);
        way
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
