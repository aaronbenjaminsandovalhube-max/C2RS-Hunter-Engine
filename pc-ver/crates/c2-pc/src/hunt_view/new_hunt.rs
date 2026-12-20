//! `ReInitGame`: a fresh `Hunt` (on load and on restart).

use super::*;

/// Snow for a map whose `.c2map` beside it says so (Ice Age's areas in
/// the combined game).
fn c2map_snow(map: &Path) -> Option<c2_formats::mee::Snow> {
    let stem = map.file_stem()?.to_string_lossy().to_ascii_lowercase();
    std::fs::read_dir(map.parent()?)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("c2map"))
        })
        .filter_map(|p| {
            c2_formats::menu_txt::parse_c2map(&String::from_utf8_lossy(&std::fs::read(p).ok()?))
        })
        .find(|a| a.project.eq_ignore_ascii_case(&stem))
        .filter(|a| a.snow)
        .map(|_| c2_formats::mee::Snow::ICE_AGE)
}

/// Local-ish date and time for trophy records (UTC; no timezone database).
fn local_clock() -> (i32, i32, i32, i32, i32) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y as i32,
        m as i32,
        d as i32,
        (rem / 3600) as i32,
        (rem % 3600 / 60) as i32,
    )
}

impl HuntView {
    /// `ReInitGame`: the saved trophy room is (re)loaded, the hunter put at a
    /// random landing spot and the herd placed (or the trophies, in the room).
    pub(super) fn new_hunt(
        view: &AreaView,
        species: Vec<c2_core::dino::Species>,
        infos: &[WeaponInfo],
        anims: &[c2_core::game::WeaponAnims],
        seed: u32,
        setup: &HuntSetup,
        mee: Option<&c2_formats::mee::Tables>,
    ) -> Hunt {
        Self::new_hunt_inner(view, species, infos, anims, seed, setup, mee, false)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn new_hunt_inner(
        view: &AreaView,
        species: Vec<c2_core::dino::Species>,
        infos: &[WeaponInfo],
        anims: &[c2_core::game::WeaponAnims],
        seed: u32,
        setup: &HuntSetup,
        mee: Option<&c2_formats::mee::Tables>,
        skip_herd: bool,
    ) -> Hunt {
        let area = view.area();
        let mut room = crate::save::load(&setup.game_dir, setup.reg);
        c2_core::dino::variants::remap_trophies(&species, &mut room);
        let trophy = setup.trophy();
        let mut rng = MsRand::new(seed);
        let player = if trophy {
            Player::new(
                area,
                mee.and_then(|t| t.trophy_start)
                    .or(area.trophy_start)
                    .unwrap_or((76, 70)),
            )
        } else {
            let own = setup
                .mission
                .as_ref()
                .and_then(|m| m.start_cell(area, seed));
            let cell =
                own.unwrap_or_else(|| area.landings[seed as usize % area.landings.len().max(1)]);
            Player::new(area, cell)
        };
        if trophy {
            // Which start the room used (a layout beside the map, the add-on's
            // `_RES.TXT`, or the original's cell) and where that put the hunter.
            let from = if mee.and_then(|t| t.trophy_start).is_some() {
                "_RES.TXT"
            } else if area.trophy_start.is_some() {
                "TROPHY.SPOT"
            } else {
                "default"
            };
            tracing::info!(
                "trophy room: start from {from}, hunter at ({:.0}, {:.0}, {:.0}), {} map marks, {} stand cells, {} bad object cells",
                player.x,
                player.y,
                player.z,
                area.marked_landings.len(),
                area.landings.len(),
                area.bad_object_cells
            );
        }
        let herd = if skip_herd {
            Herd {
                species,
                chars: Vec::new(),
                demo_index: None,
                skin_rng: Some(rng.fork(c2_core::dino::variants::SKIN_STREAM)),
                ..Default::default()
            }
        } else {
            place_herd(area, species, &room, &player, &mut rng, setup, mee)
        };
        if !trophy && !skip_herd {
            log_targets(&herd, setup);
        }
        let carried = if trophy {
            c2_formats::bits::Bits::NONE
        } else {
            setup.weapons
        };
        let weapons = Weapons::new(infos.to_vec(), anims.to_vec(), carried, setup.double_ammo);
        let opts = instance_options(&room.options, setup);
        let own_snow = area.snow;
        let mut hunt = Hunt::new(area, player, herd, weapons, rng, opts, room);
        if let Some(plan) = &setup.mission {
            hunt.start_mission(plan.clone());
        }
        if !trophy && setup.survival.is_none() {
            apply_instance(&mut hunt, area, setup);
        }
        // The area's snow (Ice Age).
        hunt.effects.snow = mee
            .and_then(|t| t.snow)
            .or(own_snow)
            .or_else(|| c2map_snow(&setup.map))
            .filter(|_| !trophy)
            .map(|s| c2_core::effects::Snowfall::new(s, 2000));
        if let Some(s) = &hunt.effects.snow {
            tracing::info!("snow: {} flakes", s.kind.dens);
        }
        // Survival: the waves the menu prices buy, or a script (Classic's,
        // or the instance's waves file), in Mount Ravan's ravine.
        if let Some(kind) = setup.survival {
            let waves = crate::survival_setup::wave_setup(&crate::instance_rules::get());
            let mut opts = SurvivalOptions::pick_with(&hunt, kind, SURVIVAL_MAX, &waves);
            opts.starting_budget = setup.survival_budget;
            hunt.start_survival(area, opts);
        }
        hunt.clock = local_clock();
        hunt.area_no = setup
            .map
            .file_stem()
            .and_then(|s| c2_formats::mee::area_of(&s.to_string_lossy()))
            .map_or(0, |n| n as i32);
        hunt
    }
}

/// The herd: the trophies in the room; else the dialect's spawn tables or
/// the original's placement around the hunter.
fn place_herd(
    area: &c2_core::area::Area,
    species: Vec<c2_core::dino::Species>,
    room: &c2_formats::sav::Save,
    player: &Player,
    rng: &mut MsRand,
    setup: &HuntSetup,
    mee: Option<&c2_formats::mee::Tables>,
) -> Herd {
    let o = &room.options;
    let mut herd = Herd {
        species,
        chars: Vec::new(),
        demo_index: None,
        // Registry skin draws: from the hunt's seed, apart from the main
        // sequence (docs/SPECIES-VARIANTS.md D44).
        skin_rng: Some(rng.fork(c2_core::dino::variants::SKIN_STREAM)),
        max_chars: setup.pc.hunt_chars(false),
        ..Default::default()
    };
    // Dialect games: the trophy room's spots (where trophies stand, and
    // which a kill takes).
    if let Some(t) = mee {
        herd.trophy_spots = t.trophies.clone();
    }
    // The spawn ecosystem (`_WORLD.TXT`), before anything is placed.
    if !setup.trophy() && setup.survival.is_none() {
        herd.eco = ecosystem(setup, &herd.species, area.time);
    }
    if setup.trophy() {
        herd.place_trophies(area, room, rng);
    } else if let Some(t) = mee {
        herd.place_mee(area, (player.x, player.z), rng, t, o.dens);
    } else {
        let opts = PlaceOptions {
            density: o.dens,
            opt_agres: o.agres,
            targets: setup.targets,
            max_ambient: None,
        };
        herd.place(area, (player.x, player.z), rng, opts);
    }
    tracing::info!("placed {} characters", herd.chars.len());
    herd
}

/// The instance's spawn ecosystem for the hunt's map (`None`: it has none).
fn ecosystem(
    setup: &HuntSetup,
    species: &[c2_core::dino::Species],
    time: c2_core::area::TimeOfDay,
) -> Option<c2_core::dino::eco::State> {
    let huntdat = setup.map.parent().and_then(|p| p.parent())?;
    let bytes = find_file(
        huntdat,
        c2_formats::world::PATH.trim_start_matches("HUNTDAT/"),
    )
    .and_then(|p| std::fs::read(p).ok())?;
    let stem = setup.map.file_stem()?.to_string_lossy();
    let world = c2_formats::world::World::parse(&bytes);
    let eco = c2_core::dino::eco::State::load(&world, &stem, species, time)?;
    tracing::info!(area = %stem, "spawn ecosystem on");
    Some(eco)
}

/// Logs how many of each selected target were placed (a warning for none).
fn log_targets(herd: &Herd, setup: &HuntSetup) {
    for (i, sp) in herd.species.iter().enumerate() {
        let slot = sp
            .tuning
            .menu_slot
            .or_else(|| {
                sp.mee
                    .as_ref()
                    .filter(|m| (10..30).contains(&m.ai))
                    .map(|m| m.call_no)
            })
            .unwrap_or(sp.info.ai - 10);
        if slot < 0 || !setup.targets.has(10 + slot as usize) {
            continue;
        }
        let count = herd.chars.iter().filter(|c| c.ctype == i).count();
        tracing::info!(species = %sp.info.name, model = %sp.info.file, slot, count, "hunt target placement");
        if count == 0 {
            tracing::warn!(species = %sp.info.name, "selected target has no placed animals on this map");
        }
    }
}

/// [`hunt_options`] with the instance's locks on blood and the death
/// animation, read from the game being played, so they hold however the hunt
/// was started (`play`, `hunt`, any mode).
pub(super) fn instance_options(o: &c2_formats::sav::Options, setup: &HuntSetup) -> HuntOptions {
    let mut opts = hunt_options(o, setup);
    opts.apply_content_locks(&crate::instance_rules::read(huntdat_of(setup)));
    opts
}

/// The hunt's options from the save's and the PC's settings.
fn hunt_options(o: &c2_formats::sav::Options, setup: &HuntSetup) -> HuntOptions {
    let trophy = setup.trophy();
    let half_tranq = o.tranq != 0
        && setup.pc.multi_ammo != 0
        && setup.pc.half_tranq != 0
        && setup.survival.is_none();
    let opts = HuntOptions {
        targets: setup.targets,
        // Hardcore survival hunts with the radar.
        radar: o.radar != 0 || HuntView::endless_night(setup),
        secret_radar: setup.pc.secret_radar != 0,
        opt_agres: o.agres,
        opt_sens: o.sens,
        // ctViewR: 42 + OptViewR / 8 * 2 cells; 60 in the trophy room.
        view_r: if trophy { 60 } else { 42 + o.view_r / 8 * 2 },
        render_r: 0,
        camo: o.camo != 0,
        scent: o.scent != 0,
        // Multi ammo's Half tranq splits the rounds; Full tranq is the
        // original's tranquilizer.
        tranq: o.tranq != 0 && !half_tranq,
        half_tranq,
        free_observer: setup.observer && setup.pc.advanced_observer != 0,
        observer: setup.observer,
        trophy,
        all_trophies: setup.pc.all_trophies != 0,
        score_factor: 1.0,
        dino_run_k: 1.0,
        blood: setup.pc.blood != 0,
        death_anim: setup.pc.death_anim != 0,
        afraid_every: 1,
        // The Wii U's staggered far AI is off on PC (every animal every tick).
        distant_every: 1,
        no_call_bonus: c2_formats::bits::Bits::NONE,
        notice_k: 1.0,
        stealth: false,
        teleport: setup.pc.teleport != 0,
        map_holsters: setup.pc.map_holsters != 0,
        auto_chamber: false,
        dynamic_night: None,
        night_vision_active: false,
        advanced_binoculars: setup.advanced_binoculars,
        scuba: setup.scuba,
        // An APK base turns it off by its kit (`instance_rules::sways`), which
        // the caller knows.
        rifle_sway: true,
        session: false,
    };
    let mut opts = opts;
    opts.render_r = if trophy {
        opts.view_r
    } else {
        // High-end view draws farther than this; the animals keep the
        // standard maximum (ReplaceCharacterForward places them past
        // it, which past the map's size would never succeed).
        setup
            .pc
            .render_cells(opts.view_r)
            .min(crate::settings::MAX_RENDER_CELLS)
    };
    opts
}

/// The data folder of the game `setup`'s map belongs to.
fn huntdat_of(setup: &HuntSetup) -> &Path {
    setup
        .map
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(Path::new("."))
}

/// The instance's settings on a hunt: predation (`_PREDATION.TXT`, when the
/// recipe turns it on), bounded fleeing, the secret animals' cap, then its spawn rules.
fn apply_instance(hunt: &mut Hunt, area: &c2_core::area::Area, setup: &HuntSetup) {
    let huntdat = huntdat_of(setup);
    // Advanced behavior (`_BEHAVIOR.TXT`, when the instance turns a part
    // on): awareness, and creature behavior's senses, capabilities and
    // friend and foe lists.
    let read = |path: &str| {
        find_file(huntdat, path.trim_start_matches("HUNTDAT/")).and_then(|p| std::fs::read(p).ok())
    };
    let behavior = read(c2_formats::behavior::PATH).map(|b| {
        let (file, skipped) = c2_formats::behavior::Behavior::parse_report(&b);
        for s in skipped {
            tracing::warn!("{}: {s}", c2_formats::behavior::PATH);
        }
        file
    });
    let species = &hunt.herd.species;
    hunt.herd.behavior = behavior
        .as_ref()
        .and_then(|f| c2_core::dino::behave::Rules::from_file(f, species));
    hunt.herd.awareness = behavior
        .as_ref()
        .and_then(|f| c2_core::dino::aware::Rules::from_file(f, species));
    // Predation (`_PREDATION.TXT`, when the recipe turns it on), with
    // creature behavior folded in.
    hunt.herd.predation = c2_core::dino::predation::load_with(
        read(c2_formats::predation::PATH).as_deref(),
        hunt.herd.behavior.as_deref(),
        species,
    );
    // Herding (creature behavior, phase 2): herds, juveniles, circle
    // defense and coordinated pursuit, for species that opt in.
    hunt.herd.herding = hunt.herd.behavior.as_deref().and_then(|b| {
        c2_core::dino::herding::Herding::new(
            b,
            species,
            hunt.herd.predation.as_deref().map(|p| &p.rules),
        )
    });
    // The hunter relationship (creature behavior, phase 5): species that
    // accept the hunter's quiet company.
    hunt.herd.trust = hunt.herd.behavior.as_deref().and_then(|b| {
        c2_core::dino::trust::Trust::new(
            b,
            species,
            hunt.herd.predation.as_deref().map(|p| &p.rules),
        )
    });
    for (on, what) in [
        (hunt.herd.predation.is_some(), "predation"),
        (hunt.herd.awareness.is_some(), "awareness"),
        (hunt.herd.behavior.is_some(), "creature behavior"),
        (hunt.herd.herding.is_some(), "herding"),
        (hunt.herd.trust.is_some(), "the hunter relationship"),
    ] {
        if on {
            tracing::info!("{what} on");
        }
    }
    // Bounded fleeing, when the player turned it on: the instance's limits
    // (`_FLEE.TXT`), else the built-in ones.
    hunt.herd.flee = (setup.pc.bounded_flee != 0).then(|| {
        let bytes = find_file(
            huntdat,
            c2_formats::flee::PATH.trim_start_matches("HUNTDAT/"),
        )
        .and_then(|p| std::fs::read(p).ok());
        tracing::info!("bounded fleeing on");
        c2_core::dino::flee::FleeTable::load(bytes.as_deref(), &hunt.herd.species)
    });
    let secret: Vec<bool> = (0..hunt.herd.species.len())
        .map(|ctype| {
            let c = c2_core::dino::Character {
                ctype,
                ai: hunt.herd.species[ctype].runs_as(),
                ..Default::default()
            };
            (setup.pc.secret_dinos == 0 || hunt.is_huntable(&c)) && !hunt.is_target(&c)
        })
        .collect();
    hunt.herd
        .cap_population(setup.pc.secret_dinos.max(0) as usize, |ct| secret[ct]);
    // The instance's spawn rules (`_RULES.TXT`), after the cap: its
    // extra animals always come.
    let rules = crate::instance_rules::read(huntdat);
    if !rules.is_empty() {
        let stem = setup.map.file_stem().unwrap_or_default().to_string_lossy();
        let extra = hunt.apply_spawn_rules(area, &rules, &stem);
        tracing::info!(area = %stem, extra, "instance spawn rules");
    }
    // The hardcore hunt ruleset (`hunt` lines), after the animals are set;
    // only a hunt started as a hardcore one plays it.
    if setup.hardcore {
        hunt.start_hardcore(area, &rules.hunt);
    }
    if hunt.hardcore.is_some() {
        tracing::info!("hardcore hunt ruleset on");
    }
}

#[cfg(test)]
mod content_lock_tests;

#[cfg(test)]
mod radar_lock_tests {
    use super::*;
    use crate::settings::PcSettings;
    use c2_core::game::radar::{classify, RadarInput, RadarKind};
    use c2_formats::rules::Rules;

    /// A `HUNTDAT` folder holding `rules` as `_RULES.TXT`.
    pub(super) fn huntdat(name: &str, rules: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("c2rs-radar-lock-{name}-{}", std::process::id()))
            .join("HUNTDAT");
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("_RULES.TXT"), rules).expect("rules file");
        dir
    }

    pub(super) fn setup(pc: PcSettings) -> HuntSetup {
        HuntSetup {
            game_dir: PathBuf::new(),
            map: PathBuf::from("HUNTDAT/AREAS/AREA1.MAP"),
            time: c2_core::area::TimeOfDay::Day,
            seed: Some(1),
            targets: c2_formats::bits::Bits::NONE,
            weapons: c2_formats::bits::Bits::NONE,
            double_ammo: false,
            night_vision: false,
            flashlight: false,
            advanced_binoculars: false,
            scuba: false,
            observer: false,
            survival: None,
            survival_budget: 0,
            mission: None,
            hardcore: false,
            reg: 0,
            from_menu: false,
            pc,
        }
    }

    /// The dot of an unpicked huntable animal nothing marks.
    fn unmarked(opts: &HuntOptions) -> Option<RadarKind> {
        classify(
            &RadarInput {
                huntable: true,
                ..Default::default()
            },
            opts.radar_policy(),
        )
        .map(|d| d.kind)
    }

    /// The whole path: `_RULES.TXT` file, the player's settings file, the
    /// lock, the hunt's options, the radar dot.
    #[test]
    fn a_rules_file_lock_reaches_the_radar_through_the_hunt_options() {
        let own = PcSettings::parse("secret_radar = 1\n");
        let sav = c2_formats::sav::Options::default();

        // No lock: the player's own value decides.
        let free = Rules::parse(b"");
        let opts = hunt_options(&sav, &setup(crate::instance_rules::apply(own, &free)));
        assert_eq!(unmarked(&opts), Some(RadarKind::Secret));
        let off = PcSettings::parse("secret_radar = 0\n");
        let opts = hunt_options(&sav, &setup(crate::instance_rules::apply(off, &free)));
        assert_eq!(unmarked(&opts), None);

        // A rules file locking it off beats the player's on.
        let dir = huntdat("off", "lock secret_radar 0\n");
        let rules = crate::instance_rules::read(&dir);
        assert!(rules.is_locked(c2_formats::rules::Lock::SecretRadar));
        let locked = crate::instance_rules::apply(own, &rules);
        assert_eq!(locked.secret_radar, 0);
        let opts = hunt_options(&sav, &setup(locked));
        assert!(!opts.secret_radar);
        assert_eq!(unmarked(&opts), None);

        // A rules file locking it on beats the player's off.
        let dir = huntdat("on", "lock secret_radar 1\n");
        let rules = crate::instance_rules::read(&dir);
        let opts = hunt_options(&sav, &setup(crate::instance_rules::apply(off, &rules)));
        assert_eq!(unmarked(&opts), Some(RadarKind::Secret));
    }

    /// Authored `radar = TRUE` keeps its colour and "?" in either mode.
    #[test]
    fn locked_off_still_shows_authored_marks() {
        let locked = crate::instance_rules::apply(
            PcSettings::default(),
            &Rules::parse(b"lock secret_radar 0\n"),
        );
        let opts = hunt_options(&c2_formats::sav::Options::default(), &setup(locked));
        let d = classify(
            &RadarInput {
                authored: Some(true),
                rgb: Some([1, 2, 3]),
                mystery: true,
                huntable: true,
                ..Default::default()
            },
            opts.radar_policy(),
        )
        .expect("authored mark");
        assert_eq!(
            (d.kind, d.rgb, d.mystery),
            (RadarKind::Authored, Some([1, 2, 3]), true)
        );
    }

    /// Hunt in a locked instance, store, then open an unlocked one: the
    /// player's own preference is back, and precedence is lock > own.
    #[test]
    fn switching_from_a_locked_recipe_to_an_unlocked_one_restores_the_preference() {
        let file = PcSettings::parse("secret_radar = 1\nteleport = 1\ndynamic_time = 0\n");
        let locked = Rules::parse(b"lock secret_radar 0\nlock teleport 0\n");
        let shown = crate::instance_rules::apply(file, &locked);
        assert_eq!((shown.secret_radar, shown.teleport), (0, 0));
        // The player changes an unlocked setting while locked, then it is stored.
        let mut edited = shown;
        edited.dynamic_time = 1;
        let stored = crate::instance_rules::unapply(edited, &file, &locked);
        let text = stored.to_text();
        // Next launch: the other recipe has no locks.
        let reloaded = PcSettings::parse(&text);
        let unlocked = crate::instance_rules::apply(reloaded, &Rules::parse(b""));
        assert_eq!(unlocked.secret_radar, 1, "own preference restored");
        assert_eq!(unlocked.teleport, 1, "other locks restore too");
        assert_eq!(unlocked.dynamic_time, 1, "unlocked edits are kept");
        // And a locked recipe again re-applies its value, not the stored one.
        assert_eq!(
            crate::instance_rules::apply(reloaded, &locked).secret_radar,
            0
        );
    }
}
