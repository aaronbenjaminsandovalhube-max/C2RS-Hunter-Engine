//! Fix missing for the add-ons and menu overlays made from the player's
//! APKs, on small made-up folders.
use super::apk_repair::assigned_apk;
use super::*;
use crate::config::{AddonOrigin, Imported};
use crate::source_text as text;
use crate::sources::Title;
use c2_mods::mobile_base::{build_ui, UI_MARKER};
use c2_mods::recipe::{pin_game, sha256};

/// The recipe `r.toml` with no base and one add-on `amarg` of one file
/// holding `data`, remembered in `folder`; its game is another made-up one.
fn addon_recipe(w: &mut Window, scratch: &Path, data: &[u8], folder: &Path) -> PathBuf {
    let dir = scratch.join("recipes");
    let path = recipe(&dir, "");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text += &format!(
        "\n[[mods]]\nid = 'amarg'\nloose = true\n[mods.files]\n'AMARG.CAR' = '{}'\n",
        sha256(data)
    );
    std::fs::write(&path, text).unwrap();
    remember(w, &path, Some(game(&dir.join("game"), b"game")));
    let used = w.app.cfg.remembered.last_mut().unwrap();
    used.folders.insert("amarg".into(), folder.to_path_buf());
    path
}

/// A made-up import of the add-on, its file holding `data`.
fn imported(dir: &Path, data: &[u8]) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("AMARG.CAR"), data).unwrap();
    dir.to_path_buf()
}

fn folder_of(w: &Window, path: &Path, id: &str) -> Option<PathBuf> {
    w.app.cfg.remembered(path)?.folders.get(id).cloned()
}

#[test]
fn an_addon_is_found_among_the_imports_by_its_hashes() {
    isolated(
        "apk_addons::an_addon_is_found_among_the_imports_by_its_hashes",
        |scratch| {
            let mobile = crate::config::data_dir().join("mobile");
            let mut w = Window::past_notices(scratch);
            let gone = mobile.join("old/Amarg");
            let path = addon_recipe(&mut w, scratch, b"amarg", &gone);
            // The same name with other contents is not it.
            imported(&mobile.join("a/Amarg"), b"other");
            let note = fixed(&mut w, &path);
            assert!(note.contains("amarg"), "{note}");
            assert_eq!(folder_of(&w, &path, "amarg"), Some(gone));
            let good = imported(&mobile.join("b/Amarg"), b"amarg");
            let note = fixed(&mut w, &path);
            assert!(note.contains("everything was found"), "{note}");
            assert_eq!(folder_of(&w, &path, "amarg"), Some(good));
            // The player's own search folders are as they were.
            assert_eq!(w.app.cfg.mod_dirs.len(), 1);
        },
    );
}

/// The bytes of a made-up APK with the least that has a menu overlay.
pub(super) fn menu_apk(tint: u8) -> Vec<u8> {
    use std::io::Write as _;
    let sprite = "sprite optic_sight {\n\ttexture = \"gui_a\"\n\ttc_x = 0\n\ttc_y = 0\n\t\
                  tc_width = 4\n\ttc_height = 4\n}\n";
    let mut tga = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 8, 0, 32, 0x28];
    tga.extend([tint, 20, 30, 255].repeat(64));
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in [
        ("assets/ui/sprites_gui.cfg", sprite.as_bytes()),
        ("assets/textures/gui_a.tga", &tga),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// An instance whose menu overlay `ui` is pinned as made from the APK
/// holding `pinned`, each pin passed through `pin`, and remembered in
/// `folder`; with `assigned` as the APK assigned for Dinosaur Hunter.
fn overlay_instance(
    scratch: &Path,
    pinned: &[u8],
    assigned: Option<&[u8]>,
    folder: &Path,
    pin: fn(&str, String) -> String,
) -> (Window, PathBuf) {
    let (apk, made) = (scratch.join("pinned.apk"), scratch.join("pinned"));
    std::fs::write(&apk, pinned).unwrap();
    build_ui(&apk, &made).unwrap();
    let dir = scratch.join("recipes");
    let path = recipe(&dir, "");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text += "\n[[overlays]]\nid = 'ui'\n[overlays.files]\n";
    for (file, hash) in pin_game(&made).unwrap().files {
        text += &format!("'{file}' = '{}'\n", pin(&file, hash));
    }
    std::fs::write(&path, text).unwrap();
    let mut w = Window::past_notices(scratch);
    if let Some(data) = assigned {
        let apk = assigned_apk(scratch, data);
        w.app.cfg.sources.remember(Title::DhcApk, &apk);
    }
    remember(&mut w, &path, Some(game(&dir.join("game"), b"game")));
    let used = w.app.cfg.remembered.last_mut().unwrap();
    used.folders.insert("ui".into(), folder.to_path_buf());
    fixed(&mut w, &path);
    (w, path)
}

fn as_made(_: &str, hash: String) -> String {
    hash
}

fn no_overlay_built() -> bool {
    !crate::config::data_dir().join("apk-ui").exists()
}

#[test]
fn a_gone_menu_overlay_is_rebuilt_in_its_folder_once_approved() {
    isolated(
        "apk_addons::a_gone_menu_overlay_is_rebuilt_in_its_folder_once_approved",
        |scratch| {
            let folder = scratch.join("ui");
            std::fs::create_dir(&folder).unwrap();
            let apk = menu_apk(1);
            let (mut w, path) = overlay_instance(scratch, &apk, Some(&apk), &folder, as_made);
            assert!(w.shows(text::APK_REPAIR_NEEDED), "{:?}", w.drawn);
            let note = w.note();
            assert!(note.contains(&text::fix_overlay_gone("ui")), "{note}");
            assert!(!note.contains("Download each"), "{note}");
            assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
            w.click(text::APK_REBUILD);
            assert!(w.note().contains("everything was found"), "{}", w.note());
            assert!(w.app.ui.dialog.is_none() && no_overlay_built());
            assert!(folder.join(UI_MARKER).is_file());
            assert_eq!(folder_of(&w, &path, "ui"), Some(folder));
        },
    );
}

#[test]
fn a_changed_menu_overlay_is_left_alone_and_rebuilt_elsewhere() {
    isolated(
        "apk_addons::a_changed_menu_overlay_is_left_alone_and_rebuilt_elsewhere",
        |scratch| {
            let folder = game(&scratch.join("ui"), b"mine");
            let apk = menu_apk(1);
            let (mut w, path) = overlay_instance(scratch, &apk, Some(&apk), &folder, as_made);
            assert!(w.shows(text::APK_REPAIR_OVERLAY), "{:?}", w.drawn);
            assert!(no_overlay_built());
            w.click(text::APK_REBUILD);
            assert!(w.note().contains("everything was found"), "{}", w.note());
            let out = crate::config::data_dir().join("apk-ui/game");
            assert_eq!(folder_of(&w, &path, "ui"), Some(out));
            assert_eq!(
                std::fs::read(folder.join("HUNTDAT/X.CAR")).unwrap(),
                b"mine"
            );
            assert!(!folder.join(UI_MARKER).exists());
        },
    );
}

#[test]
fn only_the_apk_the_overlay_was_made_from_is_used() {
    isolated(
        "apk_addons::only_the_apk_the_overlay_was_made_from_is_used",
        |scratch| {
            let (apk, other) = (menu_apk(1), menu_apk(2));
            for (assigned, message) in [
                (None, text::APK_REPAIR_NONE),
                // Assigned from here on: the settings are saved.
                (Some(other.as_slice()), text::APK_REPAIR_DIFFERENT),
            ] {
                let gone = scratch.join("gone");
                let (w, _) = overlay_instance(scratch, &apk, assigned, &gone, as_made);
                assert!(w.shows(message), "{:?}", w.drawn);
                assert!(!w.shows(text::APK_REBUILD) && no_overlay_built());
            }
        },
    );
}

/// The converter changed since the recipe was made: the rebuild is kept for
/// the player's "Use this folder anyway", but not taken for them, and not
/// asked about over and over.
#[test]
fn a_rebuilt_overlay_that_is_not_as_pinned_is_reported() {
    isolated(
        "apk_addons::a_rebuilt_overlay_that_is_not_as_pinned_is_reported",
        |scratch| {
            let folder = scratch.join("ui");
            let apk = menu_apk(1);
            let old = |file: &str, hash: String| {
                if file.ends_with("SPRITES.CFG") {
                    sha256(b"older")
                } else {
                    hash
                }
            };
            let (mut w, path) = overlay_instance(scratch, &apk, Some(&apk), &folder, old);
            w.click(text::APK_REBUILD);
            let note = w.note();
            let made = std::fs::read(folder.join("HUNTDAT/MOBILE/SPRITES.CFG")).unwrap();
            for part in ["SPRITES.CFG", &sha256(b"older"), &sha256(&made)] {
                assert!(note.contains(part), "{part}: {note}");
            }
            assert!(w.app.ui.dialog.is_none());
            assert_eq!(folder_of(&w, &path, "ui"), Some(folder));
            assert!(w.app.cfg.accepted_overlays.is_empty());
            // Play stops at the choice.
            w.app.start(path, crate::instances::Destination::Play);
            w.settle();
            assert!(w.shows("Use this folder anyway"), "{:?}", w.drawn);
        },
    );
}

#[test]
fn a_chosen_overlay_folder_is_kept_and_checked() {
    isolated(
        "apk_addons::a_chosen_overlay_folder_is_kept_and_checked",
        |scratch| {
            let gone = scratch.join("gone");
            let (mut w, path) = overlay_instance(scratch, &menu_apk(1), None, &gone, as_made);
            w.click(text::APK_CANCEL);
            w.app.repair_overlay_picked(path.clone(), "ui", &gone);
            assert!(w.note().contains("isn't a game folder"), "{}", w.note());
            let made = scratch.join("pinned");
            w.app.repair_overlay_picked(path.clone(), "ui", &made);
            w.settle();
            assert!(w.note().contains("everything was found"), "{}", w.note());
            assert_eq!(folder_of(&w, &path, "ui"), Some(made));
        },
    );
}

fn dino_hunter() -> AddonOrigin {
    AddonOrigin {
        apk: sha256(b"apk"),
        game_id: "dinohunter-apk".into(),
        file: "game.apk".into(),
    }
}

#[test]
fn an_import_records_its_apk_by_folder_in_the_settings() {
    isolated(
        "apk_addons::an_import_records_its_apk_by_folder_in_the_settings",
        |scratch| {
            let out = crate::config::data_dir().join("mobile/game");
            let amarg = imported(&out.join("Amarg"), b"amarg");
            let mut w = Window::past_notices(scratch);
            w.app.import_done(out.clone(), Some(dino_hunter()));
            let kept = Window::start().app.cfg.addon_origins;
            assert_eq!(kept.len(), 2);
            for dir in [&amarg, &out] {
                assert_eq!(kept.get(dir), Some(&dino_hunter()));
            }
        },
    );
}

#[test]
fn a_gone_import_is_named_with_its_apk_only_when_recorded() {
    isolated(
        "apk_addons::a_gone_import_is_named_with_its_apk_only_when_recorded",
        |scratch| {
            let gone = crate::config::data_dir().join("mobile/game/Amarg");
            let mut w = Window::past_notices(scratch);
            let path = addon_recipe(&mut w, scratch, b"amarg", &gone);
            let note = fixed(&mut w, &path);
            let line = text::fix_addon("amarg", Imported::Unrecorded, None);
            assert!(note.contains(&line), "{note}");
            w.app.cfg.record_origin(&gone, &[], &dino_hunter());
            let note = fixed(&mut w, &path);
            let line = text::fix_addon("amarg", Imported::From(Title::DhcApk), None);
            assert!(note.contains(&line), "{note}");
            assert!(w.app.ui.dialog.is_none() && !gone.exists());
        },
    );
}

#[test]
fn an_addon_from_elsewhere_keeps_the_download_text() {
    isolated(
        "apk_addons::an_addon_from_elsewhere_keeps_the_download_text",
        |scratch| {
            let mut w = Window::past_notices(scratch);
            let path = addon_recipe(&mut w, scratch, b"amarg", &scratch.join("gone"));
            let note = fixed(&mut w, &path);
            assert!(
                note.contains("still missing amarg. Download each"),
                "{note}"
            );
            assert!(!note.contains("APK"), "{note}");
        },
    );
}

/// The stuck state: the import came from the right APK, but by another
/// version of the importer than the recipe was pinned with. It is reported
/// with the file and both hashes, never taken, and nothing accepts it.
#[test]
fn an_import_that_is_not_as_pinned_is_reported_and_not_used() {
    isolated(
        "apk_addons::an_import_that_is_not_as_pinned_is_reported_and_not_used",
        |scratch| {
            let dir = crate::config::data_dir().join("mobile/game/Amarg");
            imported(&dir, b"newer importer");
            let mut w = Window::past_notices(scratch);
            let path = addon_recipe(&mut w, scratch, b"older importer", &dir);
            w.app.cfg.record_origin(&dir, &[], &dino_hunter());
            let note = fixed(&mut w, &path);
            let (expected, found) = (sha256(b"older importer"), sha256(b"newer importer"));
            let line = format!("AMARG.CAR: expected {expected}, found {found}");
            assert!(note.contains(&line), "{note}");
            assert!(w.app.ui.dialog.is_none());
            assert_eq!(
                std::fs::read(dir.join("AMARG.CAR")).unwrap(),
                b"newer importer"
            );
            // Play stops at the recipe page, which has no way past it.
            w.app.start(path, crate::instances::Destination::Play);
            w.settle();
            let page = w.app.ui.recipe_page.as_ref().unwrap();
            assert!(!page.ready());
            assert!(!w.shows("anyway"), "{:?}", w.drawn);
        },
    );
}
