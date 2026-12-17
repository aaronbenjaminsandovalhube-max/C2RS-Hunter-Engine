//! Herding (creature behavior, phase 2): synthetic species on a flat area.

use alloc::{boxed::Box, vec::Vec};

use c2_formats::behavior::Behavior;
use c2_formats::predation::Predation;

use super::*;
use crate::area::Area;
use crate::dino::predation::run::Predators;
use crate::dino::predation::tests::species;
use crate::dino::{ai, Ctx, Herd};
use crate::rng::MsRand;

const STEGO: usize = 0;
const CALF: usize = 1;
const PARA: usize = 2;
const RAPTOR: usize = 3;
const GALLI: usize = 4;

/// Stego 5, Calf 2 (a smaller Stego), Para 6, Raptor 10, Galli 3.
fn roster() -> Vec<Species> {
    let mut calf = species("Calf", ai::STEGO, 2);
    calf.info.scale0 = 500;
    vec![
        species("Stego", ai::STEGO, 5),
        calf,
        species("Para", ai::PARA, 6),
        species("Raptor", ai::VELO, 10),
        species("Galli", ai::PARA, 3),
    ]
}

const MID: f32 = 512.0 * CELL;

/// A herd of `at` (type, x and z offsets from the middle, cells) with
/// behavior `text` and, when `prey` is set, predation on its food chain.
fn herd(area: &Area, text: &str, prey: bool, at: &[(usize, f32, f32)]) -> Herd {
    let species = roster();
    let f = Behavior::parse(text.as_bytes());
    let behavior = behave::Rules::from_file(&f, &species);
    let predation = prey.then(|| {
        Box::new(Predators::new(predation::Rules::with_behavior(
            Some(&Predation::default()),
            behavior.as_deref(),
            &species,
        )))
    });
    let herding = behavior
        .as_deref()
        .and_then(|b| Herding::new(b, &species, predation.as_deref().map(|p| &p.rules)));
    let mut h = Herd {
        species,
        predation,
        behavior,
        herding,
        ..Default::default()
    };
    for &(ctype, dx, dz) in at {
        let (x, z) = (MID + dx * CELL, MID + dz * CELL);
        let mut c = Character {
            ctype,
            pos: [x, area.land_height(x, z), z],
            tgx: x,
            tgz: z,
            ..Default::default()
        };
        c.reset(&h.species[ctype], &mut MsRand::new(1), 128);
        h.chars.push(c);
    }
    h
}

fn hunter_at(area: &Area, dx: f32, dz: f32) -> HunterView {
    let (x, z) = (MID + dx * CELL, MID + dz * CELL);
    HunterView {
        x,
        z,
        y: area.land_height(x, z) + 220.0,
        head_y: 220.0,
        alive: true,
        ..Default::default()
    }
}

/// Steps the herd for `ms` with the hunter at `hv`, stopping early when
/// `until` holds.
fn run(h: &mut Herd, area: &Area, hv: HunterView, ms: i32, until: impl Fn(&Herd) -> bool) {
    let mut rng = MsRand::new(5);
    let mut events = Vec::new();
    for t in 0..ms / 20 {
        let mut ctx = Ctx {
            area,
            rng: &mut rng,
            dt: 20,
            real_time: t * 20,
            hunter: hv,
            others: &[],
            target: Default::default(),
            struck: None,
            opt_agres: 128,
            tranq: false,
            view_r: 74,
            render_r: 74,
            run_k: 1.0,
            flee: None,
            eco: None,
            events: &mut events,
        };
        h.step(&mut ctx);
        if until(h) {
            break;
        }
    }
}

/// The hunter far away: nothing alarms anyone.
fn far(area: &Area) -> HunterView {
    hunter_at(area, -300.0, -300.0)
}

fn d(a: &Character, b: &Character) -> f32 {
    dist2(a, b).sqrt()
}

/// Alarms character `i` about the hunter, as `CheckAfraid` does.
fn alarm_now(h: &mut Herd, i: usize) {
    let c = &mut h.chars[i];
    c.state = 2;
    c.afraid_time = 10_000;
    c.aware_hunter = true;
}

fn herding(h: &Herd) -> &Herding {
    h.herding.as_deref().expect("herding on")
}

#[test]
fn off_without_herd_capabilities_or_friends() {
    let species = roster();
    for text in [
        "behavior 1\n",
        "behavior 1\nanimal Stego\narchetype grazer\n",
        "behavior 1\nanimal Stego\nfoe Raptor\n",
    ] {
        let f = Behavior::parse(text.as_bytes());
        let b = behave::Rules::from_file(&f, &species).unwrap_or_default();
        assert!(Herding::new(&b, &species, None).is_none(), "{text}");
    }
    for text in [
        "behavior 1\nanimal Stego\ncan herd 1\n",
        "behavior 1\nanimal Stego\narchetype herd_grazer\n",
        "behavior 1\nanimal Stego\nfriend Para\n",
    ] {
        let f = Behavior::parse(text.as_bytes());
        let b = behave::Rules::from_file(&f, &species).unwrap_or_default();
        assert!(Herding::new(&b, &species, None).is_some(), "{text}");
    }
}

#[test]
fn kin_is_own_kind_mutual_friends_and_listed_young() {
    let species = roster();
    let rules = |text: &str| {
        let f = Behavior::parse(text.as_bytes());
        let b = behave::Rules::from_file(&f, &species).unwrap_or_default();
        Herding::new(&b, &species, None).unwrap_or_default()
    };
    let h = rules(
        "behavior 1\nanimal Stego\ncan herd 1\ncan juveniles 1\njuvenile Calf\nfriend Para\n\
         animal Para\ncan herd 1\nfriend Stego\nanimal Galli\ncan herd 1\nfriend Stego\n",
    );
    assert!(h.kin(STEGO, STEGO));
    assert!(h.kin(STEGO, PARA) && h.kin(PARA, STEGO), "mutual friends");
    assert!(!h.kin(STEGO, GALLI), "a one-sided friend does not herd");
    assert!(
        h.joins(GALLI, STEGO),
        "but shares the alarms of the one it lists"
    );
    assert!(!h.joins(STEGO, GALLI));
    assert!(h.kin(STEGO, CALF) && h.kin(CALF, STEGO), "listed young");
    assert!(!h.kin(CALF, CALF), "the young herd through an adult");
    assert!(!h.kin(RAPTOR, RAPTOR), "no herd capability");
    // Without `juveniles`, the listing does nothing.
    let h = rules("behavior 1\nanimal Stego\ncan herd 1\njuvenile Calf\n");
    assert!(!h.kin(STEGO, CALF));
}

#[test]
fn kin_within_reach_form_one_herd_and_follow_the_leader() {
    let area = Area::flat(10);
    let mut h = herd(
        &area,
        "behavior 1\nanimal Stego\ncan herd 1\n",
        false,
        &[
            (STEGO, 0.0, 0.0),
            (STEGO, 10.0, 0.0),
            (STEGO, 20.0, 0.0),
            (STEGO, 100.0, 0.0),
        ],
    );
    h.chars[0].tgx = MID - 40.0 * CELL;
    run(&mut h, &area, far(&area), THINK_MS, |_| false);
    let m: Vec<Member> = (0..4).map(|i| herding(&h).member(i)).collect();
    assert_eq!(m[0].herd, Some(0), "chained within reach: one herd");
    assert_eq!((m[1].herd, m[2].herd), (Some(0), Some(0)));
    assert_eq!(m[3].herd, None, "too far");
    let lead = [h.chars[0].tgx, h.chars[0].tgz];
    for c in &h.chars[1..3] {
        let off = ((c.tgx - lead[0]).powi(2) + (c.tgz - lead[1]).powi(2)).sqrt();
        assert!(
            off <= FOLLOW.1 + 1.0,
            "a follower wanders near the leader's goal: {off}"
        );
    }
}

#[test]
fn a_lone_member_walks_over_to_its_kin() {
    let area = Area::flat(10);
    let mut h = herd(
        &area,
        "behavior 1\nanimal Stego\ncan herd 1\n",
        false,
        &[(STEGO, 0.0, 0.0), (STEGO, 40.0, 0.0)],
    );
    assert!(d(&h.chars[0], &h.chars[1]) > LINK);
    run(&mut h, &area, far(&area), 120_000, |h| {
        herding(h).member(0).herd.is_some()
    });
    assert_eq!(herding(&h).member(1).herd, Some(0), "they met and herd");
}

#[test]
fn an_alarm_spreads_to_herdmates_and_friends_only() {
    let area = Area::flat(10);
    let mut h = herd(
        &area,
        "behavior 1\nanimal Stego\ncan herd 1\nanimal Galli\nfriend Stego\n",
        false,
        &[
            (STEGO, 0.0, 0.0),
            (STEGO, 8.0, 0.0),
            (GALLI, 0.0, 8.0),
            (PARA, 0.0, -8.0),
        ],
    );
    alarm_now(&mut h, 0);
    run(&mut h, &area, far(&area), THINK_MS, |_| false);
    assert_ne!(h.chars[1].state, 0, "the herdmate runs too");
    assert!(h.chars[1].aware_hunter);
    assert_ne!(
        h.chars[2].state, 0,
        "a species listing it as a friend runs too"
    );
    assert_eq!(h.chars[3].state, 0, "a stranger is not alarmed");
}

/// Two herdmates do not keep alarming each other: once the one that
/// sensed the hunter calms, the herd calms.
#[test]
fn a_shared_alarm_is_not_passed_back() {
    let area = Area::flat(10);
    let mut h = herd(
        &area,
        "behavior 1\nanimal Stego\ncan herd 1\n",
        false,
        &[(STEGO, 0.0, 0.0), (STEGO, 4.0, 0.0)],
    );
    alarm_now(&mut h, 0);
    h.chars[0].afraid_time = 1_000;
    run(&mut h, &area, far(&area), THINK_MS, |_| false);
    assert!(herding(&h).member(1).shared);
    run(&mut h, &area, far(&area), 60_000, |h| {
        h.chars.iter().all(|c| c.state == 0)
    });
    assert!(h.chars.iter().all(|c| c.state == 0), "the herd calmed down");
    let d = |h: &Herd| {
        h.chars
            .iter()
            .map(|c| (c.state, c.afraid_time))
            .collect::<Vec<_>>()
    };
    let calm = d(&h);
    run(&mut h, &area, far(&area), 5_000, |_| false);
    assert!(
        h.chars.iter().all(|c| c.state == 0),
        "and stays calm: {calm:?} -> {:?}",
        d(&h)
    );
}

#[test]
fn carnivores_take_up_an_attack_only_when_they_coordinate() {
    let area = Area::flat(10);
    for (text, shared) in [
        ("behavior 1\nanimal Raptor\ncan herd 1\n", false),
        ("behavior 1\nanimal Raptor\narchetype pack_hunter\n", true),
    ] {
        let mut h = herd(
            &area,
            text,
            false,
            &[(RAPTOR, 0.0, 0.0), (RAPTOR, 6.0, 0.0)],
        );
        alarm_now(&mut h, 0);
        run(&mut h, &area, far(&area), THINK_MS, |_| false);
        assert_eq!(h.chars[1].state != 0, shared, "{text}");
    }
}

#[test]
fn a_herd_flees_a_predator_together() {
    let area = Area::flat(10);
    let mut h = herd(
        &area,
        "behavior 1\nanimal Stego\ncan herd 1\n",
        true,
        // The raptor is close to the first stego, beyond the second's
        // flee range.
        &[(RAPTOR, -10.0, 0.0), (STEGO, 0.0, 0.0), (STEGO, 12.0, 0.0)],
    );
    run(&mut h, &area, far(&area), THINK_MS, |_| false);
    assert_eq!(h.chars[1].predation.goal, Goal::Flee(0));
    assert_eq!(
        h.chars[2].predation.goal,
        Goal::Flee(0),
        "the herdmate flees with it"
    );
}

const YOUNG: &str = "behavior 1\nanimal Stego\ncan herd 1\ncan juveniles 1\njuvenile Calf\n";

#[test]
fn an_alarmed_juvenile_runs_to_behind_its_guardian() {
    let area = Area::flat(10);
    let mut h = herd(&area, YOUNG, false, &[(STEGO, 0.0, 0.0), (CALF, 3.0, 3.0)]);
    let hv = hunter_at(&area, -20.0, 0.0);
    run(&mut h, &area, far(&area), THINK_MS, |_| false);
    let m = herding(&h).member(1);
    assert!(m.juvenile && m.guardian == Some(0));
    assert!(
        herding(&h).steer(1, &h.chars, hv).is_none(),
        "calm: its own way"
    );
    alarm_now(&mut h, 1);
    let t = herding(&h).steer(1, &h.chars, hv).expect("steered");
    // Its AI runs from the view: the point it runs to is the mirror.
    let c = &h.chars[1];
    let (px, pz) = (2.0 * c.pos[0] - t.view.x, 2.0 * c.pos[2] - t.view.z);
    let g = &h.chars[0];
    assert!(
        (px - (g.pos[0] + BEHIND)).abs() < 1.0,
        "behind it, away from the hunter"
    );
    assert!((pz - g.pos[2]).abs() < 1.0);
    assert!(!t.strikes());
}

#[test]
fn scaled_down_members_are_juveniles_with_juvenile_scale() {
    let area = Area::flat(10);
    let text = "behavior 1\nanimal Stego\ncan herd 1\ncan juveniles 1\njuvenile_scale 80\n";
    let mut h = herd(&area, text, false, &[(STEGO, 0.0, 0.0), (STEGO, 3.0, 0.0)]);
    h.chars[1].scale = 0.7;
    run(&mut h, &area, far(&area), THINK_MS, |_| false);
    assert!(!herding(&h).member(0).juvenile);
    assert!(herding(&h).member(1).juvenile);
    assert_eq!(herding(&h).member(1).guardian, Some(0));
}

const RING_HERD: &str = "behavior 1\nanimal Stego\narchetype herd_grazer\njuvenile Calf\n";

/// Two adults and a calf, the hunter 20 cells off, one adult alarmed.
fn ringed(area: &Area) -> (Herd, HunterView) {
    let mut h = herd(
        area,
        RING_HERD,
        false,
        &[(STEGO, 3.0, 0.0), (STEGO, -3.0, 0.0), (CALF, 0.0, 0.0)],
    );
    let hv = hunter_at(area, 20.0, 0.0);
    alarm_now(&mut h, 0);
    run(&mut h, area, hv, THINK_MS, |_| false);
    (h, hv)
}

#[test]
fn adults_ring_the_young_against_a_threat_and_walk_round_calm() {
    let area = Area::flat(10);
    let (mut h, hv) = ringed(&area);
    for i in 0..3 {
        let r = herding(&h).member(i).ring.expect("in the ring");
        assert_eq!(r.threat, Threat::Hunter);
    }
    run(&mut h, &area, hv, 2_000, |_| false);
    let center = herding(&h)
        .member(0)
        .ring
        .map(|r| r.center)
        .unwrap_or_default();
    for (i, c) in h.chars.iter().enumerate() {
        assert_eq!(c.state, 0, "{i} holds, calm");
        let r = ((c.tgx - center[0]).powi(2) + (c.tgz - center[1]).powi(2)).sqrt();
        let want = if i == 2 { INNER } else { RING };
        assert!(
            (r - want).abs() < 2.0,
            "{i}: its waypoint is on its ring ({r})"
        );
    }
}

#[test]
fn the_ring_breaks_into_flight_when_the_threat_closes_in() {
    let area = Area::flat(10);
    let (mut h, _) = ringed(&area);
    let near = hunter_at(&area, 8.0, 0.0);
    run(&mut h, &area, near, THINK_MS, |_| false);
    for (i, c) in h.chars.iter().enumerate() {
        assert!(herding(&h).member(i).ring.is_none());
        assert_ne!(c.state, 0, "{i} runs");
    }
    // It does not ring again at once.
    let hv = hunter_at(&area, 20.0, 0.0);
    run(&mut h, &area, hv, THINK_MS, |_| false);
    assert!(herding(&h).member(0).ring.is_none());
}

#[test]
fn the_ring_breaks_when_an_adult_dies_or_its_time_is_up() {
    let area = Area::flat(10);
    let (mut h, hv) = ringed(&area);
    h.chars[1].health = 0;
    run(&mut h, &area, hv, THINK_MS, |_| false);
    assert!(herding(&h).member(0).ring.is_none());
    assert_ne!(h.chars[0].state, 0, "the survivors run");

    let (mut h, hv) = ringed(&area);
    run(&mut h, &area, hv, CIRCLE_MS + THINK_MS, |h| {
        herding(h).member(0).ring.is_none()
    });
    assert!(herding(&h).member(0).ring.is_none(), "time is up");
}

#[test]
fn coordinated_packmates_share_prey_and_close_in_from_their_sides() {
    let area = Area::flat(10);
    let at = [
        (RAPTOR, -10.0, 0.0),
        (RAPTOR, -10.0, 4.0),
        (STEGO, 6.0, 0.0),
    ];
    let mut solo = herd(&area, "behavior 1\nanimal Raptor\ncan herd 1\n", true, &at);
    run(&mut solo, &area, far(&area), 2 * THINK_MS, |_| false);
    let hunting = |h: &Herd| {
        (0..2)
            .filter(|&i| h.chars[i].predation.goal == Goal::Hunt(2))
            .count()
    };
    assert_eq!(hunting(&solo), 1, "without coordination one keeps the prey");

    let mut pack = herd(
        &area,
        "behavior 1\nanimal Raptor\narchetype pack_hunter\n",
        true,
        &at,
    );
    run(&mut pack, &area, far(&area), 2 * THINK_MS, |_| false);
    assert_eq!(hunting(&pack), 2, "packmates share it");
    let f: Vec<Option<f32>> = (0..2).map(|i| herding(&pack).member(i).flank).collect();
    assert!(f[0].is_some() && f[1].is_some() && f[0] != f[1], "{f:?}");
}

#[test]
fn flank_points_turn_off_the_line_until_close() {
    let to = [0.0, 0.0];
    assert_eq!(flank_point([20.0 * CELL, 0.0], to, 0.0), None, "no turn");
    assert_eq!(
        flank_point([2.0 * CELL, 0.0], to, 0.8),
        None,
        "close: straight in"
    );
    let (x, z) = flank_point([20.0 * CELL, 0.0], to, 0.8).unwrap_or_default();
    assert!((x.hypot(z) - FLANK_R).abs() < 1.0);
    assert!(z > 0.0, "turned one way");
    let (_, z) = flank_point([20.0 * CELL, 0.0], to, -0.8).unwrap_or_default();
    assert!(z < 0.0, "and the other");
    assert_eq!(spread(0), 0.0);
    assert!(spread(1) > 0.0 && spread(2) < 0.0 && spread(3) > spread(1));
}

/// Animals that take no part move exactly as without herding.
#[test]
fn non_members_are_untouched() {
    let area = Area::flat(10);
    let at = [(PARA, 0.0, 0.0), (PARA, 5.0, 0.0), (GALLI, 0.0, 5.0)];
    let mut on = herd(&area, "behavior 1\nanimal Raptor\ncan herd 1\n", false, &at);
    assert!(on.herding.is_some());
    let mut off = herd(&area, "behavior 1\n", false, &at);
    assert!(off.herding.is_none());
    let hv = hunter_at(&area, 10.0, 10.0);
    run(&mut on, &area, hv, 20_000, |_| false);
    run(&mut off, &area, hv, 20_000, |_| false);
    for (a, b) in on.chars.iter().zip(&off.chars) {
        assert_eq!(
            (a.pos, a.state, a.tgx, a.tgz),
            (b.pos, b.state, b.tgx, b.tgz)
        );
    }
}

#[test]
fn removed_characters_renumber_herds_and_rings() {
    let area = Area::flat(10);
    let (mut h, _) = ringed(&area);
    if let Some(hd) = h.herding.as_deref_mut() {
        hd.members[2].guardian = Some(1);
        if let Some(r) = &mut hd.members[0].ring {
            r.threat = Threat::Animal(2);
        }
        if let Some(r) = &mut hd.members[2].ring {
            r.threat = Threat::Animal(1);
        }
    }
    h.chars.remove(1);
    h.forget(1);
    let m: Vec<Member> = (0..2).map(|i| herding(&h).member(i)).collect();
    assert_eq!(m[0].herd, Some(0));
    assert_eq!(
        m[0].ring.map(|r| r.threat),
        Some(Threat::Animal(1)),
        "renumbered"
    );
    assert_eq!(m[1].guardian, None, "its guardian is gone");
    assert!(m[1].ring.is_none(), "and so is what it stood against");
}
