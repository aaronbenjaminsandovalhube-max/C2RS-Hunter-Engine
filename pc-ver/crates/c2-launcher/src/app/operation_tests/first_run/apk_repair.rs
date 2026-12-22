//! Fix missing for an instance built from an APK, on small made-up APKs
//! and game folders.
use super::*;
use crate::jobs::ApkTarget;
use crate::source_text as text;
use crate::sources::Title;

/// The recipe `r.toml` on a base built from the APK holding `apk`.
pub(super) fn apk_recipe(dir: &Path, apk: &[u8]) -> PathBuf {
    let path = recipe(dir, "sa");
    std::fs::create_dir_all(dir.join("bases")).unwrap();
    std::fs::write(
        dir.join("bases/sa.toml"),
        format!(
            "[base]\nid = 'sa'\napk = '{}'\n",
            c2_mods::recipe::sha256(apk)
        ),
    )
    .unwrap();
    path
}

/// A made-up game folder built from the APK holding `apk` by this converter.
pub(super) fn built(dir: &Path, apk: &[u8]) -> PathBuf {
    built_by(dir, apk, Some(c2_mods::mobile_base::CONVERTER))
}

/// [`built`] by the converter `version`; `None`: from before it was recorded.
fn built_by(dir: &Path, apk: &[u8], version: Option<u32>) -> PathBuf {
    std::fs::create_dir_all(dir.join("HUNTDAT")).unwrap();
    let stamp = version.map_or(String::new(), |v| format!("converter {v}\n"));
    std::fs::write(
        dir.join(c2_mods::mobile_base::SOURCE_APK),
        format!("{}\n{stamp}", c2_mods::recipe::sha256(apk)),
    )
    .unwrap();
    dir.to_path_buf()
}

pub(super) fn remembered_game(w: &Window, path: &Path) -> Option<PathBuf> {
    w.app.cfg.remembered(path).and_then(|r| r.game.clone())
}

#[test]
fn a_gone_apk_folder_is_found_again_among_the_built_games() {
    isolated(
        "apk_repair::a_gone_apk_folder_is_found_again_among_the_built_games",
        |scratch| {
            let dir = scratch.join("recipes");
            let path = apk_recipe(&dir, b"apk");
            let apk_base = crate::config::data_dir().join("apk-base");
            built(&apk_base.join("other"), b"other apk");
            // Half-built leftovers are never taken.
            built(&apk_base.join(".c2rs-install-game/data"), b"apk");
            let copy = built(&apk_base.join("game"), b"apk");
            let mut w = Window::past_notices(scratch);
            remember(&mut w, &path, Some(dir.join("gone")));
            let note = fixed(&mut w, &path);
            assert!(note.contains("everything was found"), "{note}");
            assert_eq!(remembered_game(&w, &path), Some(copy));
        },
    );
}

#[test]
fn building_from_an_apk_assigns_it() {
    isolated("apk_repair::building_from_an_apk_assigns_it", |scratch| {
        let apk = scratch.join("Dino Hunter.apk");
        std::fs::write(&apk, b"apk").unwrap();
        for (id, title) in [
            ("dinohunter-apk", Title::DhcApk),
            ("iceage-apk", Title::IceAgeApk),
        ] {
            let out = built(&scratch.join(id), b"apk");
            let marker = out.join(c2_mods::mobile_base::SOURCE_APK);
            std::fs::write(marker, format!("sha256:00\ngame_id {id}\n")).unwrap();
            let mut w = Window::past_notices(scratch);
            w.app.apk_base_done(out, &apk, ApkTarget::Game);
            assert_eq!(w.app.cfg.sources.path(title), Some(apk.as_path()));
            let size = w.app.cfg.sources.paths[&title].size;
            assert_eq!(size, Some(3));
            // Kept in the settings file.
            assert_eq!(
                Window::start().app.cfg.sources.path(title),
                Some(apk.as_path())
            );
        }
    });
}

/// An APK instance whose game folder is gone, with `assigned` as the APK
/// assigned for Dinosaur Hunter, after Fix missing. The base is the APK
/// holding `apk`.
fn gone(scratch: &Path, assigned: Option<PathBuf>) -> (Window, PathBuf) {
    let dir = scratch.join("recipes");
    let path = apk_recipe(&dir, b"apk");
    let mut w = Window::past_notices(scratch);
    if let Some(apk) = assigned {
        w.app.cfg.sources.remember(Title::DhcApk, &apk);
    }
    remember(&mut w, &path, Some(dir.join("game")));
    fixed(&mut w, &path);
    (w, path)
}

pub(super) fn assigned_apk(scratch: &Path, data: &[u8]) -> PathBuf {
    let apk = scratch.join("game.apk");
    std::fs::write(&apk, data).unwrap();
    apk
}

fn nothing_built() -> bool {
    !crate::config::data_dir().join("apk-base").exists()
}

#[test]
fn files_present_ask_nothing() {
    isolated("apk_repair::files_present_ask_nothing", |scratch| {
        let dir = scratch.join("recipes");
        let path = apk_recipe(&dir, b"apk");
        let mut w = Window::past_notices(scratch);
        let apk = assigned_apk(scratch, b"apk");
        w.app.cfg.sources.remember(Title::DhcApk, &apk);
        remember(&mut w, &path, Some(built(&dir.join("game"), b"apk")));
        let note = fixed(&mut w, &path);
        assert!(note.contains("everything was found"), "{note}");
        assert!(w.app.ui.dialog.is_none());
        assert!(!w.shows(text::APK_REBUILD));
    });
}

#[test]
fn gone_files_offer_a_rebuild_and_build_nothing_unasked() {
    isolated(
        "apk_repair::gone_files_offer_a_rebuild_and_build_nothing_unasked",
        |scratch| {
            let apk = assigned_apk(scratch, b"apk");
            let (mut w, _) = gone(scratch, Some(apk));
            assert!(w.shows(text::APK_REPAIR_NEEDED), "{:?}", w.drawn);
            assert!(w.note().contains(text::FIX_APK_GONE), "{}", w.note());
            for button in [text::APK_REBUILD, text::APK_CHOOSE_FOLDER, text::APK_CANCEL] {
                assert!(w.shows(button), "{button}");
            }
            assert!(!w.shows(text::APK_OPEN_SETTINGS));
            assert!(nothing_built());
            w.click(text::APK_CANCEL);
            assert!(w.app.ui.dialog.is_none() && nothing_built());
        },
    );
}

#[test]
fn no_assigned_apk_points_to_settings() {
    isolated(
        "apk_repair::no_assigned_apk_points_to_settings",
        |scratch| {
            let (mut w, _) = gone(scratch, None);
            assert!(w.shows(text::APK_REPAIR_NONE), "{:?}", w.drawn);
            assert!(!w.shows(text::APK_REBUILD));
            w.click(text::APK_OPEN_SETTINGS);
            assert_eq!(
                w.app.ui.sources.stage,
                Some(crate::app::sources::Stage::Welcome)
            );
            assert!(nothing_built());
        },
    );
}

#[test]
fn an_assigned_apk_that_is_gone_is_named() {
    isolated(
        "apk_repair::an_assigned_apk_that_is_gone_is_named",
        |scratch| {
            let apk = scratch.join("gone.apk");
            let (w, _) = gone(scratch, Some(apk.clone()));
            assert!(w.shows(&text::apk_repair_gone(&apk)), "{:?}", w.drawn);
            assert!(!w.shows(text::APK_REBUILD));
            assert!(nothing_built());
        },
    );
}

#[test]
fn another_version_of_the_apk_is_not_used() {
    isolated(
        "apk_repair::another_version_of_the_apk_is_not_used",
        |scratch| {
            let apk = assigned_apk(scratch, b"newer");
            let (w, _) = gone(scratch, Some(apk));
            assert!(w.shows(text::APK_REPAIR_DIFFERENT), "{:?}", w.drawn);
            assert!(!w.shows(text::APK_REBUILD));
            assert!(nothing_built());
        },
    );
}

#[test]
fn an_instance_without_an_apk_gets_no_apk_text() {
    isolated(
        "apk_repair::an_instance_without_an_apk_gets_no_apk_text",
        |scratch| {
            let dir = scratch.join("recipes");
            let path = recipe(&dir, "sa");
            base_list(&dir, b"sa");
            let mut w = Window::past_notices(scratch);
            remember(&mut w, &path, Some(dir.join("gone")));
            let note = fixed(&mut w, &path);
            assert!(!note.contains("APK"), "{note}");
            assert!(w.app.ui.dialog.is_none());
            assert!(!w.drawn.iter().any(|(t, _)| t.contains("Android APK")));
        },
    );
}

#[test]
fn a_chosen_folder_is_kept_and_checked_again() {
    isolated(
        "apk_repair::a_chosen_folder_is_kept_and_checked_again",
        |scratch| {
            let (mut w, path) = gone(scratch, None);
            let empty = scratch.join("empty");
            std::fs::create_dir_all(&empty).unwrap();
            w.app.repair_folder_picked(path.clone(), empty);
            assert!(w.note().contains("isn't a game folder"), "{}", w.note());
            let chosen = built(&scratch.join("chosen"), b"apk");
            w.app.repair_folder_picked(path.clone(), chosen.clone());
            w.settle();
            assert!(w.note().contains("everything was found"), "{}", w.note());
            assert_eq!(remembered_game(&w, &path), Some(chosen));
        },
    );
}

#[test]
fn a_rebuilt_game_becomes_the_instances_and_is_checked() {
    isolated(
        "apk_repair::a_rebuilt_game_becomes_the_instances_and_is_checked",
        |scratch| {
            let apk = assigned_apk(scratch, b"apk");
            let (mut w, path) = gone(scratch, Some(apk.clone()));
            w.click(text::APK_CANCEL);
            let out = built(&scratch.join("rebuilt"), b"apk");
            let target = ApkTarget::Repair(path.clone());
            w.app.apk_base_done(out.clone(), &apk, target);
            w.settle();
            assert!(w.note().contains("everything was found"), "{}", w.note());
            assert_eq!(remembered_game(&w, &path), Some(out));
        },
    );
}

#[test]
fn a_rebuild_leaves_an_occupied_folder_alone() {
    isolated(
        "apk_repair::a_rebuild_leaves_an_occupied_folder_alone",
        |scratch| {
            let apk = assigned_apk(scratch, b"apk");
            let (mut w, _) = gone(scratch, Some(apk));
            let original = scratch.join("recipes/game");
            std::fs::create_dir_all(&original).unwrap();
            std::fs::write(original.join("mine"), b"mine").unwrap();
            // The made-up APK cannot be built; the target is chosen first.
            w.click(text::APK_REBUILD);
            let job = w.app.job.current().unwrap();
            assert_eq!(job.title, "Building the game from your APK");
            let log = job.lines().join("\n");
            assert!(log.contains("was left untouched"), "{log}");
            assert!(log.contains("apk-base"), "{log}");
            assert_eq!(std::fs::read(original.join("mine")).unwrap(), b"mine");
            assert_eq!(std::fs::read_dir(&original).unwrap().count(), 1);
        },
    );
}

/// An instance on a game built from the APK holding `apk` by the converter
/// `version`, after Fix missing.
fn on_build(scratch: &Path, version: Option<u32>, assigned: bool) -> (Window, PathBuf, PathBuf) {
    let dir = scratch.join("recipes");
    let path = apk_recipe(&dir, b"apk");
    let game = built_by(&dir.join("game"), b"apk", version);
    let mut w = Window::past_notices(scratch);
    if assigned {
        let apk = assigned_apk(scratch, b"apk");
        w.app.cfg.sources.remember(Title::DhcApk, &apk);
    }
    remember(&mut w, &path, Some(game.clone()));
    let note = fixed(&mut w, &path);
    assert!(note.contains("everything was found"), "{note}");
    (w, path, game)
}

#[test]
fn a_build_by_an_older_converter_offers_a_rebuild_and_stays_in_use() {
    isolated(
        "apk_repair::a_build_by_an_older_converter_offers_a_rebuild_and_stays_in_use",
        |scratch| {
            for version in [None, Some(c2_mods::mobile_base::CONVERTER - 1)] {
                let (mut w, path, game) = on_build(scratch, version, true);
                assert!(w.shows(text::APK_REPAIR_OLDER), "{:?}", w.drawn);
                assert!(w.shows(text::APK_REBUILD) && nothing_built());
                w.click(text::APK_CANCEL);
                assert!(w.app.ui.dialog.is_none() && nothing_built());
                assert_eq!(remembered_game(&w, &path), Some(game));
            }
        },
    );
}

#[test]
fn an_older_build_without_its_apk_points_to_settings() {
    isolated(
        "apk_repair::an_older_build_without_its_apk_points_to_settings",
        |scratch| {
            let (w, _, _) = on_build(scratch, None, false);
            assert!(w.shows(text::APK_REPAIR_OLDER_NO_APK), "{:?}", w.drawn);
            assert!(w.shows(text::APK_OPEN_SETTINGS) && !w.shows(text::APK_REBUILD));
        },
    );
}

#[test]
fn a_build_by_this_converter_is_not_asked_about() {
    isolated(
        "apk_repair::a_build_by_this_converter_is_not_asked_about",
        |scratch| {
            let version = Some(c2_mods::mobile_base::CONVERTER);
            let (w, _, _) = on_build(scratch, version, true);
            assert!(w.app.ui.dialog.is_none());
        },
    );
}

/// A second instance on the same older build takes the first one's rebuild,
/// and the older folder stays.
#[test]
fn a_rebuild_already_made_from_that_apk_is_taken() {
    isolated(
        "apk_repair::a_rebuild_already_made_from_that_apk_is_taken",
        |scratch| {
            let (mut w, path, game) = on_build(scratch, None, true);
            let apk_base = crate::config::data_dir().join("apk-base");
            built_by(&apk_base.join("a-older"), b"apk", None);
            built(&apk_base.join("b-other"), b"other");
            let rebuilt = built(&apk_base.join("c-rebuilt"), b"apk");
            w.click(text::APK_REBUILD);
            assert!(w.note().contains("everything was found"), "{}", w.note());
            assert!(w.app.ui.dialog.is_none());
            assert_eq!(remembered_game(&w, &path), Some(rebuilt));
            assert!(game.join("HUNTDAT").is_dir());
        },
    );
}
