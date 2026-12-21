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

#[test]
fn session_mode_enforces_rules_and_refuses_pause_teleport_survival_hardcore_and_hooks() {
    use super::support::blank_save;
    use crate::dino::Herd;
    use crate::game::{validate_session, Hook, Hooks, HuntOptions, SessionRefusal, SESSION_VIEW_R};
    use crate::player::Player;
    use crate::rng::MsRand;
    use alloc::boxed::Box;
    use c2_formats::hardcore::Hunt as HardcoreRules;

    // 1. Refusal table for mods, script mods, and balance files.
    let refusal_cases = [
        (false, false, false, Ok(())),
        (true, false, false, Err(SessionRefusal::Mods)),
        (false, true, false, Err(SessionRefusal::ScriptMods)),
        (false, false, true, Err(SessionRefusal::BalanceFiles)),
        (true, true, true, Err(SessionRefusal::Mods)),
    ];
    for (mods, scripts, balance, expected) in refusal_cases {
        assert_eq!(validate_session(mods, scripts, balance), expected);
    }

    // 2. Session options normalize range, teleport, sway, 3DS-friendly, day cycle, etc.
    let (area, base_hunt, car) = setup(true);
    let opts = HuntOptions {
        session: true,
        view_r: 42,
        render_r: 384,
        teleport: true,
        rifle_sway: false,
        notice_k: 0.5,
        dynamic_night: Some(true),
        stealth: true,
        dino_run_k: 0.5,
        afraid_every: 4,
        distant_every: 8,
        scuba: true,
        free_observer: true,
        ..Default::default()
    };
    let mut h = Hunt::new(
        &area,
        Player::new(&area, (512, 512)),
        Herd::default(),
        base_hunt.weapons,
        MsRand::new(1),
        opts,
        blank_save(),
    );
    assert!(h.opts.session);
    assert_eq!(h.opts.view_r, SESSION_VIEW_R);
    assert_eq!(h.opts.render_r, SESSION_VIEW_R);
    assert!(!h.opts.teleport);
    assert!(h.opts.rifle_sway);
    assert_eq!(h.opts.notice_k, 1.0);
    assert_eq!(h.opts.dynamic_night, None);
    assert!(!h.opts.stealth);
    assert_eq!(h.opts.dino_run_k, 1.0);
    assert_eq!(h.opts.afraid_every, 1);
    assert_eq!(h.opts.distant_every, 1);
    assert!(!h.opts.scuba);
    assert!(!h.opts.free_observer);
    assert!(h.player.session);

    // 3. No pausing the session tick.
    h.toggle_pause();
    assert!(!h.paused);
    h.paused = true;
    h.time_stopped = true;
    let mut ev = Vec::new();
    h.tick(
        &area,
        &[None, Some(&car)],
        &HuntInput::default(),
        10,
        &mut ev,
    );
    assert!(!h.paused);
    assert_eq!(h.real_time, 10);

    // 4. Teleport, survival, and hardcore are refused.
    assert!(!h.can_teleport());
    assert!(h
        .request_teleport(&area, 500.0 * 256.0, 500.0 * 256.0)
        .is_err());

    h.start_survival(
        &area,
        SurvivalOptions {
            roster: vec![(1, 0)],
            ..Default::default()
        },
    );
    assert!(h.survival.is_none());

    let hc = HardcoreRules {
        no_radar: true,
        ..Default::default()
    };
    h.start_hardcore(&area, &hc);
    assert!(h.hardcore.is_none());

    // 5. Script hooks are refused and cleared from the first live step.
    struct DummyHooks;
    impl Hooks for DummyHooks {
        fn wants(&self, _name: &str) -> bool {
            true
        }
        fn run(&mut self, _hunt: &mut Hunt, _area: &crate::area::Area, _hook: &mut Hook) -> bool {
            true
        }
    }
    h.hooks = Some(Box::new(DummyHooks));
    assert!(!h.hooked("player_damage"));
    h.tick(
        &area,
        &[None, Some(&car)],
        &HuntInput::default(),
        10,
        &mut ev,
    );
    assert!(h.hooks.is_none());
}

/// A respawned hunter cannot be struck for [`RESPAWN_SHIELD_MS`]; after it a
/// strike kills as ever.
#[test]
fn respawn_shield_blocks_strikes_for_ten_seconds() {
    use crate::game::{HuntInput, RESPAWN_SHIELD_MS};
    let (area, mut h, car) = setup(false);
    let cars = [None, Some(&car)];
    let mut out = Vec::new();
    assert_eq!(RESPAWN_SHIELD_MS, 10_000);
    h.grant_respawn_shield();
    assert!(h.shielded());
    h.strike_hunter(&area, 0, 0, false, &mut out);
    assert!(h.death.is_none(), "the shield stops the strike");
    for _ in 0..(RESPAWN_SHIELD_MS / 10 - 1) {
        h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    }
    assert!(h.shielded(), "still up just before 10 s");
    h.strike_hunter(&area, 0, 0, false, &mut out);
    assert!(h.death.is_none());
    h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    assert!(!h.shielded(), "down after 10 s");
    h.strike_hunter(&area, 0, 0, false, &mut out);
    assert!(h.death.is_some(), "the strike lands afterwards");
}

/// A session hunt waits for the host's respawn: a held death does not end
/// the hunt however long the death camera runs.
#[test]
fn held_death_does_not_restart_until_released() {
    let (area, mut h, _) = setup(false);
    let mut out = Vec::new();
    h.kill_hunter(&area, Some(0), 0, false, &mut out);
    h.respawn_hold = true;
    if let Some(d) = h.death.as_mut() {
        d.time = 20_000;
    }
    assert_eq!(h.outcome(), None);
    h.respawn_hold = false;
    assert_eq!(h.outcome(), Some(crate::game::Outcome::Died));
}

/// A session's respawn keeps the herd, the clock and the score: only the
/// hunter comes back, and its body leaves the creature list.
#[test]
fn revive_brings_the_hunter_back_into_the_same_hunt() {
    let (area, mut h, _) = setup(false);
    let mut out = Vec::new();
    h.kill_hunter(&area, Some(0), 0, false, &mut out);
    assert!(h.death_pending());
    let body = h.death.as_ref().map(|d| d.body).expect("body");
    let herd = h.herd.chars.len() - 1;
    let mut uids: Vec<u32> = h.herd.chars.iter().map(|c| c.uid()).collect();
    uids.remove(body);
    h.revive(Some(([1000.0, 5.0, 2000.0], 1.5)));
    assert!(h.death.is_none() && !h.death_pending());
    assert_eq!(h.health, MAX_HEALTH);
    assert_eq!(
        (h.player.x, h.player.z, h.player.alpha),
        (1000.0, 2000.0, 1.5)
    );
    assert_eq!(h.herd.chars.len(), herd);
    assert_eq!(h.herd.demo_index, None);
    let after: Vec<u32> = h.herd.chars.iter().map(|c| c.uid()).collect();
    assert_eq!(after, uids);
    assert_eq!(h.outcome(), None);
}
