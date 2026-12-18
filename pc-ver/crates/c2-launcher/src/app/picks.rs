//! Answers to `pick::ask`: the chooser's page on the phone, and each pick
//! handed to the page that asked for it.

use eframe::egui;

use super::Launcher;
use crate::pick::Intent;

impl Launcher {
    /// Opens the chooser for a request waiting (the phone only).
    pub(super) fn open_chooser(&mut self) {
        #[cfg(target_os = "android")]
        if let Some((intent, spec)) = crate::pick::take_request() {
            self.ui.chooser = Some(crate::chooser::Chooser::open(intent, spec));
        }
    }

    /// The chooser, drawn in place of the page while it is open.
    pub(super) fn chooser_page(&mut self, ui: &mut egui::Ui) {
        let Some(c) = &mut self.ui.chooser else {
            return;
        };
        match c.ui(ui) {
            None => {}
            Some(crate::chooser::Done::Cancelled) => self.ui.chooser = None,
            Some(crate::chooser::Done::Picked(intent, paths)) => {
                self.ui.chooser = None;
                #[cfg(target_os = "android")]
                crate::pick::give(intent, paths);
                #[cfg(not(target_os = "android"))]
                let _ = (intent, paths);
            }
        }
    }

    /// Hands each answer to what asked for it.
    pub(super) fn handle_picks(&mut self) {
        while let Some((intent, paths)) = crate::pick::take() {
            let first = paths.first().cloned();
            match intent {
                Intent::ImportRecipe => {
                    if let Some(p) = first {
                        self.import_recipe_from(&p);
                    }
                }
                Intent::BaseApk => {
                    if let Some(apk) = first {
                        self.base_from_apk(apk, true);
                    }
                }
                Intent::Source(t) => {
                    if let Some(p) = first {
                        self.source_picked(Some(t), p);
                    }
                }
                Intent::SourceFolder => {
                    if let Some(p) = first {
                        self.source_folder_picked(p);
                    }
                }
                Intent::Downloads => {
                    if let Some(p) = first {
                        if self.cfg.add_search_dir(p) {
                            self.save();
                        }
                    }
                }
                Intent::BaseFolder | Intent::Pins(_) | Intent::EntryFolder(_) => {
                    if let Some(e) = &mut self.ui.recipe_edit {
                        e.picked(intent, paths);
                    }
                }
            }
        }
    }
}
