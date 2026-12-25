//! Trains the network that nations think with. See docs/development.md.
#![expect(clippy::disallowed_methods, reason = "training may round as it likes")]
use std::cell::RefCell;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use sim::{
    AT_ONCE, Brain, Choice, Difficulty, Event, Kind, MOVE, Net, Order, Role, Rules, SELF, Script, Ship,
    Weapon, World,
};

const FIRST: usize = 96;
const SECOND: usize = 48;
/// Ticks between decisions.
const PACE: u32 = 5;
/// One in this many decisions is learned from.
const KEEP: u32 = 12;
const LATER: f32 = 0.999;
const TRACE: f32 = 0.985;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f32) as usize).min(n - 1)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mind {
    Net { brain: usize, heat: f64 },
    Cheese(Cheese),
}

/// A decision to learn from.
struct Lesson {
    me: [f32; SELF],
    choice: Choice,
    which: usize,
    picked: usize,
    odds: f32,
    gain: f32,
}

struct Step {
    me: [f32; SELF],
    score: f32,
    kept: Vec<(usize, Choice, usize, f32)>,
}

#[derive(Default)]
struct Notes {
    steps: Vec<Vec<Step>>,
}

struct Pilot {
    brains: Rc<Vec<Brain>>,
    minds: Vec<Mind>,
    record: Vec<bool>,
    notes: Rc<RefCell<Notes>>,
    dice: Dice,
}

fn score(w: &World, player: u32) -> f32 {
    let nations = (1..w.players.len() as u32).filter(|&p| w.role(p) != Role::Tribe && w.is_player(p));
    let (mut all, mut mine) = (0.0, 0.0);
    for p in nations {
        let room = w.max_troops(p) as f64;
        all += room;
        mine += if p == player { room } else { 0.0 };
    }
    if !w.is_player(player) {
        return 0.0;
    }
    let land = w.players[player as usize].tiles as f64 / w.land as f64;
    (12.0 * (0.7 * land + 0.3 * mine / all)) as f32
}

/// Strategies that are easy to fall for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cheese {
    /// Puts everything into warships near others' coasts.
    Spam,
    /// Throws its army at the weakest neighbor, again and again.
    Rush,
    /// Never starts a war with a nation.
    Turtle,
    /// Gets a silo early and spends the rest on bombs.
    Nukes,
    /// Befriends everyone and stabs whoever got weak.
    Betray,
}

const CHEESES: [Cheese; 5] = [Cheese::Spam, Cheese::Rush, Cheese::Turtle, Cheese::Nukes, Cheese::Betray];

/// A place for a building, looked for around the middle of the player's land.
fn spot(w: &World, player: u32, kind: Kind) -> Option<u32> {
    let (x, y) = w.players[player as usize].center()?;
    let salt = w.tick + player;
    (0..48u32).find_map(|i| {
        let h = (salt.wrapping_mul(2_654_435_761) ^ i.wrapping_mul(40_503)).wrapping_mul(2_246_822_519);
        let dx = x as i64 + (h % 121) as i64 - 60;
        let dy = y as i64 + ((h >> 8) % 121) as i64 - 60;
        if dx < 0 || dy < 0 || dx >= w.width as i64 || dy >= w.height as i64 {
            return None;
        }
        w.can_build(player, kind, dy as u32 * w.width + dx as u32).ok()
    })
}

/// What the cheese does differently from `orders`, the ones it would otherwise give.
fn cheat(w: &World, player: u32, cheese: Cheese, mut orders: Vec<Order>) -> Vec<Order> {
    let me = &w.players[player as usize];
    let nations =
        || (1..w.players.len() as u32).filter(|&p| p != player && w.is_player(p) && w.role(p) != Role::Tribe);
    let troops = |p: u32| w.players[p as usize].troops;
    let foe = |p: u32| w.role(p) != Role::Tribe;
    match cheese {
        Cheese::Spam => {
            // Builds as usual, but warships get the gold first.
            orders.retain(|o| !matches!(o, Order::Nuke { .. } | Order::Warship { .. }));
            if me.levels[Kind::PORT.index()] > 0
                && w.due(player, 20)
                && me.gold >= w.warship_price(player, Ship::WARSHIP)
            {
                let theirs = w.buildings.iter().filter(|b| tile::owner(w.tiles[b.at as usize]) != player);
                if let Some(near) = theirs.min_by_key(|b| (w.distance(b.at, me.home), b.at)) {
                    let size = w.tiles.len() as u32;
                    let ring = (0..64).map(|i| (near.at + (i % 8) * 8 + (i / 8) * 8 * w.width) % size);
                    let sea = ring.into_iter().find(|&t| w.can_buy_warship(player, Ship::WARSHIP, t).is_ok());
                    orders.splice(0..0, sea.map(|at| Order::Warship { player, kind: Ship::WARSHIP, at }));
                }
            }
        }
        Cheese::Rush => {
            // All it has on the weakest neighbor, as soon as that's enough to hurt.
            orders.retain(|o| !matches!(o, Order::Ally { .. }));
            if w.due(player, 30) && me.troops * 2 > w.max_troops(player) {
                let near = nations().filter(|&p| w.can_attack(player, p).is_ok() && w.touches(player, p));
                if let Some(target) = near.min_by_key(|&p| (troops(p), p)).filter(|&p| troops(p) < me.troops)
                {
                    orders.retain(|o| !matches!(o, Order::Attack { target, .. } if *target != tile::NOBODY));
                    orders.push(Order::Attack { player, target, troops: me.troops * 6 / 10 });
                }
            }
        }
        Cheese::Turtle => {
            // Fights nations only once it's far ahead, and guards what it has.
            let comes = |p: u32| w.attacks.iter().any(|a| a.player == p && a.target == player);
            let far_ahead = |p: u32| troops(p) * 2 < me.troops;
            orders.retain(|o| match *o {
                Order::Attack { target, .. } => {
                    target == tile::NOBODY || !foe(target) || comes(target) || far_ahead(target)
                }
                Order::Betray { .. } => false,
                _ => true,
            });
            let marched = w.attacks.iter().any(|a| a.target == player && foe(a.player));
            if marched && w.due(player, 100) {
                orders.splice(
                    0..0,
                    spot(w, player, Kind::POST).map(|at| Order::Build { player, kind: Kind::POST, at }),
                );
            }
        }
        Cheese::Nukes => {
            let has = |k: Kind| me.levels[k.index()];
            if has(Kind::CITY) >= 3 {
                orders.retain(|o| {
                    !matches!(
                        o,
                        Order::Build { .. }
                            | Order::Upgrade { .. }
                            | Order::Nuke { .. }
                            | Order::Warship { .. }
                    )
                });
                if has(Kind::SILO) < 2 {
                    orders.extend(spot(w, player, Kind::SILO).map(|at| Order::Build {
                        player,
                        kind: Kind::SILO,
                        at,
                    }));
                } else if w.due(player, 10) {
                    let theirs = w.buildings.iter().filter(|b| {
                        let p = tile::owner(w.tiles[b.at as usize]);
                        p != player && foe(p) && !w.allied(player, p)
                    });
                    let goal = theirs.min_by_key(|b| (b.kind != Kind::CITY, w.distance(b.at, me.home), b.at));
                    if let Some(b) = goal {
                        orders.push(Order::Nuke { player, weapon: Weapon::ATOM, at: b.at });
                    }
                }
            }
        }
        Cheese::Betray => {
            orders.retain(|o| !matches!(o, Order::Refuse { .. } | Order::Betray { .. }));
            if w.due(player, 50) {
                for p in nations().filter(|&p| w.touches(player, p)) {
                    if !w.allied(player, p) {
                        orders.push(Order::Ally { player, with: p });
                    } else if troops(p) < me.troops * 6 / 10 {
                        orders.push(Order::Betray { player, ally: p });
                        orders.push(Order::Attack { player, target: p, troops: me.troops * 6 / 10 });
                        break;
                    }
                }
            }
        }
    }
    orders
}

impl Script for Pilot {
    fn name(&self) -> &'static str {
        "Pilot"
    }

    fn think(&mut self, w: &World, player: u32) -> Option<Vec<Order>> {
        if w.role(player) != Role::Nation {
            return None;
        }
        match self.minds[player as usize] {
            _ if !w.due(player, PACE) => Some(Vec::new()).map(|orders| self.between(w, player, orders)),
            Mind::Net { brain, heat } => {
                let record = self.record[player as usize];
                Some(self.play(player, brain, heat, record, w))
            }
            // The first brain given, with its cheese on top.
            Mind::Cheese(c) => {
                let orders = self.play(player, 0, 0.3, false, w);
                Some(cheat(w, player, c, orders))
            }
        }
    }
}

impl Pilot {
    /// Some cheeses act between the brain's decisions too.
    fn between(&self, w: &World, player: u32, orders: Vec<Order>) -> Vec<Order> {
        match self.minds[player as usize] {
            Mind::Cheese(c) => cheat(w, player, c, orders),
            Mind::Net { .. } => orders,
        }
    }
}

impl Pilot {
    fn play(&mut self, player: u32, brain: usize, heat: f64, record: bool, w: &World) -> Vec<Order> {
        let eyes = w.look(player);
        let (me, mut orders, mut kept) = (eyes.myself(), Vec::new(), Vec::new());
        let keep = record && self.dice.below(KEEP as usize) == 0;
        for (which, at_once) in AT_ONCE.into_iter().enumerate() {
            for _ in 0..at_once {
                let choice = eyes.choice(which, &orders);
                if choice.moves.len() < 2 {
                    break;
                }
                let odds = self.brains[brain].odds(which, &me, &choice, heat);
                let mut roll = self.dice.next() as f64;
                let hit = |o: &f64| {
                    roll -= o;
                    roll < 0.0
                };
                let i = odds.iter().position(hit).unwrap_or(0);
                orders.extend(&choice.orders[i]);
                if keep {
                    let choice = Choice { moves: choice.moves, orders: Vec::new() };
                    kept.push((which, choice, i, odds[i] as f32));
                }
                if i == 0 {
                    break;
                }
            }
        }
        if record {
            let step = Step { me, score: score(w, player), kept };
            self.notes.borrow_mut().steps[player as usize].push(step);
        }
        orders
    }
}

struct Played {
    land: Vec<f64>,
    steps: Vec<(Vec<Step>, f32)>,
}

fn play(seed: u32, brains: &[Brain], minds: &[Mind], record: &[bool], minutes: u32) -> Played {
    let nations = minds.len() - 1;
    let roles = [vec![Role::Nation; nations], vec![Role::Tribe; 5 * nations]].concat();
    let mut w = World::new(Rules::base(), 1024, 512, seed, Difficulty::Impossible, &roles);
    let notes = Rc::new(RefCell::new(Notes::default()));
    notes.borrow_mut().steps.resize_with(minds.len(), Vec::new);
    let pilot = Pilot {
        brains: Rc::new(brains.to_vec()),
        minds: minds.to_vec(),
        record: record.to_vec(),
        notes: notes.clone(),
        dice: Dice(seed as u64 * 7919 + 13),
    };
    w.scripts = vec![Some(Box::new(pilot))];
    while w.winner.is_none() && w.tick < minutes * 600 {
        w.step(&[]);
        w.changed.clear();
        w.events.retain(|e| matches!(e, Event::Allied { .. }));
        w.events.clear();
        assert!(w.scripts[0].is_some(), "the pilot failed");
    }
    let end: Vec<f32> = (0..minds.len() as u32).map(|p| if p == 0 { 0.0 } else { score(&w, p) }).collect();
    let mut notes = std::mem::take(&mut *notes.borrow_mut());
    Played {
        land: w.players[1..minds.len()].iter().map(|p| p.tiles as f64).collect(),
        steps: notes.steps.drain(..).zip(end).filter(|s| !s.0.is_empty()).collect(),
    }
}

/// Sums over a match of what every living nation holds, sampled every ten seconds.
fn watch(seed: u32, brain: &[Brain]) -> [f64; 15] {
    let roles = [vec![Role::Nation; 12], vec![Role::Tribe; 60]].concat();
    let mut w = World::new(Rules::base(), 1024, 512, seed, Difficulty::Impossible, &roles);
    let pilot = Pilot {
        brains: Rc::new(brain.to_vec()),
        minds: vec![Mind::Net { brain: 0, heat: 0.3 }; 13],
        record: vec![false; 13],
        notes: Rc::default(),
        dice: Dice(seed as u64),
    };
    w.scripts = vec![Some(Box::new(pilot))];
    let mut sum = [0.0; 15];
    while w.winner.is_none() && w.tick < 9000 {
        w.step(&[]);
        for e in &w.events {
            match e {
                Event::Launched { .. } => sum[12] += 1.0,
                Event::Betrayed { .. } => sum[13] += 1.0,
                Event::Allied { .. } => sum[14] += 1.0,
                _ => {}
            }
        }
        w.changed.clear();
        w.events.clear();
        if !w.tick.is_multiple_of(100) {
            continue;
        }
        for p in 1..=12u32 {
            if !w.is_player(p) {
                continue;
            }
            let me = &w.players[p as usize];
            let full = me.troops as f64 / w.max_troops(p) as f64;
            let loaded = w.buildings.iter().any(|b| {
                b.kind == Kind::SILO
                    && b.done <= w.tick
                    && w.owner(b.at) == p
                    && b.tubes.iter().any(|&t| t <= w.tick)
            });
            let ships = w.warships.iter().filter(|s| s.player == p).count();
            let built: u32 = me.levels.iter().sum();
            let level = |k: Kind| f64::from(me.levels[k.index()]);
            let row = [
                1.0,
                me.gold as f64 / w.price(p, Kind::CITY) as f64,
                f64::from(u8::from(loaded && me.gold >= w.weapon_price(Weapon::ATOM))),
                full,
                f64::from(u8::from(full >= 0.9)),
                ships as f64,
                f64::from(built),
                level(Kind::SILO),
                level(Kind::SAM),
                level(Kind::PORT),
                level(Kind::POST),
            ];
            sum.iter_mut().zip(row).for_each(|(s, x)| *s += x);
        }
    }
    sum[11] = (1..=12).filter(|&p| !w.is_player(p)).count() as f64;
    sum
}

/// Runs jobs on all threads and returns what they made, in order.
fn spread<T: Send>(jobs: u32, threads: usize, job: impl Fn(u32) -> T + Sync) -> Vec<T> {
    let next = AtomicU32::new(0);
    let work = || {
        let mine = std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|&n| n < jobs));
        mine.map(|n| (n, job(n))).collect::<Vec<_>>()
    };
    let mut all: Vec<(u32, T)> = std::thread::scope(|s| {
        let all: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        all.into_iter().flat_map(|t| t.join().expect("a job")).collect()
    });
    all.sort_by_key(|a| a.0);
    all.into_iter().map(|a| a.1).collect()
}

struct Learner {
    net: Net,
    mean: Vec<f32>,
    square: Vec<f32>,
    steps: i32,
}

impl Learner {
    fn new(net: Net) -> Self {
        Self { mean: vec![0.0; Net::SIZE], square: vec![0.0; Net::SIZE], steps: 0, net }
    }

    /// Adam.
    fn learn(&mut self, slope: &[f32], rate: f32) {
        self.steps += 1;
        let long = slope.iter().map(|s| s * s).sum::<f32>().sqrt();
        let cut = (1.0 / long.max(1e-9)).min(1.0);
        let (a, b) = (1.0 - 0.9f32.powi(self.steps), 1.0 - 0.999f32.powi(self.steps));
        for i in 0..Net::SIZE {
            let s = slope[i] * cut;
            self.mean[i] = 0.9 * self.mean[i] + 0.1 * s;
            self.square[i] = 0.999 * self.square[i] + 0.001 * s * s;
            self.net.weights[i] -= rate * (self.mean[i] / a) / ((self.square[i] / b).sqrt() + 1e-8);
        }
    }
}

/// A move's numbers, both layers' outputs for it, and how the loss changes with its rating.
type Rated = ([f32; MOVE], [f32; FIRST], [f32; SECOND], f32);

/// Adds to `slope` how the loss changes with each weight, given how it changes with the ratings.
fn back(net: &Net, me: &[f32; SELF], moves: &[Rated], slope: &mut [f32]) {
    let mut start = [0.0; FIRST];
    for (choice, first, second, d) in moves.iter().filter(|m| m.3 != 0.0) {
        let mut below = [0.0; SECOND];
        for j in 0..SECOND {
            if second[j] > 0.0 {
                slope[Net::OUT_AT + j] += d * second[j];
                below[j] = d * net.weights[Net::OUT_AT + j];
                slope[Net::BIAS_AT + FIRST + j] += below[j];
            }
        }
        let mut lower = [0.0; FIRST];
        for i in 0..FIRST {
            if first[i] > 0.0 {
                let row = Net::SECOND_AT + i * SECOND;
                for j in 0..SECOND {
                    slope[row + j] += first[i] * below[j];
                    lower[i] += net.weights[row + j] * below[j];
                }
            }
        }
        for (k, x) in choice.iter().enumerate().filter(|c| *c.1 != 0.0) {
            let row = (SELF + k) * FIRST;
            slope[row..row + FIRST].iter_mut().zip(&lower).for_each(|(s, l)| *s += x * l);
        }
        start.iter_mut().zip(&lower).for_each(|(s, l)| *s += l);
    }
    for (k, x) in me.iter().enumerate().filter(|c| *c.1 != 0.0) {
        slope[k * FIRST..(k + 1) * FIRST].iter_mut().zip(&start).for_each(|(s, l)| *s += x * l);
    }
    slope[Net::BIAS_AT..][..FIRST].iter_mut().zip(&start).for_each(|(s, l)| *s += l);
}

/// One lesson's part of the slope. Returns (loss-ish, how unsure it is, whether it'd pick the same).
fn study(net: &Net, l: &Lesson, unsure: f32, slope: &mut [f32]) -> (f32, f32, f32) {
    let start = net.start(&l.me);
    let mut moves: Vec<_> = l.choice.moves.iter().map(|m| (*m, net.rate(&start, m))).collect();
    let best = moves.iter().map(|m| m.1.0).fold(f32::MIN, f32::max);
    let mut odds: Vec<f32> = moves.iter().map(|m| (m.1.0 - best).exp()).collect();
    let sum: f32 = odds.iter().sum();
    odds.iter_mut().for_each(|o| *o /= sum);
    let spread: f32 = -odds.iter().map(|o| o * o.max(1e-9).ln()).sum::<f32>();
    let ratio = odds[l.picked] / l.odds;
    let clipped = l.gain > 0.0 && ratio > 1.2 || l.gain < 0.0 && ratio < 0.8;
    let push = if clipped { 0.0 } else { l.gain * ratio };
    let ready: Vec<_> = moves
        .drain(..)
        .enumerate()
        .map(|(i, (m, (_, first, second)))| {
            let wanted = (i == l.picked) as u8 as f32;
            let more = -odds[i] * (odds[i].max(1e-9).ln() + spread);
            (m, first, second, -push * (wanted - odds[i]) - unsure * more)
        })
        .collect();
    back(net, &l.me, &ready, slope);
    let same = odds.iter().all(|&o| o <= odds[l.picked]) as u8 as f32;
    (-odds[l.picked].max(1e-9).ln(), spread, same)
}

fn total(parts: &[Vec<f32>], count: usize) -> Vec<f32> {
    let mut sum = vec![0.0; Net::SIZE];
    parts.iter().for_each(|p| sum.iter_mut().zip(p).for_each(|(s, x)| *s += x / count as f32));
    sum
}

struct Pass {
    rounds: usize,
    batch: usize,
    rate: f32,
    unsure: [f32; 3],
}

/// Returns for each network the mean loss, uncertainty and share of moves it would pick itself.
fn train(
    learners: &mut [Learner],
    lessons: &mut [Lesson],
    pass: &Pass,
    threads: usize,
    dice: &mut Dice,
) -> String {
    let mut report = String::new();
    lessons.sort_by_key(|l| l.which);
    for which in 0..3 {
        let from = lessons.partition_point(|l| l.which < which);
        let to = lessons.partition_point(|l| l.which <= which);
        let ours = &mut lessons[from..to];
        if ours.len() < 100 {
            continue;
        }
        let mean = ours.iter().map(|l| l.gain).sum::<f32>() / ours.len() as f32;
        let wide = (ours.iter().map(|l| (l.gain - mean).powi(2)).sum::<f32>() / ours.len() as f32).sqrt();
        ours.iter_mut().for_each(|l| l.gain = ((l.gain - mean) / wide.max(1e-6)).clamp(-4.0, 4.0));
        let mut sums = [0.0f64; 3];
        for _ in 0..pass.rounds {
            for i in (1..ours.len()).rev() {
                ours.swap(i, dice.below(i + 1));
            }
            for batch in ours.chunks(pass.batch) {
                let net = &learners[which].net;
                let size = batch.len().div_ceil(threads);
                let parts = spread(batch.len().div_ceil(size) as u32, threads, |n| {
                    let mut slope = vec![0.0; Net::SIZE];
                    let mut seen = [0.0f64; 3];
                    for l in batch.chunks(size).nth(n as usize).expect("a part") {
                        let s = study(net, l, pass.unsure[which], &mut slope);
                        [s.0, s.1, s.2].iter().zip(&mut seen).for_each(|(a, b)| *b += *a as f64);
                    }
                    (slope, seen)
                });
                parts.iter().for_each(|p| sums.iter_mut().zip(p.1).for_each(|(a, b)| *a += b));
                let slope = total(&parts.into_iter().map(|p| p.0).collect::<Vec<_>>(), batch.len());
                learners[which].learn(&slope, pass.rate);
            }
        }
        let n = (ours.len() * pass.rounds) as f64;
        let _ = write!(
            report,
            " [{} of {}: loss {:.2} unsure {:.2} same {:.0}%]",
            ["war", "money", "talk"][which],
            ours.len(),
            sums[0] / n,
            sums[1] / n,
            100.0 * sums[2] / n
        );
    }
    report
}

/// How much better than expected each decision turned out, and what the judge should have said.
fn judge(net: &Net, games: Vec<(Vec<Step>, f32)>) -> (Vec<Lesson>, Vec<([f32; SELF], f32)>) {
    let (mut lessons, mut goals) = (Vec::new(), Vec::new());
    for (steps, end) in games {
        let guess = |s: &Step| net.rate(&net.start(&s.me), &[0.0; MOVE]).0;
        let guesses: Vec<f32> = steps.iter().map(guess).collect();
        let (mut ahead, mut next, mut after) = (0.0, 0.0, end);
        // Where the player ends up counts once more.
        let mut bonus = end;
        for (i, s) in steps.into_iter().enumerate().rev() {
            let reward = after - s.score + bonus;
            let off = reward + LATER * next - guesses[i];
            ahead = off + LATER * TRACE * ahead;
            (next, after, bonus) = (guesses[i], s.score, 0.0);
            if !s.kept.is_empty() {
                goals.push((s.me, ahead + guesses[i]));
            }
            for (which, choice, picked, odds) in s.kept {
                lessons.push(Lesson { me: s.me, choice, which, picked, odds, gain: ahead });
            }
        }
    }
    (lessons, goals)
}

fn train_judge(l: &mut Learner, goals: &mut [([f32; SELF], f32)], threads: usize, dice: &mut Dice) -> f32 {
    let mean = goals.iter().map(|g| g.1).sum::<f32>() / goals.len() as f32;
    let wide = goals.iter().map(|g| (g.1 - mean).powi(2)).sum::<f32>();
    let mut off = 0.0;
    for _ in 0..4 {
        for i in (1..goals.len()).rev() {
            goals.swap(i, dice.below(i + 1));
        }
        off = 0.0;
        for batch in goals.chunks(2048) {
            let size = batch.len().div_ceil(threads);
            let net = &l.net;
            let parts = spread(batch.len().div_ceil(size) as u32, threads, |n| {
                let (mut slope, mut off) = (vec![0.0; Net::SIZE], 0.0);
                for (me, goal) in batch.chunks(size).nth(n as usize).expect("a part") {
                    let (out, first, second) = net.rate(&net.start(me), &[0.0; MOVE]);
                    off += (out - goal).powi(2);
                    back(net, me, &[([0.0; MOVE], first, second, out - goal)], &mut slope);
                }
                (slope, off)
            });
            off += parts.iter().map(|p| p.1).sum::<f32>();
            let slope = total(&parts.into_iter().map(|p| p.0).collect::<Vec<_>>(), batch.len());
            l.learn(&slope, 1e-3);
        }
    }
    1.0 - off / wide.max(1e-6)
}

/// The first brain's share of the land against others, on maps nothing trains on, with sides
/// swapped. Returns the mean and how far off it may be.
fn test(brains: &[Brain], ours: Mind, foe: Mind, maps: u32, minutes: u32, threads: usize) -> (f64, f64) {
    let shares = spread(2 * maps, threads, |n| {
        let first = |p: usize| (p as u32 + n).is_multiple_of(2);
        let minds: Vec<Mind> = (0..13).map(|p| if first(p) { ours } else { foe }).collect();
        let land = play(1_000_000 + n / 2, brains, &minds, &[false; 13], minutes).land;
        let mine: f64 = land.iter().enumerate().filter(|l| first(l.0 + 1)).map(|l| l.1).sum();
        mine / land.iter().sum::<f64>()
    });
    let mean = shares.iter().sum::<f64>() / shares.len() as f64;
    let wide = shares.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / shares.len() as f64;
    (100.0 * mean, 100.0 * (wide / shares.len() as f64).sqrt())
}

/// Against a reference brain and every cheese. Returns the report and a single number to rank
/// brains by: mostly the reference, partly the worst cheese.
fn gauntlet(brain: &Brain, reference: &Brain, heat: f64, maps: u32, threads: usize) -> (String, f64) {
    let brains = [brain.clone(), reference.clone()];
    let me = Mind::Net { brain: 0, heat };
    let (old, wide) = test(&brains, me, Mind::Net { brain: 1, heat }, maps, 15, threads);
    let mut report = format!("shipped {old:.1}% (±{wide:.1})");
    let mut worst = 100.0f64;
    for cheese in CHEESES {
        let (share, wide) = test(&brains, me, Mind::Cheese(cheese), maps / 2, 15, threads);
        let _ = write!(report, ", {cheese:?} {share:.1}% (±{wide:.1})");
        worst = worst.min(share);
    }
    (report, 0.7 * old + 0.3 * worst)
}

fn save(dir: &Path, name: &str, learners: &[Learner]) {
    let brain = Brain([0, 1, 2].map(|i| learners[i].net.clone()));
    // In one go, so that stopping it never leaves half a brain.
    let part = dir.join("part");
    std::fs::write(&part, brain.bytes()).expect("room on the disk");
    std::fs::rename(&part, dir.join(name)).expect("a folder");
    let judge = Brain([3, 3, 3].map(|i| learners[i].net.clone()));
    std::fs::write(dir.join("judge.bin"), judge.bytes()).expect("room on the disk");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: u32| args.get(i).map_or(or, |n| n.parse().expect("a whole number"));
    let dir = PathBuf::from(&args[1]);
    std::fs::create_dir_all(&dir).expect("a folder");
    let load = |name: &str| Brain::read(&std::fs::read(dir.join(name)).ok()?);
    let threads = number(3, 8) as usize;
    let mut dice = Dice(number(4, 1) as u64);
    let fresh = |dice: &mut Dice| {
        let wide = |i: usize| {
            if i < Net::SECOND_AT {
                0.12
            } else if i < Net::OUT_AT {
                0.17
            } else {
                0.05
            }
        };
        let weights = (0..Net::SIZE)
            .map(|i| if i >= Net::BIAS_AT { 0.0 } else { (dice.next() + dice.next() - 1.0) * 2.4 * wide(i) });
        Net { weights: weights.collect() }
    };
    let shipped = Brain::read(include_bytes!("../src/ai/brain.bin")).expect("the shipped brain");
    let brain = load("brain.bin").unwrap_or_else(|| shipped.clone());
    let critic = load("judge.bin").map_or_else(|| fresh(&mut dice), |b| b.0[0].clone());
    let mut learners: Vec<Learner> = brain.0.into_iter().chain([critic]).map(Learner::new).collect();
    let now = |l: &[Learner]| Brain([0, 1, 2].map(|i| l[i].net.clone()));
    let begun = Instant::now();
    match args[0].as_str() {
        "play" => {
            // The second number is how many minutes to run for.
            let games = 6 * threads as u32;
            let limit = u64::from(number(2, 10)) * 60;
            let read = |n: String| Brain::read(&std::fs::read(dir.join(n)).ok()?);
            let mut past: Vec<Brain> = (0..400).filter_map(|i| read(format!("past{i:03}.bin"))).collect();
            let mut saved = past.len();
            if past.is_empty() {
                past.push(now(&learners));
            }
            let text = |n: &str| std::fs::read_to_string(dir.join(n)).ok();
            let mut best: f64 = text("best.txt").and_then(|t| t.trim().parse().ok()).unwrap_or(0.0);
            let done: usize = text("rounds.txt").and_then(|t| t.trim().parse().ok()).unwrap_or(0);
            // Only play against this one, to find what beats it.
            let target = std::env::var("TARGET")
                .ok()
                .map(|f| Brain::read(&std::fs::read(f).expect("a brain")).expect("a brain"));
            let knobs = std::env::var("UNSURE").unwrap_or_else(|_| "0.004,0.004,0.008".into());
            let rate = std::env::var("RATE").map_or(1e-4, |r| r.parse().expect("a number"));
            let mut knobs = knobs.split(',').map(|x| x.parse::<f32>().expect("a number"));
            let unsure = [0; 3].map(|_| knobs.next().expect("three numbers"));
            // How hard each cheese still is, to practice against it more.
            let mut hard = [1.0f32; 5];
            for round in done.. {
                if begun.elapsed().as_secs() >= limit {
                    break;
                }
                let mut brains: Vec<Brain> =
                    std::iter::once(now(&learners)).chain(past.iter().cloned()).collect();
                brains.extend(target.clone());
                let salt = dice.below(1 << 24) as u32;
                let weights = hard;
                let played = spread(games, threads, |n| {
                    let mut dice = Dice((u64::from(salt) << 20) | u64::from(n));
                    let me = Mind::Net { brain: 0, heat: 1.0 };
                    // Half the time a recent version.
                    let count = brains.len() - 1 - usize::from(target.is_some());
                    let pick = if dice.below(2) == 0 {
                        count - dice.below(count.min(8))
                    } else {
                        1 + dice.below(count)
                    };
                    let cheese = n % 3 == 0 && target.is_none();
                    let mut roll = dice.next() * weights.iter().sum::<f32>();
                    let which = weights.iter().position(|w| {
                        roll -= w;
                        roll < 0.0
                    });
                    let which = which.unwrap_or(0);
                    let foe = if target.is_some() {
                        Mind::Net { brain: brains.len() - 1, heat: 0.3 }
                    } else if cheese {
                        Mind::Cheese(CHEESES[which])
                    } else {
                        Mind::Net { brain: pick, heat: 0.6 }
                    };
                    let mine = 4 + dice.below(5);
                    let mut order: Vec<Mind> = (0..13).map(|p| if p <= mine { me } else { foe }).collect();
                    for i in (2..13).rev() {
                        order.swap(i, 1 + dice.below(i));
                    }
                    let record: Vec<bool> = order.iter().map(|m| *m == me).collect();
                    let minutes = [8, 12, 15, 20][dice.below(4)];
                    let seed = 10_000 + dice.below(900_000) as u32;
                    let game = play(seed, &brains, &order, &record, minutes);
                    let all: f64 = game.land.iter().sum();
                    let ours =
                        game.land.iter().zip(&order[1..]).filter(|l| *l.1 == me).map(|l| l.0).sum::<f64>();
                    // Share of the land for each of ours against each of theirs: a half is even.
                    let a = ours / mine as f64;
                    let b = (all - ours) / (12 - mine) as f64;
                    let kind = if cheese { 2 + which } else { 1 };
                    (game.steps, kind, a / (a + b))
                });
                let mut sum = [(0.0, 0u32); 7];
                for g in &played {
                    sum[g.1].0 += g.2;
                    sum[g.1].1 += 1;
                }
                let mean =
                    |k: usize| if sum[k].1 == 0 { -1.0 } else { 100.0 * sum[k].0 / f64::from(sum[k].1) };
                for (i, h) in hard.iter_mut().enumerate() {
                    if sum[2 + i].1 > 0 {
                        *h = 0.9 * *h + 0.1 * (1.5 - mean(2 + i) as f32 / 100.0 * 1.4).max(0.15);
                    }
                }
                let steps = played.into_iter().flat_map(|g| g.0).collect();
                let (mut lessons, mut goals) = judge(&learners[3].net, steps);
                let sure = train_judge(&mut learners[3], &mut goals, threads, &mut dice);
                let mut report = String::new();
                // The judge has to know the game before anyone listens to it, or the network drifts.
                if round >= 30 {
                    let pass = Pass { rounds: 3, batch: 2048, rate, unsure };
                    report = train(&mut learners, &mut lessons, &pass, threads, &mut dice);
                }
                save(&dir, "brain.bin", &learners);
                std::fs::write(dir.join("rounds.txt"), format!("{}", round + 1)).expect("room on the disk");
                if round % 15 == 14 {
                    past.push(now(&learners));
                    std::fs::write(dir.join(format!("past{saved:03}.bin")), now(&learners).bytes())
                        .expect("room");
                    saved += 1;
                    if past.len() > 30 {
                        past.remove(dice.below(15));
                    }
                }
                println!(
                    "{round} {:.0?} past {:.0} spam {:.0} rush {:.0} turtle {:.0} nukes {:.0} betray {:.0} judge {sure:.2}{report}",
                    begun.elapsed(),
                    mean(1),
                    mean(2),
                    mean(3),
                    mean(4),
                    mean(5),
                    mean(6)
                );
                if round % 60 == 59 && target.is_none() {
                    let (report, rank) = gauntlet(&now(&learners), &shipped, 0.3, 24, threads);
                    println!("  GAUNTLET {round}: {report} => {rank:.1}");
                    if rank > best {
                        best = rank;
                        save(&dir, &format!("best{round}.bin"), &learners);
                        std::fs::copy(dir.join(format!("best{round}.bin")), dir.join("best.bin"))
                            .expect("a copy");
                        std::fs::write(dir.join("best.txt"), format!("{best}")).expect("room on the disk");
                        println!("  NEW BEST {best:.1}");
                    }
                }
            }
        }
        "stats" => {
            // How the brain wastes what it has, over matches against itself.
            let brain = [now(&learners)];
            let games = spread(number(2, 16), threads, |n| watch(2_000_000 + n, &brain));
            let count: f64 = games.iter().map(|g| g[0]).sum();
            let names = [
                "gold held, in cities' worth",
                "share of time a silo is loaded and a bomb affordable",
                "troops as a share of the most",
                "share of time troops are at 90% or more",
                "warships each",
                "buildings each",
                "silos each",
                "SAMs each",
                "ports each",
                "posts each",
            ];
            for (i, name) in names.iter().enumerate() {
                println!("{name}: {:.2}", games.iter().map(|g| g[i + 1]).sum::<f64>() / count);
            }
            let per = |i: usize| games.iter().map(|g| g[i]).sum::<f64>() / games.len() as f64;
            println!(
                "nations dead by the end: {:.1} of 12, nukes: {:.0}, betrayals: {:.0}, alliances: {:.0}",
                per(11),
                per(12),
                per(13),
                per(14)
            );
        }
        "gauntlet" => {
            for heat in [0.1, 0.3, 0.8] {
                let (report, rank) = gauntlet(&now(&learners), &shipped, heat, number(2, 24), threads);
                println!("heat {heat}: {report} => {rank:.1}");
            }
        }
        "test" => {
            // Against another brain.
            let other = Brain::read(&std::fs::read(&args[5]).expect("a brain")).expect("a brain");
            for heat in [0.1, 0.4] {
                let brains = [now(&learners), other.clone()];
                let (ours, theirs) = (Mind::Net { brain: 0, heat }, Mind::Net { brain: 1, heat });
                let (share, wide) = test(&brains, ours, theirs, number(2, 24), 15, threads);
                println!("heat {heat}: {share:.1}% (±{wide:.1})");
            }
        }
        other => panic!("play, gauntlet, stats or test, not {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slope has to match what a small step in each weight does to the loss.
    #[test]
    fn slopes_are_right() {
        let mut dice = Dice(0);
        let mut net = Net { weights: (0..Net::SIZE).map(|_| (dice.next() - 0.5) * 0.3).collect() };
        let mut some = |n: usize| (0..n).map(|_| dice.next() - 0.3).collect::<Vec<f32>>();
        let me: [f32; SELF] = some(SELF).try_into().expect("as many");
        let moves: Vec<[f32; MOVE]> = (0..5).map(|_| some(MOVE).try_into().expect("as many")).collect();
        let choice = Choice { moves, orders: Vec::new() };
        let l = Lesson { me, choice, which: 0, picked: 2, odds: 0.2, gain: 0.7 };
        let mut slope = vec![0.0; Net::SIZE];
        let unsure = 0.3;
        study(&net, &l, unsure, &mut slope);
        // What the slope is of: the push on the picked move's odds, and how spread out they are.
        let loss = |net: &Net| {
            let start = net.start(&l.me);
            let rated: Vec<f64> = l.choice.moves.iter().map(|m| net.rate(&start, m).0 as f64).collect();
            let sum: f64 = rated.iter().map(|r| r.exp()).sum();
            let odds: Vec<f64> = rated.iter().map(|r| r.exp() / sum).collect();
            let spread: f64 = -odds.iter().map(|o| o * o.ln()).sum::<f64>();
            -0.7 * odds[2] / 0.2 - unsure as f64 * spread
        };
        let mut checked = 0;
        for i in (0..Net::SIZE).step_by(37).chain(Net::OUT_AT..Net::SIZE) {
            let was = net.weights[i];
            net.weights[i] = was + 5e-4;
            let more = loss(&net);
            net.weights[i] = was - 5e-4;
            let less = loss(&net);
            net.weights[i] = was;
            let real = ((more - less) / 1e-3) as f32;
            assert!((real - slope[i]).abs() < 0.01 + 0.05 * real.abs(), "{i}: {real} but {}", slope[i]);
            checked += (real.abs() > 0.02) as u32;
        }
        assert!(checked > 15, "only {checked} matter");
    }
}
