//! An APK chosen by hand for an instance is put in Settings or kept for that
//! instance only, as the player says.
use super::apk_addons::menu_apk;
use super::apk_imports::{import, log, me_instance, weapon_apk, WEAPON};
use super::apk_repair::built;
use super::*;
use crate::app::apk_choice::{Keep, Making};
use crate::jobs::ApkTarget;
use crate::source_text as text;
use crate::sources::Title;

/// What the settings file keeps: the APK in Settings, and the instance's.
fn saved(path: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let cfg = Window::start().app.cfg;
    let own = cfg.instance_apks.get(path);
    (
        cfg.sources.path(Title::DhcApk).map(Path::to_path_buf),
        own.and_then(|own| own.get(&Title::DhcApk).cloned()),
    )
}

/// The editor on an instance with the Modder's Edition, and `in_settings`
/// as the APK in Settings.
fn editing(scratch: &Path, in_settings: &Path) -> (Window, PathBuf) {
    let mut w = Window::past_notices(scratch);
    let path = me_instance(&mut w, scratch);
    w.app.cfg.sources.remember(Title::DhcApk, in_settings);
    w.app.save();
    w.app.edit_recipe(&path);
    w.settle();
    (w, path)
}

fn made() -> PathBuf {
    crate::config::data_dir().join("mobile/game").join(WEAPON)
}

#[test]
fn an_import_updates_settings_when_told_to() {
    isolated(
        "apk_choice::an_import_updates_settings_when_told_to",
        |scratch| {
            let old = scratch.join("old.apk");
            let (mut w, path) = editing(scratch, &old);
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            // Chosen for this instance only before.
            w.app.cfg.keep_instance_apk(&path, Title::DhcApk, &old);
            w.app.apk_chosen(apk.clone(), Making::AddOns);
            w.settle();
            for shown in [text::APK_USE_TITLE, text::APK_USE_HELP, text::APK_CANCEL] {
                assert!(w.shows(shown), "{shown}: {:?}", w.drawn);
            }
            assert!(!made().exists(), "made before the answer");
            w.click(text::APK_USE_SETTINGS);
            assert!(made().is_dir(), "{}", log(&w));
            assert_eq!(saved(&path), (Some(apk), None));
        },
    );
}

#[test]
fn an_import_for_one_instance_leaves_settings_alone_and_repairs_it() {
    isolated(
        "apk_choice::an_import_for_one_instance_leaves_settings_alone_and_repairs_it",
        |scratch| {
            let other = weapon_apk(&scratch.join("other.apk"), 2);
            let (mut w, path) = editing(scratch, &other);
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            w.app.apk_chosen(apk.clone(), Making::AddOns);
            w.settle();
            w.click(text::APK_USE_INSTANCE);
            assert!(made().is_dir(), "{}", log(&w));
            assert_eq!(saved(&path), (Some(other.clone()), Some(apk.clone())));
            w.click("Save and exit");
            // Fix missing goes by the instance's own APK.
            std::fs::remove_dir_all(made()).unwrap();
            fixed(&mut w, &path);
            assert!(w.shows(&text::apk_own_used(&apk)), "{:?}", w.drawn);
            w.click(text::APK_REBUILD);
            assert!(w.note().contains("everything was found"), "{}", w.note());
            assert!(made().is_dir());
            assert_eq!(saved(&path), (Some(other), Some(apk.clone())));
            // A copy of the instance has it too; a deleted one keeps nothing.
            let copy = path.with_file_name("copy.toml");
            std::fs::copy(&path, &copy).unwrap();
            w.app.recipe_saved(&path, &copy);
            assert!(w.app.cfg.is_instance_apk(&copy, &apk));
            w.app.remove_instance(&copy).unwrap();
            assert!(!w.app.cfg.is_instance_apk(&copy, &apk));
        },
    );
}

#[test]
fn an_instances_own_apk_that_is_gone_is_named() {
    isolated(
        "apk_choice::an_instances_own_apk_that_is_gone_is_named",
        |scratch| {
            let mut w = Window::past_notices(scratch);
            let path = me_instance(&mut w, scratch);
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            import(&mut w, &path, apk.clone());
            w.click("Save and exit");
            w.app.cfg.keep_instance_apk(&path, Title::DhcApk, &apk);
            std::fs::remove_dir_all(made()).unwrap();
            std::fs::write(&apk, b"another").unwrap();
            let note = fixed(&mut w, &path);
            assert!(note.contains(text::APK_OWN_DIFFERENT), "{note}");
            std::fs::remove_file(&apk).unwrap();
            let note = fixed(&mut w, &path);
            assert!(note.contains(&text::apk_own_gone(&apk)), "{note}");
        },
    );
}

#[test]
fn cancel_or_a_failed_import_keeps_nothing() {
    isolated(
        "apk_choice::cancel_or_a_failed_import_keeps_nothing",
        |scratch| {
            let old = scratch.join("old.apk");
            let (mut w, path) = editing(scratch, &old);
            let broken = scratch.join("broken.apk");
            std::fs::write(&broken, b"not an APK").unwrap();
            for making in [Making::AddOns, Making::BaseGame] {
                for answer in [
                    text::APK_CANCEL,
                    text::APK_USE_SETTINGS,
                    text::APK_USE_INSTANCE,
                ] {
                    w.app.apk_chosen(broken.clone(), making);
                    w.settle();
                    w.click(answer);
                    assert!(w.app.ui.dialog.is_none() && w.app.ui.apk_keep.is_none());
                    assert_eq!(saved(&path), (Some(old.clone()), None));
                }
            }
        },
    );
}

#[test]
fn the_apk_in_settings_is_not_asked_about() {
    isolated(
        "apk_choice::the_apk_in_settings_is_not_asked_about",
        |scratch| {
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            let (mut w, path) = editing(scratch, &apk);
            w.app.apk_chosen(apk.clone(), Making::AddOns);
            w.settle();
            assert!(!w.shows(text::APK_USE_TITLE));
            assert!(made().is_dir(), "{}", log(&w));
            assert_eq!(saved(&path), (Some(apk), None));
        },
    );
}

/// Every way an APK is chosen for a base game asks: the picker, and a drop
/// on the editor.
#[test]
fn a_base_game_from_an_apk_follows_the_answer() {
    isolated(
        "apk_choice::a_base_game_from_an_apk_follows_the_answer",
        |scratch| {
            let old = scratch.join("old.apk");
            let (mut w, path) = editing(scratch, &old);
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            w.app.dropped(vec![apk.clone()]);
            w.settle();
            assert!(w.shows(text::APK_USE_TITLE), "{:?}", w.drawn);
            w.click(text::APK_CANCEL);
            let out = built(&scratch.join("built"), b"apk");
            let marker = out.join(c2_mods::mobile_base::SOURCE_APK);
            std::fs::write(marker, "sha256:00\ngame_id dinohunter-apk\n").unwrap();
            for only_here in [true, false] {
                w.app.ui.apk_keep = Some(Keep {
                    recipe: path.clone(),
                    only_here,
                });
                w.app.apk_base_done(out.clone(), &apk, ApkTarget::Recipe);
                let want = if only_here {
                    (Some(old.clone()), Some(apk.clone()))
                } else {
                    (Some(apk.clone()), None)
                };
                assert_eq!(saved(&path), want);
                w.settle();
            }
            // Fix missing's rebuild assigns nothing: its APK was assigned.
            w.app.ui.recipe_edit = None;
            w.app
                .apk_base_done(out, &old, ApkTarget::Repair(path.clone()));
            assert_eq!(saved(&path), (Some(apk), None));
        },
    );
}

#[test]
fn a_menu_overlay_from_an_apk_follows_the_answer() {
    isolated(
        "apk_choice::a_menu_overlay_from_an_apk_follows_the_answer",
        |scratch| {
            for (answer, name) in [
                (text::APK_USE_INSTANCE, "one"),
                (text::APK_USE_SETTINGS, "all"),
            ] {
                let old = scratch.join("old.apk");
                let (mut w, path) = editing(&scratch.join(name), &old);
                w.app.ui.recipe_edit = None;
                let apk = scratch.join(format!("{name}.apk"));
                std::fs::write(&apk, menu_apk(1)).unwrap();
                w.app.apk_chosen(apk.clone(), Making::MenuOverlay);
                w.settle();
                w.click(answer);
                let ui = crate::config::data_dir().join("apk-ui").join(name);
                assert!(ui.is_dir(), "{}", log(&w));
                let want = if answer == text::APK_USE_INSTANCE {
                    (Some(old), Some(apk))
                } else {
                    (Some(apk), None)
                };
                assert_eq!(saved(&path), want);
            }
        },
    );
}
