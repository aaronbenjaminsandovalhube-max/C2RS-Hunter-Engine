//! The touch layout's options through the real view: lefty mode, the fire
//! modes, tap to jump and the look's speed and inversion, on the made-up
//! kit over the user's own game. Needs `C2_ORIGINAL_DIR`, a GPU, symlinks.
#![cfg(unix)]

use super::kit_tests::{centre, tap, touch_frame};
use super::touch_hud_tests::Rig;
use super::view_tests::{step, wait};
use super::*;
use crate::input::Finger;
use crate::settings_touch::TouchPrefs;
use c2_pad::Action as A;

fn finger(at: (f32, f32), new: bool) -> Finger {
    Finger {
        id: 1,
        at,
        start: at,
        new,
    }
}

/// The frame a finger lifts at `at`.
fn lift(at: (f32, f32)) -> Input {
    let mut i = touch_frame();
    i.lifted.push(finger(at, false));
    i
}

/// A finger still down, at `at`.
fn held(at: (f32, f32)) -> Input {
    let mut i = touch_frame();
    i.fingers.push(finger(at, false));
    i
}

/// What the hunt would read after the touches of `input`.
fn read(v: &mut HuntView, mut input: Input) -> Input {
    v.before_update(&mut input);
    input
}

fn arm(v: &mut HuntView, gpu: &Gpu) {
    v.pending.toggle_weapon = true;
    wait(v, gpu, 2.0);
    step(v, gpu, 0.0, touch_frame());
    assert!(v.hunt.weapons.pose().is_some(), "armed");
}

fn with(touch: TouchPrefs) -> impl FnOnce(&mut crate::settings::PcSettings) {
    move |p| p.touch = touch
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_fire_modes_reach_the_same_action() {
    let Some(rig) = Rig::new("fire_modes") else {
        return;
    };
    let g = Geom::new(super::view_tests::SIZE, false);
    let fire_box = centre(g.lower_box(g.compass_edge()));
    let attached = g.attached_fire();
    let lower = (g.sw / 2.0 + 200.0, g.sh * 0.8);
    let upper = (g.sw / 2.0 + 200.0, g.sh * 0.3);
    let fire_of = |i: &Input| i.pad.held(A::Fire);
    let new = |fire| TouchPrefs {
        fire,
        ..TouchPrefs::default()
    };

    // Left: the button fires while held, nothing at the weapon.
    let mut v = rig.view(with(new(FIRE_LEFT)));
    arm(&mut v, &rig.gpu);
    assert!(fire_of(&read(&mut v, tap(fire_box))), "left button fires");
    let mut v = rig.view(with(new(FIRE_LEFT)));
    arm(&mut v, &rig.gpu);
    assert!(!fire_of(&read(&mut v, tap((attached.0, attached.1)))));
    assert!(v.touch.look.is_some(), "the middle looks");

    // Attached: the button at the weapon fires while held, and the left
    // one is the binoculars.
    let mut v = rig.view(with(new(FIRE_ATTACHED)));
    arm(&mut v, &rig.gpu);
    assert!(fire_of(&read(&mut v, tap((attached.0, attached.1)))));
    let i = read(&mut v, lift((attached.0, attached.1)));
    assert!(!fire_of(&i), "let go: no fire");
    let mut v = rig.view(with(new(FIRE_ATTACHED)));
    arm(&mut v, &rig.gpu);
    assert!(!fire_of(&read(&mut v, tap(fire_box))), "left is binoculars");

    // Quick tap: a tap low on the screen fires; a drag does not; high up
    // nothing (no tap to jump).
    let mut v = rig.view(with(new(FIRE_TAP)));
    arm(&mut v, &rig.gpu);
    read(&mut v, tap(lower));
    assert!(fire_of(&read(&mut v, lift(lower))), "a quick tap fires");
    let mut v = rig.view(with(new(FIRE_TAP)));
    arm(&mut v, &rig.gpu);
    read(&mut v, tap(upper));
    assert!(!fire_of(&read(&mut v, lift(upper))), "high up: no shot");
    let mut v = rig.view(with(new(FIRE_TAP)));
    arm(&mut v, &rig.gpu);
    read(&mut v, tap(lower));
    let far = (lower.0 + 200.0, lower.1);
    assert!(!fire_of(&read(&mut v, lift(far))), "a drag is a look");
    // Unarmed, a tap fires nothing.
    let mut v = rig.view(with(new(FIRE_TAP)));
    read(&mut v, tap(lower));
    assert!(!fire_of(&read(&mut v, lift(lower))));
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn a_quick_tap_jumps_only_when_asked() {
    let Some(rig) = Rig::new("tap_jump") else {
        return;
    };
    let at = (900.0, 300.0);
    for (on, jumps) in [(0, false), (1, true)] {
        let mut v = rig.view(with(TouchPrefs {
            tap_jump: on,
            ..TouchPrefs::default()
        }));
        read(&mut v, tap(at));
        let i = read(&mut v, lift(at));
        assert_eq!(i.pad.held(A::Jump), jumps, "tap_jump {on}");
    }
    // A drag is a look, not a jump.
    let mut v = rig.view(with(TouchPrefs {
        tap_jump: 1,
        ..TouchPrefs::default()
    }));
    read(&mut v, tap(at));
    assert!(!read(&mut v, lift((at.0 + 150.0, at.1))).pad.held(A::Jump));
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn lefty_mirrors_the_hit_areas_and_the_layout() {
    let Some(rig) = Rig::new("lefty") else {
        return;
    };
    let n = Geom::new(super::view_tests::SIZE, false);
    let l = Geom::new(super::view_tests::SIZE, true);
    let on = TouchPrefs {
        lefty: 1,
        ..TouchPrefs::default()
    };
    // The call, now at the left edge; its old place looks.
    let mut v = rig.view(with(on));
    read(&mut v, tap((l.call().0, l.call().1)));
    assert!(matches!(v.touch.hold, Some((_, Pick::Call, _))));
    let mut v = rig.view(with(on));
    read(&mut v, tap((n.call().0, n.call().1)));
    assert!(
        v.hunt.map_mode || v.touch.hold.is_none(),
        "the compass side now"
    );
    // The compass at the right edge opens the map.
    let mut v = rig.view(with(on));
    let c = centre(l.upper_box(l.compass_edge()));
    step(&mut v, &rig.gpu, 0.1, tap(c));
    step(&mut v, &rig.gpu, 0.1, touch_frame());
    assert!(v.hunt.map_mode);
    // The stick on the right: a touch there is the stick.
    let mut v = rig.view(with(on));
    let s = l.stick();
    read(&mut v, tap((s.0, s.1)));
    assert!(v.touch.look.is_none(), "the stick took it");
    let mut v = rig.view(|_| {});
    let s = l.stick();
    read(&mut v, tap((s.0, s.1)));
    assert!(v.touch.look.is_some(), "the normal layout looks there");
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_touch_look_follows_its_speed_and_inversion_and_not_the_mouse() {
    let Some(rig) = Rig::new("look") else {
        return;
    };
    let (a, b) = ((900.0, 300.0), (940.0, 330.0));
    let delta = |t: TouchPrefs| {
        let mut v = rig.view(with(t));
        read(&mut v, tap(a));
        read(&mut v, held(b)).mouse_delta
    };
    let k = 1920.0 / super::view_tests::SIZE.0 as f32;
    let base = delta(TouchPrefs::default());
    assert!((base.0 - 40.0 * k).abs() < 1e-3 && (base.1 - 30.0 * k).abs() < 1e-3);
    let fast = delta(TouchPrefs {
        look_speed: 255,
        ..TouchPrefs::default()
    });
    assert!(fast.0 > base.0 * 1.9 && fast.1 > base.1 * 1.9);
    let slow = delta(TouchPrefs {
        look_speed: 0,
        ..TouchPrefs::default()
    });
    assert!((slow.0 - base.0 / 2.0).abs() < 1e-3);
    let y = delta(TouchPrefs {
        look_invert: 1,
        ..TouchPrefs::default()
    });
    assert_eq!((y.0, y.1), (base.0, -base.1));
    let x = delta(TouchPrefs {
        look_invert: 2,
        ..TouchPrefs::default()
    });
    assert_eq!((x.0, x.1), (-base.0, base.1));
    // A mouse drag (no touch) ignores all of it.
    let mut v = rig.view(with(TouchPrefs {
        look_speed: 255,
        look_invert: 3,
        ..TouchPrefs::default()
    }));
    let mut m = Input::default();
    m.mouse_delta = (10.0, 5.0);
    assert_eq!(read(&mut v, m).mouse_delta, (10.0, 5.0));
}

/// The stick's push `up` of its travel (forward), held for a second;
/// the hunter's forward speed after it.
fn speed_with(rig: &Rig, up: f32) -> f32 {
    let mut v = rig.view(|_| {});
    let g = v.touch_geom();
    let (x, y, _) = g.stick();
    let at = (x, y - g.stick_travel() * up);
    step(&mut v, &rig.gpu, 0.1, tap(at));
    for _ in 0..10 {
        step(&mut v, &rig.gpu, 0.1, held(at));
    }
    v.hunt.player.vspeed
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_touch_stick_walks_in_proportion_and_runs_at_full_push() {
    let Some(rig) = Rig::new("analogue_stick") else {
        return;
    };
    let (still, soft, half, full, run) = (
        speed_with(&rig, 0.0),
        speed_with(&rig, 0.3),
        speed_with(&rig, 0.55),
        speed_with(&rig, 0.9),
        speed_with(&rig, 1.0),
    );
    assert_eq!(still, 0.0);
    assert!(
        soft > 0.02 && soft < half && half < full,
        "{soft} {half} {full}"
    );
    assert!((full - 0.3).abs() < 0.02, "full walking speed: {full}");
    assert!(run > 0.6, "the run: {run}");
    // Keys are as they were: full walking speed with no stick.
    let mut v = rig.view(|_| {});
    for _ in 0..10 {
        step(&mut v, &rig.gpu, 0.1, super::view_tests::key(KeyCode::KeyW));
    }
    assert!(
        (v.hunt.player.vspeed - 0.3).abs() < 0.01,
        "{}",
        v.hunt.player.vspeed
    );
}
