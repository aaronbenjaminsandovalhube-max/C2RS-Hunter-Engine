use super::support::{info, setup, weapon_ticks};
use crate::dino::{ai, Character, Species};
use crate::game::survival::tuning;
use crate::game::{
    dangerous, Arena, GameEvent, Hunt, HuntInput, SurvivalKind, SurvivalOptions, WaveList,
    WeaponState, MAX_HEALTH, WAVE_HEALTH,
};
#[cfg(not(feature = "std"))]
use alloc::{string::String, vec, vec::Vec};
use c2_formats::car::Car;

#[test]
fn variant_replacements_and_survival_waves_use_the_same_selector() {
    use crate::dino::variants::Variant;
    let (area, mut hunt, car) = setup(false);
    let mut sp = Species::new(info(ai::VELO), &car);
    sp.hunt_price = Some(20);
    hunt.herd.species[1] = sp.clone();
    hunt.herd.species.push(sp);
    hunt.herd.species[1].variant = Some(Variant {
        owner: 1,
        token: 11,
        skin: String::new(),
        choices: vec![(1, 0.0), (2, 1.0)],
        registry: false,
        own_spawns: false,
    });
    hunt.herd.species[2].variant = Some(Variant {
        owner: 1,
        token: 12,
        skin: String::new(),
        choices: vec![],
        registry: false,
        own_spawns: false,
    });
    hunt.herd.chars.clear();
    hunt.add_secondary_one(&area, 1);
    assert_eq!(hunt.herd.chars.len(), 1);
    assert_eq!(hunt.herd.chars[0].ctype, 2);
    let opts = SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 4);
    assert_eq!(
        opts.roster,
        [(1, 20)],
        "members must not multiply the roster"
    );
    hunt.start_survival(&area, opts);
    hunt.survival.as_mut().expect("survival").rest_ms = 0;
    hunt.survival_step(&area, 10, &mut Vec::new());
    assert!(!hunt.herd.chars.is_empty());
    assert!(hunt.herd.chars.iter().all(|c| c.ctype == 2));
}

#[test]
fn budget_survival_filters_rosters_and_spends_without_touching_hunter_points() {
    let (area, mut hunt, car) = setup(false);
    for (name, file, cost) in [
        ("Chasmosaurus", "chasmosa.car", 18.0),
        ("Velociraptor", "velo2.car", 25.0),
        ("Mod raptor", "mods/raptor.car", 12.0),
        ("Free raptor", "free.car", 0.0),
        ("Broken raptor", "broken.car", -1.0),
    ] {
        let mut i = info(ai::VELO);
        i.name = name.into();
        i.file = file.into();
        i.base_score = 999.0;
        let mut sp = Species::new(i, &car);
        sp.hunt_price = Some(cost as i32);
        hunt.herd.species.push(sp);
    }
    let classic = SurvivalOptions::pick(&hunt, SurvivalKind::Classic, 6);
    assert_eq!(classic.roster, [(2, 18), (3, 25)]);
    let modded = SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 6);
    assert_eq!(modded.roster, [(2, 18), (3, 25), (4, 12), (5, 0)]);
    // Hardcore's waves are Modded's (only the night and the kit differ).
    let hardcore = SurvivalOptions::pick(&hunt, SurvivalKind::Hardcore, 6);
    assert_eq!(hardcore.roster, modded.roster);
    assert!(SurvivalKind::Hardcore.endless_night() && !SurvivalKind::Modded.endless_night());
    assert!(!SurvivalKind::ALL.contains(&SurvivalKind::Hardcore));
    assert!(classic.budget_ready());
    assert_eq!(classic.initial_budget(), 36);
    assert_eq!(modded.initial_budget(), 10);
    hunt.room.score = 987;
    hunt.start_survival(&area, classic);
    // Budget waves retain the mobile arena and face its fixed approach.
    assert!((hunt.player.x - 89330.13).abs() <= 128.0);
    assert!((hunt.player.z - 65388.617).abs() <= 128.0);
    assert!(hunt.player.alpha < 0.0);
    assert!(hunt.herd.chars.is_empty());
    let mut events = Vec::new();
    hunt.survival.as_mut().unwrap().rest_ms = 0;
    hunt.survival_step(&area, 10, &mut events);
    assert_eq!(hunt.wave(), 1);
    assert!((1..=2).contains(&hunt.herd.chars.len()));
    assert!(hunt.herd.chars.iter().all(|c| matches!(c.ctype, 2 | 3)));
    assert!(hunt
        .herd
        .chars
        .iter()
        .all(|c| (c.pos[0] - 84069.125).abs() <= 3000.0
            && (c.pos[2] - 45230.77).abs() <= 2000.0
            && c.pos[2] < hunt.player.z));
    assert_eq!(hunt.room.score, 987);
    // A starting budget below the automatic one is raised to it: the first
    // wave is always bought.
    hunt.herd.chars.clear();
    let s = hunt.survival.as_mut().unwrap();
    s.wave = 0;
    s.rest_ms = 0;
    s.opts.roster = vec![(3, 31)];
    s.opts.starting_budget = 30;
    assert_eq!(s.opts.initial_budget(), 62);
    assert!(s.opts.budget_ready());
    hunt.survival_step(&area, 10, &mut events);
    assert_eq!(hunt.wave(), 1);
    assert!(!hunt.herd.chars.is_empty());
    // An empty roster never starts a wave or silently skips a round.
    hunt.herd.chars.clear();
    let s = hunt.survival.as_mut().unwrap();
    s.wave = 0;
    s.rest_ms = 0;
    s.opts.roster.clear();
    assert!(!s.opts.budget_ready());
    hunt.survival_step(&area, 10, &mut events);
    assert_eq!(hunt.wave(), 0);
    assert!(hunt.herd.chars.is_empty());
}

/// The handoff's case: a pack locks 50 points and the cheapest attacker
/// costs 150. The survival starts with the automatic 300; a higher
/// configured budget is kept.
#[test]
fn survival_starting_budget_never_falls_below_the_automatic_one() {
    let opts = |starting_budget| SurvivalOptions {
        roster: vec![(2, 150), (3, 360), (4, 1500)],
        starting_budget,
        max_wave: 6,
        ..Default::default()
    };
    assert_eq!(opts(0).initial_budget(), 300);
    assert_eq!(opts(50).initial_budget(), 300);
    assert!(opts(50).budget_ready());
    assert_eq!(opts(400).initial_budget(), 400);
    assert_eq!(opts(400).wave_budget(2), 440);
    // Free animals: the automatic minimum is ten.
    let free = SurvivalOptions {
        roster: vec![(2, 0)],
        starting_budget: 5,
        max_wave: 6,
        ..Default::default()
    };
    assert_eq!(free.initial_budget(), 10);
}

#[test]
fn budget_survival_requires_a_working_dialect_attack() {
    let (_, mut hunt, car) = setup(false);
    let mut i = info(ai::VELO);
    i.base_score = 18.0;
    let mut sp = Species::new(i, &car);
    sp.hunt_price = Some(18);
    sp.mee = Some(alloc::boxed::Box::new(crate::dino::mee::MeeInfo {
        ai: ai::VELO,
        kill_dist: 0,
        run_speed: 0.8,
        ..crate::dino::mee::MeeInfo::new(ai::VELO)
    }));
    hunt.herd.species.push(sp);
    assert!(!SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 6).budget_ready());
    hunt.herd.species[2].mee.as_mut().unwrap().kill_dist = 25;
    assert!(SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 6).budget_ready());
    hunt.herd.species[2].ani_time.clear();
    assert!(!SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 6).budget_ready());
}

#[test]
fn survival_sends_growing_waves_and_awards_no_trophies() {
    let (area, mut hunt, car) = setup(false);
    hunt.herd.species.push(Species::new(info(ai::VELO), &car));
    assert!(dangerous(&hunt.herd.species[2]) && !dangerous(&hunt.herd.species[1]));
    hunt.start_survival(
        &area,
        SurvivalOptions {
            roster: vec![(2, 0)],
            max_wave: 3,
            arena: open_arena(),
            ..Default::default()
        },
    );
    // Even plant-eaters go: only the wave roster may populate survival.
    assert!(hunt.herd.chars.is_empty());
    hunt.add_secondary_one(&area, 1);
    assert!(
        hunt.herd.chars.is_empty(),
        "no ambient replacements in survival"
    );
    let cars = [None, Some(&car), Some(&car)];
    let mut out = Vec::new();
    let wave = |hunt: &Hunt, n: u32| hunt.herd.chars.iter().filter(|c| c.wave == n).count();
    let run = |hunt: &mut Hunt, ms: i32, out: &mut Vec<GameEvent>| {
        for _ in 0..ms / 10 {
            hunt.tick(&area, &cars, &HuntInput::default(), 10, out);
        }
    };
    run(&mut hunt, 600, &mut out);
    assert_eq!((hunt.wave(), wave(&hunt, 1)), (1, 3));
    assert!(out
        .iter()
        .any(|e| matches!(e, GameEvent::Message(m) if m.starts_with("Wave 1"))));
    for c in hunt.herd.chars.iter().filter(|c| c.wave == 1) {
        assert!(c.aware_hunter && c.state != 0);
        assert!(
            (1..=WAVE_HEALTH).contains(&c.health),
            "a shotgun blast kills"
        );
        assert!(open_arena().spawn[1] - c.pos[2] <= 1024.0, "from the box");
    }
    // Killed: logged, but no score, trophy or ship.
    while let Some(i) = hunt
        .herd
        .chars
        .iter()
        .position(|c| c.wave == 1 && c.health > 0)
    {
        hunt.debug_bag(&area, i, &mut out);
    }
    assert_eq!((hunt.kills.len(), hunt.room.score), (3, 0));
    assert!(hunt.ship.tasks.is_empty() && hunt.room.bodies.iter().all(|b| b.ctype == 0));
    // The next wave (capped at 3) replaces the fallen; health is back.
    hunt.health = 1000;
    run(&mut hunt, 2100, &mut out);
    assert_eq!((hunt.wave(), wave(&hunt, 1), wave(&hunt, 2)), (2, 0, 3));
    assert_eq!(hunt.health, MAX_HEALTH);
}

#[test]
fn box_survival_waves_keep_to_the_ravine_floor() {
    let (mut area, mut hunt, car) = setup(false);
    // High ground everywhere, a ravine floor (cells x 380..400) running
    // from the spawn box (z ~ 400) down to the hunter (z ~ 500).
    for z in 0..1024 {
        for x in 0..1024 {
            let floor = (380..400).contains(&x) && (360..540).contains(&z);
            area.map.height[z * 1024 + x] = if floor { 10 } else { 60 };
        }
    }
    let mut i = info(ai::CHASM);
    i.name = "Chasmosaurus".into();
    hunt.herd.species.push(Species::new(i, &car));
    let arena = Arena {
        hunter: [390.0 * 256.0, 500.0 * 256.0],
        spawn: [390.0 * 256.0, 400.0 * 256.0, 1000.0, 1000.0],
        ..Arena::ravine()
    };
    hunt.start_survival(&area, priced(3, arena));
    let cars = [None, Some(&car), Some(&car)];
    let mut out = Vec::new();
    for _ in 0..60 {
        hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    }
    let i = hunt
        .herd
        .chars
        .iter()
        .position(|c| c.wave == 1)
        .expect("a wave");
    let on_floor = |c: &Character| (380.0 * 256.0..400.0 * 256.0).contains(&c.pos[0]);
    assert!(on_floor(&hunt.herd.chars[i]));
    // Pushed up the wall: back on the floor next step.
    hunt.herd.chars[i].pos[0] = 420.0 * 256.0;
    hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    assert!(
        on_floor(&hunt.herd.chars[i]),
        "{}",
        hunt.herd.chars[i].pos[0] / 256.0
    );
}

#[test]
fn survival_waves_start_by_the_hunter_not_up_a_mountain() {
    let (mut area, mut hunt, car) = setup(false);
    // The box's west half a plateau far above the hunter.
    for z in 0..1024 {
        for x in 0..388 {
            area.map.height[z * 1024 + x] = 250;
        }
    }
    let mut i = info(ai::CHASM);
    i.name = "Chasmosaurus".into();
    hunt.herd.species.push(Species::new(i, &car));
    let arena = Arena {
        hunter: [100_000.0, 100_000.0],
        spawn: [100_000.0, 106_000.0, 2000.0, 500.0],
        ..Arena::ravine()
    };
    hunt.start_survival(&area, priced(6, arena));
    let cars = [None, Some(&car), Some(&car)];
    let mut out = Vec::new();
    for _ in 0..60 {
        hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    }
    let wave: Vec<&Character> = hunt.herd.chars.iter().filter(|c| c.wave == 1).collect();
    assert_eq!(wave.len(), 6);
    assert!(
        wave.iter().all(|c| c.pos[0] >= 388.0 * 256.0),
        "none on the plateau"
    );
}

#[test]
fn blocked_budget_survival_box_never_falls_back_behind_the_hunter_or_skips_a_wave() {
    let (mut area, mut hunt, car) = setup(false);
    // Entire spawn box is on a plateau with no route down to the hunter's
    // pocket, and the rest is sea: no other arena to fit
    // (`Arena::fitted`), so the blocked one stays.
    for z in 0..1024 {
        for x in 0..1024 {
            let i = z * 1024 + x;
            if (370..388).contains(&x) && (390..410).contains(&z) {
                area.map.height[i] = 250;
            } else if !((396..=404).contains(&x) && (396..=404).contains(&z)) {
                area.map.flags[i] |= crate::area::cell_flags::WATER;
                area.map.water[i] = 0;
                area.map.height[i] = 0;
            }
        }
    }
    hunt.herd.species.push(Species::new(info(ai::ALLO), &car));
    hunt.start_survival(
        &area,
        SurvivalOptions {
            max_wave: 3,
            roster: vec![(2, 18)],
            arena: Arena {
                hunter: [400.0 * 256.0, 400.0 * 256.0],
                spawn: [380.0 * 256.0, 400.0 * 256.0, 512.0, 512.0],
                first_ms: 0,
                rest_ms: 100,
                ..Arena::ravine()
            },
            ..Default::default()
        },
    );
    let mut out = Vec::new();
    for _ in 0..25 {
        hunt.tick(
            &area,
            &[None, Some(&car), Some(&car)],
            &HuntInput::default(),
            10,
            &mut out,
        );
    }
    assert!(
        hunt.herd.chars.is_empty(),
        "no ring fallback outside the box"
    );
    assert_eq!(hunt.wave(), 0, "blocked first wave remains pending");
    assert!(out
        .iter()
        .any(|e| matches!(e, GameEvent::Message(m) if m.contains("spawn blocked"))));
    let before = (hunt.player.x, hunt.player.z);
    let input = HuntInput {
        controls: crate::player::Controls {
            strafe_right: true,
            ..Default::default()
        },
        ..Default::default()
    };
    for _ in 0..20 {
        hunt.tick(&area, &[None, Some(&car), Some(&car)], &input, 10, &mut out);
    }
    assert_ne!(
        (hunt.player.x, hunt.player.z),
        before,
        "survival still allows dodging"
    );
}

#[test]
fn survival_menu_prices_override_scores_and_roamers_use_their_ai_donor() {
    use c2_formats::{menu_txt::MenuData, res_txt::ResTxt};
    let (_, mut hunt, car) = setup(false);
    let menu = MenuData::from_res(&ResTxt::parse(
        "characters {\n{\n name = 'First'\n ai = 15\n price = 3\n}\n{\n name = 'Second'\n ai = 15\n price = 4\n}\n}\nprices {\n dino = 50\n dino = 100\n survival_start = 150\n}\n"
    ).unwrap());
    assert_eq!(menu.survival_budget, 150);
    for slot in [0, 1, -1] {
        let mut i = info(ai::VELO);
        i.base_score = 999.0;
        let mut sp = Species::new(i, &car);
        sp.tuning.menu_slot = Some(slot);
        hunt.herd.species.push(sp);
    }
    crate::game::price_species(&mut hunt.herd.species, &menu);
    assert_eq!(hunt.herd.species[2].hunt_price, Some(50));
    assert_eq!(hunt.herd.species[3].hunt_price, Some(100));
    assert_eq!(hunt.herd.species[4].hunt_price, Some(50));
    let mut opts = SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 6);
    assert_eq!(opts.roster, [(2, 50), (3, 100), (4, 50)]);
    assert_eq!(opts.initial_budget(), 100);
    assert_eq!(opts.wave_budget(2), 110);
    opts.starting_budget = menu.survival_budget;
    assert_eq!(opts.wave_budget(1), 150);
    assert_eq!(opts.wave_budget(2), 165);
    opts.starting_budget = 20;
    assert_eq!(opts.initial_budget(), 100);
    assert!(opts.budget_ready());
}

#[test]
fn survival_free_animals_keep_their_price_and_are_bounded_by_wave_cap() {
    let (area, mut hunt, car) = setup(false);
    let mut sp = Species::new(info(ai::VELO), &car);
    sp.hunt_price = Some(0);
    hunt.herd.species.push(sp);
    let opts = SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 3);
    assert_eq!(opts.initial_budget(), 10);
    assert!(opts.budget_ready());
    hunt.start_survival(&area, opts);
    hunt.survival.as_mut().unwrap().rest_ms = 0;
    hunt.survival_step(&area, 10, &mut Vec::new());
    assert_eq!(hunt.wave(), 1);
    assert_eq!(hunt.herd.chars.len(), 3);
}

/// The fixed list's five stock animals, priced: character types 2
/// (Chasmosaurus) to 6 (Ceratosaurus).
fn stock_five(hunt: &mut Hunt, car: &Car) {
    for (name, file, ai_id) in [
        ("Chasmosaurus", "chasmosa.car", ai::CHASM),
        ("Allosaurus", "allo.car", ai::ALLO),
        ("Velociraptor", "velo2.car", ai::VELO),
        ("Spinosaurus", "spino.car", ai::SPINO),
        ("Ceratosaurus", "cerato1.car", ai::CERAT),
    ] {
        let mut i = info(ai_id);
        i.name = name.into();
        i.file = file.into();
        let mut sp = Species::new(i, car);
        sp.hunt_price = Some(10);
        hunt.herd.species.push(sp);
    }
}

#[test]
fn the_fixed_wave_list_comes_in_order_and_its_bodies_sink_away() {
    let (area, mut hunt, car) = setup(false);
    stock_five(&mut hunt, &car);
    let mut opts = SurvivalOptions::pick(&hunt, SurvivalKind::Classic, 12);
    assert_eq!(opts.cast, [Some(2), Some(3), Some(4), Some(5), Some(6)]);
    assert!(opts.direct_waves && opts.classic_hunter);
    assert_eq!(opts.waves, WaveList::Budget, "budget waves by default");
    opts.waves = WaveList::Fixed;
    opts.arena = open_arena();
    assert!(opts.budget_ready());
    hunt.start_survival(&area, opts);
    let cars = [Some(&car); 7];
    let mut out = Vec::new();
    let mut waves: Vec<Vec<usize>> = Vec::new();
    // Every wave shot down as it comes, for 13 s.
    for t in 1..=1300 {
        hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
        let n = hunt.wave();
        if n as usize > waves.len() {
            let w = hunt.herd.chars.iter().filter(|c| c.wave == n);
            waves.push(w.map(|c| c.ctype).collect());
            assert!(hunt
                .herd
                .chars
                .iter()
                .filter(|c| c.wave == n)
                .all(|c| c.direct_wave && c.state != 0 && c.afraid_time == tuning::ALERT_MS));
        }
        while let Some(i) = hunt
            .herd
            .chars
            .iter()
            .position(|c| c.wave > 0 && c.health > 0)
        {
            hunt.debug_bag(&area, i, &mut out);
        }
        // Wave 1 fell at 0.5 s: on the ground at 4 s, sunk 4 s later.
        let sunk = |hunt: &Hunt| {
            let c = hunt.herd.chars.iter().find(|c| c.wave == 1)?;
            Some(area.land_height(c.pos[0], c.pos[2]) - c.pos[1])
        };
        if t == 400 {
            assert!(sunk(&hunt).is_some_and(|d| d.abs() < 1.0));
        }
        if t == 850 {
            assert!(sunk(&hunt).is_some_and(|d| (d - 512.0).abs() < 8.0));
        }
    }
    assert_eq!(
        waves[..5],
        [
            vec![2, 2],
            vec![2, 2, 2],
            vec![2, 2, 3],
            vec![2, 2, 3, 3],
            vec![2, 2, 3, 4]
        ]
    );
    // One every 2 s from 0.5 s.
    assert_eq!(hunt.wave(), 7);
    assert!(out
        .iter()
        .any(|e| matches!(e, GameEvent::Message(m) if m == "Wave 1")));
    assert!(hunt.herd.chars.iter().all(|c| c.wave != 1), "gone at 12 s");
    assert!(hunt.herd.chars.iter().any(|c| c.wave == 2));
}

#[test]
fn direct_waves_come_from_afar_straight_through_a_wall() {
    let (mut area, mut hunt, car) = setup(false);
    stock_five(&mut hunt, &car);
    // The box 92 cells off (beyond every hunter's give-up distance), a
    // steep no-way wall across the way, with room round it.
    let arena = Arena {
        hunter: [512.0 * 256.0, 512.0 * 256.0],
        spawn: [512.0 * 256.0, 420.0 * 256.0, 512.0, 512.0],
        ..Arena::ravine()
    };
    for z in 440..=441 {
        for x in 490..=534 {
            let i = crate::area::idx(x, z);
            area.map.height[i] = 200;
            area.map.flags[i] |= crate::area::cell_flags::NO_WAY;
        }
    }
    let mut opts = SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 12);
    // Chasmosaurus and Velociraptor.
    opts.roster = vec![(2, 10), (4, 10)];
    opts.starting_budget = 20;
    opts.arena = arena;
    hunt.start_survival(&area, opts);
    assert_eq!(hunt.survival.as_ref().map(|s| s.opts.arena), Some(arena));
    let cars = [Some(&car); 7];
    let mut out = Vec::new();
    for _ in 0..850 {
        hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    }
    let wave: Vec<&Character> = hunt.herd.chars.iter().filter(|c| c.wave == 1).collect();
    assert_eq!(wave.len(), 2);
    for c in wave {
        assert!(
            c.pos[2] > 442.0 * 256.0,
            "through the wall: {}",
            c.pos[2] / 256.0
        );
        assert!(c.state != 0 && c.afraid_time > tuning::ALERT_MS - 10_000);
        assert_eq!((c.tgx, c.tgz), (hunt.player.x, hunt.player.z));
    }
}

#[test]
fn the_classic_hunter_starts_ready_cannot_jump_and_shoots_through_hills() {
    let (mut area, mut hunt, car) = setup(false);
    hunt.start_survival(
        &area,
        SurvivalOptions {
            direct_waves: true,
            classic_hunter: true,
            unlimited: true,
            ..Default::default()
        },
    );
    // The ravine's spot and view, the weapon in hand.
    let p = &hunt.player;
    assert_eq!((p.x, p.z), (89330.13, 65388.617));
    assert_eq!(
        (p.alpha, p.beta),
        (tuning::HUNTER_ALPHA, tuning::HUNTER_BETA)
    );
    assert_eq!(hunt.weapons.state, WeaponState::Ready);
    // A narrower view: 0.72 of the angle.
    let half = |zoom: f32| libm::atanf(0.6 / zoom);
    assert!((half(hunt.view_zoom()) - 0.72 * half(1.0)).abs() < 1e-4);
    assert_eq!(hunt.zoom(), 1.0);
    let (da, db) = hunt.weapon_sway();
    assert!(da.abs() <= 0.001 && db.abs() <= 0.0005);
    // No jumping.
    let y = hunt.player.y;
    let jump = HuntInput {
        controls: crate::player::Controls {
            jump: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut out = Vec::new();
    for _ in 0..30 {
        hunt.tick(&area, &[None, Some(&car)], &jump, 10, &mut out);
    }
    assert!((hunt.player.y - y).abs() < 1.0);
    assert!(!out
        .iter()
        .any(|e| matches!(e, GameEvent::Player(crate::player::PlayerEvent::Jump))));
    // An animal 3000 ahead, a hill half way: Classic's rounds
    // go through the hill, hit three times as hard and spend nothing.
    hunt.player.beta = 0.0;
    let (sa, ca) = hunt.player.alpha.sin_cos();
    let (hx, hz) = (hunt.player.x, hunt.player.z);
    let ahead = |d: f32| (hx + sa * d, hz - ca * d);
    let (x, z) = ahead(3000.0);
    let mut c = Character {
        ctype: 1,
        alpha: crate::dino::PI / 2.0 + hunt.player.alpha,
        pos: [x, area.land_height(x, z), z],
        ..Default::default()
    };
    c.reset(&hunt.herd.species[1], &mut hunt.rng, 128);
    (c.wave, c.health) = (1, 18);
    hunt.herd.chars.push(c);
    let (x, z) = ahead(1500.0);
    let (cx, cz) = ((x / 256.0) as usize, (z / 256.0) as usize);
    for dz in 0..3 {
        for dx in 0..3 {
            area.map.height[crate::area::idx(cx + dx - 1, cz + dz - 1)] = 60;
        }
    }
    let cars = [Some(&car), Some(&car)];
    let fire = HuntInput {
        fire: true,
        ..Default::default()
    };
    let left = hunt.weapons.shots_left[0];
    let mut ev = Vec::new();
    weapon_ticks(&mut hunt, &area, &cars, fire, 1, &mut ev);
    assert_eq!(hunt.herd.chars[0].health, 18 - 3 * 4, "rifle power 4, x3");
    assert_eq!(hunt.weapons.shots_left[0], left);
    // Without them, the hill stops the round.
    hunt.survival.as_mut().unwrap().opts.classic_hunter = false;
    weapon_ticks(&mut hunt, &area, &cars, HuntInput::default(), 50, &mut ev);
    ev.clear();
    weapon_ticks(&mut hunt, &area, &cars, fire, 1, &mut ev);
    assert!(ev.iter().any(|e| matches!(
        e,
        GameEvent::Impact {
            hit: crate::trace::Hit::Ground,
            ..
        }
    )));
    assert_eq!(hunt.herd.chars[0].health, 6);
    assert_eq!(hunt.weapons.shots_left[0], left - 1);
}

/// Flat test ground: the hunter in the middle, the box 16 cells north.
fn open_arena() -> Arena {
    Arena {
        hunter: [512.0 * 256.0, 512.0 * 256.0],
        spawn: [512.0 * 256.0, 496.0 * 256.0, 512.0, 512.0],
        ..Arena::ravine()
    }
}

/// Every wave animal (character type 2) free, up to `max_wave` a wave.
fn priced(max_wave: usize, arena: Arena) -> SurvivalOptions {
    SurvivalOptions {
        roster: vec![(2, 0)],
        max_wave,
        arena,
        unlimited: true,
        ..Default::default()
    }
}

#[test]
fn survival_is_held_on_mount_ravan_or_the_last_listed_area() {
    use crate::game::survival_area;
    let stock = ["AREA1", "AREA2", "AREA3", "AREA4", "area5", "AREA6"];
    assert_eq!(survival_area(&stock, true), Some(4), "Mount Ravan");
    // A standalone game (no stock animals): its own last map.
    assert_eq!(survival_area(&stock, false), Some(5));
    assert_eq!(
        survival_area(&["AREA1", "AREA2"], true),
        Some(1),
        "no AREA5"
    );
    assert_eq!(survival_area::<&str>(&[], true), None);
}

#[test]
fn survival_hunts_with_the_shotgun_or_the_third_weapon() {
    use crate::game::survival_weapon;
    let stock = [
        ("Pistol", "pistol.car"),
        ("Rifle", "rifle.car"),
        ("Shotgun", "shotgun.car"),
    ];
    assert_eq!(survival_weapon(&stock), Some(2));
    let renamed = [("Boomstick", "WEAPONS/SHOTGUN.CAR"), ("Rifle", "rifle.car")];
    assert_eq!(survival_weapon(&renamed), Some(0), "by its model");
    let named = [("Bow", "bow.car"), ("shotgun ", "pump.car")];
    assert_eq!(survival_weapon(&named), Some(1), "by its name");
    let other = [
        ("Bow", "bow.car"),
        ("Rifle", "rifle.car"),
        ("Blaster", "blaster.car"),
        ("Laser", "laser.car"),
    ];
    assert_eq!(survival_weapon(&other), Some(2), "the third");
    assert_eq!(survival_weapon(&other[..2]), Some(1), "fewer: the last");
    assert_eq!(survival_weapon(&[]), None);
}

/// Wave 1 comes on each of the original game's maps, objects and all
/// (`C2_ORIGINAL_HUNTDAT`; skipped without it).
#[cfg(feature = "std")]
#[test]
fn survival_wave_spawns_on_every_original_map() {
    use crate::area::{Area, TimeOfDay};
    let Ok(root) = std::env::var("C2_ORIGINAL_HUNTDAT") else {
        return;
    };
    for n in 1..=6 {
        let path = |ext: &str| std::path::Path::new(&root).join(format!("AREAS/AREA{n}.{ext}"));
        let (Ok(m), Ok(r)) = (std::fs::read(path("MAP")), std::fs::read(path("RSC"))) else {
            continue;
        };
        let area = Area::new(
            c2_formats::map::parse(&m).unwrap(),
            c2_formats::rsc::parse(&r).unwrap(),
            TimeOfDay::Day,
        );
        let (_, mut hunt, car) = setup(false);
        let mut i = info(ai::CHASM);
        i.name = "Chasmosaurus".into();
        hunt.herd.species.push(Species::new(i, &car));
        hunt.start_survival(&area, priced(3, Arena::ravine()));
        let cars = [None, Some(&car), Some(&car)];
        let mut out = Vec::new();
        for _ in 0..60 {
            hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
        }
        assert!(
            hunt.herd.chars.iter().any(|c| c.wave == 1),
            "AREA{n}: no wave animal placed"
        );
    }
}

/// Direct waves on Mount Ravan, objects and all
/// (`C2_ORIGINAL_HUNTDAT`; skipped without it): wave 1's Chasmosaurs come
/// straight from the box to the hunter, over ground the engine's own
/// collision would refuse, and get him.
#[cfg(feature = "std")]
#[test]
fn direct_waves_reach_the_hunter_on_mount_ravan() {
    use crate::area::{Area, TimeOfDay};
    let Ok(root) = std::env::var("C2_ORIGINAL_HUNTDAT") else {
        return;
    };
    let path = |ext: &str| std::path::Path::new(&root).join(format!("AREAS/AREA5.{ext}"));
    let (Ok(m), Ok(r)) = (std::fs::read(path("MAP")), std::fs::read(path("RSC"))) else {
        return;
    };
    let area = Area::new(
        c2_formats::map::parse(&m).unwrap(),
        c2_formats::rsc::parse(&r).unwrap(),
        TimeOfDay::Day,
    );
    let (_, mut hunt, car) = setup(false);
    stock_five(&mut hunt, &car);
    let mut opts = SurvivalOptions::pick(&hunt, SurvivalKind::Classic, 12);
    opts.waves = WaveList::Fixed;
    hunt.start_survival(&area, opts);
    assert_eq!(
        hunt.survival.as_ref().map(|s| s.opts.arena),
        Some(Arena::ravine())
    );
    let cars = [Some(&car); 7];
    let mut out = Vec::new();
    let mut refused = 0;
    let mut ms = 0;
    while hunt.death.is_none() && ms < 30_000 {
        hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
        ms += 10;
        for c in hunt
            .herd
            .chars
            .iter()
            .filter(|c| c.wave == 1 && c.health > 0)
        {
            let mut p = c.pos;
            if crate::dino::check_place_collision(&area, &mut p, true, true) {
                refused += 1;
            }
        }
    }
    let by = hunt
        .death
        .and_then(|d| d.killer)
        .and_then(|i| hunt.herd.chars.get(i));
    std::println!(
        "Mount Ravan: wave 1 got the hunter at {ms} ms; {refused} steps on refused ground"
    );
    assert!(by.is_some_and(|c| c.wave == 1 && c.ctype == 2), "{ms} ms");
    assert!(
        refused > 0,
        "nothing in the way: no test of passing through"
    );
}
