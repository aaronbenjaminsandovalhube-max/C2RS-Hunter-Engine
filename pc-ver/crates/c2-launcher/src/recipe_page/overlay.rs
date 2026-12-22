//! Pinned overlays whose folder differs from the recipe: the files are
//! listed, and the player may choose "Use this folder anyway". The verdict is
//! the one `c2-pc` and the console cooker go by
//! (`c2_mods::recipe::OverlayCheck`). Add-ons and standalone games have no
//! such choice.

use std::collections::BTreeMap;
use std::path::PathBuf;

use c2_mods::recipe::{Located, OverlayCheck, RecipeMod};
use eframe::egui::{self, RichText};

use super::{Page, Row, Status};
use crate::apk_repair::{is_menu_overlay, Difference, Files};
use crate::app::panel;
use crate::theme;

/// A pinned overlay's folder that differs and may be used anyway.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Differs {
    pub missing: Vec<String>,
    pub mismatched: Vec<String>,
}

impl Row {
    /// What the check of the row's folder leaves the player to choose.
    pub(super) fn checked(&mut self, l: &Located) {
        let differs =
            self.kind == "overlay" && matches!(l.overlay_check(), OverlayCheck::Differs(_));
        self.differs = differs.then(|| Differs {
            missing: l.missing.clone(),
            mismatched: l.mismatched.iter().map(|(p, ..)| p.clone()).collect(),
        });
        let there = l.root.is_some();
        self.difference = there.then(|| Difference::first(l, &self.entry)).flatten();
    }

    /// Whether the row's folder is the one `accepted` for it earlier.
    pub(super) fn accepted_before(&self, accepted: &BTreeMap<String, PathBuf>) -> bool {
        self.kind == "overlay"
            && self.folder.is_some()
            && accepted.get(&self.entry.id) == self.folder.as_ref()
    }

    /// The folder differs, and the player said to use it anyway.
    fn accepted(&self) -> bool {
        self.accept && self.differs.is_some()
    }

    /// Its folder matches, or is accepted.
    pub(super) fn usable(&self) -> bool {
        matches!(self.status, Status::Ok(_)) || self.accepted()
    }

    /// The player's choice of folder, which a search doesn't replace: one
    /// accepted, or one accepted before and still being checked.
    pub(super) fn held(&self) -> bool {
        self.accept && (self.status == Status::Checking || self.differs.is_some())
    }
}

impl Page {
    /// The overlay folders accepted earlier for this instance: ticked again
    /// where they are still the entry's folder.
    pub fn set_accepted_overlays(&mut self, accepted: BTreeMap<String, PathBuf>) {
        for row in &mut self.rows {
            row.accept = row.accepted_before(&accepted);
        }
        self.overlays_accepted_for = accepted;
    }

    /// The first menu overlay made from an APK that can't be used, once
    /// checked, and what is wrong with it.
    pub(crate) fn menu_overlay_problem(&self) -> Option<(RecipeMod, Files)> {
        let missing = self.missing();
        let row = missing
            .iter()
            .find(|r| r.kind == "overlay" && is_menu_overlay(&r.entry))?;
        let there = row.folder.as_deref().is_some_and(super::holds_game);
        let files = if there { Files::Differ } else { Files::Gone };
        Some((row.entry.clone(), files))
    }

    /// The overlays used although they differ, each with its folder (kept by
    /// the launcher for that folder).
    pub fn accepted_overlays(&self) -> BTreeMap<String, PathBuf> {
        self.rows
            .iter()
            .filter(|r| r.accepted())
            .filter_map(|r| Some((r.entry.id.clone(), r.folder.clone()?)))
            .collect()
    }

    /// For each overlay folder that differs: its files, and the choice.
    pub(super) fn overlays_ui(&mut self, ui: &mut egui::Ui) {
        for row in &mut self.rows {
            let Some(d) = &row.differs else { continue };
            ui.add_space(4.0);
            panel(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Overlay {}: that folder isn't the release the recipe pins ({} missing, \
                         {} different). Choose the right folder, or use it anyway if it is \
                         another release or your own edit of it.",
                        row.entry.id,
                        d.missing.len(),
                        d.mismatched.len()
                    ))
                    .color(theme::red()),
                );
                if let Some(f) = &row.folder {
                    ui.label(RichText::new(f.display().to_string()).color(theme::path()));
                }
                let height = ui.text_style_height(&egui::TextStyle::Monospace);
                let lines = d.missing.len() + d.mismatched.len();
                egui::ScrollArea::vertical()
                    .max_height(120.0)
                    .id_salt(("overlay-differs", &row.entry.id))
                    .show_rows(ui, height, lines, |ui, shown| {
                        for i in shown {
                            let line = match d.missing.get(i) {
                                Some(p) => format!("missing    {p}"),
                                None => match d.mismatched.get(i - d.missing.len()) {
                                    Some(p) => format!("different  {p}"),
                                    None => continue,
                                },
                            };
                            ui.label(RichText::new(line).monospace().color(theme::dim()));
                        }
                    });
                ui.checkbox(&mut row.accept, "Use this folder anyway");
            });
        }
    }
}
