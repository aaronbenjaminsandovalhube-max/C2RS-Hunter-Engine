use super::support::{info, setup, weapon_ticks};
use crate::dino::{ai, Character, Species};
use crate::game::survival::tuning;
use crate::game::{
    dangerous, Arena, GameEvent, Hunt, HuntInput, SurvivalKind, SurvivalOptions, WaveList,
    WaveSetup, WeaponState, MAX_HEALTH, WAVE_HEALTH,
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
    let mut classic = SurvivalOptions::pick(&hunt, SurvivalKind::Classic, 6);
    // The budget's logic, on Classic's roster (Classic's own waves are scripted).
    classic.waves = WaveList::Budget;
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

/// The launcher's animals scope for Modded and Hardcore: the stock
/// animals, the installed non-stock ones, or both; Classic ignores it.
#[test]
fn the_animals_scope_picks_stock_modded_or_both() {
    use c2_formats::rules::SurvivalAnimals;
    let (_, mut hunt, car) = setup(false);
    for (name, file) in [
        ("Chasmosaurus", "chasmosa.car"),
        ("Velociraptor", "velo2.car"),
        ("Mod raptor", "mods/raptor.car"),
        ("Velociraptor", "mods/velo2.car"),
    ] {
        let mut i = info(ai::VELO);
        i.name = name.into();
        i.file = file.into();
        let mut sp = Species::new(i, &car);
        sp.hunt_price = Some(15);
        hunt.herd.species.push(sp);
    }
    let pick = |kind, animals| {
        let setup = WaveSetup {
            animals,
            ..WaveSetup::default()
        };
        let o = SurvivalOptions::pick_with(&hunt, kind, 6, &setup);
        o.roster.iter().map(|&(i, _)| i).collect::<Vec<_>>()
    };
    let modded = SurvivalKind::Modded;
    assert_eq!(pick(modded, SurvivalAnimals::Vanilla), [2, 3]);
    assert_eq!(pick(modded, SurvivalAnimals::Modded), [4, 5]);
    assert_eq!(pick(modded, SurvivalAnimals::Both), [2, 3, 4, 5]);
    assert_eq!(
        pick(SurvivalKind::Hardcore, SurvivalAnimals::Modded),
        [4, 5]
    );
    // The default (an old rules file) is today's Modded roster.
    let old = SurvivalOptions::pick(&hunt, modded, 6);
    assert_eq!(old.roster.len(), 4);
    assert_eq!(old.waves, WaveList::Budget);
    for animals in SurvivalAnimals::ALL {
        assert_eq!(pick(SurvivalKind::Classic, animals), [2, 3]);
    }
}

/// Modded and Hardcore follow the instance's waves file by name (modded
/// animals included), the built-in list without one; Classic never reads
/// the file.
#[test]
fn scripted_modded_waves_follow_the_file_by_name() {
    use c2_formats::rules::{SurvivalAnimals, SurvivalSetup, SurvivalWaves};
    let (area, mut hunt, car) = setup(false);
    stock_five(&mut hunt, &car);
    let mut i = info(ai::VELO);
    (i.name, i.file) = ("Mod Raptor".into(), "mods/raptor.car".into());
    let mut sp = Species::new(i, &car);
    sp.hunt_price = Some(10);
    hunt.herd.species.push(sp);
    let rules = SurvivalSetup {
        waves: SurvivalWaves::Scripted,
        ..SurvivalSetup::default()
    };
    let file = "; mine\nmod raptor x2, Unicorn\nUnicorn\nALLOSAURUS\n";
    let setup = WaveSetup::new(&rules, Some(file));
    let o = SurvivalOptions::pick_with(&hunt, SurvivalKind::Modded, 8, &setup);
    assert_eq!(o.waves, WaveList::Scripted);
    assert_eq!(o.script, [vec![7, 7], vec![3]], "unknown names skipped");
    assert!(o.budget_ready() && !o.classic_hunter);
    // Without a file: the built-in list, by name.
    let builtin = SurvivalOptions::pick_with(
        &hunt,
        SurvivalKind::Hardcore,
        8,
        &WaveSetup::new(&rules, None),
    );
    assert_eq!(builtin.script.len(), 20);
    assert_eq!(builtin.script[0], [2, 2]);
    // Classic keeps its list whatever the file says.
    let classic = SurvivalOptions::pick_with(&hunt, SurvivalKind::Classic, 8, &setup);
    assert_eq!(classic.script, builtin.script);
    // A scope with none of the file's animals: nothing to send.
    let vanilla = WaveSetup {
        animals: SurvivalAnimals::Modded,
        script: Some(c2_formats::survival_waves::parse("Allosaurus\n")),
        ..setup.clone()
    };
    let none = SurvivalOptions::pick_with(&hunt, SurvivalKind::Modded, 8, &vanilla);
    assert!(none.script.is_empty() && !none.budget_ready());
    // The waves come in the file's order, the last repeating.
    let mut opts = o;
    opts.arena = open_arena();
    hunt.start_survival(&area, opts);
    let mut out = Vec::new();
    for n in 1..=3u32 {
        hunt.survival.as_mut().unwrap().rest_ms = 0;
        for c in hunt.herd.chars.iter_mut() {
            c.health = 0;
            c.dead_ms = crate::dino::SUNK_MS;
        }
        hunt.survival_step(&area, 10, &mut out);
        assert_eq!(hunt.wave(), n);
        let mut kinds: Vec<usize> = hunt
            .herd
            .chars
            .iter()
            .filter(|c| c.wave == n)
            .map(|c| c.ctype)
            .collect();
        kinds.sort_unstable();
        assert_eq!(kinds, if n == 1 { vec![7, 7] } else { vec![3] });
    }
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
    assert_eq!((hunt.wave(), wave(&hunt, 2)), (2, 3));
    assert_eq!(hunt.health, MAX_HEALTH);
    // The fallen of wave 1 lie there and sink, and are gone at 12 s.
    assert_eq!(wave(&hunt, 1), 3);
    for c in hunt.herd.chars.iter_mut().filter(|c| c.wave == 1) {
        c.dead_ms = crate::dino::SUNK_MS - 10;
    }
    run(&mut hunt, 50, &mut out);
    assert_eq!(wave(&hunt, 1), 0);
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

/// Ice Age's five stock animals, the ones that stand in for Carnivores 2's.
fn ice_age_five(hunt: &mut Hunt, car: &Car) {
    for (name, file, ai_id) in [
        ("Wooly rhinoceros", "rhino.car", ai::CHASM),
        ("Smilodon", "smilo.car", ai::ALLO),
        ("Wolf", "wolf.car", ai::VELO),
        ("Bear", "bear.car", ai::SPINO),
        ("Diatryma", "diatr.car", ai::CERAT),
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
fn classic_survival_sends_ice_age_stand_ins_only_where_the_animal_is_missing() {
    // Ice Age: no Carnivores 2 animal, so the built-in list is the stand-ins'.
    let (_, mut ice, car) = setup(false);
    ice_age_five(&mut ice, &car);
    let o = SurvivalOptions::pick(&ice, SurvivalKind::Classic, 8);
    assert!(o.budget_ready(), "Classic offered implies a script");
    assert_eq!(o.script.len(), 20);
    // Wave 1 is two Chasmosaurus: two rhinoceroses.
    assert_eq!(o.script[0], [2, 2]);
    // Wave 5: two Chasmosaurus, Allosaurus, Velociraptor.
    assert_eq!(o.script[4], [2, 2, 3, 4]);
    // Stock Carnivores 2 resolves by name, as before.
    let (_, mut c2, car) = setup(false);
    stock_five(&mut c2, &car);
    let o = SurvivalOptions::pick(&c2, SurvivalKind::Classic, 8);
    assert_eq!(o.script[0], [2, 2]);
    assert_eq!(o.script[4], [2, 2, 3, 4]);
    // A pack with only some of the Carnivores 2 animals keeps those and
    // takes a stand-in just for the missing one.
    let (_, mut mixed, car) = setup(false);
    stock_five(&mut mixed, &car);
    mixed.herd.species.truncate(4);
    ice_age_five(&mut mixed, &car);
    let o = SurvivalOptions::pick(&mixed, SurvivalKind::Classic, 8);
    // Spinosaurus is missing: the bear (index 7).
    assert_eq!(o.script[8], [2, 3, 3, 7]);
    // Neither the animal nor its stand-in: still nothing, still not ready.
    let (_, mut none, car) = setup(false);
    let mut i = info(ai::TREX);
    (i.name, i.file) = ("T-Rex".into(), "tirex.car".into());
    let mut sp = Species::new(i, &car);
    sp.hunt_price = Some(10);
    none.herd.species.push(sp);
    let o = SurvivalOptions::pick(&none, SurvivalKind::Classic, 8);
    assert!(o.script.is_empty() && !o.budget_ready());
}

#[test]
fn the_fixed_wave_list_comes_in_order_and_its_bodies_sink_away() {
    let (area, mut hunt, car) = setup(false);
    stock_five(&mut hunt, &car);
    let mut opts = SurvivalOptions::pick(&hunt, SurvivalKind::Classic, 12);
    assert_eq!(opts.script.len(), 20);
    assert_eq!(opts.script[0], [2, 2]);
    assert_eq!(opts.script[19], [2, 3, 4, 4, 5, 5, 6, 3]);
    assert!(opts.classic_hunter);
    assert_eq!(opts.waves, WaveList::Scripted, "Classic follows the script");
    let modded = SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 12);
    assert_eq!(modded.waves, WaveList::Budget);
    assert!(!modded.classic_hunter);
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
            assert!(sunk(&hunt).is_some_and(|d| (d - 500.0).abs() < 8.0));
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
    opts.waves = WaveList::Scripted;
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

#[test]
fn a_survival_ends_at_once_with_its_score_and_best_score() {
    let (area, mut hunt, car) = setup(false);
    hunt.herd.species.push(Species::new(info(ai::VELO), &car));
    hunt.start_survival(
        &area,
        SurvivalOptions {
            roster: vec![(2, 0)],
            max_wave: 2,
            arena: open_arena(),
            ..Default::default()
        },
    );
    let cars = [None, Some(&car), Some(&car)];
    let mut out = Vec::new();
    for _ in 0..60 {
        hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    }
    while let Some(i) = hunt
        .herd
        .chars
        .iter()
        .position(|c| c.wave > 0 && c.health > 0)
    {
        hunt.debug_bag(&area, i, &mut out);
    }
    let score = hunt.survival_score();
    assert_eq!(score, hunt.kills.iter().map(|k| k.score).sum::<i32>());
    // Confirming the exit needs no evacuation: the next step leaves.
    hunt.press_escape();
    hunt.confirm_exit();
    hunt.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    assert_eq!(hunt.outcome(), Some(crate::game::Outcome::Exited));
    // The record keeps the best score; a lower one does not replace it.
    let weapon = |_: usize| String::from("Shotgun");
    let end = crate::game::HuntEnd {
        completed: true,
        map: "AREA1",
        area: "Delta",
        weapon: &weapon,
        best_score: 10_000,
    };
    let done = hunt.finish(&end).expect("finished");
    assert_eq!(done.summary.score, score);
    assert_eq!(done.summary.best_score, 10_000);
    let mut rec = crate::record::Record {
        best_score: 10_000,
        ..Default::default()
    };
    done.record.expect("lines").apply(&mut rec);
    assert_eq!(rec.best_score, 10_000.max(score));
}

#[test]
fn survival_is_refused_while_puppets_exist() {
    let (area, mut hunt, _) = setup(false);
    hunt.herd.set_puppet_uid(0, 5).unwrap();
    let n = hunt.herd.chars.len();
    let opts = SurvivalOptions::pick(&hunt, SurvivalKind::Modded, 4);
    let (x, z) = (hunt.player.x, hunt.player.z);
    hunt.start_survival(&area, opts);
    assert!(hunt.survival.is_none());
    assert_eq!(hunt.herd.chars.len(), n, "the puppet stays");
    assert!(hunt.herd.chars[0].puppet);
    assert_eq!((hunt.player.x, hunt.player.z), (x, z));
}
