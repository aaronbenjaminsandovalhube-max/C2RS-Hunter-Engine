use super::support::setup;
use crate::area::Area;
use crate::dino::ai;
use crate::dino::flee::{self, FleeTable, Lockout};
use crate::game::{GameEvent, Hunt, HuntInput};
#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, format, vec, vec::Vec};
use c2_formats::bits::Bits;

#[test]
fn explicit_menu_identity_overrides_authored_roaming_radar() {
    let (_, mut h, _) = setup(false);
    let c = h.herd.chars[0].clone();
    h.opts.targets = Bits::bit(30);
    h.herd.species[c.ctype].tuning.radar = Some(true);
    h.herd.species[c.ctype].tuning.menu_slot = Some(-1);
    assert!(!h.is_target(&c));
    h.herd.species[c.ctype].tuning.menu_slot = Some(21);
    assert!(!h.is_target(&c));
    h.herd.species[c.ctype].tuning.menu_slot = Some(20);
    assert!(h.is_target(&c));
}

#[test]
fn original_ai_in_a_mixed_pack_uses_its_menu_slot() {
    let (_, mut hunt, _) = setup(false);
    let original_ai = hunt.herd.species[1].info.ai;
    let res = c2_formats::res_txt::ResTxt::parse(&format!(
        "characters {{\n{{\n ai = {original_ai}\n nativeAI = TRUE\n menuSlot = 71\n}}\n}}\n"
    ))
    .expect("script");
    let tables = c2_formats::mee::Tables::read(
        &res,
        &c2_formats::mee::Hunt {
            area: Some(1),
            time: 1,
            picked: Bits::bit(71),
        },
    );
    crate::mee::tune(&mut hunt.herd.species[1..2], &tables);
    assert!(
        hunt.herd.species[1].mee.is_none(),
        "retains stock animation layout"
    );
    assert_eq!(hunt.herd.species[1].info.ai, original_ai);
    assert_eq!(hunt.call_bit(&hunt.herd.chars[0]), Some(81));
}

#[test]
fn no_blood_leaves_no_trail() {
    let (area, mut hunt, _) = setup(false);
    hunt.opts.blood = false;
    hunt.herd.chars[0].health = 3;
    hunt.herd.chars[0].blood_ttime = 90_000;
    let mut out = Vec::new();
    for _ in 0..500 {
        hunt.tick(&area, &[], &HuntInput::default(), 10, &mut out);
    }
    assert!(hunt.effects.blood.is_empty());
    hunt.opts.blood = true;
    for _ in 0..500 {
        hunt.tick(&area, &[], &HuntInput::default(), 10, &mut out);
    }
    assert!(!hunt.effects.blood.is_empty());
}

#[test]
fn animals_keep_to_where_the_hunter_can_go() {
    let area = Area::flat(10);
    let at = |cell: f32| {
        let mut p = [cell * 256.0 + 128.0, 0.0, 500.0 * 256.0];
        crate::dino::check_place_collision_p(&area, &mut p)
    };
    assert!(!at(500.0) && !at(40.0));
    assert!(at(20.0) && at(990.0), "outside the hunter's 36..980");
}

#[test]
fn friendly_and_stealth_shorten_noticing() {
    let normal = notice_range(1.0, false, false);
    assert!(normal > 0.0);
    let friendly = notice_range(0.6, false, false);
    assert!(
        friendly < normal && friendly > 0.0,
        "{friendly} vs {normal}"
    );
    // Crouched, stealth halves how visible the hunter is (sight; smell
    // still finds him).
    let crouched = notice_range_by(1.0, false, true, 0.0);
    assert!(crouched > 0.0);
    assert!(notice_range_by(1.0, true, true, 0.0) < crouched);
    // Standing, stealth changes nothing.
    assert_eq!(
        notice_range_by(1.0, true, false, 0.0),
        notice_range_by(1.0, false, false, 0.0)
    );
}

/// Stealth crouch only makes the hunter harder to notice. An animal already
/// alarmed stays alarmed when he crouches: the check never clears fear, and
/// (outside the dialect) skips alarmed animals altogether.
#[test]
fn crouching_does_not_cancel_an_alarm() {
    for dialect in [false, true] {
        let (area, mut hunt, _) = setup(false);
        hunt.opts.stealth = true;
        hunt.wind.speed = 0.0;
        if dialect {
            let m = crate::dino::mee::MeeInfo::new(ai::STEGO);
            hunt.herd.species[1].mee = Some(Box::new(m));
        }
        let c = &mut hunt.herd.chars[0];
        c.pos = [hunt.player.x, c.pos[1], hunt.player.z - 2000.0];
        (c.lookx, c.lookz) = (0.0, 1.0);
        hunt.check_afraid(&area, 10);
        let (fear, state) = (hunt.herd.chars[0].afraid_time, hunt.herd.chars[0].state);
        assert!(fear > 0 && state != 0, "noticed standing: {fear} {state}");
        assert!(hunt.herd.chars[0].aware_hunter);

        // Crouched and backed off to where a calm animal would not notice.
        hunt.player.head_y = 110.0;
        hunt.player.z += 30_000.0;
        for _ in 0..50 {
            hunt.check_afraid(&area, 10);
        }
        let c = &hunt.herd.chars[0];
        assert_eq!(
            (c.afraid_time, c.state),
            (fear, state),
            "dialect: {dialect}"
        );
        assert!(c.aware_hunter);
    }
}

#[test]
fn dialect_calls_go_by_menu_slot() {
    let (area, mut hunt, car) = setup(false);
    let cars = [None, Some(&car)];
    let mut m = crate::dino::mee::MeeInfo::new(ai::STEGO);
    (m.call_no, m.fear_calls) = (3, vec![5]);
    hunt.herd.species[1].mee = Some(Box::new(m));
    // Can't see or smell the hunter: only calls move it.
    hunt.herd.species[1].info.look_k = 0.0;
    hunt.herd.species[1].info.smell_k = 0.0;
    hunt.opts.targets = Bits::bit(13) | Bits::bit(15);
    let call = HuntInput {
        call: true,
        ..Default::default()
    };
    let mut out = Vec::new();
    // Slot 3's call: it comes over (heads near the hunter).
    hunt.target_call = 13;
    hunt.tick(&area, &cars, &call, 10, &mut out);
    let c = &hunt.herd.chars[0];
    assert!((c.tgx - hunt.player.x).abs() <= 1800.0 && (c.tgz - hunt.player.z).abs() <= 1800.0);
    assert_eq!(c.state, 0);
    assert!(out
        .iter()
        .any(|e| matches!(e, GameEvent::Call { call: 13, .. })));
    assert!(hunt.calling(), "a call just made shows as calling");
    hunt.tick(&area, &cars, &HuntInput::default(), 2_600, &mut out);
    assert!(!hunt.calling(), "the call clip is over after 2.5 s");
    // Slot 5's call: it fears that one.
    hunt.call_lock = 0;
    hunt.target_call = 15;
    hunt.tick(&area, &cars, &call, 10, &mut out);
    assert_ne!(hunt.herd.chars[0].state, 0);
}

#[test]
fn dialect_ambients_without_a_call_are_not_the_first_menu_animal() {
    let (_, mut hunt, _) = setup(false);
    hunt.opts.targets = Bits::bit(10);
    let c = hunt.herd.chars[0].clone();
    // `callNo` left out: 0, as the engine reads it.
    hunt.herd.species[1].mee = Some(Box::new(crate::dino::mee::MeeInfo::new(ai::STEGO)));
    assert!(hunt.is_target(&c));
    hunt.herd.species[1].mee = Some(Box::new(crate::dino::mee::MeeInfo::new(2)));
    assert_eq!(hunt.call_bit(&c), None);
    assert!(!hunt.is_target(&c));
    // Unless its data puts it on the radar.
    hunt.herd.species[1].tuning.radar = Some(true);
    assert!(hunt.is_target(&c));
}

/// The farthest an animal ahead notices the hunter, in steps of 500.
fn notice_range(notice_k: f32, stealth: bool, crouched: bool) -> f32 {
    notice_range_by(notice_k, stealth, crouched, 1.0)
}

/// [`notice_range`] for an animal with `smell` (0: sight only).
fn notice_range_by(notice_k: f32, stealth: bool, crouched: bool, smell: f32) -> f32 {
    let mut last = 0.0;
    for k in 1..80 {
        let d = k as f32 * 500.0;
        let (area, mut hunt, _) = setup(false);
        (hunt.opts.notice_k, hunt.opts.stealth) = (notice_k, stealth);
        if crouched {
            hunt.player.head_y = 110.0;
        }
        hunt.wind.speed = 0.0;
        hunt.herd.species[1].info.smell_k = smell.max(1e-4);
        let c = &mut hunt.herd.chars[0];
        c.pos = [hunt.player.x, c.pos[1], hunt.player.z - d];
        (c.lookx, c.lookz) = (0.0, 1.0);
        hunt.check_afraid(&area, 10);
        if hunt.herd.chars[0].afraid_time != 0 {
            last = d;
        }
    }
    last
}

/// A herbivore that has just fled, 2000 units off and facing the hunter,
/// with bounded fleeing on under `lockout`. `run`: the hunter has just run
/// at it (a second's measure, so the pace is known).
fn just_fled(lockout: Lockout, run: bool) -> (Area, Hunt) {
    let (area, mut hunt, _) = setup(false);
    hunt.wind.speed = 0.0;
    hunt.herd.flee = Some(Box::new(FleeTable {
        lockout,
        ..Default::default()
    }));
    let c = &mut hunt.herd.chars[0];
    c.pos = [hunt.player.x, c.pos[1], hunt.player.z - 2000.0];
    (c.lookx, c.lookz) = (0.0, 1.0);
    (c.state, c.afraid_time) = (0, 0);
    c.flight.fled = true;
    c.flight.end();
    if run {
        let (x, z) = (hunt.player.x, hunt.player.z);
        hunt.herd.pace.tick(x, z, 0);
        hunt.player.z -= 700.0;
        hunt.herd.pace.tick(x, z - 700.0, 1000);
    }
    (area, hunt)
}

/// `ms` of calm time, with the animal's flee clock and the senses checked
/// each 10 ms as the game does.
fn calm_for(hunt: &mut Hunt, area: &Area, ms: i32) {
    for _ in 0..ms / 10 {
        hunt.herd.chars[0].flee_tick(10);
        hunt.check_afraid(area, 10);
    }
}

/// Standing still, the hunter in view: the animal stays calm for its soft
/// lockout (25 s), then sight alarms it again and it flees.
#[test]
fn a_fled_animal_waits_out_its_lockout_before_sight_starts_another_flight() {
    let (area, mut hunt) = just_fled(Lockout::Soft, false);
    calm_for(&mut hunt, &area, flee::LOCK_STILL_MS - 100);
    assert_eq!(hunt.herd.chars[0].state, 0, "still locked");
    calm_for(&mut hunt, &area, 100);
    assert_ne!(hunt.herd.chars[0].state, 0, "alarmed once the lockout ends");
}

/// The hunter runs at the animal: a soft lockout ends at once.
#[test]
fn a_hunter_running_at_a_fled_animal_alarms_it_at_once() {
    let (area, mut hunt) = just_fled(Lockout::Soft, true);
    calm_for(&mut hunt, &area, 10);
    assert_ne!(hunt.herd.chars[0].state, 0);
}

/// The 3DS's hard lockout holds the animal for its full time, even while
/// the hunter runs at it.
#[test]
fn a_hard_lockout_holds_whatever_the_hunter_does() {
    let lockout = Lockout::Hard {
        ms: flee::HARD_LOCK_MS,
    };
    let (area, mut hunt) = just_fled(lockout, true);
    calm_for(&mut hunt, &area, flee::HARD_LOCK_MS - 100);
    assert_eq!(hunt.herd.chars[0].state, 0, "still locked");
    calm_for(&mut hunt, &area, 100);
    assert_ne!(hunt.herd.chars[0].state, 0, "alarmed once the lockout ends");
}

#[test]
fn the_radar_dot_follows_pick_authored_mark_and_tracker() {
    use crate::game::radar::RadarKind;
    let (_, mut h, _) = setup(false);
    h.opts.secret_radar = true;
    let mut c = h.herd.chars[0].clone();
    c.ai = 12;
    h.herd.species[c.ctype].info.ai = 12;
    h.opts.targets = Bits::bit(30);
    h.herd.species[c.ctype].tuning.menu_slot = Some(21);
    // Not picked, nothing authored: the blue "secret" dot.
    let d = h.radar_dot(&c, false).expect("huntable");
    assert_eq!((d.kind, d.rgb), (RadarKind::Secret, None));
    // Authored purple "?": its own colour.
    let t = &mut h.herd.species[c.ctype].tuning;
    (t.radar, t.radar_rgb, t.mystery) = (Some(true), Some([240, 100, 240]), true);
    let d = h.radar_dot(&c, false).expect("marked");
    assert_eq!(
        (d.kind, d.rgb, d.mystery),
        (RadarKind::Authored, Some([240, 100, 240]), true)
    );
    // Picked with `radar = FALSE`: blue with the setting on, hidden off.
    h.herd.species[c.ctype].tuning.menu_slot = Some(20);
    h.herd.species[c.ctype].tuning.radar = Some(false);
    assert_eq!(
        h.radar_dot(&c, false).map(|d| d.kind),
        Some(RadarKind::Secret)
    );
    h.opts.secret_radar = false;
    assert_eq!(h.radar_dot(&c, false), None);
    // Unmarked and picked: green either way.
    h.herd.species[c.ctype].tuning.radar = None;
    assert_eq!(
        h.radar_dot(&c, false).map(|d| d.kind),
        Some(RadarKind::Picked)
    );
    // Unmarked, not picked: hidden off.
    h.herd.species[c.ctype].tuning.menu_slot = Some(21);
    assert_eq!(h.radar_dot(&c, false), None);
    h.opts.secret_radar = true;
    // A tracker hit overrides all of it.
    c.tracked = Some(([9, 8, 7], None));
    let d = h.radar_dot(&c, false).expect("tracked");
    assert_eq!((d.kind, d.rgb), (RadarKind::Tracked, Some([9, 8, 7])));
}

#[test]
fn a_skin_sharing_its_species_colour_takes_the_default_skins_colour() {
    use crate::game::radar::RadarKind;
    let (_, mut h, _) = setup(false);
    h.opts.secret_radar = true;
    let mut c = h.herd.chars[0].clone();
    c.ai = 12;
    let normal = c.ctype;
    h.herd.species[normal].info.ai = 12;
    h.opts.targets = Bits::bit(30);
    h.herd.species[normal].tuning.menu_slot = Some(21);
    // An alt skin of the same animal, marked purple with a "?".
    let mut albino = h.herd.species[normal].clone();
    let t = &mut albino.tuning;
    (t.radar, t.radar_rgb, t.mystery) = (Some(true), Some([240, 100, 240]), true);
    h.herd.species.push(albino);
    c.ctype = h.herd.species.len() - 1;
    let d = h.radar_dot(&c, false).expect("marked");
    assert_eq!(d.rgb, Some([240, 100, 240]), "its own colour by default");
    // All skins in the species' colour: the default's (blue) here.
    h.herd.species[c.ctype].tuning.radar_color_of = Some(normal);
    let d = h.radar_dot(&c, false).expect("still shown");
    assert_eq!((d.kind, d.rgb, d.mystery), (RadarKind::Secret, None, true));
    // The default's own colour (a recipe dot) reaches the skin.
    h.herd.species[normal].tuning.radar_dot_rgb = Some([0, 200, 0]);
    assert_eq!(
        h.radar_dot(&c, false).and_then(|d| d.rgb),
        Some([0, 200, 0])
    );
    // A reference to itself or to nothing changes nothing.
    for i in [c.ctype, 999] {
        h.herd.species[c.ctype].tuning.radar_color_of = Some(i);
        assert_eq!(
            h.radar_dot(&c, false).and_then(|d| d.rgb),
            Some([240, 100, 240])
        );
    }
}

#[test]
fn blue_secret_dots_are_off_by_default_and_other_dots_are_unaffected() {
    use crate::game::radar::RadarKind;
    let (_, mut h, _) = setup(false);
    assert!(!h.opts.secret_radar, "default off");
    let mut c = h.herd.chars[0].clone();
    c.ai = 12;
    h.herd.species[c.ctype].info.ai = 12;
    h.opts.targets = Bits::bit(30);
    h.herd.species[c.ctype].tuning.menu_slot = Some(21);
    // Unpicked, unmarked: no blue dot by default, a blue one when on.
    assert_eq!(h.radar_dot(&c, false), None);
    h.opts.secret_radar = true;
    assert_eq!(
        h.radar_dot(&c, false).map(|d| d.kind),
        Some(RadarKind::Secret)
    );
    h.opts.secret_radar = false;
    // Picked (green) and tracked dots show either way.
    h.herd.species[c.ctype].tuning.menu_slot = Some(20);
    assert_eq!(
        h.radar_dot(&c, false).map(|d| d.kind),
        Some(RadarKind::Picked)
    );
    c.tracked = Some(([9, 8, 7], None));
    assert_eq!(
        h.radar_dot(&c, false).map(|d| (d.kind, d.rgb)),
        Some((RadarKind::Tracked, Some([9, 8, 7])))
    );
}

/// A hunter view standing `d` units behind animal 0 (the animal faces +z).
fn remote_hunter_at(hunt: &Hunt, d: f32) -> crate::dino::HunterView {
    let c = &hunt.herd.chars[0];
    crate::dino::HunterView {
        x: c.pos[0],
        y: c.pos[1],
        z: c.pos[2] + d,
        head_y: 220.0,
        alive: true,
        ..Default::default()
    }
}

#[test]
fn an_animal_notices_a_remote_hunter_far_from_the_local_player() {
    let (area, mut hunt, _) = setup(false);
    hunt.wind.speed = 0.0;
    let c = &mut hunt.herd.chars[0];
    // The local player is far off; the animal looks at the remote hunter.
    c.pos = [hunt.player.x, c.pos[1], hunt.player.z - 60_000.0];
    (c.lookx, c.lookz) = (0.0, 1.0);
    hunt.check_afraid(&area, 10);
    assert_eq!(hunt.herd.chars[0].afraid_time, 0, "nobody near");
    let remote = remote_hunter_at(&hunt, 1500.0);
    hunt.check_afraid_with(&area, 10, &[remote]);
    let c = &hunt.herd.chars[0];
    assert!(c.afraid_time > 0 && c.state == 2 && c.aware_hunter);
}

#[test]
fn a_dead_local_player_does_not_blind_animals_to_a_remote_hunter() {
    let (area, mut hunt, _) = setup(false);
    hunt.wind.speed = 0.0;
    hunt.health = 0;
    let c = &mut hunt.herd.chars[0];
    (c.lookx, c.lookz) = (0.0, 1.0);
    let remote = remote_hunter_at(&hunt, 1500.0);
    hunt.check_afraid_with(&area, 10, &[remote]);
    assert!(hunt.herd.chars[0].afraid_time > 0);
}

#[test]
fn a_dead_or_diving_remote_hunter_is_not_noticed() {
    for (alive, underwater) in [(false, false), (true, true)] {
        let (area, mut hunt, _) = setup(false);
        hunt.wind.speed = 0.0;
        hunt.health = 0;
        let c = &mut hunt.herd.chars[0];
        (c.lookx, c.lookz) = (0.0, 1.0);
        let remote = crate::dino::HunterView {
            alive,
            underwater,
            ..remote_hunter_at(&hunt, 1500.0)
        };
        hunt.check_afraid_with(&area, 10, &[remote]);
        assert_eq!(hunt.herd.chars[0].afraid_time, 0, "{alive} {underwater}");
    }
}

#[test]
fn a_remote_shot_alarms_animals_in_earshot_only() {
    let (_, mut hunt, _) = setup(false);
    let c = hunt.herd.chars[0].pos;
    let near = [c[0] + 800.0, c[1], c[2]];
    hunt.remote_shot_noise(0, near, false);
    assert!(hunt.herd.chars[0].afraid_time > 0, "heard");
    let (_, mut far, _) = setup(false);
    far.remote_shot_noise(0, [c[0] + 4.0e6, c[1], c[2]], false);
    assert_eq!(far.herd.chars[0].afraid_time, 0, "out of earshot");
}
