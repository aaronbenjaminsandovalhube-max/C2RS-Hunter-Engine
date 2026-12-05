//! Instances made by + New and Clone. Their file is written before the
//! editor opens, so Cancel removes it again while it has never been saved.

use std::io::{ErrorKind, Write};

use c2_mods::recipe::Recipe;

use super::*;

/// Writes the new file `to`, never over a file that is there.
pub(super) fn create(to: &Path, text: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)?;
    file.write_all(text.as_bytes()).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

impl Launcher {
    /// A new, empty instance, opened to edit.
    pub(super) fn new_instance(&mut self, name: &str) {
        // Not written unless it can be opened.
        if !self.can_start_operation() {
            return;
        }
        let id = crate::instances::id_from(name);
        let to = crate::config::recipes_dir().join(format!("{id}.toml"));
        let mut r = Recipe::default();
        r.recipe.id = id;
        r.recipe.name = name.trim().to_string();
        r.recipe.version = "1".into();
        // Made now: nothing from an earlier version to review.
        r.settings.species.mark_reviewed();
        let text = r.to_toml();
        let made =
            std::fs::create_dir_all(crate::config::recipes_dir()).and_then(|()| create(&to, &text));
        match made {
            Ok(()) => {
                self.ui.instances.refresh(&self.cfg);
                self.edit_new(&to, text);
            }
            Err(e) => self.ui.note = Some((format!("Not created: {e}"), theme::red())),
        }
    }

    /// Opens the instance just written to `to` as `text`, as never saved.
    pub(super) fn edit_new(&mut self, to: &Path, text: String) {
        self.edit_recipe(to);
        if let Some(e) = self.ui.recipe_edit.as_mut().filter(|e| e.path == to) {
            e.unsaved_file = Some(text.into_bytes());
        }
    }

    /// The window is closing: an instance still open in the editor that was
    /// never saved goes, as with Cancel.
    pub(super) fn close_window(&mut self) {
        let unsaved = self
            .ui
            .recipe_edit
            .take_if(|e| e.unsaved_file.is_some())
            .and_then(|e| Some((e.path, e.unsaved_file?)));
        if let Some((path, written)) = unsaved {
            self.remove_unsaved(&path, &written);
            self.save();
        }
    }

    /// Cancel on a never saved instance: its file and what the launcher
    /// kept for it removed, if the file is still as `written`.
    pub(super) fn remove_unsaved(&mut self, path: &Path, written: &[u8]) {
        let shown = path.display();
        let kept = |why: String| (format!("Kept {shown}: {why}."), theme::red());
        self.ui.note = Some(match std::fs::read(path) {
            Ok(now) if now == written => match self.remove_instance(path) {
                Ok(()) => (
                    format!("New instance not saved: removed {shown}."),
                    theme::text(),
                ),
                Err(e) => kept(format!("it can't be removed ({e})")),
            },
            Ok(_) => kept("its file changed since it was made".into()),
            // Already gone: nothing to remove.
            Err(e) if e.kind() == ErrorKind::NotFound => return,
            Err(e) => kept(format!("it can't be read ({e})")),
        });
    }
}
