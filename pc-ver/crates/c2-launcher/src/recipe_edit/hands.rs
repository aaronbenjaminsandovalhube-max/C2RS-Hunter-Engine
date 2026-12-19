//! The recipe editor's Advanced page: weapon hands (`[[settings.hands]]`,
//! `c2_mods::hands`). The rules are made in the hands editor (`hands_view`,
//! opened from here or an instance's Options > Weapon hands...) and kept in
//! the recipe, so its builds, packages and exports carry them. A rules
//! file or the player's global `hands.txt` is imported through a preview
//! (`hands_import`); `hands.txt` itself is never changed.

use std::collections::BTreeSet;
use std::path::PathBuf;

use c2_mods::hands::ModelHands;
use c2_mods::hands_list::HandsWeapon;
use c2_mods::recipe::Recipe;
use eframe::egui::{self, RichText};

use crate::app::help;
use crate::theme;

/// Where an import reads from.
pub(super) enum Source {
    /// A rules file.
    File(PathBuf),
    /// The player's global `hands.txt`.
    Global,
}

/// What the panel asks for.
enum Action {
    Nothing,
    /// Open the editor: at the first gun, or at one model's gun.
    Open(Option<String>),
    Import(Source),
}

impl super::instance::Extras {
    /// The Advanced page's weapon hands panel.
    pub(super) fn hands_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: &mut Recipe,
        game: &[PathBuf],
        folders: &std::collections::BTreeMap<String, PathBuf>,
        handle: &mut crate::jobs::Handle,
    ) {
        let (inst, _) = super::instance::instance(r, game, folders);
        let weapons = inst.and_then(|i| self.hands.get(&i, handle));
        let ids = weapons.as_deref().map(|w| present(w));
        let before = r.settings.hands.clone();
        let note = self.hands_note.clone();
        match hands_panel(ui, r, ids.as_ref(), note.as_deref()) {
            Action::Nothing => {}
            Action::Open(w) => self.hands_wanted = Some(w),
            Action::Import(source) => self.start_import(source, &r.settings.hands, ids.as_ref()),
        }
        self.import_modal(ui.ctx(), r);
        if r.settings.hands != before {
            // The editor starts again from the recipe's entries.
            self.hands_editor = None;
        }
        if weapons.is_none() {
            if let Some(e) = self.hands.error() {
                ui.label(RichText::new(format!("Can't read the weapons: {e}")).color(theme::red()));
                if ui.small_button("Try again").clicked() {
                    self.hands.forget();
                }
            } else if !game.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the instance's weapons...");
                });
            }
        }
    }

    /// Reads `source` and shows what importing it would do.
    pub(in crate::recipe_edit) fn start_import(
        &mut self,
        source: Source,
        list: &[ModelHands],
        present: Option<&BTreeSet<String>>,
    ) {
        let read = match &source {
            Source::File(p) => super::hands_import::read_file(p),
            Source::Global => Ok((crate::hands::player(), false)),
        };
        let label = match &source {
            Source::File(p) => p
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
            Source::Global => "Your global weapon hands (hands.txt)".into(),
        };
        let planned = read.and_then(|(h, capped)| {
            super::hands_import::plan(&h, capped, list, present).map_err(|e| match source {
                Source::Global => "You have no global weapon hands.".to_string(),
                Source::File(_) => e,
            })
        });
        match planned {
            Ok(plan) => {
                self.hands_note = None;
                self.hands_import = Some((label, plan));
            }
            Err(e) => self.hands_note = Some(e),
        }
    }

    /// The import's preview, while there is one; Apply puts the entries in
    /// the recipe.
    pub(super) fn import_modal(&mut self, ctx: &egui::Context, r: &mut Recipe) {
        use super::hands_import::{apply, preview_ui, Answer};
        let Some((label, plan)) = &self.hands_import else {
            return;
        };
        match preview_ui(ctx, label, plan) {
            Answer::Waiting => {}
            Answer::Cancel => self.hands_import = None,
            Answer::Apply => {
                apply(plan, &mut r.settings.hands);
                self.hands_note = Some(format!("Imported {} model(s).", plan.changes()));
                self.hands_import = None;
                self.hands_editor = None;
            }
        }
    }

    /// The editor's page: the guns and their 3D view, over the recipe's
    /// entries. True when it was closed.
    pub(super) fn hands_page(
        &mut self,
        ui: &mut egui::Ui,
        r: &mut Recipe,
        game: &[PathBuf],
        folders: &std::collections::BTreeMap<String, PathBuf>,
        handle: &mut crate::jobs::Handle,
    ) -> bool {
        if let Some(Some(id)) = self.hands_wanted.take() {
            self.hands_select = Some(id);
        }
        let (inst, _) = super::instance::instance(r, game, folders);
        let Some(inst) = inst else {
            ui.label(
                RichText::new("Choose the base game first (Base game page).").color(theme::red()),
            );
            return ui.button("Close").clicked();
        };
        let Some(weapons) = self.hands.get(&inst, handle) else {
            ui.add_space(8.0);
            match self.hands.error().map(str::to_string) {
                Some(e) => {
                    ui.label(
                        RichText::new(format!("Can't read the weapons: {e}")).color(theme::red()),
                    );
                    if ui.button("Try again").clicked() {
                        self.hands.forget();
                    }
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Reading the instance's weapons...");
                    });
                }
            }
            return ui.button("Close").clicked();
        };
        let editor = self.hands_editor.get_or_insert_with(|| {
            let global = crate::hands::player();
            super::hands_view::Editor::new(super::hands_session::Session::new(
                &weapons,
                &r.settings.hands,
                &global,
            ))
        });
        if let Some(id) = self.hands_select.take() {
            editor.select_model(&id);
        }
        let closed = editor.ui(ui, &mut r.settings.hands) == super::hands_view::Outcome::Close;
        self.import_modal(ui.ctx(), r);
        if closed {
            self.hands_editor = None;
        }
        closed
    }
}

/// The weapons' model ids (`sha256:<hex>`, lower case).
fn present(weapons: &[HandsWeapon]) -> BTreeSet<String> {
    weapons.iter().filter_map(|w| w.id.clone()).collect()
}

/// The panel: the buttons, then the instance's entries. `present` holds
/// the instance's model ids once they are read.
fn hands_panel(
    ui: &mut egui::Ui,
    r: &mut Recipe,
    present: Option<&BTreeSet<String>>,
    note: Option<&str>,
) -> Action {
    let mut action = Action::Nothing;
    ui.label(RichText::new("Weapon hands").color(theme::sand()).strong());
    help(
        ui,
        "Which parts of each weapon model are the hunter's arms, hidden where the gun is shown \
         alone (the DHC OS armoury, guns held in VR). Pick them in the editor, gun by gun; \
         what you use is kept in this instance, so everyone who builds or imports it gets it, \
         on every platform, over their own choices. Changes no hunt; kept by Play Vanilla.",
    );
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(present.is_some(), egui::Button::new("Open editor..."))
            .on_hover_text("Choose which parts of each gun are the hunter's hands.")
            .clicked()
        {
            action = Action::Open(None);
        }
        if ui
            .button("Import hands.txt...")
            .on_hover_text(
                "Add the rules of a weapon hands file (a mod's _HANDS.TXT, or one shared with a \
                 recipe), after a preview.",
            )
            .clicked()
        {
            // Answered through `pick::take` (the system dialog, or the
            // phone's file picker): `handle_picks` imports it.
            crate::pick::ask(
                crate::pick::Intent::HandsFile,
                crate::pick::Spec::new(crate::pick::Want::File).filter("Weapon hands", &["txt"]),
            );
        }
        if ui
            .button("From my global file")
            .on_hover_text(
                "Add your own choices (hands.txt in the data folder) for this instance's \
                 weapons, after a preview. The file is never changed.",
            )
            .clicked()
        {
            action = Action::Import(Source::Global);
        }
    });
    if let Some(n) = note {
        ui.label(RichText::new(n).color(theme::dim()));
    }
    if r.settings.hands.is_empty() {
        ui.label(RichText::new("None: the game's own rules.").color(theme::dim()));
        return action;
    }
    let mut remove = None;
    egui::Grid::new("weapon-hands")
        .striped(true)
        .num_columns(4)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for (i, h) in r.settings.hands.iter().enumerate() {
                let name = if h.note.is_empty() {
                    h.model.chars().take(19).collect::<String>() + "..."
                } else {
                    h.note.clone()
                };
                ui.label(RichText::new(name).color(theme::text()))
                    .on_hover_text(&h.model);
                let absent = present.is_some_and(|p| !p.contains(&h.model.to_ascii_lowercase()));
                if absent {
                    ui.label(RichText::new("not in this instance").color(theme::red()))
                        .on_hover_text(
                            "The game has no weapon with this model file, so this entry does \
                             nothing here. Remove it, or keep it for a game that has it.",
                        );
                } else {
                    ui.label(RichText::new(h.summary()).color(theme::dim()));
                }
                if ui
                    .add_enabled(
                        present.is_some() && !absent,
                        egui::Button::new("Edit").small(),
                    )
                    .clicked()
                {
                    action = Action::Open(Some(h.model.clone()));
                }
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        r.settings.hands.remove(i);
    }
    action
}
