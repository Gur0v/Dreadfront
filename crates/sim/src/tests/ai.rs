use super::*;

/// Every order a nation could give has to be one the rules take.
fn legal(w: &mut World, player: u32) {
    let eyes = w.look(player);
    let orders: Vec<Order> = (0..CHOICES).flat_map(|i| eyes.choice(i, &[]).orders).flatten().collect();
    for order in orders {
        let ok = match order {
            Order::Attack { target, .. } => w.can_attack(player, target).is_ok(),
            Order::Boat { to, .. } => w.can_sail(player, to).is_ok(),
            Order::Build { kind, at, .. } => w.can_build(player, kind, at).is_ok(),
            Order::Upgrade { at, .. } => w.can_upgrade(player, at).is_ok(),
            Order::Nuke { weapon, at, .. } => w.can_nuke(player, weapon, at).is_ok(),
            Order::Warship { kind, at, .. } => w.can_buy_warship(player, kind, at).is_ok(),
            Order::Ally { with, .. } => w.can_ally(player, with).is_ok(),
            _ => true,
        };
        assert!(ok, "{order:?} at tick {}", w.tick);
    }
}

#[test]
fn nations_only_consider_legal_moves() {
    let mut w = match_of_bots(5, 300);
    for _ in 0..40 {
        for player in 1..=6 {
            if w.is_player(player) {
                w.players[player as usize].gold += 200_000;
                legal(&mut w, player);
            }
        }
        run(&mut w, 100);
    }
}

#[test]
fn nations_never_consider_hurting_friends() {
    let mut w = cold_war();
    w.set_allied(1, 2, true);
    let eyes = w.look(1);
    for order in (0..CHOICES).flat_map(|i| eyes.choice(i, &[]).orders).flatten() {
        let hurts = match order {
            Order::Attack { target, .. } => target == 2,
            Order::Boat { to, .. } => w.owner(to) == 2,
            Order::Nuke { at, .. } => w.owner(at) == 2,
            _ => false,
        };
        assert!(!hurts, "{order:?}");
    }
}

/// Troops that are already spoken for can't be sent twice.
#[test]
fn nations_do_not_attack_the_same_one_twice_at_once() {
    let mut w = cold_war();
    fill(&mut w, 2, 80..100, 10..118);
    let given = [Order::Attack { player: 1, target: 2, troops: 1000 }];
    let again = w.look(1).choice(0, &given).orders;
    assert!(!again.iter().flatten().any(|o| matches!(o, Order::Attack { target: 2, .. })));
}

/// What the network learned has to be worth something: left alone with tribes, nations take land.
#[test]
fn nations_take_land_and_put_it_to_use() {
    let w = match_of_bots(5, 3000);
    let owned: u64 = (1..=6).map(|p| w.players[p].tiles).sum();
    assert!(owned * 10 > 9 * w.land, "{owned} of {}", w.land);
    assert!(w.buildings.len() > 6, "{} buildings", w.buildings.len());
}

#[test]
fn the_same_match_plays_the_same_twice() {
    assert_eq!(match_of_bots(3, 1500).checksum(), match_of_bots(3, 1500).checksum());
}

#[test]
fn a_brain_survives_its_file() {
    let bytes: Vec<u8> = (0..Brain::BYTES / 4).flat_map(|i| (i as f32 * 0.001).to_le_bytes()).collect();
    assert_eq!(Brain::read(&bytes).expect("the right size").bytes(), bytes);
    assert!(Brain::read(&bytes[4..]).is_none());
}

/// Gives player 1 the orders a nation would, at the moment nations get theirs.
struct Stand;

impl Script for Stand {
    fn name(&self) -> &'static str {
        "Stand"
    }

    fn orders(&mut self, world: &mut World, orders: &mut Vec<Order>) -> Result<(), String> {
        orders.extend(world.think(1));
        Ok(())
    }
}

/// A human who plays like a nation gets the very match that nation would.
#[test]
fn nobody_can_tell_humans_from_nations() {
    let roles = [vec![Role::Nation; 6], vec![Role::Tribe; 12]].concat();
    // A truce long enough for neighbors to meet.
    let mut rules = Rules::base();
    std::rc::Rc::make_mut(&mut rules).game.truce_seconds = 60.0;
    for seed in 0..4 {
        let [nation, human] = [Role::Nation, Role::Human].map(|role| {
            let mut w = World::new(rules.clone(), 512, 256, seed, Difficulty::Impossible, &roles);
            w.players[1].role = role;
            if role == Role::Human {
                w.scripts = vec![Some(Box::new(Stand))];
            }
            run(&mut w, 3000);
            (w.checksum(), w.players.swap_remove(1).opinions)
        });
        assert_eq!(human, nation, "seed {seed}");
    }
}
