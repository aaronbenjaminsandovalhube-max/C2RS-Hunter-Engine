//! Further first-run defects: the settings switch, a folder with no game,
//! an accepted base game and a cancelled copy.
use super::*;

/// The game's settings file, in the scratch data folder.
fn game_settings() -> PathBuf {
    let data = crate::config::data_dir();
    std::fs::create_dir_all(&data).unwrap();
    data.join("c2rs.cfg")
}

const SWITCH: &str = "DHC OS terminal (main menu and hunt setup)";

#[test]
#[ignore = "reproduces an unreadable settings file being replaced by one switch; remove when fixed"]
fn an_unreadable_settings_file_is_not_overwritten() {
    isolated(
        "findings::an_unreadable_settings_file_is_not_overwritten",
        |scratch| {
            let settings = game_settings();
            // Not UTF-8, so it can't be read as the settings it holds.
            let bytes = b"fog = 0\n# \xff\nblood = 0\n";
            std::fs::write(&settings, bytes).unwrap();
            let path = recipe(&scratch.join("recipes"), "");
            let mut w = Window::past_notices(scratch);
            w.app.edit_recipe(&path);
            w.settle();
            w.click(SWITCH);
            assert_eq!(std::fs::read(&settings).unwrap(), bytes);
            let note = w.note();
            assert!(
                note.contains("c2rs.cfg") && note.contains("left as it is"),
                "the player is told: {note:?}"
            );
        },
    );
}

#[test]
fn a_missing_settings_file_is_made_by_the_switch() {
    isolated(
        "findings::a_missing_settings_file_is_made_by_the_switch",
        |scratch| {
            let settings = game_settings();
            let path = recipe(&scratch.join("recipes"), "");
            let mut w = Window::past_notices(scratch);
            w.app.edit_recipe(&path);
            w.settle();
            w.click(SWITCH);
            let text = std::fs::read_to_string(&settings).unwrap();
            assert_eq!(text, "dhc_terminal = 1\n");
        },
    );
}

#[test]
#[ignore = "reproduces a folder with no game being used; remove when fixed"]
fn a_folder_with_no_game_is_never_used_anyway() {
    isolated(
        "findings::a_folder_with_no_game_is_never_used_anyway",
        |scratch| {
            let mut wrong = Vec::new();
            for base in ["sa", ""] {
                let dir = scratch.join(format!("recipes-{base}"));
                let path = recipe(&dir, base);
                base_list(&dir, b"sa");
                let empty = dir.join("empty");
                std::fs::create_dir_all(&empty).unwrap();
                // Not accepted yet, and accepted by an earlier version.
                for accepted in [false, true] {
                    let mut w = Window::past_notices(scratch);
                    remember(&mut w, &path, Some(empty.clone()));
                    if accepted {
                        w.app.cfg.accepted_bases.insert(path.clone(), empty.clone());
                    }
                    w.app
                        .start(path.clone(), crate::instances::Destination::Play);
                    w.settle();
                    let case = format!("base '{base}', accepted {accepted}");
                    if w.shows("Use this game anyway") {
                        wrong.push(format!("{case}: offered"));
                    }
                    if w.app.ui.recipe_page.is_none() || w.app.cfg.recipe.is_some() {
                        wrong.push(format!("{case}: put in use; note: {:?}", w.note()));
                    } else if !w.shows("no HUNTDAT folder") {
                        wrong.push(format!("{case}: the page doesn't say why"));
                    }
                }
                let mut w = Window::past_notices(scratch);
                remember(&mut w, &path, Some(empty));
                let note = fixed(&mut w, &path);
                if note.contains("everything was found") || !note.contains("no HUNTDAT folder") {
                    wrong.push(format!("base '{base}', Fix missing: {note}"));
                }
            }
            assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        },
    );
}

#[test]
#[ignore = "reproduces Fix missing reporting a mismatch for an accepted game; remove when fixed"]
fn fix_missing_takes_a_game_used_anyway() {
    isolated(
        "findings::fix_missing_takes_a_game_used_anyway",
        |scratch| {
            let dir = scratch.join("recipes");
            let path = recipe(&dir, "sa");
            base_list(&dir, b"sa");
            let other = game(&dir.join("game"), b"zz");
            let mut w = Window::past_notices(scratch);
            remember(&mut w, &path, Some(other.clone()));
            w.app.cfg.accepted_bases.insert(path.clone(), other.clone());
            let note = fixed(&mut w, &path);
            assert!(note.contains("everything was found"), "{note}");
            assert!(w.app.cfg.base_accepted(&path, Some(&other)), "still kept");
            // Accepted for another folder only: this one differs.
            w.app
                .cfg
                .accepted_bases
                .insert(path.clone(), dir.join("elsewhere"));
            let note = fixed(&mut w, &path);
            assert!(note.contains("isn't the one"), "{note}");
        },
    );
}

#[test]
#[ignore = "reproduces Clone then Cancel leaving the copy; remove when fixed"]
fn cancel_after_clone_leaves_no_copy() {
    isolated("findings::cancel_after_clone_leaves_no_copy", |scratch| {
        let dir = scratch.join("recipes");
        let path = recipe(&dir, "sa");
        base_list(&dir, b"sa");
        let original = std::fs::read(&path).unwrap();
        let folder = game(&dir.join("game"), b"sa");
        let mut w = Window::past_notices(scratch);
        remember(&mut w, &path, Some(folder.clone()));
        w.app.cfg.playtime.insert(path.clone(), 60);
        w.app
            .cfg
            .accepted_bases
            .insert(path.clone(), folder.clone());
        w.app.clone_recipe(&path, "copy");
        w.settle();
        let copy = dir.join("copy.toml");
        assert!(
            copy.exists() && w.app.ui.recipe_edit.is_some(),
            "{}",
            w.note()
        );
        w.click("Cancel");
        assert!(w.app.ui.recipe_edit.is_none(), "left the editor");
        assert!(!copy.exists(), "cancelled, but the copy stays");
        assert!(w.app.cfg.remembered(&copy).is_none(), "nothing kept for it");
        assert!(!w.app.cfg.instance_builds.contains_key(&copy));
        // The instance it was copied from is as it was.
        assert_eq!(std::fs::read(&path).unwrap(), original);
        let kept = w.app.cfg.remembered(&path).and_then(|u| u.game.clone());
        assert_eq!(kept, Some(folder.clone()));
        assert_eq!(w.app.cfg.playtime.get(&path), Some(&60));
        assert!(w.app.cfg.base_accepted(&path, Some(&folder)));
    });
}
