//! "Remove from instance" on the Base game page of an APK-built instance.
use super::apk_repair::{apk_recipe, assigned_apk, built, remembered_game};
use super::*;
use crate::source_text as text;

/// The editor on an APK instance whose game folder is `game`.
fn editing(scratch: &Path, game: Option<PathBuf>) -> (Window, PathBuf) {
    let path = apk_recipe(&scratch.join("recipes"), b"apk");
    let mut w = Window::past_notices(scratch);
    remember(&mut w, &path, game);
    w.app.edit_recipe(&path);
    w.settle();
    (w, path)
}

fn remove(w: &mut Window) {
    w.click(text::REMOVE_APK);
    assert!(w.shows(text::REMOVE_APK_TITLE), "{:?}", w.drawn);
    w.click(text::REMOVE_APK_CONFIRM);
    w.click("Save");
}

#[test]
fn removing_forgets_the_game_and_keeps_its_folder() {
    isolated(
        "apk_remove::removing_forgets_the_game_and_keeps_its_folder",
        |scratch| {
            let game = built(&crate::config::data_dir().join("apk-base/game"), b"apk");
            let (mut w, path) = editing(scratch, Some(game.clone()));
            remove(&mut w);
            assert_eq!(remembered_game(&w, &path), None);
            assert!(!w.shows(text::REMOVE_APK));
            assert!(game.join("HUNTDAT").is_dir());
            assert!(game.join(c2_mods::mobile_base::SOURCE_APK).is_file());
            // The recipe's base is left as it was.
            let recipe = c2_mods::recipe::Recipe::load(&path).unwrap();
            assert_eq!(recipe.recipe.base, "sa");
            // Kept in the settings, and Fix missing neither takes the
            // folder back nor asks for the APK.
            w.app.ui.recipe_edit = None;
            let mut w = Window::past_notices(scratch);
            assert!(w.app.cfg.remembered(&path).unwrap().base_removed);
            let note = fixed(&mut w, &path);
            assert!(note.contains("no game folder"), "{note}");
            assert!(!note.contains("APK"), "{note}");
            assert!(w.app.ui.dialog.is_none() && !w.app.busy());
            assert_eq!(remembered_game(&w, &path), None);
        },
    );
}

#[test]
fn a_gone_apk_game_can_be_removed() {
    isolated("apk_remove::a_gone_apk_game_can_be_removed", |scratch| {
        let gone = scratch.join("gone");
        let (mut w, path) = editing(scratch, Some(gone));
        remove(&mut w);
        assert_eq!(remembered_game(&w, &path), None);
    });
}

#[test]
fn cancel_keeps_the_game() {
    isolated("apk_remove::cancel_keeps_the_game", |scratch| {
        let apk = assigned_apk(scratch, b"apk");
        let game = built(&scratch.join("game"), b"apk");
        let (mut w, path) = editing(scratch, Some(game.clone()));
        w.click(text::REMOVE_APK);
        w.click(text::APK_CANCEL);
        assert!(!w.shows(text::REMOVE_APK_TITLE));
        let draft = &w.app.ui.recipe_edit.as_ref().unwrap().draft;
        assert_eq!(draft.game.as_ref(), Some(&game));
        assert_eq!(remembered_game(&w, &path), Some(game));
        assert!(apk.is_file());
    });
}

#[test]
fn no_game_reference_shows_no_action() {
    isolated("apk_remove::no_game_reference_shows_no_action", |scratch| {
        let (w, _) = editing(scratch, None);
        assert!(w.shows("No game folder chosen yet."), "{:?}", w.drawn);
        assert!(!w.shows(text::REMOVE_APK));
    });
}
