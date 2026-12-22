use super::support::{info, setup};
use crate::dino::{ai, DinoInfo, Species};
use crate::game::{death_cam_view, DeathCam};
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, vec::Vec};

#[test]
fn death_camera_faces_the_body_while_the_orbit_catches_up() {
    let (area, mut hunt, _) = setup(false);
    let mut out = Vec::new();
    let killer = hunt.herd.chars[0].ctype;
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    assert_eq!(hunt.tally.killed_by, Some(killer), "the record's killer");
    let mut d = hunt.death.expect("death camera");
    let body = hunt.herd.chars[d.body].pos;
    d.pos = [body[0] - 1200.0, body[1], body[2] + 600.0];
    d.alpha = 2.5;
    d.base = 2400.0;
    hunt.death_cam(&area, d, 16);
    let d = hunt.death.expect("death camera");
    assert!(d.pos[1] >= body[1] + d.lift);
    let (pos, yaw, _) = hunt.camera();
    let (dx, dz) = (body[0] - pos[0], body[2] - pos[2]);
    let distance = dx.hypot(dz);
    assert!((yaw.sin() - dx / distance).abs() < 1e-5);
    assert!((-yaw.cos() - dz / distance).abs() < 1e-5);
    for _ in 0..200 {
        let d = hunt.death.expect("death camera");
        hunt.death_cam(&area, d, 16);
    }
    let d = hunt.death.expect("death camera");
    let radius = (body[0] - d.pos[0]).hypot(body[2] - d.pos[2]);
    assert!(
        (radius - d.base).abs() < 1.0,
        "orbit radius {radius}, expected {}",
        d.base
    );
}

#[test]
fn scripted_death_camera_scales_with_a_large_killer() {
    let (_, mut hunt, _) = setup(false);
    let mut m = crate::dino::mee::MeeInfo::new(ai::TREX);
    m.cam_base = Some(1424.0);
    m.cam_y = Some(768.0);
    hunt.herd.species[1].mee = Some(Box::new(m));
    hunt.herd.chars[0].scale = 1.5;
    assert_eq!(
        death_cam_view(
            Some((&hunt.herd.chars[0], &hunt.herd.species[1])),
            false,
            false
        ),
        (2136.0, 1152.0)
    );
}

#[test]
fn carried_hunter_switches_clip_when_killer_walks_away() {
    let (area, mut hunt, _) = setup(false);
    let res = c2_formats::res_txt::ResTxt::parse("characters {\n{\n ai = 18\n walkAnim = 0\n killtype {\n hunterSync = TRUE\n carryCorpse = TRUE\n eatAnim = 1\n hunterAnim = 0\n hunterCarryAnim = 2\n }\n}\n}\n").expect("script");
    let m = crate::mee::info(&res.sections[0].blocks[0], ai::TREX);
    let eating = m.kill_types[0].anim;
    let walking = m.walk;
    hunt.herd.species[1].mee = Some(Box::new(m));
    hunt.herd.chars[0].phase = eating;
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    let body = hunt.death.expect("death camera").body;
    assert_eq!(hunt.herd.chars[body].phase, 0);
    hunt.herd.chars[0].phase = walking;
    hunt.herd.chars[0].ftime = 321;
    hunt.herd.chars[0].pos[0] += 600.0;
    hunt.sync_killed_body(&area);
    assert_eq!(hunt.herd.chars[body].phase, 2);
    assert_eq!(hunt.herd.chars[body].ftime, 321);
    assert_eq!(hunt.herd.chars[body].pos, hunt.herd.chars[0].pos);
}

#[test]
fn synchronized_kill_keeps_the_body_on_the_killers_animation() {
    let (area, mut hunt, _) = setup(false);
    let res = c2_formats::res_txt::ResTxt::parse("characters {\n{\n ai = 18\n killtype {\n hunterSync = TRUE\n eatAnim = 0\n hunterAnim = 0\n }\n}\n}\n").expect("script");
    let m = crate::mee::info(&res.sections[0].blocks[0], ai::CHASM);
    assert!(m.kill_types[0].hunter_sync);
    hunt.herd.species[1].mee = Some(Box::new(m));
    let killer = &mut hunt.herd.chars[0];
    (
        killer.phase,
        killer.alpha,
        killer.beta,
        killer.gamma,
        killer.scale,
        killer.ftime,
    ) = (0, 1.2, 0.1, -0.2, 1.7, 123);
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    let body = hunt.death.as_ref().map(|d| d.body).expect("body");
    for time in [123, 456] {
        hunt.herd.chars[0].ftime = time;
        hunt.sync_killed_body(&area);
        let (b, k) = (&hunt.herd.chars[body], &hunt.herd.chars[0]);
        assert_eq!(
            (b.pos, b.alpha, b.beta, b.gamma, b.scale, b.ftime),
            (k.pos, k.alpha, k.beta, k.gamma, k.scale, k.ftime)
        );
    }
    hunt.remove_character(0);
    assert_eq!(hunt.death.as_ref().and_then(|d| d.killer), None);
    assert_eq!(hunt.death.as_ref().map(|d| d.body), Some(body - 1));
}

#[test]
fn a_killer_naming_its_hunter_lays_that_body() {
    let (area, mut hunt, car) = setup(false);
    let own = DinoInfo {
        file: "MODS/game/HUNTER.CAR".into(),
        ..info(0)
    };
    hunt.herd.species.push(Species::new(own, &car));
    let mut m = crate::dino::mee::MeeInfo::new(ai::STEGO);
    m.hunter_file = Some("mods/game/hunter.car".into());
    hunt.herd.species[1].mee = Some(Box::new(m));
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    let body = hunt.death.as_ref().map(|d| d.body).expect("dead");
    assert_eq!(hunt.herd.chars[body].ctype, 2, "its own hunter");
    // Without the name, the first hunter.
    let (area, mut hunt, _) = setup(false);
    hunt.kill_hunter(&area, Some(0), 99, false, &mut out);
    let body = hunt.death.as_ref().map(|d| d.body).expect("dead");
    assert_eq!(hunt.herd.chars[body].ctype, 0);
    assert_eq!(
        hunt.herd.chars[body].phase, 0,
        "past its animations: the first"
    );
}

#[test]
fn no_death_camera_prompts_at_once() {
    let (_, mut hunt, _) = setup(false);
    hunt.death = Some(DeathCam {
        body: 0,
        killer: None,
        time: 1,
        pos: [0.0; 3],
        alpha: 0.0,
        beta: 0.0,
        base: 824.0,
        lift: 256.0,
        kind: 0,
    });
    assert!(!hunt.show_exit());
    hunt.opts.death_anim = false;
    assert!(hunt.show_exit());
}

/// `Hunt2.cpp`: a poisonous fog zone caps health at 100000 and drains 64
/// per ms (net 60 with the 4 per ms recovery), then kills; a harmless zone,
/// or a poisonous one whose top is below the eye, does nothing.
#[test]
fn poisonous_fog_drains_health_and_kills() {
    use crate::game::{HuntInput, MAX_HEALTH};
    use c2_formats::rsc::Fog;
    let fog = |y_begin: f32, mortal: i32| Fog {
        rgb: 0,
        y_begin,
        mortal,
        transp: 512.0,
        f_limit: 200.0,
    };
    let run = |zone: u8, top: f32, f_limit: f32, ticks: usize| {
        let (mut area, mut hunt, _) = setup(false);
        let mut f0 = fog(255.0, 0);
        f0.f_limit = f_limit;
        let mut f1 = fog(top, 1);
        f1.f_limit = f_limit;
        area.rsc.fogs = [f0, f1].into();
        area.map.fogs.fill(zone);
        let mut out = Vec::new();
        for _ in 0..ticks {
            hunt.tick(&area, &[], &HuntInput::default(), 10, &mut out);
        }
        (hunt.health, hunt.death.is_some())
    };
    // 100000 - 640, then -600 per tick: dead on tick 167.
    assert_eq!(run(2, 255.0, 200.0, 166), (360, false));
    let (health, dead) = run(2, 255.0, 200.0, 167);
    assert!(health <= 0 && dead);
    let (health_zero_limit, dead_zero_limit) = run(2, 255.0, 0.0, 167);
    assert!(
        health_zero_limit <= 0 && dead_zero_limit,
        "zero visual limit still poisons"
    );
    assert_eq!(
        run(1, 255.0, 200.0, 200),
        (MAX_HEALTH, false),
        "harmless zone"
    );
    // Flat ground at 10 (640 units); the eye is above a top of 5 (320).
    assert_eq!(
        run(2, 5.0, 200.0, 200),
        (MAX_HEALTH, false),
        "below the eye"
    );
}

/// The bar warns from the first tick in poisonous fog and, once out, stays
/// until the recovery reaches 100000. An observer never has one.
#[test]
fn the_health_bar_shows_in_poisonous_fog_until_health_recovers() {
    use crate::game::{HuntInput, HEALTH_BAR_FULL};
    use c2_formats::rsc::Fog;
    let (mut area, mut hunt, _) = setup(false);
    let fog = |mortal| Fog {
        rgb: 0,
        y_begin: 255.0,
        mortal,
        transp: 512.0,
        f_limit: 200.0,
    };
    area.rsc.fogs = [fog(0), fog(1)].into();
    let mut out = Vec::new();
    let mut tick = |hunt: &mut crate::game::Hunt, area: &crate::area::Area| {
        hunt.tick(area, &[], &HuntInput::default(), 10, &mut out);
    };
    tick(&mut hunt, &area);
    assert_eq!(hunt.health_bar(), None, "unhurt");

    area.map.fogs.fill(2);
    tick(&mut hunt, &area);
    assert!(hunt.health_bar().is_some(), "at once");
    for _ in 0..99 {
        tick(&mut hunt, &area);
    }
    // 100000 - 640 - 99 * 600.
    assert_eq!(hunt.health, 39_960);
    assert!(hunt.health_bar().is_some_and(|b| b.fraction() < 0.4));

    area.map.fogs.fill(0);
    // 40 a tick: 1501 ticks to 100000.
    for _ in 0..1500 {
        tick(&mut hunt, &area);
    }
    assert!(hunt.health < HEALTH_BAR_FULL && hunt.health_bar().is_some());
    tick(&mut hunt, &area);
    assert_eq!(hunt.health_bar(), None, "recovered");

    area.map.fogs.fill(2);
    hunt.opts.observer = true;
    tick(&mut hunt, &area);
    assert_eq!(hunt.health_bar(), None, "an observer is kept whole");
    hunt.opts.observer = false;
    hunt.opts.trophy = true;
    tick(&mut hunt, &area);
    assert_eq!(hunt.health_bar(), None, "so is the trophy room's visitor");
}

#[test]
fn reviving_removes_the_hunters_body() {
    let (area, mut hunt, _) = setup(false);
    let mut out = Vec::new();
    let before = hunt.herd.chars.len();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    assert_eq!(hunt.herd.chars.len(), before + 1, "a body is laid");
    hunt.revive(None);
    assert!(hunt.death.is_none());
    assert_eq!(hunt.herd.chars.len(), before, "the body is gone");
}

#[test]
fn a_character_removed_elsewhere_fixes_the_body_and_killer_indices() {
    let (area, mut hunt, _) = setup(false);
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    let body = hunt.death.as_ref().map(|d| d.body).expect("body");
    // The caller removed a puppet in front of the body itself.
    let spare = hunt.herd.chars[0].clone();
    hunt.herd.chars.insert(0, spare);
    hunt.death.as_mut().expect("death").body += 1;
    hunt.herd.chars.remove(0);
    hunt.character_removed(0);
    assert_eq!(hunt.death.as_ref().map(|d| d.body), Some(body));
    assert_eq!(hunt.death.as_ref().and_then(|d| d.killer), None);
}

#[test]
fn an_invincible_hunter_survives_a_strike_at_full_health() {
    let (area, mut hunt, _) = setup(false);
    hunt.invincible = true;
    hunt.health = 1;
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, true, &mut out);
    assert!(hunt.death.is_none() && out.is_empty());
    assert_eq!(hunt.health, hunt.rules.max_health);
}
