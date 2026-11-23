//! The hunter relationship (phase 5): synthetic species, timers and
//! attraction run directly (no AI steps, so nobody moves).

use alloc::{boxed::Box, format, vec, vec::Vec};

use c2_formats::behavior::Behavior;

use super::*;
use crate::dino::ai;
use crate::dino::predation::tests::species;
use crate::rng::MsRand;

const PARA: usize = 0;
const STEGO: usize = 1;
const RAPTOR: usize = 2;

fn roster() -> Vec<Species> {
    vec![
        species("Para", ai::PARA, 6),
        species("Stego", ai::STEGO, 5),
        species("Raptor", ai::VELO, 10),
    ]
}

const MID: f32 = 512.0 * CELL;

fn rules(text: &str) -> (Vec<Species>, Option<Box<behave::Rules>>) {
    let species = roster();
    let f = Behavior::parse(text.as_bytes());
    let b = behave::Rules::from_file(&f, &species);
    (species, b)
}

fn trust(text: &str) -> Option<Box<Trust>> {
    let (species, b) = rules(text);
    Trust::new(b.as_deref()?, &species, None)
}

/// Calm animals of `at` (type, x and z offsets from the middle, cells).
fn chars(at: &[(usize, f32, f32)]) -> Vec<Character> {
    let species = roster();
    at.iter()
        .map(|&(ctype, dx, dz)| {
            let (x, z) = (MID + dx * CELL, MID + dz * CELL);
            let mut c = Character {
                ctype,
                pos: [x, 0.0, z],
                tgx: x,
                tgz: z,
                ..Default::default()
            };
            c.reset(&species[ctype], &mut MsRand::new(1), 128);
            (c.state, c.afraid_time) = (0, 0);
            c
        })
        .collect()
}

/// The hunter at the middle, crouched (`crouched`) or standing.
fn hunter(crouched: bool) -> HunterView {
    HunterView {
        x: MID,
        z: MID,
        y: 220.0,
        head_y: if crouched { 120.0 } else { 220.0 },
        alive: true,
        ..Default::default()
    }
}

/// Thinks for `ms`.
fn run(t: &mut Trust, cs: &mut [Character], hv: HunterView, ms: i32) {
    for _ in 0..ms / THINK_MS {
        t.think(cs, hv, None, THINK_MS);
    }
}

const PARA_10S: &str = "behavior 1\nanimal Para\nhunter_eligible 1\nhunter_time 10\n";

#[test]
fn only_species_that_accept_the_hunter_take_part() {
    assert!(trust("behavior 1\nanimal Para\narchetype grazer\n").is_none());
    assert!(
        trust("animal Para\nhunter_eligible 1\n").is_none(),
        "part off"
    );
    assert!(
        trust("behavior 1\nanimal Raptor\nhunter_eligible 1\n").is_none(),
        "a carnivore needs the opt-in"
    );
    assert!(
        trust("behavior 1\nanimal Raptor\nhunter_eligible 1\nhunter_predator_ok 1\n").is_some()
    );
    let t = trust("behavior 1\nanimal Stego\nhunter_start friendly\n").unwrap_or_default();
    let cs = chars(&[(STEGO, 10.0, 0.0), (PARA, 10.0, 0.0)]);
    assert_eq!(t.bond(0, &cs[0]).level, Level::Friendly, "its start level");
    assert_eq!(t.bond(1, &cs[1]).level, Level::Wary, "no entry");
}

#[test]
fn quiet_company_makes_it_trusted_at_half_and_friendly_at_the_end() {
    let mut t = trust(PARA_10S).unwrap_or_default();
    let mut cs = chars(&[(PARA, 12.0, 0.0)]);
    run(&mut t, &mut cs, hunter(true), 4_800);
    assert_eq!(t.bond(0, &cs[0]).level, Level::Wary);
    run(&mut t, &mut cs, hunter(true), 300);
    assert_eq!(t.bond(0, &cs[0]).level, Level::Trusted, "at half the time");
    run(&mut t, &mut cs, hunter(true), 5_100);
    let b = t.bond(0, &cs[0]);
    assert_eq!(
        (b.level, b.ms),
        (Level::Friendly, 10_000),
        "capped at the time"
    );
}

#[test]
fn every_condition_is_needed() {
    let progress = |hv: HunterView, dx: f32, setup: &dyn Fn(&mut Trust, &mut Character)| {
        let mut t = trust(PARA_10S).unwrap_or_default();
        let mut cs = chars(&[(PARA, dx, 0.0)]);
        setup(&mut t, &mut cs[0]);
        run(&mut t, &mut cs, hv, 3_000);
        t.bond(0, &cs[0]).ms
    };
    let none = |_: &mut Trust, _: &mut Character| {};
    assert_eq!(progress(hunter(true), 12.0, &none), 3_000, "all conditions");
    assert_eq!(progress(hunter(false), 12.0, &none), 0, "standing");
    assert_eq!(progress(hunter(true), 30.0, &none), 0, "too far");
    assert_eq!(progress(hunter(true), 4.0, &none), 0, "too close");
    let running = |t: &mut Trust, _: &mut Character| t.running = true;
    assert_eq!(progress(hunter(true), 12.0, &running), 0, "running");
    let alarmed = |_: &mut Trust, c: &mut Character| {
        c.state = 2;
        c.afraid_time = 10_000;
    };
    assert_eq!(
        progress(hunter(true), 12.0, &alarmed),
        0,
        "the animal alarmed"
    );
    let dead = HunterView {
        alive: false,
        ..hunter(true)
    };
    assert_eq!(progress(dead, 12.0, &none), 0, "the hunter dead");
    let mut t = trust("behavior 1\nanimal Para\nhunter_start trusted\nhunter_time 10\n")
        .unwrap_or_default();
    let mut cs = chars(&[(PARA, 12.0, 0.0)]);
    run(&mut t, &mut cs, hunter(true), 3_000);
    assert_eq!(t.bond(0, &cs[0]).ms, 0, "not eligible: no timer");
}

/// The bond after reaching trusted (6 s of 10), then one threat action.
fn after_threat(reset: &str, act: &dyn Fn(&mut Trust, &mut Vec<Character>)) -> Bond {
    let mut t = trust(&format!("{PARA_10S}hunter_reset {reset}\n")).unwrap_or_default();
    let mut cs = chars(&[(PARA, 12.0, 0.0)]);
    run(&mut t, &mut cs, hunter(true), 6_000);
    assert_eq!(t.bond(0, &cs[0]).level, Level::Trusted);
    act(&mut t, &mut cs);
    t.bond(0, &cs[0])
}

#[test]
fn each_threat_action_applies_the_reset() {
    let shot = |t: &mut Trust, cs: &mut Vec<Character>| {
        t.threat(0, &cs[0]);
        run(t, cs, hunter(false), THINK_MS);
    };
    let call = |t: &mut Trust, cs: &mut Vec<Character>| {
        t.note_call();
        run(t, cs, hunter(false), THINK_MS);
    };
    let stand_close = |t: &mut Trust, cs: &mut Vec<Character>| {
        cs[0].pos[0] = MID + 4.0 * CELL;
        run(t, cs, hunter(false), THINK_MS);
    };
    let run_close = |t: &mut Trust, cs: &mut Vec<Character>| {
        cs[0].pos[0] = MID + 4.0 * CELL;
        t.running = true;
        run(t, cs, hunter(true), THINK_MS);
    };
    for (what, act) in [
        ("a shot", &shot as &dyn Fn(&mut Trust, &mut Vec<Character>)),
        ("a call", &call),
        ("standing up close", &stand_close),
        ("running close", &run_close),
    ] {
        let b = after_threat("reset", act);
        assert_eq!((b.level, b.ms), (Level::Wary, 0), "reset: {what}");
        let b = after_threat("pause", act);
        assert_eq!((b.level, b.ms), (Level::Trusted, 6_000), "pause: {what}");
        let b = after_threat("decay", act);
        assert_eq!(
            (b.level, b.ms),
            (Level::Wary, 3_500),
            "decay: a quarter of the time lost, {what}"
        );
    }
    // Standing up farther away is no threat.
    let b = after_threat("reset", &|t, cs| run(t, cs, hunter(false), THINK_MS));
    assert_eq!((b.level, b.ms), (Level::Trusted, 6_000));
}

#[test]
fn aggression_always_resets_and_makes_the_herd_hostile() {
    let text = "behavior 1\nanimal Para\narchetype herd_grazer\nhunter_start friendly\n\
                hunter_eligible 1\nhunter_reset pause\n";
    let (species, b) = rules(text);
    let b = b.unwrap_or_default();
    let mut herding = Herding::new(&b, &species, None).unwrap_or_default();
    let mut t = Trust::new(&b, &species, None).unwrap_or_default();
    let mut cs = chars(&[(PARA, 12.0, 0.0), (PARA, 14.0, 2.0), (PARA, -200.0, 0.0)]);
    herding.think(&mut cs, None, hunter(true), None, false, THINK_MS);
    assert_eq!(herding.member(1).herd, Some(0), "one herd of the first two");
    t.aggression(1, &cs, Some(&herding));
    for (i, c) in cs.iter().enumerate().take(2) {
        let b = t.bond(i, c);
        assert!(b.hostile && b.level == Level::Wary, "{i}: {b:?}");
        assert!(!t.calm_toward(i, c, 120.0));
    }
    let far = t.bond(2, &cs[2]);
    assert!(
        !far.hostile && far.level == Level::Friendly,
        "not in the herd"
    );
    run(&mut t, &mut cs, hunter(true), 20_000);
    assert_eq!(
        t.bond(0, &cs[0]).ms,
        0,
        "a hostile animal never gains trust"
    );
}

#[test]
fn what_each_level_lets_pass() {
    let t = trust(
        "behavior 1\nanimal Para\nhunter_start trusted\nanimal Stego\nhunter_start friendly\n",
    )
    .unwrap_or_default();
    let cs = chars(&[(PARA, 12.0, 0.0), (STEGO, 12.0, 0.0), (RAPTOR, 12.0, 0.0)]);
    let (crouched, standing) = (120.0, 220.0);
    assert!(t.calm_toward(0, &cs[0], crouched));
    assert!(
        !t.calm_toward(0, &cs[0], standing),
        "trusted: standing alarms"
    );
    assert!(
        t.calm_toward(1, &cs[1], standing),
        "friendly: standing is fine"
    );
    assert!(!t.calm_toward(2, &cs[2], crouched), "wary");
    let mut running = t.clone();
    running.running = true;
    assert!(!running.calm_toward(1, &cs[1], standing), "running alarms");
}

#[test]
fn trusted_animals_keep_with_a_hunter_who_follows_and_leave_one_who_does_not() {
    let mut t = trust(
        "behavior 1\nanimal Para\nhunter_start trusted\nanimal Stego\nhunter_start friendly\n",
    )
    .unwrap_or_default();
    let mut cs = chars(&[(PARA, 28.0, 0.0), (STEGO, 0.0, 28.0)]);
    for c in &mut cs {
        c.tgx = MID + 60.0 * CELL;
    }
    run(&mut t, &mut cs, hunter(false), THINK_MS);
    let band = |c: &Character| flat_dist(c.tgx, c.tgz, hunter(false));
    let p = band(&cs[0]);
    assert!(
        (TRUSTED_BAND.0..=TRUSTED_BAND.1).contains(&p),
        "{}",
        p / CELL
    );
    let s = band(&cs[1]);
    assert!(
        (FRIENDLY_BAND.0..=FRIENDLY_BAND.1).contains(&s),
        "{}",
        s / CELL
    );
    // The hunter beyond ATTRACT (he did not keep with them): no pull.
    let mut cs = chars(&[(PARA, 40.0, 0.0)]);
    let before = (cs[0].tgx, cs[0].tgz);
    run(&mut t, &mut cs, hunter(false), THINK_MS);
    assert_eq!((cs[0].tgx, cs[0].tgz), before);
    // An alarmed animal flees as usual: no pull.
    let mut cs = chars(&[(PARA, 28.0, 0.0)]);
    cs[0].state = 2;
    let before = (cs[0].tgx, cs[0].tgz);
    run(&mut t, &mut cs, hunter(false), THINK_MS);
    assert_eq!((cs[0].tgx, cs[0].tgz), before);
}

#[test]
fn a_herd_comes_along_through_its_leader() {
    let text = "behavior 1\nanimal Para\narchetype herd_grazer\nhunter_start trusted\n";
    let (species, b) = rules(text);
    let b = b.unwrap_or_default();
    let mut herding = Herding::new(&b, &species, None).unwrap_or_default();
    let mut t = Trust::new(&b, &species, None).unwrap_or_default();
    let mut cs = chars(&[(PARA, 26.0, 0.0), (PARA, 28.0, 3.0)]);
    for c in &mut cs {
        c.tgx = MID + 60.0 * CELL;
    }
    herding.think(&mut cs, None, hunter(false), None, false, THINK_MS);
    let follower = (cs[1].tgx, cs[1].tgz);
    t.think(&mut cs, hunter(false), Some(&herding), THINK_MS);
    let lead = flat_dist(cs[0].tgx, cs[0].tgz, hunter(false));
    assert!(
        (TRUSTED_BAND.0..=TRUSTED_BAND.1).contains(&lead),
        "the leader is drawn"
    );
    assert_eq!(
        (cs[1].tgx, cs[1].tgz),
        follower,
        "the follower keeps to its herd"
    );
}

#[test]
fn the_same_hunt_gives_the_same_bonds() {
    let go = || {
        let mut t = trust(PARA_10S).unwrap_or_default();
        let mut cs = chars(&[(PARA, 12.0, 0.0), (PARA, 18.0, 5.0), (PARA, 3.0, 0.0)]);
        run(&mut t, &mut cs, hunter(true), 7_000);
        t.note_call();
        run(&mut t, &mut cs, hunter(true), 9_000);
        (
            t.bonds.clone(),
            cs.iter().map(|c| (c.tgx, c.tgz)).collect::<Vec<_>>(),
        )
    };
    assert_eq!(go(), go());
}
