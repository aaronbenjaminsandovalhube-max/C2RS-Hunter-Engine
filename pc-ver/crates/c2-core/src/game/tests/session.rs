use super::support::setup;
use crate::game::{GameEvent, Hunt, HuntInput, SurvivalOptions, MAX_HEALTH, TELEPORT_COOLDOWN_MS};
#[cfg(not(feature = "std"))]
use alloc::{vec, vec::Vec};

#[test]
fn teleport_takes_five_seconds_then_cools_down_a_minute() {
    let (area, mut hunt, car) = setup(false);
    let cars = [None, Some(&car)];
    let mut out = Vec::new();
    let to = (600.0 * 256.0, 610.0 * 256.0);
    assert!(
        hunt.request_teleport(&area, to.0, to.1).is_err(),
        "off by default"
    );
    hunt.opts.teleport = true;
    hunt.request_teleport(&area, to.0, to.1).expect("starts");
    let run = |hunt: &mut Hunt, ms: i32, out: &mut Vec<GameEvent>| {
        for _ in 0..ms / 10 {
            hunt.tick(&area, &cars, &HuntInput::default(), 10, out);
        }
    };
    run(&mut hunt, 4_900, &mut out);
    assert!((hunt.player.x - to.0).abs() > 1000.0, "not yet");
    run(&mut hunt, 200, &mut out);
    assert!((hunt.player.x - to.0).abs() < 256.0 && (hunt.player.z - to.1).abs() < 256.0);
    assert!(hunt
        .request_teleport(&area, 500.0 * 256.0, 500.0 * 256.0)
        .is_err());
    run(&mut hunt, TELEPORT_COOLDOWN_MS, &mut out);
    assert!(hunt
        .request_teleport(&area, 500.0 * 256.0, 500.0 * 256.0)
        .is_ok());
    // Not in a survival.
    hunt.start_survival(
        &area,
        SurvivalOptions {
            roster: vec![(1, 0)],
            ..Default::default()
        },
    );
    hunt.cancel_teleport();
    assert!(!hunt.can_teleport());
}

#[test]
fn pause_freezes_and_health_recovers() {
    let (area, mut h, _car) = setup(true);
    let mut ev = Vec::new();
    h.health = MAX_HEALTH - 100;
    h.tick(&area, &[], &HuntInput::default(), 10, &mut ev);
    assert_eq!(h.health, MAX_HEALTH - 60);
    h.toggle_pause();
    let (t, pos) = (h.real_time, h.herd.chars[0].pos);
    h.tick(&area, &[], &HuntInput::default(), 10, &mut ev);
    assert_eq!((h.real_time, h.health), (t, MAX_HEALTH - 60));
    assert_eq!(h.herd.chars[0].pos, pos);
    h.press_escape();
    assert!(!h.paused && !h.exit_prompt);
}

/// An observer's hunt drops the saved camouflage, scent and tranquilizer
/// but keeps the radar; a normal hunt keeps them all.
#[test]
fn observer_hunt_masks_the_saved_accessories() {
    use crate::dino::Herd;
    use crate::game::HuntOptions;
    use crate::rng::MsRand;
    let (area, h, _) = setup(false);
    let saved = HuntOptions {
        camo: true,
        scent: true,
        tranq: true,
        half_tranq: true,
        radar: true,
        ..Default::default()
    };
    for observer in [false, true] {
        let opts = HuntOptions { observer, ..saved };
        let hunt = Hunt::new(
            &area,
            h.player.clone(),
            Herd::default(),
            h.weapons.clone(),
            MsRand::new(1),
            opts,
            super::support::blank_save(),
        );
        let o = hunt.opts;
        assert_eq!(
            (o.camo, o.scent, o.tranq, o.half_tranq),
            (!observer, !observer, !observer, !observer),
            "observer {observer}"
        );
        assert!(o.radar, "the radar stays (observer {observer})");
    }
}

/// `AddDeadBody` clears `ExitTime`: a hunter killed while waiting to be
/// evacuated dies as at any other time.
#[test]
fn death_cancels_the_evacuation() {
    let (area, mut h, car) = setup(false);
    let cars = [None, Some(&car)];
    let mut out = Vec::new();
    h.press_escape();
    h.confirm_exit();
    h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    h.kill_hunter(&area, Some(0), 0, false, &mut out);
    // Past the countdown: the hunt goes on with the death camera.
    for _ in 0..500 {
        h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    }
    assert_eq!(h.outcome(), None, "the countdown ended with the hunter");
    assert!(!h.show_exit(), "the prompt comes 6 s after the death");
    for _ in 0..800 {
        h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    }
    assert_eq!(h.outcome(), Some(crate::game::Outcome::Died));
}

/// `AddDeadBody` says "Transportation cancelled." only if the countdown was
/// running, once, and before the death itself is reported.
#[test]
fn death_during_the_countdown_says_the_transport_is_cancelled() {
    use crate::game::{GameEvent, TRANSPORT_CANCELLED};
    let cancelled = GameEvent::Message(TRANSPORT_CANCELLED.into());
    for waiting in [false, true] {
        let (area, mut h, car) = setup(false);
        let cars = [None, Some(&car)];
        let mut out = Vec::new();
        if waiting {
            h.press_escape();
            h.confirm_exit();
            h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
        }
        out.clear();
        h.kill_hunter(&area, Some(0), 0, false, &mut out);
        // A second blow to the body says nothing more.
        h.kill_hunter(&area, Some(0), 0, false, &mut out);
        let said: Vec<usize> = (0..out.len()).filter(|&i| out[i] == cancelled).collect();
        assert_eq!(said.len(), usize::from(waiting), "waiting {waiting}");
        let died = out
            .iter()
            .position(|e| matches!(e, GameEvent::HunterDied { .. }))
            .expect("the death");
        assert!(said.iter().all(|&i| i < died));
    }
}
