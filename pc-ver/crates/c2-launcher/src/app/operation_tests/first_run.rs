//! A new player's first screens, driven through the whole window on synthetic
//! files.
//!
//! These screens save the settings, so each test runs again in a child process
//! with every user folder pointed at a scratch one.
use super::*;
use crate::app::update_notice::{SAVES_084, VARIANTS_080};
use crate::publish::tests::Temp;

mod apk_addon_rebuild;
mod apk_addons;
mod apk_choice;
mod apk_folder;
mod apk_imports;
mod apk_remove;
mod apk_repair;
mod findings;
mod new_instance;
mod settings_apk;
mod sources;

/// Set in the child process: its scratch folder.
const SCRATCH: &str = "C2_FIRST_RUN_SCRATCH";

/// Runs `body` in a copy of this test process that has only scratch user
/// folders; `name` is the calling test's own name.
fn isolated(name: &str, body: fn(&Path)) {
    if let Some(scratch) = std::env::var_os(SCRATCH) {
        body(Path::new(&scratch));
        return;
    }
    let module = module_path!()
        .split_once("::")
        .map_or(module_path!(), |m| m.1);
    let scratch = Temp::new();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child
        .arg(format!("{module}::{name}"))
        .args(["--exact", "--include-ignored", "--nocapture"])
        .env(SCRATCH, &scratch.0);
    for var in [
        "HOME",
        "XDG_DATA_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "USERPROFILE",
    ] {
        child.env(var, scratch.0.join(var.to_ascii_lowercase()));
    }
    let out = child.output().unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    // A name that matches nothing would pass without running anything.
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "{name}:\n{stderr}\n{stdout}"
    );
}

/// The launcher's window without a display.
struct Window {
    app: Launcher,
    ctx: egui::Context,
    frame: eframe::Frame,
    /// The text drawn in the last frame, with where it is.
    drawn: Vec<(String, egui::Rect)>,
}

fn texts(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
        egui::Shape::Text(t) => out.push((
            t.galley.text().to_string(),
            t.galley.rect.translate(t.pos.to_vec2()),
        )),
        _ => {}
    }
}

impl Window {
    /// The launcher as started, from the settings in the scratch folders.
    fn start() -> Self {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        Window {
            app: Launcher::new(&cc, Mode::Full),
            ctx,
            frame: eframe::Frame::_new_kittest(),
            drawn: Vec::new(),
        }
    }

    /// Started, with the upgrade notices out of the way and nothing but an
    /// empty folder to search for games and downloads.
    fn past_notices(scratch: &Path) -> Self {
        let mut w = Self::start();
        w.app.ui.sources.stage = None;
        for id in [VARIANTS_080, SAVES_084] {
            w.app.cfg.notices_seen.insert(id.to_string());
        }
        let empty = scratch.join("search");
        std::fs::create_dir_all(&empty).unwrap();
        w.app.cfg.mod_dirs = vec![empty];
        w
    }

    fn draw(&mut self, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 3000.0),
            )),
            events,
            ..Default::default()
        };
        let (app, frame) = (&mut self.app, &mut self.frame);
        let mut out = self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, frame));
        out.textures_delta.clear();
        self.drawn.clear();
        for s in &out.shapes {
            texts(&s.shape, &mut self.drawn);
        }
    }

    /// Frames until the launcher's checks are done and the screen is still.
    fn settle(&mut self) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut still = 0;
        while still < 4 {
            assert!(std::time::Instant::now() < until, "never settled");
            self.draw(Vec::new());
            let working = self.app.busy()
                || self.app.ui.fixing.is_some()
                || self
                    .app
                    .ui
                    .recipe_page
                    .as_ref()
                    .is_some_and(|p| p.working());
            if working {
                still = 0;
                std::thread::sleep(std::time::Duration::from_millis(10));
            } else {
                still += 1;
            }
        }
    }

    fn shows(&self, part: &str) -> bool {
        self.drawn.iter().any(|(t, _)| t.contains(part))
    }

    /// Leaves the instance editor: Cancel, or Back to instances where the
    /// bar has nothing to save.
    fn leave_editor(&mut self) {
        if self.drawn.iter().any(|(t, _)| t == "Cancel") {
            self.click("Cancel");
        } else {
            self.click("Back to instances");
        }
    }

    /// Clicks the widget labelled `label`.
    fn click(&mut self, label: &str) {
        let pos = self
            .drawn
            .iter()
            .find(|(t, _)| t == label)
            .map(|(_, r)| r.center())
            .unwrap_or_else(|| panic!("no '{label}' on screen: {:?}", self.drawn));
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        self.draw(vec![egui::Event::PointerMoved(pos)]);
        self.draw(vec![press(true)]);
        self.draw(vec![press(false)]);
        self.settle();
    }

    fn note(&self) -> String {
        self.app
            .ui
            .note
            .as_ref()
            .map_or(String::new(), |(n, _)| n.clone())
    }
}

/// A recipe `r.toml` on the base `sa` (none if `base` is empty).
fn recipe(dir: &Path, base: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("r.toml");
    std::fs::write(&path, format!("[recipe]\nid = 'r'\nbase = '{base}'\n")).unwrap();
    path
}

/// The hash list of the base `sa`: one file holding `data`.
fn base_list(dir: &Path, data: &[u8]) {
    std::fs::create_dir_all(dir.join("bases")).unwrap();
    std::fs::write(
        dir.join("bases/sa.toml"),
        format!(
            "[base]\nid = 'sa'\n\n[files]\n'HUNTDAT/X.CAR' = '{}'\n",
            c2_mods::recipe::sha256(data)
        ),
    )
    .unwrap();
}

/// A made-up game folder whose one file holds `data`.
fn game(dir: &Path, data: &[u8]) -> PathBuf {
    std::fs::create_dir_all(dir.join("HUNTDAT")).unwrap();
    std::fs::write(dir.join("HUNTDAT/X.CAR"), data).unwrap();
    dir.to_path_buf()
}

fn remember(w: &mut Window, path: &Path, game: Option<PathBuf>) {
    w.app.cfg.remembered.push(RecipeUse {
        path: path.to_path_buf(),
        game,
        ..Default::default()
    });
}

#[test]
fn a_page_with_no_game_does_not_call_it_a_different_game() {
    isolated(
        "a_page_with_no_game_does_not_call_it_a_different_game",
        |scratch| {
            let mut wrong = Vec::new();
            // An instance naming a base game, and one just made with + New.
            for base in ["sa", ""] {
                let dir = scratch.join(format!("recipes-{base}"));
                let path = recipe(&dir, base);
                base_list(&dir, b"sa");
                let mut w = Window::past_notices(scratch);
                w.app.start(path, crate::instances::Destination::Play);
                w.settle();
                assert!(w.app.ui.recipe_page.is_some(), "the page stays open");
                assert!(w.shows("none yet"), "there is no game");
                for text in [
                    "That folder isn't this instance's base game",
                    "Use this game anyway",
                ] {
                    if w.shows(text) {
                        wrong.push(format!("base '{base}', no game folder: shows \"{text}\""));
                    }
                }
            }
            assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        },
    );
}

#[test]
fn accepting_no_game_does_not_continue_to_play() {
    isolated("accepting_no_game_does_not_continue_to_play", |scratch| {
        let dir = scratch.join("recipes");
        let path = recipe(&dir, "sa");
        base_list(&dir, b"sa");
        let mut w = Window::past_notices(scratch);
        w.app.start(path, crate::instances::Destination::Play);
        w.settle();
        if w.shows("Use this game anyway") {
            w.click("Use this game anyway");
        }
        let note = w.note();
        assert!(
            w.app.ui.recipe_page.is_some() && w.app.cfg.recipe.is_none(),
            "the page closed and the instance was put in use with no game; note: {note:?}"
        );
    });
}

/// Fix missing on `path`, run to its message.
fn fixed(w: &mut Window, path: &Path) -> String {
    w.app.fix_missing(path.to_path_buf());
    w.settle();
    w.note()
}

#[test]
fn fix_missing_tells_the_base_from_another_game() {
    isolated("fix_missing_tells_the_base_from_another_game", |scratch| {
        for (data, want) in [
            (b"sa", "everything was found"),
            (b"zz", "base game isn't the one"),
        ] {
            let dir = scratch.join(want);
            let path = recipe(&dir, "sa");
            base_list(&dir, b"sa");
            let mut w = Window::past_notices(scratch);
            remember(&mut w, &path, Some(game(&dir.join("game"), data)));
            let note = fixed(&mut w, &path);
            assert!(note.contains(want), "{note}");
        }
    });
}

#[test]
fn fix_missing_with_no_game_does_not_report_a_wrong_base() {
    isolated(
        "fix_missing_with_no_game_does_not_report_a_wrong_base",
        |scratch| {
            let dir = scratch.join("recipes");
            let path = recipe(&dir, "sa");
            base_list(&dir, b"sa");
            let mut w = Window::past_notices(scratch);
            let note = fixed(&mut w, &path);
            assert!(!note.contains("everything was found"), "{note}");
            assert!(
                !note.contains("isn't the one"),
                "no game folder at all, but: {note}"
            );
            assert!(note.contains("no game folder"), "{note}");
        },
    );
}

#[test]
fn fix_missing_with_a_broken_hash_list_does_not_report_success() {
    isolated(
        "fix_missing_with_a_broken_hash_list_does_not_report_success",
        |scratch| {
            let mut wrong = Vec::new();
            // The list unreadable or absent; with a game folder and without.
            for (case, list, with_game) in [
                ("broken list, a game", Some("[base\n"), true),
                ("missing list, a game", None, true),
                ("missing list, no game", None, false),
            ] {
                let dir = scratch.join(case);
                let path = recipe(&dir, "sa");
                if let Some(text) = list {
                    std::fs::create_dir_all(dir.join("bases")).unwrap();
                    std::fs::write(dir.join("bases/sa.toml"), text).unwrap();
                }
                let mut w = Window::past_notices(scratch);
                if with_game {
                    remember(&mut w, &path, Some(game(&dir.join("game"), b"sa")));
                }
                let note = fixed(&mut w, &path);
                if note.contains("everything was found")
                    || !note.contains("can't be checked")
                    || note.contains("no game folder") == with_game
                {
                    wrong.push(format!("{case}: {note}"));
                }
            }
            assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        },
    );
}

#[test]
fn fix_missing_reports_the_downloads_and_the_base_together() {
    isolated(
        "fix_missing_reports_the_downloads_and_the_base_together",
        |scratch| {
            let dir = scratch.join("recipes");
            let path = recipe(&dir, "sa");
            base_list(&dir, b"sa");
            let text = std::fs::read_to_string(&path).unwrap();
            std::fs::write(
                &path,
                format!(
                    "{text}[[mods]]\nid = 'absent'\n[mods.files]\n'HUNTDAT/X.CAR' = 'sha256:00'\n"
                ),
            )
            .unwrap();
            let mut w = Window::past_notices(scratch);
            remember(&mut w, &path, Some(game(&dir.join("game"), b"zz")));
            let note = fixed(&mut w, &path);
            assert!(note.contains("still missing absent"), "{note}");
            assert!(note.contains("base game isn't the one"), "{note}");
        },
    );
}

#[test]
fn a_new_player_stays_new_once_the_settings_are_saved() {
    isolated("a_new_player_stays_new_once_the_settings_are_saved", |_| {
        // The game's options alone (the DHC OS switch) are no earlier use.
        let data = crate::config::data_dir();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("c2rs.cfg"), "dhc_terminal = 1\n").unwrap();
        let mut w = Window::start();
        w.app.save();
        // Saves made since: still not someone who upgraded.
        std::fs::write(data.join("trophy00.sav"), b"x").unwrap();
        let mut w = Window::start();
        w.settle();
        assert!(!w.shows("Got it"), "{:?}", w.drawn);
    });
}

#[test]
fn saves_from_the_game_alone_make_an_earlier_player() {
    isolated("saves_from_the_game_alone_make_an_earlier_player", |_| {
        let data = crate::config::data_dir();
        // Shared saves, the Ice Age profile's and an instance's.
        for save in [
            "trophy00.sav",
            "ice-age/TROPHY01.SAV",
            "instances/72/trophy02.sav",
        ] {
            let _ = std::fs::remove_dir_all(&data);
            let save = data.join(save);
            std::fs::create_dir_all(save.parent().unwrap()).unwrap();
            std::fs::write(&save, b"x").unwrap();
            let mut w = Window::start();
            w.settle();
            assert!(w.shows("Got it"), "{}", save.display());
        }
    });
}

#[test]
fn settings_that_cannot_be_read_make_an_earlier_player() {
    isolated(
        "settings_that_cannot_be_read_make_an_earlier_player",
        |_| {
            let data = crate::config::data_dir();
            std::fs::create_dir_all(&data).unwrap();
            std::fs::write(data.join("launcher.toml"), "x = [").unwrap();
            // The first start sets the file aside; the next finds only that.
            for start in ["broken", "set aside"] {
                let mut w = Window::start();
                w.settle();
                assert!(w.shows("Got it"), "{start}");
            }
            assert!(!data.join("launcher.toml").exists());
        },
    );
}

#[test]
fn a_player_with_earlier_settings_is_shown_the_upgrade_notices() {
    isolated(
        "a_player_with_earlier_settings_is_shown_the_upgrade_notices",
        |_| {
            // Settings from a version that recorded no notices.
            let data = crate::config::data_dir();
            std::fs::create_dir_all(&data).unwrap();
            std::fs::write(data.join("launcher.toml"), "[playtime]\n'old.toml' = 60\n").unwrap();
            let mut w = Window::start();
            w.settle();
            assert!(w.shows("Recipes made before v0.8.0"), "{:?}", w.drawn);
            w.click("Got it");
            assert!(w.shows("Back up your saves"), "{:?}", w.drawn);
            w.click("Got it");
            assert!(!w.shows("Got it"));
        },
    );
}

#[test]
fn a_new_player_is_not_shown_upgrade_notices() {
    isolated("a_new_player_is_not_shown_upgrade_notices", |_| {
        assert!(!crate::config::data_dir().exists(), "nothing saved yet");
        let mut w = Window::start();
        w.settle();
        let mut shown = Vec::new();
        while w.shows("Got it") && shown.len() < 5 {
            for title in ["Recipes made before v0.8.0", "Back up your saves"] {
                if w.shows(title) {
                    shown.push(title);
                }
            }
            w.click("Got it");
        }
        assert!(
            shown.is_empty(),
            "first launch showed upgrade notices: {shown:?}"
        );
    });
}

#[test]
fn android_texts_match_what_the_build_accepts() {
    isolated("android_texts_match_what_the_build_accepts", |scratch| {
        let dir = scratch.join("recipes");
        let path = recipe(&dir, "");
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        // A PC game (no APK marker) is accepted.
        assert!(crate::android::validate_base(&game(&dir.join("pc"), b"pc")).is_ok());
        let mut wrong = Vec::new();
        let mut w = Window::past_notices(scratch);
        remember(&mut w, &path, Some(empty.clone()));
        w.app.ui.build_for = Some(path);
        w.app.ui.tab = Tab::Build;
        w.settle();
        if w.shows("needs an APK base") {
            wrong.push("platform button: \"(needs an APK base)\"".to_string());
        }
        w.app.ui.tab = Tab::Android;
        w.settle();
        if w.shows("must be built from your own mobile APK") {
            wrong.push("Android page help: \"must be built from your own mobile APK\"".into());
        }
        let error = crate::android::validate_base(&empty).unwrap_err();
        if error.contains("Use my APK as the game") {
            wrong.push(format!("error names a control that is gone: {error}"));
        }
        // The controls it names are on the Base game page.
        w.app.edit_recipe(&w.app.ui.build_for.clone().unwrap());
        w.settle();
        for label in ["Choose game folder...", "Build from my APK..."] {
            if !error.contains(label) || !w.shows(label) {
                wrong.push(format!(
                    "\"{label}\" not in the error and on the page: {error}"
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    });
}

#[test]
fn windows_help_names_controls_that_exist() {
    isolated("windows_help_names_controls_that_exist", |scratch| {
        let mut w = Window::past_notices(scratch);
        w.app.ui.tab = Tab::Windows;
        w.settle();
        assert!(w.shows("Windows package"), "{:?}", w.drawn);
        assert!(
            !w.shows("Select Build Windows on Instances"),
            "no control is called 'Build Windows': it is Build, then Windows"
        );
    });
}

/// A file made in the recipes folder beside the test program, removed after.
struct Made(PathBuf);

impl Drop for Made {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn cancel_after_new_leaves_no_instance() {
    isolated("cancel_after_new_leaves_no_instance", |scratch| {
        let dir = crate::config::recipes_dir();
        let program = std::env::current_exe().unwrap();
        assert!(
            dir.starts_with(program.parent().unwrap()),
            "only ever write beside the test program: {}",
            dir.display()
        );
        let name = format!("first run {}", std::process::id());
        let made = Made(dir.join(format!("{}.toml", crate::instances::id_from(&name))));
        let mut w = Window::past_notices(scratch);
        w.settle();
        w.click("+ New");
        w.draw(vec![egui::Event::Text(name)]);
        w.settle();
        w.click("OK");
        assert!(w.app.ui.recipe_edit.is_some(), "{}", w.note());
        w.click("Cancel");
        assert!(w.app.ui.recipe_edit.is_none(), "left the editor");
        assert!(
            !made.0.exists(),
            "cancelled, but the instance stays: {}",
            made.0.display()
        );
    });
}

/// By design (`docs/DECISIONS.md`, 2026-12-22): the checkbox in the instance
/// editor is the game's own setting for that instance, so it is written at
/// once, where the game reads it, and the editor's Cancel is no undo. The
/// settings file every instance shares is the default and is left alone.
#[test]
fn the_dhc_terminal_switch_is_the_instances_own_and_survives_cancel() {
    isolated(
        "the_dhc_terminal_switch_is_the_instances_own_and_survives_cancel",
        |scratch| {
            let data = crate::config::data_dir();
            std::fs::create_dir_all(&data).unwrap();
            let settings = data.join("c2rs.cfg");
            let global = "fog = 1\ndhc_terminal = 0\n";
            std::fs::write(&settings, global).unwrap();
            let path = recipe(&scratch.join("recipes"), "");
            let mut w = Window::past_notices(scratch);
            w.app.edit_recipe(&path);
            w.settle();
            assert!(w.shows("for this instance only"), "the page says so");
            w.click("DHC OS terminal (main menu and hunt setup)");
            let own = instance_settings("r");
            assert_eq!(std::fs::read_to_string(&own).unwrap(), "dhc_terminal = 1\n");
            // The recipe is unchanged, so the bar offers only the way back.
            assert!(!w.shows("Save and exit"), "nothing to save in the recipe");
            w.click("Back to instances");
            assert!(w.app.ui.recipe_edit.is_none(), "left the editor");
            assert_eq!(std::fs::read_to_string(&own).unwrap(), "dhc_terminal = 1\n");
            assert_eq!(std::fs::read_to_string(&settings).unwrap(), global);
            assert!(crate::game_cfg::terminal("r"));
            assert!(!crate::game_cfg::terminal("other"), "not another's");
        },
    );
}

/// Instance `id`'s own settings file as the game finds it: `c2-pc`'s
/// `save::instance_dir` and `settings_instance` use these same functions.
fn instance_settings(id: &str) -> PathBuf {
    use c2_core::user_data::{data_dir, instance_dir, INSTANCE_SETTINGS};
    instance_dir(&data_dir(), id).join(INSTANCE_SETTINGS)
}

#[test]
fn the_launcher_writes_an_instances_settings_where_the_game_reads_them() {
    isolated(
        "the_launcher_writes_an_instances_settings_where_the_game_reads_them",
        |_| {
            crate::game_cfg::set_terminal("a/b", true).unwrap();
            let file = instance_settings("a/b");
            // The game's own test (`settings_instance`) pins the same layout.
            assert!(file.ends_with("c2rs/instances/612f62/instance.cfg"));
            assert_eq!(
                std::fs::read_to_string(&file).unwrap(),
                "dhc_terminal = 1\n"
            );
            // What the game keeps there stays, and its change is seen.
            std::fs::write(&file, "dhc_theme = 3\ndhc_terminal = 0\n").unwrap();
            crate::game_cfg::refresh();
            assert!(!crate::game_cfg::terminal("a/b"));
            crate::game_cfg::set_terminal("a/b", true).unwrap();
            assert_eq!(
                std::fs::read_to_string(&file).unwrap(),
                "dhc_theme = 3\ndhc_terminal = 1\n"
            );
        },
    );
}

#[test]
fn the_terminal_recommendation_turns_it_on_for_that_instance_alone() {
    isolated(
        "the_terminal_recommendation_turns_it_on_for_that_instance_alone",
        |scratch| {
            let path = recipe(&scratch.join("recipes"), "");
            let mut w = Window::past_notices(scratch);
            assert!(w.app.dhc_hint_answer(&path, true));
            assert!(crate::game_cfg::terminal("r"));
            assert!(!crate::game_cfg::terminal("other"));
            assert!(!crate::config::data_dir().join("c2rs.cfg").exists());
        },
    );
}
