//! The editor's Base game page: the instance's name, the game it is built
//! on (any Carnivores 2 game folder, one built from the player's APK, or a
//! standalone mod on its own), checked against the base profiles' hashes
//! so a wrong game is shown before it is played, and the pinned overlays.
//! The base game's parts are picked on the Advanced page.

use super::*;
use crate::app::{help, panel};
use crate::source_text as text;

const ID_TIP: &str = "Lower case letters, digits and '-': the built game's folder name.";

/// What the Base game page asks of the launcher.
pub enum BaseAsk {
    Nothing,
    /// Build the game from the player's APK, for this instance.
    ChooseApk,
}

impl Editor {
    pub fn base_ui(&mut self, ui: &mut egui::Ui, busy: bool) -> BaseAsk {
        let mut ask = BaseAsk::Nothing;
        let removable = self.has_apk_game();
        let mut remove = false;
        let r = &mut self.recipe;
        panel(ui, |ui| {
            ui.label(RichText::new("Instance").color(theme::section()));
            if crate::touch::phone() {
                // Each box on a line of its own, as wide as the page.
                for (label, value, tip) in [
                    ("Name", &mut r.recipe.name, None),
                    ("Id", &mut r.recipe.id, Some(ID_TIP)),
                    ("Version", &mut r.recipe.version, None),
                ] {
                    ui.label(label);
                    let w = ui.available_width();
                    let edit = ui.add_sized(
                        [w, 44.0],
                        egui::TextEdit::singleline(value).align(egui::Align2::LEFT_CENTER),
                    );
                    if let Some(t) = tip {
                        edit.on_hover_text(t);
                    }
                }
            } else {
                // Rows of their own, not a grid: in a grid the fields stayed as
                // narrow as three letters.
                let row = |ui: &mut egui::Ui, name: &str, text: &mut String, w: f32| {
                    ui.horizontal(|ui| {
                        ui.add_sized([64.0, 20.0], egui::Label::new(name));
                        ui.add(egui::TextEdit::singleline(text).desired_width(w))
                    })
                    .inner
                };
                row(ui, "Name", &mut r.recipe.name, 340.0);
                row(ui, "Id", &mut r.recipe.id, 340.0).on_hover_text(ID_TIP);
                row(ui, "Version", &mut r.recipe.version, 120.0);
            }
        });
        ui.add_space(6.0);
        panel(ui, |ui| {
            ui.label(RichText::new("Base game").color(theme::section()));
            help(ui, crate::touch::BASE_GAME_HELP.get());
            ui.horizontal_wrapped(|ui| {
                if ui.button("Choose game folder...").clicked() {
                    crate::pick::ask(
                        crate::pick::Intent::BaseFolder,
                        crate::pick::Spec::new(crate::pick::Want::Folder),
                    );
                }
                if ui
                    .add_enabled(!busy, egui::Button::new(crate::touch::APK_BUTTON.get()))
                    .on_hover_text(crate::touch::APK_BUTTON_TIP.get())
                    .clicked()
                {
                    ask = BaseAsk::ChooseApk;
                }
                if removable {
                    remove = ui
                        .add_enabled(!busy, egui::Button::new(text::REMOVE_APK))
                        .clicked();
                }
            });
            self.game_status_ui(ui);
        });
        ui.add_space(6.0);
        self.list_ui(ui, Kind::Overlay);
        if !self.draft.overlays.is_empty() {
            ui.add_space(6.0);
            self.loose_overlays_ui(ui);
        }
        self.confirm_remove |= remove;
        if self.confirm_remove {
            self.remove_dialog(ui.ctx());
        }
        // The base game's parts are picked on the Advanced page.
        ask
    }

    fn remove_dialog(&mut self, ctx: &egui::Context) {
        let Some(game) = self.draft.game.clone() else {
            self.confirm_remove = false;
            return;
        };
        egui::Modal::new(egui::Id::unique("apk-remove-dialog")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(
                RichText::new(text::REMOVE_APK_TITLE)
                    .color(theme::sand())
                    .strong(),
            );
            help(ui, &text::remove_apk_help(&game));
            ui.horizontal(|ui| {
                let size = egui::vec2(130.0, crate::touch::TOUCH);
                let yes =
                    egui::Button::new(RichText::new(text::REMOVE_APK_CONFIRM).color(theme::red()));
                if ui.add(yes.min_size(size)).clicked() {
                    self.remove_game();
                    self.confirm_remove = false;
                }
                let no = egui::Button::new(text::APK_CANCEL).min_size(size);
                if ui.add(no).clicked() {
                    self.confirm_remove = false;
                }
            });
        });
    }

    /// The game folder, what it is, and whether it is the base the recipe
    /// expects (its hashes).
    fn game_status_ui(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.draft.game.clone() else {
            ui.label(RichText::new("No game folder chosen yet.").color(theme::red()));
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(game.display().to_string()).color(theme::sand()));
            match crate::config::describe_game(&game) {
                Some(kind) => ui.label(RichText::new(kind).color(theme::text())),
                None => ui.label(RichText::new("no HUNTDAT folder there").color(theme::red())),
            };
        });
        let expected = self.recipe.recipe.base.clone();
        let mut take: Option<String> = None;
        match &self.base_match {
            BaseMatch::Unchecked | BaseMatch::Checking(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    help(ui, "checking which game it is...");
                });
            }
            BaseMatch::Done(_, found) => match (found, expected.is_empty()) {
                (Some(id), _) if *id == expected => {
                    ui.label(
                        RichText::new(format!("Matches the base game '{id}'."))
                            .color(theme::text()),
                    );
                }
                (Some(id), true) => {
                    ui.label(format!("This folder is the base game '{id}'."));
                    take = ui
                        .button(format!("Expect '{id}'"))
                        .on_hover_text("Play then checks the game is this one.")
                        .clicked()
                        .then(|| id.clone());
                }
                (Some(id), false) => {
                    ui.label(
                        RichText::new(format!(
                            "This folder is '{id}', but the instance expects '{expected}'. \
                             Choose the right folder, or make '{id}' the base."
                        ))
                        .color(theme::red()),
                    );
                    take = ui
                        .button(format!("Make '{id}' the base"))
                        .clicked()
                        .then(|| id.clone());
                }
                (None, true) => help(ui, "Not a known base game: any game is accepted."),
                (None, false) => {
                    ui.label(
                        RichText::new(format!(
                            "This folder doesn't match the base game '{expected}' (another \
                             version, or another game). Play will ask before using it."
                        ))
                        .color(theme::red()),
                    );
                }
            },
        }
        if let Some(id) = take {
            self.recipe.recipe.base = id;
        }
        ui.horizontal(|ui| {
            ui.label("Expected base game:");
            let r = &mut self.recipe;
            egui::ComboBox::from_id_salt("recipe-edit-base")
                .selected_text(if r.recipe.base.is_empty() {
                    "any game".to_string()
                } else {
                    r.recipe.base.clone()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut r.recipe.base, String::new(), "any game");
                    for b in &self.bases {
                        ui.selectable_value(&mut r.recipe.base, b.clone(), b);
                    }
                });
        });
    }

    /// Overlays the instance was given as plain folders (the old Game
    /// tab's), not pinned in the recipe.
    fn loose_overlays_ui(&mut self, ui: &mut egui::Ui) {
        let mut remove = None;
        panel(ui, |ui| {
            ui.label(
                RichText::new("Unpinned overlays (from the old Game tab)").color(theme::sand()),
            );
            help(
                ui,
                "Copied over the base game for this computer only; add them as pinned overlays \
                 above to share them with the recipe.",
            );
            for (i, o) in self.draft.overlays.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(o.display().to_string());
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            self.draft.overlays.remove(i);
            self.refresh_list();
        }
    }
}
