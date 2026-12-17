//! What Cancel leaves of an instance: only one made by + New or Clone and
//! never saved goes.
use super::*;

/// A window editing a copy of an instance, and the copy's path.
fn cloned(scratch: &Path) -> (Window, PathBuf) {
    let dir = scratch.join("recipes");
    let path = recipe(&dir, "");
    let mut w = Window::past_notices(scratch);
    w.app.clone_recipe(&path, "copy");
    w.settle();
    assert!(w.app.ui.recipe_edit.is_some(), "{}", w.note());
    (w, dir.join("copy.toml"))
}

fn rename(w: &mut Window, name: &str) {
    w.app.ui.recipe_edit.as_mut().unwrap().recipe.recipe.name = name.into();
    w.settle();
}

/// Cancel (Back to instances when nothing changed): the editor is left and
/// `path` is still there, holding `name`.
fn cancel_keeps(w: &mut Window, path: &Path, name: &str) {
    w.leave_editor();
    assert!(w.app.ui.recipe_edit.is_none(), "left the editor");
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("removed: {e}"));
    assert!(text.contains(name), "{text}");
}

#[test]
fn a_saved_new_instance_survives_cancel() {
    isolated("new_instance::a_saved_new_instance_survives_cancel", |s| {
        let (mut w, copy) = cloned(s);
        rename(&mut w, "kept");
        w.click("Save");
        rename(&mut w, "dropped");
        cancel_keeps(&mut w, &copy, "kept");
    });
}

#[test]
fn save_and_exit_keeps_an_untouched_new_instance() {
    isolated(
        "new_instance::save_and_exit_keeps_an_untouched_new_instance",
        |s| {
            let (mut w, copy) = cloned(s);
            w.click("Save and exit");
            assert!(w.app.ui.recipe_edit.is_none() && copy.exists());
            // Edited again, it is an instance like any other.
            w.app.edit_recipe(&copy);
            w.settle();
            cancel_keeps(&mut w, &copy, "copy");
        },
    );
}

#[test]
fn discarded_changes_leave_the_instance_never_saved() {
    isolated(
        "new_instance::discarded_changes_leave_the_instance_never_saved",
        |s| {
            let (mut w, copy) = cloned(s);
            rename(&mut w, "changed");
            w.click("Discard changes");
            assert!(copy.exists(), "still being edited");
            w.click("Cancel");
            assert!(!copy.exists(), "never saved: removed");
            assert!(w.note().contains("removed"), "{}", w.note());
        },
    );
}

#[test]
fn a_new_instance_whose_file_changed_is_kept() {
    isolated(
        "new_instance::a_new_instance_whose_file_changed_is_kept",
        |s| {
            let (mut w, copy) = cloned(s);
            let mut text = std::fs::read_to_string(&copy).unwrap();
            text.push_str("# written elsewhere\n");
            std::fs::write(&copy, &text).unwrap();
            cancel_keeps(&mut w, &copy, "# written elsewhere");
            assert!(w.note().contains("changed since"), "{}", w.note());
            assert!(w.app.cfg.remembered(&copy).is_some());
        },
    );
}

#[test]
fn cancel_keeps_an_instance_that_existed() {
    isolated("new_instance::cancel_keeps_an_instance_that_existed", |s| {
        let path = recipe(&s.join("recipes"), "");
        let before = std::fs::read(&path).unwrap();
        let mut w = Window::past_notices(s);
        w.app.edit_recipe(&path);
        w.settle();
        rename(&mut w, "changed");
        w.click("Cancel");
        assert_eq!(std::fs::read(&path).unwrap(), before);
    });
}

#[test]
fn no_new_instance_is_written_over_a_file() {
    isolated(
        "new_instance::no_new_instance_is_written_over_a_file",
        |s| {
            let path = recipe(&s.join("recipes"), "");
            let before = std::fs::read(&path).unwrap();
            assert!(crate::app::new_instance::create(&path, "other").is_err());
            assert_eq!(std::fs::read(&path).unwrap(), before);
        },
    );
}

#[test]
fn closing_the_window_removes_a_never_saved_instance() {
    isolated(
        "new_instance::closing_the_window_removes_a_never_saved_instance",
        |s| {
            let (mut w, copy) = cloned(s);
            w.app.close_window();
            assert!(!copy.exists(), "removed with the window");
        },
    );
}

#[test]
fn closing_the_window_keeps_a_saved_instance() {
    isolated(
        "new_instance::closing_the_window_keeps_a_saved_instance",
        |s| {
            let (mut w, copy) = cloned(s);
            rename(&mut w, "kept");
            w.click("Save");
            rename(&mut w, "edited");
            w.app.close_window();
            assert!(copy.exists(), "saved once: kept");
        },
    );
}
