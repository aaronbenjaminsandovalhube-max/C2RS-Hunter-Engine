//! Fix missing makes imported add-ons again from the assigned APK, on a
//! made-up APK with one weapon.
use super::apk_imports::{import, me_instance, weapon_apk, WEAPON};
use super::*;
use crate::source_text as text;
use crate::sources::Title;

const MODEL: &str = "WEAPONS/RAYGUN.CAR";

struct Case {
    w: Window,
    /// The instance, with the weapon imported and saved.
    path: PathBuf,
    /// The import's folder, `mobile/game`, with another add-on in it.
    game: PathBuf,
    /// The APK, renamed since.
    apk: PathBuf,
}

fn case(scratch: &Path, assigned: bool) -> Case {
    let mut w = Window::past_notices(scratch);
    let path = me_instance(&mut w, scratch);
    let first = weapon_apk(&scratch.join("game.apk"), 1);
    import(&mut w, &path, first.clone());
    w.click("Save");
    w.app.ui.recipe_edit = None;
    let game = crate::config::data_dir().join("mobile/game");
    std::fs::create_dir(game.join("Other")).unwrap();
    std::fs::write(game.join("Other/OTHER.CAR"), b"theirs").unwrap();
    let apk = scratch.join("renamed.apk");
    std::fs::rename(first, &apk).unwrap();
    w.app.cfg.sources.forget(Title::DhcApk);
    if assigned {
        w.app.cfg.sources.remember(Title::DhcApk, &apk);
    }
    Case { w, path, game, apk }
}

impl Case {
    /// Fix missing with the weapon's folder gone.
    fn gone(&mut self) -> String {
        let _ = std::fs::remove_dir_all(self.game.join(WEAPON));
        fixed(&mut self.w, &self.path)
    }

    fn id(&self) -> String {
        let r = c2_mods::recipe::Recipe::load(&self.path).unwrap();
        r.mods[0].id.clone()
    }

    fn folder(&self) -> Option<PathBuf> {
        let used = self.w.app.cfg.remembered(&self.path)?;
        used.folders.get(&self.id()).cloned()
    }

    fn asks(&self) -> bool {
        self.w.shows(&text::apk_repair_addons(&[&self.id()]))
    }

    /// Nothing else in the import folders changed, and nothing is left over.
    fn others_kept(&self) {
        let other = std::fs::read(self.game.join("Other/OTHER.CAR")).unwrap();
        assert_eq!(other, b"theirs");
        assert!(crate::publish::pending(&crate::config::data_dir()).is_empty());
    }
}

#[test]
fn a_gone_import_is_rebuilt_in_its_folder_once_approved() {
    isolated(
        "apk_addon_rebuild::a_gone_import_is_rebuilt_in_its_folder_once_approved",
        |scratch| {
            let mut c = case(scratch, true);
            let made = c.game.join(WEAPON);
            for answer in [text::APK_CANCEL, text::APK_REBUILD] {
                let note = c.gone();
                assert!(note.contains("Couldn't find add-on"), "{note}");
                assert!(c.asks(), "{:?}", c.w.drawn);
                assert!(!made.exists(), "built before it was approved");
                c.w.click(answer);
                assert_eq!(made.exists(), answer == text::APK_REBUILD);
            }
            assert!(
                c.w.note().contains("everything was found"),
                "{}",
                c.w.note()
            );
            assert_eq!(c.folder(), Some(made));
            c.others_kept();
        },
    );
}

#[test]
fn a_wrong_import_is_left_alone_and_rebuilt_beside_it() {
    isolated(
        "apk_addon_rebuild::a_wrong_import_is_left_alone_and_rebuilt_beside_it",
        |scratch| {
            let mut c = case(scratch, true);
            let old = c.game.join(WEAPON);
            std::fs::write(old.join(MODEL), b"mine").unwrap();
            fixed(&mut c.w, &c.path.clone());
            assert!(c.asks(), "{:?}", c.w.drawn);
            c.w.click(text::APK_REBUILD);
            assert!(
                c.w.note().contains("everything was found"),
                "{}",
                c.w.note()
            );
            let new = c.game.with_file_name("game-2").join(WEAPON);
            assert_eq!(c.folder(), Some(new.clone()));
            assert_eq!(std::fs::read(old.join(MODEL)).unwrap(), b"mine");
            assert!(c.w.app.cfg.addon_origins.contains_key(&new));
            c.others_kept();
        },
    );
}

/// The importer changed since the recipe was pinned: said with the file and
/// both hashes, and nothing is taken.
#[test]
fn a_rebuilt_import_that_is_not_as_pinned_is_reported_and_dropped() {
    isolated(
        "apk_addon_rebuild::a_rebuilt_import_that_is_not_as_pinned_is_reported_and_dropped",
        |scratch| {
            let mut c = case(scratch, true);
            let made = std::fs::read(c.game.join(WEAPON).join(MODEL)).unwrap();
            let made = c2_mods::recipe::sha256(&made);
            let older = c2_mods::recipe::sha256(b"older importer");
            let recipe = std::fs::read_to_string(&c.path).unwrap();
            assert!(recipe.contains(&made), "{recipe}");
            std::fs::write(&c.path, recipe.replace(&made, &older)).unwrap();
            c.gone();
            c.w.click(text::APK_REBUILD);
            let note = c.w.note();
            let line = format!("RAYGUN.CAR: expected {older}, got {made}");
            assert!(note.contains(&line), "{note}");
            assert!(c.w.app.ui.dialog.is_none() && !c.w.shows("anyway"));
            assert!(!c.game.join(WEAPON).exists());
            assert!(!c.game.with_file_name("game-2").exists());
            assert_eq!(c.folder(), Some(c.game.join(WEAPON)));
            c.others_kept();
        },
    );
}

#[test]
fn without_the_right_apk_the_reason_is_said_and_nothing_is_asked() {
    isolated(
        "apk_addon_rebuild::without_the_right_apk_the_reason_is_said_and_nothing_is_asked",
        |scratch| {
            let mut c = case(scratch, false);
            let gone = scratch.join("gone.apk");
            let other = weapon_apk(&scratch.join("other.apk"), 2);
            for (assigned, why) in [
                (None, text::APK_REPAIR_NONE.to_string()),
                (Some(&gone), text::apk_repair_gone(&gone)),
                (Some(&other), text::APK_REPAIR_DIFFERENT.to_string()),
            ] {
                if let Some(apk) = assigned {
                    c.w.app.cfg.sources.remember(Title::DhcApk, apk);
                }
                let note = c.gone();
                assert!(note.contains(&why), "{note}");
                assert!(c.w.app.ui.dialog.is_none());
                assert!(!c.game.join(WEAPON).exists());
            }
            assert!(c.apk.is_file());
        },
    );
}

#[test]
fn an_import_waits_for_the_overlays_it_was_made_against() {
    isolated(
        "apk_addon_rebuild::an_import_waits_for_the_overlays_it_was_made_against",
        |scratch| {
            let mut c = case(scratch, true);
            std::fs::remove_dir_all(scratch.join("me")).unwrap();
            let note = c.gone();
            assert!(note.contains(text::ADDONS_AFTER_BASE), "{note}");
            assert!(note.contains("still missing me."), "{note}");
            assert!(c.w.app.ui.dialog.is_none());
        },
    );
}
