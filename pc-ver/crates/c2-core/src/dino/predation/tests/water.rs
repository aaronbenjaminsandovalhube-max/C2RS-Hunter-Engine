//! A carnivore that kills while swimming: no meal, at most one bite, at its
//! swimming height; the body sinks.

use alloc::{boxed::Box, vec, vec::Vec};

use c2_formats::predation::{Animal, Predation};

use super::{car, fights, herd_of, roster, run, species_from, ALLO, RAPTOR, REX, STEGO};
use crate::area::{cell_flags, Area};
use crate::dino::mee::{DeathType, KillType, MeeInfo};
use crate::dino::predation::run::Goal;
use crate::dino::predation::water::SINK_SPEED;
use crate::dino::{ai, hunt, Herd, Species};

/// One step of [`run`], ms.
const STEP: i32 = 20;
/// The stock layouts' clips.
const ALLO_SWIM: usize = 2;
const ALLO_EAT: usize = 6;
const REX_SWIM: usize = 3;
const REX_EAT: usize = 9;
const VELO_EAT: usize = 6;
/// A clip no stock AI picks.
const SPARE: usize = 10;

/// Water 1920 units deep over all of a flat area.
fn lake() -> Area {
    let mut a = Area::flat(10);
    a.map.flags.fill(cell_flags::WATER);
    a.map.water.fill(0);
    a.rsc.waters = vec![c2_formats::rsc::Water {
        texture_index: 0,
        level: 40,
        transp: 0.5,
        fog_rgb: 0,
    }];
    a
}

/// A species whose clips are named as given. A `leap` clip lifts the whole
/// model off the ground; the others only move its top.
fn with_clips(name: &str, ai_id: i32, price: i32, clips: &[(usize, &str, bool)]) -> Species {
    let mut car = car();
    for &(k, clip, leap) in clips {
        let a = &mut car.animations[k];
        a.name_raw = [0; 32];
        a.name_raw[..clip.len()].copy_from_slice(clip.as_bytes());
        // Two vertices, feet and head, in two frames.
        let up = if leap { 120 } else { 0 };
        a.data = vec![0, 0, 0, 0, 100, 0, 0, up, 0, 0, 100 + up + 20, 0];
    }
    species_from(name, ai_id, price, &car)
}

/// The stock roster with species `ctype` replaced.
fn roster_with(ctype: usize, sp: Species) -> Vec<Species> {
    let mut r = roster();
    r[ctype] = sp;
    r
}

/// `hunter` and its prey 100 apart in `area`, the kill about to happen.
fn about_to_kill(species: Vec<Species>, area: &Area, hunter: usize, prey: usize) -> Herd {
    let mut h = herd_of(species, &fights(), area, &[(hunter, 0.0), (prey, 100.0)]);
    // One step puts both at their swimming height.
    run(&mut h, area, STEP, |_| false);
    h.chars[0].predation.goal = Goal::Hunt(1);
    h
}

fn kill(h: &mut Herd, area: &Area) {
    run(h, area, 2_000, |h| h.chars[1].health == 0);
    assert_eq!(h.chars[1].health, 0, "no kill");
}

/// The hunter's phase after each of `ms` of steps, checking it stays at
/// `height` and has no meal.
fn watch(h: &mut Herd, area: &Area, ms: i32, height: f32) -> Vec<usize> {
    (0..ms / STEP)
        .map(|_| {
            run(h, area, STEP, |_| false);
            let c = &h.chars[0];
            assert_eq!(c.predation.eat_ms, 0, "a meal in the water");
            assert_eq!(c.predation.eat_phase, None);
            let y = area.land_up_h(c.pos[0], c.pos[2]) - height * c.scale;
            assert!((c.pos[1] - y).abs() < 1.0, "at {} not {y}", c.pos[1]);
            c.phase
        })
        .collect()
}

/// The stretches of `phases` showing `phase`, as their lengths in steps.
fn stretches(phases: &[usize], phase: usize) -> Vec<usize> {
    phases
        .split(|&p| p != phase)
        .map(<[usize]>::len)
        .filter(|&n| n > 0)
        .collect()
}

/// A bite of the test species lasts a second: once, then swimming.
fn assert_bites_once(phases: &[usize], bite: usize, swim: usize) {
    let played = stretches(phases, bite);
    assert_eq!(played.len(), 1, "bit {} times", played.len());
    let ms = played[0] as i32 * STEP;
    assert!((900..=1_100).contains(&ms), "bit for {ms} ms");
    assert_eq!(phases[phases.len() - 1], swim);
}

#[test]
fn a_swimming_kill_without_a_bite_clip_just_swims_on() {
    let area = lake();
    // The original's Allosaurus has no bite: its jump is a leap.
    let allo = with_clips("Allo", ai::ALLO, 20, &[(4, "Rap_jmp5", true)]);
    let mut h = about_to_kill(roster_with(ALLO, allo), &area, ALLO, RAPTOR);
    kill(&mut h, &area);
    assert_eq!(h.chars[0].predation.eat_ms, 0);
    let phases = watch(&mut h, &area, 15_000, 200.0);
    assert!(
        phases.iter().all(|&p| p == ALLO_SWIM),
        "{ALLO_EAT} is the meal"
    );
    assert!(
        h.chars[0].predation.rest > 0,
        "it still rests before hunting"
    );
}

#[test]
fn a_swimming_kill_bites_once() {
    let area = lake();
    let allo = with_clips("Allo", ai::ALLO, 20, &[(SPARE, "Allo_Bite", false)]);
    let mut h = about_to_kill(roster_with(ALLO, allo), &area, ALLO, RAPTOR);
    kill(&mut h, &area);
    assert_eq!(h.chars[0].phase, SPARE);
    assert_eq!(h.chars[0].predation.eat_ms, 0);
    let phases = watch(&mut h, &area, 8_000, 200.0);
    assert_bites_once(&phases, SPARE, ALLO_SWIM);
}

#[test]
fn a_leaping_attack_is_not_a_bite_in_water() {
    let area = lake();
    let allo = with_clips("Allo", ai::ALLO, 20, &[(SPARE, "Attack", true)]);
    let mut h = about_to_kill(roster_with(ALLO, allo), &area, ALLO, RAPTOR);
    kill(&mut h, &area);
    let phases = watch(&mut h, &area, 4_000, 200.0);
    assert!(!phases.contains(&SPARE));
}

#[test]
fn a_bite_is_taken_before_another_attack() {
    let area = lake();
    let clips = [
        (SPARE - 2, "HornAttack", false),
        (SPARE - 1, "Allo_Attack", false),
        (SPARE, "Allo_Bite", false),
    ];
    for (skip, want) in [(0, SPARE), (1, SPARE)] {
        let allo = with_clips("Allo", ai::ALLO, 20, &clips[skip..]);
        let mut h = about_to_kill(roster_with(ALLO, allo), &area, ALLO, RAPTOR);
        kill(&mut h, &area);
        assert_eq!(h.chars[0].phase, want);
    }
    for (n, want) in [(2, Some(SPARE - 1)), (1, None)] {
        let allo = with_clips("Allo", ai::ALLO, 20, &clips[..n]);
        let mut h = about_to_kill(roster_with(ALLO, allo), &area, ALLO, RAPTOR);
        kill(&mut h, &area);
        let phase = h.chars[0].phase;
        match want {
            Some(w) => assert_eq!(phase, w),
            None => assert_eq!(phase, ALLO_SWIM, "a horn attack is no bite"),
        }
    }
}

/// `AnimateTRex` plays its kill clip on water too.
#[test]
fn a_swimming_rex_grabs_once_with_its_kill_clip() {
    let area = lake();
    let rex = with_clips("Rex", ai::TREX, 30, &[(REX_EAT, "Tx_kill", false)]);
    let mut h = about_to_kill(roster_with(REX, rex), &area, REX, RAPTOR);
    kill(&mut h, &area);
    assert_eq!(h.chars[0].phase, REX_EAT);
    let phases = watch(&mut h, &area, 8_000, 540.0);
    assert_bites_once(&phases, REX_EAT, REX_SWIM);
}

/// A dialect carnivore (logical phases) whose clip 5 is model animation
/// `SPARE`, and whose ground-feeding kill type eats with phase 3.
fn dialect(ai_id: i32, clip: &str, price: i32) -> Species {
    let mut m = MeeInfo::new(ai_id);
    for model in [0, 1, 2, 3, 4, SPARE as i32] {
        m.add_anim(model);
    }
    (m.run, m.walk, m.swim, m.jump) = (0, 1, 2, 5);
    m.can_swim = true;
    m.water_level = 200;
    (m.run_speed, m.walk_speed, m.swim_speed) = (1.2, 0.4, 0.4);
    m.death_types = vec![DeathType {
        die: 4,
        sleep: 4,
        ..Default::default()
    }];
    m.kill_types = vec![KillType {
        hunter_anim: hunt::EAT,
        anim: 3,
        ..Default::default()
    }];
    let mut sp = with_clips("Dialect", ai_id, price, &[(SPARE, clip, false)]);
    sp.mee = Some(Box::new(m));
    sp
}

#[test]
fn a_swimming_dialect_carnivore_bites_once_and_never_feeds() {
    let area = lake();
    // (AI, its swim height below the surface.)
    for (ai_id, clip, depth) in [(ai::ALLO, "attack", 220.0), (ai::TREX, "Tx_kill", 180.0)] {
        let species = roster_with(ALLO, dialect(ai_id, clip, 20));
        let mut h = about_to_kill(species, &area, ALLO, RAPTOR);
        kill(&mut h, &area);
        assert_eq!(h.chars[0].phase, 5, "{clip}");
        let phases = watch(&mut h, &area, 8_000, depth);
        assert_bites_once(&phases, 5, 2);
        assert!(!phases.contains(&3), "{clip}: ate");
    }
    // A hunter-staged kill clip of another name is no bite.
    let species = roster_with(ALLO, dialect(ai::ALLO, "kill", 20));
    let mut h = about_to_kill(species, &area, ALLO, RAPTOR);
    kill(&mut h, &area);
    let phases = watch(&mut h, &area, 4_000, 220.0);
    assert!(phases.iter().all(|&p| p == 2));
}

#[test]
fn a_shot_ends_the_bite() {
    let area = lake();
    let allo = with_clips("Allo", ai::ALLO, 20, &[(SPARE, "Bite", false)]);
    let mut h = about_to_kill(roster_with(ALLO, allo), &area, ALLO, RAPTOR);
    kill(&mut h, &area);
    let c = &mut h.chars[0];
    (c.state, c.aware_hunter, c.afraid_time) = (2, true, 60_000);
    let phases = watch(&mut h, &area, 500, 200.0);
    assert!(!phases.contains(&SPARE));
}

/// The body's height after each step for `ms`.
fn heights(h: &mut Herd, area: &Area, ms: i32) -> Vec<f32> {
    (0..ms / STEP)
        .map(|_| {
            run(h, area, STEP, |_| false);
            h.chars[1].pos[1]
        })
        .collect()
}

#[test]
fn a_body_killed_by_a_swimmer_sinks_to_the_bottom() {
    let area = lake();
    for prey in [roster().swap_remove(RAPTOR), dialect(ai::VELO, "none", 10)] {
        let mut h = about_to_kill(roster_with(RAPTOR, prey), &area, ALLO, RAPTOR);
        kill(&mut h, &area);
        let start = h.chars[1].pos[1];
        let bed = area.land_height(h.chars[1].pos[0], h.chars[1].pos[2]);
        assert!(start > bed + 1_000.0, "it started at {start}");
        let ys = heights(&mut h, &area, 30_000);
        let mut last = start;
        for y in &ys {
            assert!(
                *y <= last + 0.01 && last - y < SINK_SPEED * STEP as f32 + 0.01,
                "{last} -> {y}"
            );
            last = *y;
        }
        let bed = area.land_height(h.chars[1].pos[0], h.chars[1].pos[2]);
        assert!((last - bed).abs() < 1.0, "rests at {last}, bed {bed}");
    }
}

/// Raptors scavenge.
fn scavengers() -> Predation {
    Predation {
        animals: vec![Animal {
            name: "Raptor".into(),
            scavenger: true,
            ..Animal::default()
        }],
        ..fights()
    }
}

#[test]
fn a_sunk_body_is_not_scavenged() {
    let area = lake();
    // An Allosaurus kills a stegosaur; a scavenger waits by.
    let mut h = herd_of(
        roster(),
        &scavengers(),
        &area,
        &[(ALLO, 0.0), (STEGO, 100.0), (RAPTOR, 400.0)],
    );
    h.chars[0].predation.goal = Goal::Hunt(1);
    kill(&mut h, &area);
    // The killer leaves, so nothing frightens the scavenger off.
    h.chars[0].health = 0;
    for _ in 0..200 {
        run(&mut h, &area, 100, |_| false);
        assert_ne!(h.chars[2].predation.goal, Goal::Scavenge(1));
    }
    assert!(!h.chars[1].predation.eaten);
}

#[test]
fn a_swimming_scavenger_never_stands_eating() {
    let area = lake();
    for (clip, bite) in [("Vel_eat", None), ("Vel_Bite", Some(SPARE))] {
        let raptor = with_clips("Raptor", ai::VELO, 10, &[(SPARE, clip, false)]);
        // A body the hunter left.
        let mut h = herd_of(
            roster_with(RAPTOR, raptor),
            &scavengers(),
            &area,
            &[(RAPTOR, 0.0), (STEGO, 100.0)],
        );
        run(&mut h, &area, STEP, |_| false);
        h.chars[1].health = 0;
        h.chars[0].predation.goal = Goal::Scavenge(1);
        run(&mut h, &area, STEP, |_| false);
        assert!(h.chars[1].predation.eaten);
        assert!(matches!(h.chars[0].predation.goal, Goal::Run(_)));
        assert_eq!(h.chars[0].predation.eat_ms, 0);
        let phases = watch(&mut h, &area, 4_000, 160.0);
        assert!(!phases.contains(&VELO_EAT));
        assert_eq!(phases.contains(&SPARE), bite.is_some(), "{clip}");
    }
}

/// On dry land the kill is eaten as before, and the body can be scavenged.
#[test]
fn a_kill_on_land_is_eaten_as_before() {
    let area = Area::flat(10);
    let allo = with_clips("Allo", ai::ALLO, 20, &[(SPARE, "Allo_Bite", false)]);
    let mut h = about_to_kill(roster_with(ALLO, allo), &area, ALLO, STEGO);
    kill(&mut h, &area);
    assert!(h.chars[0].predation.eat_ms > 0);
    assert_eq!(h.chars[0].phase, ALLO_EAT);
    assert_eq!(h.chars[1].pos[1], 640.0);
}
