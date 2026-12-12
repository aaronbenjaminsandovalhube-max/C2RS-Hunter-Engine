//! Script control of a character ([`super::control`]): factors at 1 are
//! the game's own step, the others act on it.

#[cfg(not(feature = "std"))]
use alloc::boxed::Box;

use super::control::Control;
use super::tests::{dist, herd_with, run};
use super::{ai, Herd, HunterView};
use crate::area::Area;

fn hunter() -> HunterView {
    HunterView {
        x: 512.0 * 256.0,
        z: 512.0 * 256.0,
        y: 640.0,
        head_y: 220.0,
        alive: true,
        ..Default::default()
    }
}

/// A Parasaurolophus 800 units from the hunter (it flees him).
fn para(area: &Area) -> Herd {
    let h = hunter();
    herd_with(area, ai::PARA, 6, [h.x + 800.0, 0.0, h.z])
}

fn state(herd: &Herd) -> ([f32; 3], f32, usize, i32, i32) {
    let c = &herd.chars[0];
    (c.pos, c.alpha, c.phase, c.ftime, c.state)
}

#[test]
fn a_control_at_its_defaults_is_the_games_step() {
    let area = Area::flat(10);
    let mut plain = para(&area);
    let mut held = para(&area);
    held.chars[0].control = Some(Box::default());
    run(&mut plain, &area, hunter(), 4000);
    run(&mut held, &area, hunter(), 4000);
    assert_eq!(state(&plain), state(&held));
    // A species' flee turning of 1 is the game's too.
    let mut turned = para(&area);
    turned.species[0].tuning.flee_turn = Some(1.0);
    run(&mut turned, &area, hunter(), 4000);
    assert_eq!(state(&plain), state(&turned));
}

#[test]
fn speed_zero_freezes_and_ai_off_holds_it() {
    let area = Area::flat(10);
    for k in [
        Control {
            speed: 0.0,
            ..Control::default()
        },
        Control {
            ai: false,
            ..Control::default()
        },
    ] {
        let mut herd = para(&area);
        herd.chars[0].control = Some(Box::new(k));
        let before = state(&herd);
        run(&mut herd, &area, hunter(), 3000);
        assert_eq!(state(&herd), before);
    }
}

#[test]
fn a_faster_time_factor_flees_further() {
    let area = Area::flat(10);
    let mut plain = para(&area);
    let mut fast = para(&area);
    fast.chars[0].control_mut().speed = 2.0;
    run(&mut plain, &area, hunter(), 2000);
    run(&mut fast, &area, hunter(), 2000);
    let h = hunter();
    assert!(dist(&fast.chars[0], &h) > dist(&plain.chars[0], &h) + 300.0);
}

#[test]
fn moving_zero_keeps_it_in_place_while_it_animates() {
    let area = Area::flat(10);
    let mut herd = para(&area);
    herd.chars[0].control_mut().moving = 0.0;
    let at = herd.chars[0].pos;
    run(&mut herd, &area, hunter(), 3000);
    let c = &herd.chars[0];
    assert_eq!((c.pos[0], c.pos[2]), (at[0], at[2]));
    assert_eq!(c.state, 1, "it is still alarmed and running");
}

#[test]
fn a_leap_with_the_ai_off_carries_it_forward() {
    let area = Area::flat(10);
    let mut herd = para(&area);
    let k = herd.chars[0].control_mut();
    k.ai = false;
    k.leap = Some((500, 1.0));
    let (x, a) = (herd.chars[0].pos[0], herd.chars[0].alpha);
    run(&mut herd, &area, hunter(), 1000);
    let c = &herd.chars[0];
    assert!((c.pos[0] - (x + a.cos() * 500.0)).abs() < 1.0);
    assert!(c.control.as_ref().is_some_and(|k| k.leap.is_none()));
}
