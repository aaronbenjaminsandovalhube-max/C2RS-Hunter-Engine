//! The recipe editor's Advanced page: weapon hands (`[[settings.hands]]`,
//! `c2_mods::hands`). The rules are made in the hands editor (an
//! instance's Options > Weapon hands...), which saves them to the player's
//! `hands.txt`; "Add my weapon hands" copies the ones for this instance's
//! weapon models into the recipe, so its builds, packages and exports
//! carry them.

use std::collections::BTreeSet;
use std::path::PathBuf;

use c2_formats::hands::Hands;
use c2_mods::hands::ModelHands;
use c2_mods::hands_list::HandsWeapon;
use c2_mods::recipe::Recipe;
use eframe::egui::{self, RichText};

use crate::app::help;
use crate::theme;

/// Copies the player's rules for the models in `present` (`sha256:<hex>`,
/// lower case) into `list`, replacing the recipe's for the same model.
/// Returns how many were copied, and how many of the player's are for
/// models not in `present`.
pub(super) fn adopt(
    list: &mut Vec<ModelHands>,
    player: &Hands,
    present: &BTreeSet<String>,
) -> (usize, usize) {
    let (mut added, mut other) = (0, 0);
    for m in &player.models {
        let id = m.id.trim().to_ascii_lowercase();
        if !present.contains(&id) {
            other += 1;
            continue;
        }
        let entry = ModelHands::from_model(m);
        match list.iter_mut().find(|h| h.model.eq_ignore_ascii_case(&id)) {
            Some(h) => *h = entry,
            None => list.push(entry),
        }
        added += 1;
    }
    (added, other)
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
        let before = r.settings.hands.clone();
        if let Some(open) = hands_panel(ui, r, weapons.as_deref().map(Vec::as_slice)) {
            self.hands_wanted = Some(open);
        }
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

/// The panel. Returns a request to open the editor: at the first gun
/// (`Some(None)`), or at the model of one of the recipe's entries.
fn hands_panel(
    ui: &mut egui::Ui,
    r: &mut Recipe,
    weapons: Option<&[HandsWeapon]>,
) -> Option<Option<String>> {
    let mut open = None;
    ui.label(RichText::new("Weapon hands").color(theme::sand()).strong());
    help(
        ui,
        "Which parts of each weapon model are the hunter's arms, hidden where the gun is shown \
         alone (the DHC OS armoury, guns held in VR). Pick them in the editor, gun by gun; \
         what you use is kept in this instance, so everyone who builds or imports it gets it, \
         on every platform, over their own choices. Changes no hunt; kept by Play Vanilla.",
    );
    let note_id = egui::Id::unique("recipe-weapon-hands-note");
    ui.horizontal(|ui| {
        if ui
            .add_enabled(weapons.is_some(), egui::Button::new("Open editor..."))
            .on_hover_text("Choose which parts of each gun are the hunter's hands.")
            .clicked()
        {
            open = Some(None);
        }
        if ui
            .add_enabled(weapons.is_some(), egui::Button::new("Add my weapon hands"))
            .on_hover_text(
                "Copies your global choices (hands.txt) for this instance's weapon models \
                 (replacing the instance's for the same model).",
            )
            .clicked()
        {
            let player = crate::hands::player();
            let note = if player.models.is_empty() {
                "You have no global weapon hands.".to_string()
            } else {
                let present = present(weapons.unwrap_or_default());
                let (added, other) = adopt(&mut r.settings.hands, &player, &present);
                let mut s = format!("Added {added} model(s).");
                if other > 0 {
                    s.push_str(&format!(
                        " {other} of yours are for models not in this instance."
                    ));
                }
                s
            };
            ui.data_mut(|d| d.insert_temp(note_id, note));
        }
        if let Some(note) = ui.data(|d| d.get_temp::<String>(note_id)) {
            ui.label(RichText::new(note).color(theme::dim()));
        }
    });
    if r.settings.hands.is_empty() {
        ui.label(RichText::new("None: the game's own rules.").color(theme::dim()));
        return open;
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
                ui.label(RichText::new(h.summary()).color(theme::dim()));
                if ui
                    .add_enabled(weapons.is_some(), egui::Button::new("Edit").small())
                    .clicked()
                {
                    open = Some(Some(h.model.clone()));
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
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_formats::hands::{Part, Rule};

    #[test]
    fn only_this_instances_models_are_added() {
        let mut player = Hands::default();
        player.set(
            "sha256:AA",
            Some("HUNTDAT/WEAPONS/RIFLE.CAR"),
            vec![Rule::KeepAll],
        );
        player.set("sha256:bb", None, vec![Rule::Drop(Part::Piece(2))]);
        let present: BTreeSet<String> = ["sha256:aa".to_string()].into();
        let mut list = vec![ModelHands {
            model: "sha256:aa".into(),
            drop_pieces: vec![9],
            ..Default::default()
        }];
        assert_eq!(adopt(&mut list, &player, &present), (1, 1));
        assert_eq!(list.len(), 1, "the recipe's entry replaced");
        assert!(list[0].keep_all && list[0].drop_pieces.is_empty());
        assert_eq!(list[0].note, "HUNTDAT/WEAPONS/RIFLE.CAR");
    }
}
