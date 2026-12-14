//! Puppets and predation: an animal another machine drives is never
//! sensed as prey, charged or scavenged, and converting a live animal
//! drops what the others hold on it.

use alloc::vec;

use c2_formats::predation::{Animal, Predation};

use super::super::run::Goal;
use super::{herd, run, ALLO, RAPTOR, STEGO};
use crate::area::Area;
use crate::dino::Herd;

/// The first character of `h` that anything targets (a goal naming it).
fn targeted(h: &Herd, index: usize) -> bool {
    h.chars
        .iter()
        .enumerate()
        .any(|(j, c)| j != index && c.predation.goal.target() == Some(index))
}

#[test]
fn a_predator_never_hunts_kills_or_eats_a_puppet_herbivore() {
    let area = Area::flat(10);
    let mut h = herd(
        &Predation::default(),
        &area,
        &[(RAPTOR, 0.0), (STEGO, 1500.0)],
    );
    h.chars[1].puppet = true;
    let health = h.chars[1].health;
    let mut seen = false;
    // Long enough for the control (see the next test) to kill it.
    run(&mut h, &area, 60_000, |h| {
        seen |= targeted(h, 1) || h.chars[0].predation.goal != Goal::None;
        false
    });
    assert!(!seen, "a real predator took a goal on the puppet");
    let p = &h.chars[1];
    assert_eq!(p.health, health);
    assert!(!p.predation.eaten && !p.predation.killed_by_animal);
    assert_eq!(p.predation.goal, Goal::None, "a puppet picks no goal");
}

#[test]
fn the_same_predator_does_kill_a_real_herbivore() {
    let area = Area::flat(10);
    let mut h = herd(
        &Predation::default(),
        &area,
        &[(RAPTOR, 0.0), (STEGO, 1500.0)],
    );
    run(&mut h, &area, 60_000, |h| h.chars[1].health == 0);
    assert_eq!(h.chars[1].health, 0);
}

#[test]
fn a_scavenger_leaves_a_puppet_body_alone() {
    let area = Area::flat(10);
    let p = Predation {
        animals: vec![Animal {
            name: "Raptor".into(),
            scavenger: true,
            ..Animal::default()
        }],
        ..Predation::default()
    };
    let mut h = herd(&p, &area, &[(RAPTOR, 0.0), (STEGO, 1500.0)]);
    h.chars[1].puppet = true;
    h.chars[1].health = 0;
    run(&mut h, &area, 30_000, |_| false);
    assert!(!h.chars[1].predation.eaten);
    assert_eq!(h.chars[0].predation.goal, Goal::None);
}

#[test]
fn a_defensive_herbivore_does_not_charge_a_puppet_carnivore() {
    let area = Area::flat(10);
    let p = Predation {
        chain: vec!["Stego".into(), "Raptor".into()],
        animals: vec![Animal {
            name: "Stego".into(),
            defensive: true,
            ..Animal::default()
        }],
        ..Predation::default()
    };
    let mut h = herd(&p, &area, &[(RAPTOR, 0.0), (STEGO, 1500.0)]);
    h.chars[0].puppet = true;
    let health = h.chars[0].health;
    let mut seen = false;
    run(&mut h, &area, 30_000, |h| {
        seen |= targeted(h, 0);
        false
    });
    assert!(!seen && h.chars[0].health == health);
}

#[test]
fn converting_a_hunted_animal_ends_the_hunt() {
    let area = Area::flat(10);
    let mut h = herd(
        &Predation::default(),
        &area,
        &[(RAPTOR, 0.0), (STEGO, 2500.0)],
    );
    run(&mut h, &area, 1_000, |_| false);
    assert_eq!(h.chars[0].predation.goal, Goal::Hunt(1));
    assert_eq!(h.chars[1].predation.goal, Goal::Flee(0));
    assert_eq!(h.set_puppet_uid(1, 7), Some(7 | crate::dino::PUPPET_UID));
    assert_eq!(h.chars[0].predation.goal, Goal::None);
    assert_eq!(h.chars[1].predation, Default::default());
    assert_eq!((h.chars[1].state, h.chars[1].afraid_time), (0, 0));
    let health = h.chars[1].health;
    let mut seen = false;
    run(&mut h, &area, 60_000, |h| {
        seen |= targeted(h, 1);
        false
    });
    assert!(!seen && h.chars[1].health == health);
}

#[test]
fn converting_a_hunting_predator_stops_the_prey_fleeing_it() {
    let area = Area::flat(10);
    let mut h = herd(
        &Predation::default(),
        &area,
        &[(RAPTOR, 0.0), (STEGO, 6000.0)],
    );
    // Hunted from afar: the prey runs at any distance.
    h.chars[0].predation.goal = Goal::Hunt(1);
    h.chars[1].predation.goal = Goal::Flee(0);
    h.set_puppet_uid(0, 9);
    assert_eq!(h.chars[0].predation.goal, Goal::None);
    assert_eq!(
        h.chars[1].predation.goal,
        Goal::None,
        "the prey kept fleeing the converted predator"
    );
    run(&mut h, &area, 5_000, |_| false);
    assert_eq!(h.chars[1].predation.goal, Goal::None);
}

#[test]
fn converting_leaves_unrelated_goals_alone() {
    let area = Area::flat(10);
    let mut h = herd(
        &Predation {
            carnivore_fights: true,
            ..Predation::default()
        },
        &area,
        &[(RAPTOR, 0.0), (STEGO, 1500.0), (ALLO, -9000.0)],
    );
    h.chars[0].predation.goal = Goal::Hunt(1);
    h.set_puppet_uid(2, 3);
    assert_eq!(h.chars[0].predation.goal, Goal::Hunt(1));
}

#[test]
fn a_puppet_carnivore_takes_no_goal_and_kills_nothing() {
    let area = Area::flat(10);
    let mut h = herd(
        &Predation::default(),
        &area,
        &[(RAPTOR, 0.0), (STEGO, 1500.0)],
    );
    h.chars[0].puppet = true;
    let health = h.chars[1].health;
    run(&mut h, &area, 60_000, |_| false);
    assert_eq!(h.chars[0].predation.goal, Goal::None);
    assert_eq!(h.chars[1].health, health);
    assert!(!h.chars[1].predation.killed_by_animal);
}
