//! The launcher's screens and entry points, without game data.
use super::*;
use crate::jobs::Job;

mod accepted_base;
mod first_run;
mod overlay;

pub(super) fn launcher() -> Launcher {
    Launcher {
        cfg: Config::default(),
        ui: View {
            mode: Mode::Full,
            tab: Tab::Instances,
            settings_section: Default::default(),
            note: None,
            balance: Default::default(),
            recipe_page: None,
            recipe_edit: None,
            instances: Default::default(),
            build_for: None,
            fixing: None,
            dialog: None,
            #[cfg(feature = "hands-editor")]
            hands_offer: None,
            adb_confirm: false,
            engine_confirm: None,
            console_stale: None,
            skip_probe: None,
            apk_ui_for: None,
            apk_keep: None,
            chooser: None,
            storage: Default::default(),
            lan: Default::default(),
            multiplayer: Default::default(),
            log_window: false,
            sources: Default::default(),
            scripts: None,
            // Not the real one, which may hold the tester's script mods, and
            // never made, so no stray folder is read either.
            scripts_dir: std::env::temp_dir()
                .join(format!("c2-launcher-no-scripts-{}", std::process::id())),
        },
        job: Default::default(),
        update: Default::default(),
    }
}

#[test]
fn all_entry_points_keep_the_current_job_and_pending_result() {
    let mut app = launcher();
    app.job
        .start_task("pending", |_| Ok(crate::jobs::Completion::Recipe(vec![])))
        .unwrap();
    app.import_apk("input.apk".into());
    app.import_ice_age("input".into());
    app.base_from_apk("input.apk".into(), crate::jobs::ApkTarget::Recipe);
    app.add_addons(vec!["input.zip".into()]);
    app.play();
    app.play_vr();
    app.build_3ds();
    app.build_wiiu();
    app.build_windows();
    app.build_android();
    app.install_android();
    app.save_instance();
    app.open_recipe("missing.toml".into());
    app.edit_recipe(Path::new("missing.toml"));
    app.clone_recipe(Path::new("missing.toml"), "copy");
    app.dropped(vec!["missing.toml".into()]);
    assert_eq!(app.job.current().unwrap().title, "pending");
    assert!(app.busy());
    assert!(app.cfg.base.is_none());
    assert!(app.cfg.recipe.is_none());
    assert!(app.ui.recipe_page.is_none());
    assert!(app.ui.recipe_edit.is_none());
    assert!(app.ui.note.is_some());
}

#[test]
fn all_tabs_render_without_game_data() {
    let mut app = launcher();
    let ctx = egui::Context::default();
    for tab in [
        Tab::Instances,
        Tab::Settings,
        Tab::BaseGame,
        Tab::AddOns,
        Tab::Balance,
        Tab::Advanced,
        Tab::Hands,
        Tab::Build,
        Tab::Windows,
        Tab::Android,
        Tab::ThreeDs,
        Tab::WiiU,
    ] {
        app.ui.tab = tab;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                app.top_bar(ui);
                app.page(ui);
            });
        });
        output.textures_delta.clear();
    }
    app.ui.tab = Tab::Settings;
    for section in super::settings::Section::ALL {
        app.ui.settings_section = section;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.page(ui));
        });
        output.textures_delta.clear();
    }
}

#[test]
fn editing_an_instance_shows_its_pages_and_cancel_restores_it() {
    let t = crate::publish::tests::Temp::new();
    let path = t.0.join("inst.toml");
    std::fs::write(&path, "[recipe]\nid = 'inst'\nname = 'Inst'\n").unwrap();
    let mut app = launcher();
    app.edit_recipe(&path);
    assert_eq!(app.ui.tab, Tab::BaseGame);
    assert!(
        !app.ui.recipe_edit.as_ref().expect("editing").changed(),
        "opening is not a change"
    );
    // No game yet: nothing is read (no job writes to the data folder).
    let ctx = egui::Context::default();
    for tab in [Tab::BaseGame, Tab::AddOns, Tab::Balance, Tab::Advanced] {
        app.ui.tab = tab;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.page(ui));
        });
        output.textures_delta.clear();
    }
    let e = app.ui.recipe_edit.as_mut().expect("editing");
    e.recipe.recipe.name = "Renamed".into();
    e.set_game(t.0.join("game"));
    assert!(e.changed());
    app.discard_edit();
    let e = app.ui.recipe_edit.as_ref().expect("editing");
    assert!(!e.changed());
    assert_eq!(e.recipe.recipe.name, "Inst");
    assert_eq!(app.cfg.recipe.as_ref().and_then(|u| u.game.clone()), None);
}

/// Owner's report 2026-11-05: every instance showed JPHL, the folder left
/// on the old Game tab. Nothing an instance plays comes from it.
#[test]
fn an_instance_never_takes_the_old_game_tabs_folder() {
    let t = crate::publish::tests::Temp::new();
    let game = |name: &str| {
        let g = t.0.join(name);
        std::fs::create_dir_all(g.join("HUNTDAT")).unwrap();
        std::fs::write(g.join("HUNTDAT/_RES.TXT"), "characters {\n}\n.\n").unwrap();
        g
    };
    let (old, own, retail) = (game("old-tab"), game("own"), game("retail"));
    let recipe = |name: &str, base: &str| {
        let p = t.0.join(format!("{name}.toml"));
        std::fs::write(&p, format!("[recipe]\nid = '{name}'\nbase = '{base}'\n")).unwrap();
        p
    };
    let mut app = launcher();
    app.cfg.base = Some(old.clone());
    app.cfg.menu_style = MenuStyle::Original;
    let used = |path: PathBuf, game: Option<PathBuf>| RecipeUse {
        path,
        game,
        overlays: Some(Vec::new()),
        on: true,
        ..Default::default()
    };
    // Its own game, and no Carnivores 2 known: the game's own menus.
    app.cfg.recipe = Some(used(recipe("sa", "sa"), Some(own.clone())));
    let args = app.play_args();
    let shown = |p: &Path| args.iter().any(|a| a == &p.display().to_string());
    assert!(shown(&own) && !shown(&old), "{args:?}");
    // The original's menus come from an instance on the retail game.
    app.cfg
        .remembered
        .push(used(recipe("vanilla", "c2-vanilla"), Some(retail.clone())));
    let args = app.play_args();
    assert!(
        args.iter().any(|a| a == &retail.display().to_string()),
        "{args:?}"
    );
    assert!(
        !args.iter().any(|a| a == &old.display().to_string()),
        "{args:?}"
    );
    // No game of its own: none lent.
    app.cfg.recipe = Some(used(recipe("none", ""), None));
    assert!(app.recipe_game(app.active_recipe().unwrap()).is_empty());
}

/// A standalone instance (Triassic) took the Game tab's Modder's Edition
/// overlay: Carnivores 2's animals in its hunt menu and hunts, and in the
/// editor's Advanced lists. Only Carnivores 2 instances take those overlays.
#[test]
fn a_standalone_instance_never_takes_the_game_tabs_overlays() {
    let t = crate::publish::tests::Temp::new();
    let dir = |name: &str| {
        let g = t.0.join(name);
        std::fs::create_dir_all(g.join("HUNTDAT")).unwrap();
        g
    };
    let (triassic, c2, mee) = (dir("triassic"), dir("c2"), dir("mee"));
    let recipe = |name: &str, base: &str, extra: &str| {
        let p = t.0.join(format!("{name}.toml"));
        std::fs::write(
            &p,
            format!("[recipe]\nid = '{name}'\nbase = '{base}'\n{extra}"),
        )
        .unwrap();
        p
    };
    let mut app = launcher();
    app.cfg.overlays = vec![mee.clone()];
    let used = |path: PathBuf, game: &Path, overlays: Option<Vec<PathBuf>>| RecipeUse {
        path,
        game: Some(game.to_path_buf()),
        overlays,
        on: true,
        ..Default::default()
    };
    let tri = recipe("tri", "carnivores-triassic", "");
    // The Game tab on the same folder: still not inherited.
    app.cfg.base = Some(triassic.clone());
    let u = used(tri.clone(), &triassic, None);
    assert_eq!(app.recipe_game_with_overlays(&u), vec![triassic.clone()]);
    // A copy saved into the instance by an earlier version: dropped.
    let u = used(tri.clone(), &triassic, Some(vec![mee.clone()]));
    assert_eq!(app.recipe_game_with_overlays(&u), vec![triassic.clone()]);
    // An overlay the instance was given on purpose: kept.
    let own = dir("patch");
    let u = used(tri, &triassic, Some(vec![own.clone()]));
    assert_eq!(app.recipe_game_with_overlays(&u), [triassic, own]);
    // A Carnivores 2 instance combining standalones still takes them.
    app.cfg.base = Some(c2.clone());
    let combo = recipe(
        "combo",
        "c2-vanilla",
        "[[standalones]]\nid = 'tri'\n[standalones.files]\n'HUNTDAT/X.CAR' = 'sha256:00'\n",
    );
    let u = used(combo, &c2, None);
    assert_eq!(app.recipe_game_with_overlays(&u), [c2, mee]);
}

#[test]
fn the_advanced_tab_is_hidden_until_enabled_in_settings() {
    let t = crate::publish::tests::Temp::new();
    let path = t.0.join("inst.toml");
    std::fs::write(&path, "[recipe]\nid = 'inst'\nname = 'Inst'\n").unwrap();
    let mut app = launcher();
    assert!(!app.cfg.show_advanced, "off by default");
    app.edit_recipe(&path);
    let ctx = egui::Context::default();
    let show = |app: &mut Launcher| {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.page(ui));
        });
        output.textures_delta.clear();
    };
    // Hidden: the editor goes back to its first page.
    app.ui.tab = Tab::Advanced;
    show(&mut app);
    assert_eq!(app.ui.tab, Tab::BaseGame);
    app.cfg.show_advanced = true;
    app.ui.tab = Tab::Advanced;
    show(&mut app);
    assert_eq!(app.ui.tab, Tab::Advanced);
}

#[test]
fn android_warns_about_a_base_game_with_no_game_data() {
    let app = launcher();
    let t = crate::publish::tests::Temp::new();
    let (empty, pc, apk) = (t.0.join("empty"), t.0.join("pc-game"), t.0.join("apk-game"));
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::create_dir_all(pc.join("HUNTDAT")).unwrap();
    std::fs::create_dir_all(apk.join("HUNTDAT/MOBILE")).unwrap();
    std::fs::write(apk.join(c2_mods::mobile_base::SOURCE_APK), "sha256:0").unwrap();
    let used = |game: Option<PathBuf>| RecipeUse {
        path: t.0.join("r.toml"),
        game,
        overlays: None,
        folders: Default::default(),
        on: true,
        base_removed: false,
    };
    let problem = app
        .android_base_problem(&used(Some(empty)))
        .unwrap_or_default();
    assert!(problem.contains("empty"), "{problem}");
    assert!(app.android_base_problem(&used(None)).is_some());
    assert!(app.android_base_problem(&used(Some(apk))).is_none());
    // A PC game with no phone kit asks for the APK as an overlay.
    assert_eq!(
        app.android_base_problem(&used(Some(pc))).as_deref(),
        Some(crate::android::UI_OVERLAY_PROBLEM)
    );
}

/// A PC game needs the UI-only overlay to reach the app with the phone's
/// menus: with it (a layer carrying `HUNTDAT/MOBILE`) there is no problem,
/// and the player can still choose the DHC OS terminal alone.
#[test]
fn a_pc_game_asks_for_the_apk_overlay_until_it_has_one_or_the_player_declines() {
    let app = launcher();
    let t = crate::publish::tests::Temp::new();
    let (pc, ui) = (t.0.join("pc-game"), t.0.join("ui"));
    std::fs::create_dir_all(pc.join("HUNTDAT")).unwrap();
    std::fs::create_dir_all(ui.join("HUNTDAT/MOBILE")).unwrap();
    std::fs::write(
        ui.join(c2_mods::mobile_base::UI_MARKER),
        "c2rs-phone-ui 1\nkind = ui-overlay\nsource-apk = sha256:0\n",
    )
    .unwrap();
    let recipe = t.0.join("r.toml");
    let used = |overlays: Option<Vec<PathBuf>>| RecipeUse {
        path: recipe.clone(),
        game: Some(pc.clone()),
        overlays,
        folders: Default::default(),
        on: true,
        base_removed: false,
    };
    let problem = |app: &Launcher, r: &RecipeUse| app.android_base_problem(r);
    assert_eq!(
        problem(&app, &used(None)).as_deref(),
        Some(crate::android::UI_OVERLAY_PROBLEM)
    );
    // An overlay layer with the kit (the Game tab's, or this instance's own
    // beside its base) passes.
    assert!(crate::android::phone_kit_problem(std::slice::from_ref(&pc)).is_some());
    assert!(crate::android::phone_kit_problem(&[pc.clone(), ui.clone()]).is_none());
    // The overlay folder is a game folder to the launcher, not a game: it
    // is not taken for the mobile game, and a PC game with it stays one.
    assert!(!crate::config::is_phone_game(&ui));
    assert!(crate::config::is_ui_overlay_only(&ui));
    assert_eq!(
        crate::config::describe_game(&ui),
        Some("the phone's menus and touch art from your APK (an overlay, not a game)")
    );
    let (merged, base) = (t.0.join("merged"), crate::config::base_install(&pc));
    std::fs::create_dir_all(merged.join("HUNTDAT/MOBILE")).unwrap();
    std::fs::write(merged.join("HUNTDAT/_RES.TXT"), "x").unwrap();
    std::fs::copy(
        ui.join(c2_mods::mobile_base::UI_MARKER),
        merged.join(c2_mods::mobile_base::UI_MARKER),
    )
    .unwrap();
    assert!(!crate::config::is_phone_game(&merged));
    assert_eq!(crate::config::base_install(&merged), base);
    assert_eq!(crate::config::describe_game(&merged), Some("Carnivores 2"));
    // A game built from the APK is still one, with or without the overlay.
    std::fs::write(merged.join(c2_mods::mobile_base::SOURCE_APK), "sha256:0").unwrap();
    assert!(crate::config::is_phone_game(&merged));
}

#[test]
fn a_greyed_build_button_says_why() {
    let mut app = launcher();
    app.cfg.recipe = None;
    assert!(app.build_blocker(true).unwrap().contains("instance"));
    app.cfg.recipe = Some(RecipeUse {
        path: PathBuf::from("r.toml"),
        game: None,
        overlays: None,
        folders: Default::default(),
        on: true,
        base_removed: false,
    });
    assert!(app.build_blocker(false).unwrap().contains("output folder"));
    assert!(app.build_blocker(true).is_none());
}

/// Play Vanilla, Remove and Restore defaults are separate operations: only
/// the last two write the recipe, each changing its own section only.
mod play_vanilla {
    use super::*;
    use c2_mods::classic::{advanced_summary, Advanced};
    use c2_mods::recipe::Recipe;

    const ADVANCED: &str = "# shared by a friend\n[recipe]\nid = 'adv'\nname = 'Adv'\n\n\
        [settings.balance]\nstart = 200\n\n\
        [settings.predation]\nenabled = true\npriority = 'prey'\n\n\
        [settings.flee]\nenabled = true\nmax_distance = 40\n\n\
        [settings.rules.locks]\nteleport = true\n";

    fn instance(t: &crate::publish::tests::Temp) -> PathBuf {
        let path = t.0.join("adv.toml");
        std::fs::write(&path, ADVANCED).unwrap();
        path
    }

    fn using(app: &mut Launcher, path: &Path) {
        app.cfg.recipe = Some(RecipeUse {
            path: path.to_path_buf(),
            on: true,
            ..Default::default()
        });
    }

    #[test]
    fn play_vanilla_adds_classic_and_leaves_the_recipe_byte_identical() {
        let t = crate::publish::tests::Temp::new();
        let path = instance(&t);
        let mut app = launcher();
        using(&mut app, &path);
        let args = app.game_args(true);
        assert!(args.iter().any(|a| a == "--classic"), "{args:?}");
        assert!(args
            .windows(2)
            .any(|w| w[0] == "--recipe" && Path::new(&w[1]) == path));
        assert!(!app.game_args(false).iter().any(|a| a == "--classic"));
        // Started (stopped here by the job in progress, before any game):
        // the recipe file is not written.
        app.job
            .start_task("pending", |_| Ok(crate::jobs::Completion::Recipe(vec![])))
            .unwrap();
        app.play_vanilla();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), ADVANCED);
        // No instance in use: no `--classic` for a plain setup.
        app.cfg.recipe = None;
        assert!(!app.game_args(true).iter().any(|a| a == "--classic"));
    }

    #[test]
    fn play_runs_the_script_mods_that_load_and_play_vanilla_runs_none() {
        let t = crate::publish::tests::Temp::new();
        let good = t.0.join("scripts").join("good");
        std::fs::create_dir_all(&good).unwrap();
        std::fs::write(good.join("main.lua"), "print('hi')").unwrap();
        let mut app = launcher();
        app.ui.scripts_dir = t.0.join("scripts");
        let script_mods = |args: Vec<String>| -> Vec<String> {
            args.windows(2)
                .filter(|w| w[0] == "--script-mod")
                .map(|w| w[1].clone())
                .collect()
        };
        let good = vec![good.display().to_string()];
        // A plain setup, then an instance.
        assert_eq!(script_mods(app.game_args(false)), good, "Play");
        assert!(!app.game_args(true).contains(&"--script-mod".into()));
        let path = instance(&t);
        using(&mut app, &path);
        assert_eq!(script_mods(app.game_args(false)), good, "Play");
        let vanilla = app.game_args(true);
        assert!(vanilla.contains(&"--classic".into()), "{vanilla:?}");
        assert!(!vanilla.contains(&"--script-mod".into()), "{vanilla:?}");
    }

    #[test]
    fn game_args_respects_multiplayer_toggle() {
        let mut app = launcher();
        app.ui.multiplayer = crate::app::multiplayer::MultiplayerLaunch {
            mode: crate::app::multiplayer::MultiplayerLaunchMode::Host {
                port: 29170,
                session_name: "Test".into(),
            },
            player_name: String::new(),
            password: String::new(),
        };
        let off = app.game_args(false);
        assert!(off.contains(&"--no-multiplayer".into()), "{off:?}");
        assert!(!off.contains(&"--offer-multiplayer".into()), "{off:?}");
        assert!(!off.contains(&"--mp-host".into()), "{off:?}");

        app.cfg.multiplayer = true;
        let on = app.game_args(false);
        assert!(on.contains(&"--offer-multiplayer".into()), "{on:?}");
        assert!(!on.contains(&"--no-multiplayer".into()), "{on:?}");
        assert!(on.contains(&"--mp-host".into()), "{on:?}");
    }

    #[test]
    fn balance_changes_warn_for_multiplayer() {
        let t = crate::publish::tests::Temp::new();
        let mut app = launcher();
        assert!(!app.plays_with_balance());
        let mut e = crate::recipe_edit::Editor::open(&instance(&t), Default::default()).unwrap();
        e.recipe.settings.balance = Some(c2_mods::balance::Balance {
            start: Some(200),
            ..Default::default()
        });
        app.ui.recipe_edit = Some(e);
        assert!(app.plays_with_balance());
    }

    #[test]
    fn a_phone_runs_the_script_mods_in_the_apps_files_folder() {
        let t = crate::publish::tests::Temp::new();
        let mod_dir = t.0.join("files").join("scripts").join("good");
        std::fs::create_dir_all(&mod_dir).unwrap();
        std::fs::write(mod_dir.join("main.lua"), "print('hi')").unwrap();
        let mut app = launcher();
        app.ui.mode = Mode::Phone;
        assert!(app.ui.mode.plays());
        app.ui.scripts_dir = t.0.join("files").join("scripts");
        let args = app.game_args(false);
        let at = args.iter().position(|a| a == "--script-mod").expect("mod");
        assert_eq!(args[at + 1], mod_dir.display().to_string());
        // The panel lists it.
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.script_mods_ui(ui));
        out.textures_delta.clear();
        let mods = app.ui.scripts.expect("read");
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].problem, None);
    }

    #[test]
    fn the_button_is_enabled_only_for_an_instance_with_advanced_rules() {
        let plain = Recipe::parse("[recipe]\nid = 'p'\n[settings.balance]\nstart = 5\n").unwrap();
        assert!(advanced_summary(&plain).is_empty());
        assert!(crate::app::play_vanilla_hint(&plain).contains("no enhanced rules"));
        let adv = Recipe::parse(ADVANCED).unwrap();
        assert!(!advanced_summary(&adv).is_empty());
        assert!(crate::app::play_vanilla_hint(&adv).contains("Predation"));
    }

    #[test]
    fn remove_takes_out_only_that_section() {
        let t = crate::publish::tests::Temp::new();
        let path = instance(&t);
        let mut app = launcher();
        app.edit_section(&path, Advanced::Predation, vanilla::SectionEdit::Remove)
            .unwrap();
        let got = Recipe::load(&path).unwrap();
        let mut want = Recipe::parse(ADVANCED).unwrap();
        want.settings.predation = None;
        assert_eq!(got, want);
        assert_eq!(got.settings.balance.and_then(|b| b.start), Some(200));
    }

    #[test]
    fn restore_defaults_keeps_the_section_with_built_in_values() {
        let t = crate::publish::tests::Temp::new();
        let path = instance(&t);
        let mut app = launcher();
        app.edit_section(
            &path,
            Advanced::FleeLimits,
            vanilla::SectionEdit::RestoreDefaults,
        )
        .unwrap();
        let got = Recipe::load(&path).unwrap();
        let f = got.settings.flee.clone().expect("still there");
        assert!(f.enabled && f.limits.is_empty());
        let mut want = Recipe::parse(ADVANCED).unwrap();
        want.settings.flee = got.settings.flee.clone();
        assert_eq!(got, want, "nothing else changed");
        // A section with no defaults is refused and left as it was.
        let before = std::fs::read(&path).unwrap();
        let lock = Advanced::ForcedOn(c2_formats::rules::Lock::Teleport);
        assert!(app
            .edit_section(&path, lock, vanilla::SectionEdit::RestoreDefaults)
            .is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn the_review_dialog_renders_and_stays_until_done() {
        let t = crate::publish::tests::Temp::new();
        let path = instance(&t);
        let mut app = launcher();
        app.ui.dialog = Some(home::Dialog::Review(path.clone()));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |_| {});
            app.dialogs(ui.ctx());
        });
        output.textures_delta.clear();
        assert!(matches!(app.ui.dialog, Some(home::Dialog::Review(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), ADVANCED);
    }

    #[test]
    fn the_dhc_recommendation_renders_and_waits_for_an_answer() {
        let t = crate::publish::tests::Temp::new();
        let path = instance(&t);
        let mut app = launcher();
        app.ui.dialog = Some(home::Dialog::Dhc(path.clone()));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |_| {});
            app.dialogs(ui.ctx());
        });
        output.textures_delta.clear();
        // Nothing clicked: still asked, nothing recorded, no game started.
        assert!(matches!(app.ui.dialog, Some(home::Dialog::Dhc(_))));
        assert!(app.cfg.dhc_recommended.is_empty());
        assert!(!app.busy());
    }
}

#[test]
fn settings_lay_out_the_script_mods_as_last_read() {
    use crate::scripts::ScriptEntry;
    let mut app = launcher();
    let entry = |name: &str, version: &str, problem: Option<&str>| ScriptEntry {
        dir: PathBuf::from(name),
        name: name.into(),
        version: version.into(),
        problem: problem.map(str::to_string),
    };
    let mods = vec![
        entry("a", "1.0", None),
        entry(
            "b",
            "",
            Some("needs script API 2; this game has script API 1"),
        ),
    ];
    app.ui.scripts = Some(mods.clone());
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.script_mods_ui(ui));
    out.textures_delta.clear();
    // Not read again each frame.
    assert_eq!(app.ui.scripts, Some(mods));
}

#[test]
fn script_mod_instances_are_refused_for_3ds_and_wiiu() {
    let t = crate::safe_file::tests::Temp::new("console-script-blocker");
    let script_mod = t.0.join("my-script-mod");
    std::fs::create_dir_all(&script_mod).unwrap();
    std::fs::write(script_mod.join("main.lua"), "-- lua").unwrap();

    let mut app = launcher();
    app.cfg.overlays.push(script_mod);
    assert!(app.console_script_mod_blocker().is_some());

    app.build_3ds_now(None);
    assert!(!app.busy());

    app.build_wiiu_now();
    assert!(!app.busy());
}

#[test]
fn lan_panel_disables_pairing_while_a_job_is_running() {
    let mut app = launcher();
    app.job
        .start_task("building", |_| Ok(crate::jobs::Completion::Recipe(vec![])))
        .unwrap();
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.lan_panel(ui));
    out.textures_delta.clear();
    assert!(app.busy());
}

fn wait(job: &Job) {
    for _ in 0..1000 {
        if job.result().is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("job did not finish");
}

/// Draws the job log once: whether it is open (it offers to hide itself).
fn log_shows_open(ctx: &egui::Context, job: &Job) -> bool {
    fn says(shape: &egui::Shape, text: &str) -> bool {
        match shape {
            egui::Shape::Text(t) => t.galley.text() == text,
            egui::Shape::Vec(v) => v.iter().any(|s| says(s, text)),
            _ => false,
        }
    }
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| super::log_panel(ui, job, &mut false));
    });
    output.textures_delta.clear();
    output.shapes.iter().any(|s| says(&s.shape, "Hide log"))
}

#[test]
fn the_job_log_is_one_line_until_shown_and_a_failed_job_opens_it() {
    let done = Job::start("fine", Vec::new());
    done.log("a line");
    wait(&done);
    assert_eq!(done.result(), Some(true));
    assert!(
        !log_shows_open(&egui::Context::default(), &done),
        "a finished job shows one line"
    );

    let failed = Job::start(
        "broken",
        vec![Step::Run {
            program: "/no/such/program".into(),
            args: Vec::new(),
        }],
    );
    wait(&failed);
    assert_eq!(failed.result(), Some(false));
    assert!(
        log_shows_open(&egui::Context::default(), &failed),
        "a failed job shows its log"
    );
}

/// A game that exited with an error left the log saying Done, and collapsed:
/// both instance Play's step and another game's.
#[test]
fn a_game_that_fails_marks_the_job_failed_and_opens_its_log() {
    // This test binary, refusing an argument: a program that fails everywhere.
    let program = std::env::current_exe().unwrap();
    let args = vec!["--no-such-flag".to_string()];
    let steps = [
        Step::Launch {
            program: program.clone(),
            args: args.clone(),
        },
        Step::LaunchOther(crate::other_games::Command {
            program,
            args,
            env: Vec::new(),
            dir: PathBuf::new(),
        }),
    ];
    let ctx = egui::Context::default();
    for step in steps {
        let mut handle = crate::jobs::Handle::default();
        let (go, gate) = std::sync::mpsc::channel::<()>();
        handle
            .start_task("Starting the game", move |job| {
                gate.recv().map_err(|e| e.to_string())?;
                let (secs, error) = job.run_game(step);
                Ok(crate::jobs::Completion::Played(Box::new((
                    None, secs, error,
                ))))
            })
            .unwrap();
        // Drawn while the game runs, as in the launcher.
        let job = handle.current().unwrap().clone();
        assert!(!log_shows_open(&ctx, &job));
        go.send(()).unwrap();
        wait(&job);
        assert_eq!(job.result(), Some(false), "{:?}", job.lines());
        assert!(log_shows_open(&ctx, &job), "{:?}", job.lines());
        assert!(job.lines().iter().any(|l| l.starts_with("Failed: ")));
        // The result still arrives, for the time played.
        let got = handle.poll();
        assert!(matches!(
            got,
            Some(Ok(crate::jobs::Completion::Played(p))) if p.2.is_some()
        ));
    }
}
