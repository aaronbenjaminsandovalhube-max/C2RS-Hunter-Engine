//! What script mods do to a hunt's animals: their senses, taming, the
//! world's switches and a script's attack ([`crate::game::scripted`]).

use super::support::setup;
use crate::area::Area;
use crate::game::{Hunt, HuntInput};
use crate::CELL;
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

/// The hunt's one animal (a Stego) `d` units in front of the hunter,
/// facing him; no wind.
fn near(d: f32) -> (Area, Hunt) {
    let (area, mut hunt, _) = setup(false);
    hunt.wind.speed = 0.0;
    let c = &mut hunt.herd.chars[0];
    c.pos = [hunt.player.x, c.pos[1], hunt.player.z - d];
    (c.lookx, c.lookz) = (0.0, 1.0);
    (area, hunt)
}

#[test]
fn sight_and_smell_factors_scale_what_it_notices() {
    let (area, mut plain) = near(60.0 * CELL);
    let (_, mut dull) = near(60.0 * CELL);
    let k = dull.herd.chars[0].control_mut();
    (k.sight, k.smell) = (0.5, 0.25);
    let a = plain.notice(&area, 0, false).unwrap();
    let b = dull.notice(&area, 0, false).unwrap();
    assert!((b.1 / a.1 - 2.0).abs() < 1e-4, "sight {a:?} {b:?}");
    assert!((b.2 / a.2 - 4.0).abs() < 1e-4, "smell {a:?} {b:?}");
    // At 1 they are the game's values exactly.
    dull.herd.chars[0].control = Some(Default::default());
    assert_eq!(dull.notice(&area, 0, false), Some(a));
}

#[test]
fn tame_deaf_and_invisible_animals_ignore_the_hunter() {
    for case in 0..4 {
        let (area, mut hunt) = near(4.0 * CELL);
        match case {
            1 => hunt.herd.chars[0].control_mut().tame = true,
            2 => hunt.invisible = true,
            3 => hunt.herd.chars[0].control_mut().hearing = 0.0,
            _ => {}
        }
        if case != 3 {
            hunt.check_afraid(&area, 10);
        }
        let at = [hunt.player.x, 640.0, hunt.player.z];
        hunt.make_noise(at, 40.0 * CELL);
        let c = &hunt.herd.chars[0];
        assert_eq!(c.state != 0, case == 0, "case {case}");
        assert_eq!(c.told.is_some(), case == 0, "case {case}");
    }
}

#[test]
fn a_frozen_world_holds_its_animals() {
    let (area, mut hunt) = near(30.0 * CELL);
    hunt.frozen = true;
    let at = hunt.herd.chars[0].pos;
    let mut out = Vec::new();
    for _ in 0..300 {
        hunt.tick(&area, &[], &HuntInput::default(), 10, &mut out);
    }
    assert_eq!(hunt.herd.chars[0].pos, at);
}

#[test]
fn a_scripts_attack_needs_the_hunter_within_reach() {
    let (_, mut far) = near(30.0 * CELL);
    assert!(!far.creature_attack(0, false));
    assert!(far.creature_attack(0, true));
    let (area, mut close) = near(200.0);
    assert!(close.creature_attack(0, false));
    close.creature_kills_hunter(&area, 0);
    assert_eq!(close.health, 0);
    assert!(!close.queued.is_empty() || close.death.is_some());
}
