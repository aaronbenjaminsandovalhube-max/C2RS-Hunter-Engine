//! The hunter relationship (`dino::trust`, creature behavior phase 5) in a
//! hunt: what a trusted or friendly animal lets pass, and that killing one
//! scores as usual.

use super::support::{setup, weapon_ticks};
use crate::area::Area;
use crate::dino::behave::Rules;
use crate::dino::trust::{Level, Trust, THINK_MS};
use crate::dino::HunterView;
use crate::game::{GameEvent, Hunt, HuntInput};
use crate::CELL;
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

/// The hunt's one animal (a herbivore called "Stego"), no wind, with the
/// settings file `text`.
fn hunt_with(text: &str, mortal: bool) -> (Area, Hunt, c2_formats::car::Car) {
    let (area, mut hunt, car) = setup(mortal);
    hunt.wind.speed = 0.0;
    hunt.herd.species[1].info.name = "Stego".into();
    let f = c2_formats::behavior::Behavior::parse(text.as_bytes());
    hunt.herd.behavior = Rules::from_file(&f, &hunt.herd.species);
    hunt.herd.trust = hunt
        .herd
        .behavior
        .as_deref()
        .and_then(|b| Trust::new(b, &hunt.herd.species, None));
    (area, hunt, car)
}

/// Puts the animal `d` units in front of the hunter, facing him, calm.
fn stand(hunt: &mut Hunt, d: f32) {
    let c = &mut hunt.herd.chars[0];
    c.pos = [hunt.player.x, c.pos[1], hunt.player.z - d];
    (c.lookx, c.lookz) = (0.0, 1.0);
    (c.state, c.afraid_time) = (0, 0);
}

const WARY: &str = "behavior 1\nanimal Stego\nhunter_eligible 1\n";
const TRUSTED: &str = "behavior 1\nanimal Stego\nhunter_start trusted\n";
const FRIENDLY: &str = "behavior 1\nanimal Stego\nhunter_start friendly\n";

/// Whether the animal is alarmed by the hunter `cells` away (`head_y`:
/// crouched at 120, standing at 220).
fn alarmed(text: &str, cells: f32, head_y: f32) -> bool {
    let (area, mut h, _) = hunt_with(text, false);
    h.player.head_y = head_y;
    stand(&mut h, cells * CELL);
    h.check_afraid(&area, 10);
    h.herd.chars[0].state != 0
}

#[test]
fn closeness_alone_does_not_alarm_a_trusted_or_friendly_animal() {
    let (crouched, standing) = (120.0, 220.0);
    let cells = 4.0;
    assert!(
        alarmed(WARY, cells, crouched),
        "wary: a crouched hunter is seen"
    );
    assert!(
        !alarmed(TRUSTED, cells, crouched),
        "trusted: crouched is fine"
    );
    assert!(
        alarmed(TRUSTED, cells, standing),
        "trusted: standing alarms"
    );
    assert!(
        !alarmed(FRIENDLY, cells, standing),
        "friendly: standing is fine"
    );
    // Running alarms even a friendly animal.
    let (area, mut h, _) = hunt_with(FRIENDLY, false);
    stand(&mut h, cells * CELL);
    if let Some(t) = h.herd.trust.as_deref_mut() {
        t.running = true;
    }
    h.check_afraid(&area, 10);
    assert_ne!(h.herd.chars[0].state, 0);
}

#[test]
fn a_shot_still_alarms_a_trusted_animal_and_resets_its_trust() {
    let (_, mut h, _) = hunt_with(
        "behavior 1\nanimal Stego\nhunter_eligible 1\nhunter_time 10\n",
        false,
    );
    stand(&mut h, 12.0 * CELL);
    let hv = HunterView {
        x: h.player.x,
        z: h.player.z,
        head_y: 120.0,
        alive: true,
        ..Default::default()
    };
    let think = |h: &mut Hunt, ms: i32| {
        if let Some(t) = h.herd.trust.as_deref_mut() {
            for _ in 0..ms / THINK_MS {
                t.think(&mut h.herd.chars, hv, None, THINK_MS);
            }
        }
    };
    let level = |h: &Hunt| {
        let t = h.herd.trust.as_deref();
        t.map(|t| t.bond(0, &h.herd.chars[0])).unwrap_or_default()
    };
    think(&mut h, 6_000);
    assert_eq!(level(&h).level, Level::Trusted, "quiet company");
    h.make_noise([h.player.x, 640.0, h.player.z], 40.0 * CELL);
    assert_ne!(h.herd.chars[0].state, 0, "alarmed as usual");
    think(&mut h, THINK_MS);
    let b = level(&h);
    assert_eq!((b.level, b.ms), (Level::Wary, 0), "the shot reset it");
}

#[test]
fn killing_a_friendly_animal_scores_as_usual_and_makes_it_hostile() {
    let (area, mut h, car) = hunt_with(FRIENDLY, true);
    let cars = [Some(&car), Some(&car)];
    let mut ev = Vec::new();
    let input = |toggle_weapon, fire| HuntInput {
        toggle_weapon,
        fire,
        ..Default::default()
    };
    weapon_ticks(&mut h, &area, &cars, input(true, false), 1, &mut ev);
    weapon_ticks(&mut h, &area, &cars, HuntInput::default(), 12, &mut ev);
    weapon_ticks(&mut h, &area, &cars, input(false, true), 1, &mut ev);
    assert!(ev.contains(&GameEvent::Killed {
        index: 0,
        trophy: true
    }));
    assert_eq!(h.successes, 1, "scored as any other kill");
    let t = h.herd.trust.as_deref();
    let b = t.map(|t| t.bond(0, &h.herd.chars[0])).unwrap_or_default();
    assert!(b.hostile && b.level == Level::Wary, "{b:?}");
}
