use super::support::{setup, weapon_ticks};
use crate::game::{GameEvent, HuntInput};
use crate::trace::Hit;
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

#[test]
fn vital_hit_kills_and_noise_alarms() {
    let (area, mut h, car) = setup(true);
    let cars = [Some(&car), Some(&car)];
    let mut ev = Vec::new();
    weapon_ticks(
        &mut h,
        &area,
        &cars,
        HuntInput {
            toggle_weapon: true,
            ..Default::default()
        },
        1,
        &mut ev,
    );
    weapon_ticks(&mut h, &area, &cars, HuntInput::default(), 12, &mut ev);
    weapon_ticks(
        &mut h,
        &area,
        &cars,
        HuntInput {
            fire: true,
            ..Default::default()
        },
        1,
        &mut ev,
    );
    assert!(
        ev.iter().any(|e| matches!(
            e,
            GameEvent::Impact {
                hit: Hit::Character {
                    index: 0,
                    mortal: true
                },
                ..
            }
        )),
        "{ev:?}"
    );
    assert_eq!(h.herd.chars[0].health, 0);
    assert!(ev.contains(&GameEvent::Killed {
        index: 0,
        trophy: true
    }));
    assert_eq!(h.successes, 1);
    // The record's tallies: one round of weapon 0, and it hit.
    let shots: Vec<_> = h.tally.shots().collect();
    assert_eq!(shots, [(0, 1, 1)]);
    assert!(h.kills.iter().all(|k| !k.tranq));
    assert!(h
        .effects
        .bursts
        .iter()
        .any(|b| b.kind == crate::effects::Part::Blood && !b.parts.is_empty()));
}

#[test]
fn body_hit_wounds_and_alarms() {
    let (area, mut h, car) = setup(false);
    let cars = [Some(&car), Some(&car)];
    let mut ev = Vec::new();
    weapon_ticks(
        &mut h,
        &area,
        &cars,
        HuntInput {
            toggle_weapon: true,
            ..Default::default()
        },
        1,
        &mut ev,
    );
    weapon_ticks(&mut h, &area, &cars, HuntInput::default(), 12, &mut ev);
    weapon_ticks(
        &mut h,
        &area,
        &cars,
        HuntInput {
            fire: true,
            ..Default::default()
        },
        1,
        &mut ev,
    );
    let c = &h.herd.chars[0];
    assert_eq!(c.health, 1, "5 - power 4");
    assert_eq!(c.state, 2, "alarmed");
    assert!(c.afraid_time > 0 && c.blood_ttime > 0);
    assert!(h
        .effects
        .bursts
        .iter()
        .any(|b| b.kind == crate::effects::Part::Blood && !b.parts.is_empty()));
}

#[test]
fn a_hit_on_a_puppet_is_an_event_and_changes_nothing() {
    let (area, mut h, car) = setup(true);
    let cars = [Some(&car), Some(&car)];
    h.herd.set_puppet_uid(0, 7).unwrap();
    let health = h.herd.chars[0].health;
    let mut ev = Vec::new();
    let toggle = HuntInput {
        toggle_weapon: true,
        ..Default::default()
    };
    weapon_ticks(&mut h, &area, &cars, toggle, 1, &mut ev);
    weapon_ticks(&mut h, &area, &cars, HuntInput::default(), 12, &mut ev);
    let fire = HuntInput {
        fire: true,
        ..Default::default()
    };
    weapon_ticks(&mut h, &area, &cars, fire, 1, &mut ev);
    let hits: Vec<_> = ev
        .iter()
        .filter(|e| matches!(e, GameEvent::PuppetHit { .. }))
        .collect();
    assert_eq!(hits.len(), 1, "{ev:?}");
    assert!(matches!(
        hits[0],
        GameEvent::PuppetHit {
            uid,
            weapon: 0,
            mortal: true,
            dart: false,
            ..
        } if *uid == crate::dino::PUPPET_UID | 7
    ));
    // The target's health, score and record are another machine's.
    assert_eq!(h.herd.chars[0].health, health);
    assert!(!ev.iter().any(|e| matches!(e, GameEvent::Killed { .. })));
    assert_eq!(h.successes, 0);
    assert!(!h.herd.chars[0].damaged);
    // The impact itself still shows.
    assert!(ev.iter().any(|e| matches!(e, GameEvent::Impact { .. })));
}

#[test]
fn a_remote_body_hit_alarms_like_a_local_one() {
    let (area, mut h, _car) = setup(false);
    let mut ev = Vec::new();
    h.apply_remote_hit(&area, 0, 0, false, false, &mut ev);
    let c = &h.herd.chars[0];
    assert_eq!(c.health, 1, "5 - power 4");
    assert!(c.damaged && c.aware_hunter);
    assert_eq!(c.state, 2, "alarmed");
    assert!(c.afraid_time > 0 && c.blood_ttime > 0);
    assert_eq!(c.hit_weapon, Some(0));
}

#[test]
fn a_remote_kill_sets_the_same_state_as_a_local_one() {
    let (area, mut h, _car) = setup(true);
    h.herd.chars[0].ai = crate::dino::ai::TREX;
    h.herd.chars[0].state = 0;
    let mut ev = Vec::new();
    h.apply_remote_hit(&area, 0, 0, true, false, &mut ev);
    assert_eq!(h.herd.chars[0].health, 0);
    assert_eq!(h.herd.chars[0].state, 1, "a T-Rex's post-hit state");
    assert!(ev.contains(&GameEvent::Killed {
        index: 0,
        trophy: true
    }));
}

#[test]
fn a_remote_kill_credits_the_local_player_with_nothing() {
    let (area, mut h, _car) = setup(true);
    let mut ev = Vec::new();
    h.apply_remote_hit(&area, 0, 0, true, false, &mut ev);
    assert!(ev.contains(&GameEvent::Killed {
        index: 0,
        trophy: true
    }));
    assert_eq!(h.successes, 0);
    assert_eq!(h.room.score, 0);
    assert!(h.kills.is_empty());
    assert!(h.ship.tasks.is_empty());
    assert!(!ev.iter().any(|e| matches!(
        e,
        GameEvent::Scored { .. } | GameEvent::Trophy { .. } | GameEvent::Ship(_)
    )));
}

#[test]
fn a_remote_hit_on_a_puppet_changes_nothing() {
    let (area, mut h, _car) = setup(true);
    h.herd.set_puppet_uid(0, 7).unwrap();
    let health = h.herd.chars[0].health;
    let mut ev = Vec::new();
    h.apply_remote_hit(&area, 0, 0, true, false, &mut ev);
    assert_eq!(h.herd.chars[0].health, health);
    assert!(ev.is_empty());
}
