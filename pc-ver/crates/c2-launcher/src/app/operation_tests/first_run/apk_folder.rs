//! An APK build never goes over a folder that has files. The made-up APKs
//! here give no game, so what is checked is the folder the build was given.
use super::apk_imports::{log, weapon_apk};
use super::*;
use crate::jobs::ApkTarget;
use crate::source_text as text;
use crate::sources::{Found, Title};

const BUILDING: &str = "Building the game from your APK";

fn usual() -> PathBuf {
    crate::config::data_dir().join("apk-base/game")
}

fn started(w: &Window) -> bool {
    w.app.job.current().is_some_and(|j| j.title == BUILDING)
}

fn occupy(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("mine"), b"mine").unwrap();
}

fn untouched(dir: &Path) {
    assert_eq!(std::fs::read(dir.join("mine")).unwrap(), b"mine");
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 1);
}

/// The launcher asked to build from a made-up `game.apk`.
fn asked(scratch: &Path) -> (Window, PathBuf) {
    std::fs::create_dir_all(scratch).unwrap();
    let apk = weapon_apk(&scratch.join("game.apk"), 1);
    let mut w = Window::past_notices(scratch);
    w.app.base_from_apk(apk.clone(), ApkTarget::Game);
    w.settle();
    (w, apk)
}

fn warned(w: &Window, dir: &Path) {
    for part in [
        text::APK_FOLDER_TITLE.to_string(),
        text::apk_folder_taken(dir),
        text::APK_CHOOSE_OTHER_FOLDER.to_string(),
        text::APK_CANCEL.to_string(),
    ] {
        assert!(w.shows(&part), "{part}: {:?}", w.drawn);
    }
}

#[test]
fn an_absent_or_empty_folder_is_built_into_unasked() {
    isolated(
        "apk_folder::an_absent_or_empty_folder_is_built_into_unasked",
        |scratch| {
            for empty in [false, true] {
                if empty {
                    std::fs::create_dir_all(usual()).unwrap();
                }
                let (w, _) = asked(&scratch.join(empty.to_string()));
                assert!(w.app.ui.dialog.is_none());
                assert!(started(&w));
                assert!(!log(&w).contains("Building the game into"));
            }
        },
    );
}

#[test]
fn a_folder_with_files_is_warned_about_and_cancel_changes_nothing() {
    isolated(
        "apk_folder::a_folder_with_files_is_warned_about_and_cancel_changes_nothing",
        |scratch| {
            occupy(&usual());
            let (mut w, _) = asked(scratch);
            warned(&w, &usual());
            assert!(!started(&w));
            untouched(&usual());
            w.click(text::APK_CANCEL);
            assert!(w.app.ui.dialog.is_none() && !started(&w));
            assert!(w.app.cfg.base.is_none());
            untouched(&usual());
            assert_eq!(
                std::fs::read_dir(usual().parent().unwrap())
                    .unwrap()
                    .count(),
                1
            );
        },
    );
}

#[test]
fn a_chosen_folder_is_built_into_only_if_free() {
    isolated(
        "apk_folder::a_chosen_folder_is_built_into_only_if_free",
        |scratch| {
            for empty in [false, true] {
                occupy(&usual());
                let other = scratch.join(format!("other-{empty}"));
                occupy(&other);
                let free = scratch.join(format!("free-{empty}"));
                if empty {
                    std::fs::create_dir_all(&free).unwrap();
                }
                let (mut w, _) = asked(&scratch.join(empty.to_string()));
                w.app.apk_folder_picked(other.clone());
                w.settle();
                warned(&w, &other);
                assert!(!started(&w));
                untouched(&other);
                w.app.apk_folder_picked(free.clone());
                w.settle();
                assert!(w.app.ui.dialog.is_none());
                assert!(started(&w));
                let into = text::apk_building_into(&free);
                assert!(log(&w).contains(&into), "{}", log(&w));
                untouched(&usual());
                untouched(&other);
            }
        },
    );
}

/// The answer "only this instance" waits out the warning.
#[test]
fn the_apk_choice_is_kept_while_warned() {
    isolated(
        "apk_folder::the_apk_choice_is_kept_while_warned",
        |scratch| {
            occupy(&usual());
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            let path = recipe(&scratch.join("recipes"), "");
            let mut w = Window::past_notices(scratch);
            w.app.edit_recipe(&path);
            w.settle();
            w.app
                .apk_chosen(apk, crate::app::apk_choice::Making::BaseGame);
            w.settle();
            w.click(text::APK_USE_INSTANCE);
            warned(&w, &usual());
            assert!(w.app.ui.apk_keep.is_some());
            w.click(text::APK_CANCEL);
            assert!(w.app.ui.apk_keep.is_none());
        },
    );
}

#[test]
fn the_first_run_build_is_warned_about_too() {
    isolated(
        "apk_folder::the_first_run_build_is_warned_about_too",
        |scratch| {
            occupy(&usual());
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            let mut w = Window::past_notices(scratch);
            let found = Found {
                title: Title::DhcApk,
                path: apk,
                verified: false,
                note: None,
                asked: Vec::new(),
            };
            let free = scratch.join("free");
            for chosen in [None, Some(free.clone())] {
                w.app.build_apk(crate::app::apk_target::ApkBuild {
                    apk: found.path.clone(),
                    out: usual(),
                    purpose: crate::app::apk_target::BuildFor::Instance(Box::new(found.clone())),
                });
                w.settle();
                warned(&w, &usual());
                assert!(!started(&w) && w.app.ui.sources.making.is_none());
                match chosen {
                    None => w.click(text::APK_CANCEL),
                    Some(dir) => {
                        w.app.apk_folder_picked(dir);
                        assert!(w.app.ui.sources.making.is_some());
                        w.settle();
                        assert!(started(&w));
                        assert!(log(&w).contains(&text::apk_building_into(&free)));
                    }
                }
                untouched(&usual());
            }
        },
    );
}
