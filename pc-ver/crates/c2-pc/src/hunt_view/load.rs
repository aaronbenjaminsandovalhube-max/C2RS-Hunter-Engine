//! Loading a hunt: the area, the game's data, weapons and HUD pictures.

use super::*;
use c2_formats::menu_txt::MenuData;

/// The Modder's Edition hunt conditions for `setup` (area from the map
/// name, dawn/day/night, the menu slots picked).
fn mee_hunt(setup: &HuntSetup) -> c2_formats::mee::Hunt {
    let stem = setup
        .map
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    c2_formats::mee::Hunt {
        area: c2_formats::mee::area_of(&stem),
        time: match setup.time {
            TimeOfDay::Dusk => 0,
            TimeOfDay::Day => 1,
            TimeOfDay::Night => 2,
        },
        // Menu slot i is target bit 10 + i, so up to 22 slots (add-ons
        // past the engine's 10 get slots of their own).
        picked: setup.targets.down(10),
    }
}

fn menu_pic(hud: &mut Hud, gpu: &Gpu, huntdat: &Path, name: &str) -> Option<usize> {
    let p = find_file(&find_file(huntdat, "MENU")?, name)?;
    let (w, h, rgba) = load_tga(&p).ok()?;
    Some(hud.add_image(gpu, w, h, &rgba))
}

impl HuntView {
    /// A survival held at night (hardcore).
    pub(super) fn endless_night(setup: &HuntSetup) -> bool {
        setup.survival.is_some_and(|k| k.endless_night())
    }

    /// The dynamic day cycle this hunt plays with, if any: the setting's,
    /// from the hunt's time; hardcore survival's endless night whatever the
    /// setting says.
    pub(super) fn day_cycle(setup: &HuntSetup) -> Option<c2_core::day_cycle::DayCycle> {
        use c2_core::day_cycle::DayCycle;
        if setup.trophy() {
            None
        } else if Self::endless_night(setup) {
            Some(DayCycle::endless_night())
        } else {
            (setup.pc.dynamic_time != 0).then(|| DayCycle::new(setup.time))
        }
    }

    /// A shader or resource the driver cannot build fails the load with a
    /// message (`Gpu::guarded`) rather than aborting the game.
    pub fn load(gpu: &Gpu, setup: HuntSetup) -> Result<Self> {
        #[cfg(feature = "multiplayer")]
        {
            Self::load_session(gpu, setup, None)
        }
        #[cfg(not(feature = "multiplayer"))]
        {
            gpu.guarded("the hunt", || Self::build(gpu, setup))
        }
    }

    /// Loads a hunt with an optional multiplayer session attached before
    /// single-player world/herd setup and `scripts::hunt_new` run.
    #[cfg(feature = "multiplayer")]
    pub fn load_session(
        gpu: &Gpu,
        setup: HuntSetup,
        session: Option<crate::net::ObserverSession>,
    ) -> Result<Self> {
        gpu.guarded("the hunt", || Self::build(gpu, setup, session))
    }

    fn build(
        gpu: &Gpu,
        mut setup: HuntSetup,
        #[cfg(feature = "multiplayer")] session: Option<crate::net::ObserverSession>,
    ) -> Result<Self> {
        if let Some(kind) = setup.survival {
            survival_setup(&mut setup, kind)?;
        }
        // A multiplayer session keeps the original's 256 animals a hunt.
        #[cfg(feature = "multiplayer")]
        {
            setup.pc.animals_per_hunt = setup.pc.hunt_chars(session.is_some()) as i32;
        }
        // The hardcore hunt ruleset may leave night vision out.
        if setup.survival.is_none() && setup.hardcore {
            let huntdat = setup.map.parent().and_then(|p| p.parent());
            if huntdat.is_some_and(|d| crate::instance_rules::read(d).hunt.no_night_vision) {
                setup.night_vision = false;
            }
        }
        crate::gpu::set_classic_filter(setup.pc.classic_filter != 0);
        let mut view = AreaView::load(gpu, &setup.map, setup.time)?;
        view.rt_ok = setup.pc.rt_mode == 0 || crate::rt::backend_ok(gpu.adapter_info().backend);
        view.narrow_flashlight = setup.pc.narrow_flashlight != 0;
        view.fly = false;
        if let Some(c) = Self::day_cycle(&setup) {
            view.area.cycle = Some(c);
            view.night_vision = Some(false);
        } else if Self::free_vision(&setup) {
            view.night_vision = Some(true);
            view.flashlight = setup.flashlight && Self::endless_night(&setup);
        }
        let seed = setup.seed.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        });
        let huntdat = setup
            .map
            .parent()
            .and_then(|p| p.parent())
            .unwrap_or(Path::new("."))
            .to_path_buf();
        let (res, mee) = read_res(&huntdat, &setup)?;
        let (mut species, cars) = load_species(&huntdat, &res)?;
        if let Some(t) = &mee {
            c2_core::mee::tune(&mut species, t);
        }
        super::variants::load(&huntdat, &setup.map, &mut species)?;
        // The species registry is checked and logged; an active build's
        // also names the record's kills, scans and deaths.
        crate::species_cli::check_hunt(&huntdat);
        let area_no = setup
            .map
            .file_stem()
            .and_then(|s| c2_formats::mee::area_of(&s.to_string_lossy()));
        crate::species_play::play_identity(&huntdat, &mut species, area_no);
        #[cfg(feature = "multiplayer")]
        let mp_figures = if session.is_some() {
            crate::net::hunter_figures::HunterFigures::load(&huntdat, &res)
        } else if crate::rt::active(&setup.pc, view.rt_ok) {
            // Without a session, only Overhauled graphics' look shows the legs
            // (`draw_world`); the day cycle it needs may be set later.
            crate::net::hunter_figures::HunterFigures::load_local_legs(&huntdat, &res)
        } else {
            None
        };
        let menu = crate::menu::menu_data(&huntdat)?;
        c2_core::game::price_species(&mut species, &menu);
        if setup.survival.is_some() {
            setup.weapons = c2_formats::bits::Bits::bit(shotgun(&res, &menu)?);
        }
        setup.survival_budget =
            crate::survival_setup::budget(&crate::instance_rules::get(), menu.survival_budget);
        let mut hud = Hud::new(gpu);
        let (weapon_infos, weapon_anims, mut weapons) =
            load_weapons(gpu, view.globals(), &mut hud, &huntdat, &res.weapons);
        let kit = load_kit(gpu, &mut hud, &huntdat, &setup, res.weapons.len());
        weapons.hide_scoped = kit.is_some();
        let touch_art = (kit.is_some() || crate::touch_theme::kitless_touch()).then(|| {
            let root = crate::touch_theme::themes_root();
            let choice = crate::touch_theme::choose(setup.pc.touch_theme, &root);
            crate::touch_theme::TouchTheme::load(
                gpu,
                &mut hud,
                &choice,
                &root,
                kit.as_ref().map(|k| &k.touch),
                // Our drawn buttons: the terminal's colour, or their own.
                crate::menu::palette::accent(setup.pc.touch.theme(setup.pc.dhc_theme)),
            )
        });
        let gauges = kit
            .is_none()
            .then(|| gauges::Gauges::load(gpu, view.globals(), &huntdat))
            .flatten();
        weapons.hide_binoculars = kit.as_ref().is_some_and(HuntKit::has_binocular_mask);
        let exit_img = menu_pic(&mut hud, gpu, &huntdat, "EXIT.TGA");
        let plaque_img = menu_pic(
            &mut hud,
            gpu,
            &huntdat,
            if setup.trophy() {
                "TROPHY.TGA"
            } else {
                "TROPHY_G.TGA"
            },
        );
        let stamp_img = {
            let (w, h, px) = crate::stamp::render(crate::stamp::INK);
            Some(hud.add_image_filtered(gpu, w, h, &px, true))
        };
        let trophy_exit_img = menu_pic(&mut hud, gpu, &huntdat, "TROPHY_E.TGA");
        let pause_img = menu_pic(&mut hud, gpu, &huntdat, "PAUSE.TGA");
        let (map_img, map_at) = map_picture(gpu, &mut hud, &huntdat, &view, kit.as_ref());
        let (call_imgs, call_pics) = call_pictures(gpu, &mut hud, &huntdat, &setup, kit.as_ref());
        let dinos = DinoAssets::new(gpu, view.globals(), cars, load_ship(&huntdat));
        let species_cars: Vec<Option<&Car>> = dinos
            .cars
            .iter()
            .map(|c| c.as_ref().map(|(c, _)| c))
            .collect();
        let sounds = SoundBank::load(
            &huntdat,
            &species_cars,
            &weapons.cars(),
            dinos.ship_car(),
            &view.area().rsc,
            setup.targets,
        );
        #[cfg(feature = "multiplayer")]
        let (is_session, is_client) = (
            session.is_some(),
            session.as_ref().is_some_and(|s| s.host().is_none()),
        );
        #[cfg(not(feature = "multiplayer"))]
        let is_client = false;

        let mut hunt = Self::new_hunt_inner(
            &view,
            species,
            &weapon_infos,
            &weapon_anims,
            seed,
            &setup,
            mee.as_ref(),
            is_client,
        );
        anyhow::ensure!(
            hunt.survival.as_ref().is_none_or(|s| s.opts.budget_ready()),
            "Survival needs a loaded animal that can attack"
        );
        hunt.ship_anim_ms = dinos.ship_anim_ms();
        hunt.opts.rifle_sway = crate::instance_rules::sways(kit.is_some(), &setup.pc);
        if let Some(ms) = weapons.muzzle_ms() {
            hunt.weapons.muzzle_ms = ms;
        }
        #[cfg(feature = "multiplayer")]
        if is_session {
            hunt.opts.session = true;
            hunt.opts.apply_session_rules();
            if let Some((pos, alpha)) = session.as_ref().and_then(|s| s.drop_point()) {
                hunt.player.x = pos[0];
                hunt.player.y = pos[1];
                hunt.player.z = pos[2];
                hunt.player.alpha = alpha;
            }
        }
        fit_view(&mut view, &hunt, &setup);
        let prev_cam = hunt.camera().0;
        let books = books(&setup, &hunt, &weapon_infos);
        let effects = EffectsView::new(gpu, view.globals(), &huntdat);
        let weather = super::rt_weather::Weather::new(&setup.map, view.rt_sky);
        #[cfg_attr(not(feature = "lua"), allow(unused_mut))]
        let mut loaded = Self {
            view,
            hunt,
            dinos,
            weapons,
            weapon_infos,
            weapon_anims,
            hud,
            late: Vec::new(),
            weather,
            exit_img,
            map_img,
            map_at,
            map_heading: setup.pc.map_heading != 0,
            map_mobile: setup.pc.map_mobile != 0 || kit.is_some(),
            kit,
            touch_art,
            gauges,
            gauges_hidden: false,
            map_cursor: None,
            screen: (1280, 720),
            pointer: Default::default(),
            release_wait: false,
            touch_last: false,
            map_viewport: map_viewport::MapViewport::default(),
            teleport_pick: None,
            call_imgs,
            call_pics,
            plaque_img,
            pause_img,
            trophy_exit_img,
            setup,
            prev_cam,
            acc_ms: 0.0,
            run: false,
            pad_crouch: false,
            r3_down: None,
            touch: touch::Touch::default(),
            last_jump_tap: None,
            fire_was_down: false,
            empty_reload: None,
            pad_last: false,
            pending: HuntInput::default(),
            events: Vec::new(),
            settings: None,
            settings_wanted: false,
            settings_edge: false,
            settings_closed: false,
            kept_options: None,
            message: None,
            kill: None,
            kill_plaque: None,
            stamp_img,
            ask: None,
            picker: None,
            picker_kind: Pick::Weapon,
            picker_held: false,
            held_pick: None,
            pick_from_pad: false,
            picker_axis: 0,
            weapon_flash: 0.0,
            seed,
            flow: super::flow::Flow::new(books),
            audio: Audio::new(),
            effects,
            sounds,
            mee,
            ammo_low: (usize::MAX, 0.0),
            wet: Default::default(),
            droplets: crate::render::DropletRenderer::new(gpu),
            glare: Default::default(),
            look: Default::default(),
            #[cfg(feature = "multiplayer")]
            observer: session,
            #[cfg(feature = "multiplayer")]
            mp_streaks: None,
            #[cfg(feature = "multiplayer")]
            mp_figures,
            #[cfg(feature = "multiplayer")]
            mp_shots: Vec::new(),
            #[cfg(feature = "multiplayer")]
            mp_hud: Default::default(),
            #[cfg(feature = "multiplayer")]
            chat_open: false,
            #[cfg(feature = "multiplayer")]
            chat_input: String::new(),
            debug_hud: false,
            #[cfg(feature = "multiplayer")]
            debug_rig_gizmo: false,
            perf_step_ms: 0.0,
            perf_net_ms: 0.0,
            perf_draw_ms: 0.0,
            perf_ticks: 0,
            drive: None,
        };
        #[cfg(feature = "lua")]
        if !loaded.setup.trophy() && !loaded.hunt.opts.session {
            crate::scripts::hunt_new(
                &mut loaded.hunt,
                loaded.view.area(),
                loaded.seed,
                &mut loaded.message,
            );
        }
        Ok(loaded)
    }
}

/// What the record calls this hunt's map, area and weapons, and the
/// hunter's files.
fn books(setup: &HuntSetup, hunt: &Hunt, weapons: &[WeaponInfo]) -> super::flow::Books {
    let sav = crate::save::slot_path(setup.reg);
    super::flow::Books {
        rec: sav.with_extension("rec"),
        sav,
        map: setup
            .map
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        area: crate::save::area_title(&setup.game_dir, hunt.area_no),
        weapons: weapons.iter().map(|w| w.name.clone()).collect(),
        queue: crate::save::pending::queue().clone(),
    }
}

/// A survival: by day, every animal, no observer, double ammo or night
/// vision; hardcore at night with the flashlight in hand. The map is the
/// menu's pick (`c2_core::game::survival_area`); the arena is fitted to it
/// when the hunt starts.
fn survival_setup(setup: &mut HuntSetup, kind: SurvivalKind) -> Result<()> {
    // Hardcore: the night, the flashlight in hand.
    let night = kind.endless_night();
    setup.time = if night {
        TimeOfDay::Night
    } else {
        TimeOfDay::Day
    };
    setup.targets = c2_formats::bits::Bits::ALL;
    setup.observer = false;
    setup.double_ammo = false;
    setup.night_vision = false;
    setup.flashlight = night;
    Ok(())
}

/// The game's `_RES.TXT`. Modder's Edition data is resolved for this hunt
/// first (per-area models, spawn tables); original data is read as it is.
fn read_res(
    huntdat: &Path,
    setup: &HuntSetup,
) -> Result<(
    c2_formats::res_txt::ResData,
    Option<c2_formats::mee::Tables>,
)> {
    let res_txt = find_file(huntdat, "_RES.TXT")
        .and_then(|p| std::fs::read(p).ok())
        .map(|d| c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(&d)))
        .transpose()?
        .filter(c2_formats::mee::is_dialect);
    Ok(match res_txt {
        Some(r) => {
            let h = mee_hunt(setup);
            // Picked roaming add-ons hunt by their menu slots.
            let roamers = crate::menu::roamer_slots(huntdat, &r);
            let m = c2_core::mee::read_hunt(&r, &h, &roamers);
            (m.res, Some(m.tables))
        }
        None => (load_res(huntdat)?, None),
    })
}

/// The weapon slot survival hunts with alone: the shotgun, else (a
/// standalone game without one) the third listed weapon
/// (`c2_core::game::survival_weapon`). Only the weapons the menu lists are
/// chosen from, as on the consoles: its k-th is definition k, under the
/// menu's name for it, and a definition past its list is not offered. A
/// menu with no weapons to read leaves every definition.
fn shotgun(res: &c2_formats::res_txt::ResData, menu: &MenuData) -> Result<usize> {
    let listed = match menu.weapons.len() {
        0 => res.weapons.len(),
        n => n,
    };
    let list: Vec<(&str, &str)> = res
        .weapons
        .iter()
        .take(listed)
        .enumerate()
        .map(|(i, w)| {
            let name = menu
                .weapons
                .get(i)
                .map(|m| m.name.as_str())
                .filter(|n| !n.is_empty())
                .or(w.name.as_deref());
            (name.unwrap_or(""), w.file.as_deref().unwrap_or(""))
        })
        .collect();
    c2_core::game::survival_weapon(&list).ok_or_else(|| anyhow::anyhow!("Survival needs a weapon"))
}

/// A game built from an APK: the hunt screen as the phone game's, with
/// its painted map of the area at the hunt's time of day.
fn load_kit(
    gpu: &Gpu,
    hud: &mut Hud,
    huntdat: &Path,
    setup: &HuntSetup,
    weapons: usize,
) -> Option<HuntKit> {
    let kit_map = setup
        .map
        .file_stem()
        .and_then(|s| c2_formats::mee::area_of(&s.to_string_lossy()))
        .map(|n| {
            let t = match setup.time {
                TimeOfDay::Dusk => "DAWN",
                TimeOfDay::Day => "DAY",
                TimeOfDay::Night => "NIGHT",
            };
            format!("AREA{n}_{t}")
        });
    // Slot numbers can belong to addons after Pick parts. Only use painted
    // APK artwork when its source map still matches the selected terrain.
    let kit_map = kit_map.filter(|name| {
        let area = name.split('_').next().unwrap_or(name);
        let original = huntdat
            .join("MOBILE")
            .join("MAPS")
            .join(format!("{area}.MAP"));
        same_map(&original, &setup.map)
    });
    HuntKit::load(huntdat, hud, gpu, weapons, kit_map.as_deref())
}

// Missing provenance in older exports deliberately uses the terrain overview.
fn same_map(original: &Path, selected: &Path) -> bool {
    match (std::fs::read(original), std::fs::read(selected)) {
        (Ok(original), Ok(selected)) => original == selected,
        _ => false,
    }
}

/// The map: the frame with the area overview painted in at (11, 23), and
/// where the area sits in it. No frame (an APK-built game): the area alone,
/// the kit's frame drawn around it.
fn map_picture(
    gpu: &Gpu,
    hud: &mut Hud,
    huntdat: &Path,
    view: &AreaView,
    kit: Option<&HuntKit>,
) -> (Option<usize>, (f32, f32)) {
    let map_img = find_file(huntdat, "MENU")
        .and_then(|m| find_file(&m, "MAPFRAME.TGA"))
        .and_then(|p| c2_formats::tga::parse(&std::fs::read(p).ok()?).ok())
        .map(|mut frame| {
            let px = Hunt::map_image(view.area());
            for y in 0..256 {
                for x in 0..256 {
                    let (fx, fy) = (x + 11, y + 23);
                    if fx < frame.width && fy < frame.height {
                        frame.pixels[fy * frame.width + fx] = px[y * 256 + x];
                    }
                }
            }
            let rgba = c2_core::color::image_to_rgba8(&frame.pixels, false);
            hud.add_image(gpu, frame.width as u32, frame.height as u32, &rgba)
        });
    match map_img {
        Some(i) => (Some(i), (11.0, 23.0)),
        None if kit.is_some_and(|k| k.map.is_some()) => (kit.and_then(|k| k.map), (0.0, 0.0)),
        None if kit.is_some() => {
            let rgba = c2_core::color::image_to_rgba8(&Hunt::map_image(view.area()), false);
            (Some(hud.add_image(gpu, 256, 256, &rgba)), (0.0, 0.0))
        }
        None => (None, (11.0, 23.0)),
    }
}

/// The hunted animals' call icons (`MENU/PICS/CALLn.TGA`), and the phone
/// kit's (its animals' pictures, `DINOn.TGA`), by call id 10.. (menu slot
/// + 10).
fn call_pictures(
    gpu: &Gpu,
    hud: &mut Hud,
    huntdat: &Path,
    setup: &HuntSetup,
    kit: Option<&HuntKit>,
) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    let pics = find_file(huntdat, "MENU").and_then(|m| find_file(&m, "PICS"));
    let call_imgs: Vec<Option<usize>> = (1..=c2_core::game::MAX_CALL - 10)
        .map(|n| {
            if !setup.targets.has(n as usize + 9) {
                return None;
            }
            let p = find_file(pics.as_deref()?, &format!("CALL{n}.TGA"))?;
            let (w, h, rgba) = load_tga(&p).ok()?;
            Some(hud.add_image(gpu, w, h, &rgba))
        })
        .collect();
    let call_pics: Vec<Option<usize>> = match kit {
        Some(k) => (1..=c2_core::game::MAX_CALL - 10)
            .map(|n| {
                if !setup.targets.has(n as usize + 9) {
                    return None;
                }
                k.image(&format!("button_dino_active_{n}"), hud, gpu)
                    .or_else(|| {
                        let pics = pics.as_deref()?;
                        [format!("DINO{n}.TGA"), format!("CALL{n}.TGA")]
                            .iter()
                            .find_map(|name| {
                                let p = find_file(pics, name)?;
                                let (w, h, rgba) = load_tga(&p).ok()?;
                                Some(hud.add_image(gpu, w, h, &rgba))
                            })
                    })
            })
            .collect(),
        None => Vec::new(),
    };
    (call_imgs, call_pics)
}

/// How far the view draws (the hunt's range, or the PC's farther one) and
/// its fog, brightness and model range.
pub(super) fn fit_view(view: &mut AreaView, hunt: &Hunt, setup: &HuntSetup) {
    let drawn = if hunt.opts.render_r < crate::settings::MAX_RENDER_CELLS {
        hunt.opts.render_r
    } else {
        setup.pc.render_cells(hunt.opts.view_r)
    };
    view.radius = drawn.max(hunt.opts.view_r) as u32;
    view.high_end = setup.pc.high_end_view != 0;
    view.modern_waves = setup.pc.modern_waves != 0;
    // RT MODE covers the sun and moon glow and the sun through fog: on, they
    // are on whatever their (hidden, kept) settings say.
    let rt = crate::rt::active(&setup.pc, view.rt_ok);
    view.rt_sky = rt;
    view.rt_tier = crate::rt::Tier::from_setting(setup.pc.rt_tier);
    view.modern_sky_glow = rt || setup.pc.modern_sky_glow != 0;
    view.modern_reflections = setup.pc.modern_reflections != 0;
    view.modern_fog_glow = rt || setup.pc.modern_fog_glow != 0;
    view.desaturated_night = setup.pc.desaturated_night != 0;
    view.pitch_black_night = setup.pc.pitch_black_night != 0;
    view.original_underwater_fog = setup.pc.original_underwater_fog != 0;
    view.scuba = hunt.opts.scuba;
    view.underwater_cells = Some(hunt.opts.view_r.max(1) as u32);
    // Past the original range, fog only softens the far edge.
    view.fog_start = if hunt.opts.render_r > hunt.opts.view_r {
        0.85
    } else {
        AreaView::FOG_START
    };
    view.brightness = (hunt.room.options.brightness + 128) as f32 / 256.0;
    view.sprite_cells = setup.pc.model_cells(view.radius as i32);
    let reach = (view.radius as f32 * c2_core::CELL, view.fog_start);
    crate::look::with(|l| l.view = Some(reach));
}

#[cfg(test)]
mod map_art_tests {
    use super::same_map;

    #[test]
    fn painted_art_requires_matching_terrain_even_when_slots_match() {
        let root = std::env::temp_dir().join(format!("c2-map-art-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let original = root.join("original.MAP");
        let selected = root.join("AREA1.MAP");
        std::fs::write(&original, b"APK terrain").unwrap();
        std::fs::write(&selected, b"addon terrain").unwrap();
        assert!(!same_map(&original, &selected));
        std::fs::write(&selected, b"APK terrain").unwrap();
        assert!(same_map(&original, &selected));
        assert!(!same_map(&root.join("missing.MAP"), &selected));
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod survival_weapon_tests {
    use super::shotgun;
    use c2_formats::menu_txt::MenuData;
    use c2_formats::res_txt::{ResData, ResTxt};

    /// A script's `weapons` section: each `(name, model file)`.
    fn script(weapons: &[(&str, &str)]) -> ResTxt {
        let blocks: String = weapons
            .iter()
            .map(|(n, f)| format!("{{\n name = '{n}'\n file = '{f}'\n}}\n"))
            .collect();
        ResTxt::parse(&format!("weapons {{\n{blocks}}}\n.\n")).unwrap()
    }

    /// The definition survival carries, from `_RES.TXT`'s definitions and
    /// the names `_MENU.TXT` lists.
    fn carried(defs: &[(&str, &str)], listed: &[&str]) -> usize {
        let res: ResData = script(defs).to_data();
        let listed: Vec<(&str, &str)> = listed.iter().map(|&n| (n, "")).collect();
        let menu = MenuData::from_res(&script(&listed));
        shotgun(&res, &menu).unwrap()
    }

    #[test]
    fn the_fallback_pick_is_a_listed_weapon() {
        let defs = [
            ("Pistol", "pistol.car"),
            ("Tac Rifle", "rifle.car"),
            ("Pitbull", "dp12.car"),
        ];
        assert_eq!(carried(&defs, &["Pistol", "Tactical Rifle"]), 1);
    }

    #[test]
    fn an_unlisted_shotgun_is_not_carried_by_name_or_model() {
        let listed = ["Pistol", "Rifle"];
        for third in [("Shotgun", "dp12.car"), ("Pitbull", "SHOTGUN.CAR")] {
            let defs = [("Pistol", "pistol.car"), ("Rifle", "rifle.car"), third];
            assert_eq!(carried(&defs, &listed), 1, "{third:?}");
        }
    }

    #[test]
    fn the_menus_name_finds_the_shotgun_at_its_menu_position() {
        // As on the consoles: the menu's k-th weapon is definition k,
        // whatever order the definitions' own names suggest.
        let defs = [("Shotgun", "a.car"), ("Rifle", "b.car"), ("Bow", "c.car")];
        assert_eq!(carried(&defs, &["Rifle", "Shotgun", "Bow"]), 1);
    }

    #[test]
    fn the_shotguns_model_comes_before_any_name() {
        // A menu may call it something else ("Sighted Shotgun").
        let defs = [
            ("Revolver", "revolver.car"),
            ("Shotgun", "MODELS\\shotgun.car"),
            ("Bow", "bow.car"),
        ];
        let listed = ["8-Shot Revolver", "Sighted Shotgun", "Bow"];
        assert_eq!(carried(&defs, &listed), 1);
    }

    #[test]
    fn an_entry_without_a_menu_name_goes_by_its_definitions() {
        let defs = [("Pistol", "a.car"), ("Shotgun", "b.car"), ("Bow", "c.car")];
        assert_eq!(carried(&defs, &["Pistol", "", "Bow"]), 1);
    }

    #[test]
    fn a_menu_entry_without_a_definition_is_never_carried() {
        let defs = [("Lever Action Rifle", "lar.car")];
        assert_eq!(carried(&defs, &["Pistol", "Shotgun", "Bow"]), 0);
    }

    #[test]
    fn without_a_menu_list_every_definition_stands() {
        let defs = [
            ("Pistol", "pistol.car"),
            ("Rifle", "rifle.car"),
            ("Shotgun", "dp12.car"),
        ];
        assert_eq!(carried(&defs, &[]), 2);
        assert_eq!(carried(&defs[..2], &[]), 1);
        let none: ResData = script(&[]).to_data();
        assert!(shotgun(&none, &MenuData::default()).is_err());
    }
}
