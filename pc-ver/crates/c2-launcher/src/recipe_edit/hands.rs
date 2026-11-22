//! The recipe editor's Advanced page: weapon hands (`[[settings.hands]]`,
//! `c2_mods::hands`). The rules are made in the hands editor (an
//! instance's Options > Weapon hands...), which saves them to the player's
//! `hands.txt`; "Add my weapon hands" copies the ones for this instance's
//! weapon models into the recipe, so its builds, packages and exports
//! carry them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use c2_formats::hands::Hands;
use c2_mods::hands::ModelHands;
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

/// The `sha256:` of every `.CAR` this instance can use: those its add-ons
/// and standalones list, and those in its base game's folders.
fn instance_models(r: &Recipe, game: &[PathBuf]) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = r
        .mods
        .iter()
        .chain(&r.standalones)
        .flat_map(|m| &m.files)
        .filter(|(path, _)| path.to_ascii_lowercase().ends_with(".car"))
        .map(|(_, hash)| hash.trim().to_ascii_lowercase())
        .collect();
    let mut stack: Vec<PathBuf> = game
        .iter()
        .filter_map(|g| c2_mods::pack::find_path(g, "HUNTDAT"))
        .collect();
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for p in entries.flatten().map(|e| e.path()) {
            if p.is_dir() {
                stack.push(p);
            } else if is_car(&p) {
                if let Ok(bytes) = std::fs::read(&p) {
                    out.insert(c2_mods::recipe::sha256(&bytes));
                }
            }
        }
    }
    out
}

fn is_car(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("car"))
}

/// The Advanced page's weapon hands panel.
pub(super) fn hands_ui(ui: &mut egui::Ui, r: &mut Recipe, game: &[PathBuf]) {
    ui.label(RichText::new("Weapon hands").color(theme::sand()).strong());
    help(
        ui,
        "Which parts of each weapon model are the hunter's arms, hidden where the gun is shown \
         alone (the DHC OS armoury, guns held in VR). Pick them with the instance's Options > \
         Weapon hands..., then add them here so everyone who builds or imports this instance \
         gets them, on every platform. Changes no hunt; kept by Play Vanilla.",
    );
    let note_id = egui::Id::unique("recipe-weapon-hands-note");
    ui.horizontal(|ui| {
        if ui
            .button("Add my weapon hands")
            .on_hover_text(
                "Copies your choices from the hands editor for this instance's weapon models \
                 (replacing the recipe's for the same model).",
            )
            .clicked()
        {
            let player = crate::hands::player();
            let note = if player.models.is_empty() {
                "You have no weapon hands yet: open Options > Weapon hands... first.".to_string()
            } else {
                let present = instance_models(r, game);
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
        return;
    }
    let mut remove = None;
    egui::Grid::new("weapon-hands")
        .striped(true)
        .num_columns(3)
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
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        r.settings.hands.remove(i);
    }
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

    #[test]
    fn the_instance_lists_its_add_ons_models_and_its_games() {
        let t = crate::publish::tests::Temp::new();
        let weapons = t.0.join("game/huntdat/weapons");
        std::fs::create_dir_all(&weapons).unwrap();
        std::fs::write(weapons.join("gun.car"), b"synthetic").unwrap();
        std::fs::write(weapons.join("bullet.tga"), b"x").unwrap();
        let mut r = Recipe::default();
        r.mods.push(c2_mods::recipe::RecipeMod {
            files: [
                (
                    "HUNTDAT/WEAPONS/LEVER.CAR".to_string(),
                    "SHA256:CC".to_string(),
                ),
                ("HUNTDAT/_RES.TXT".to_string(), "sha256:dd".to_string()),
            ]
            .into(),
            ..Default::default()
        });
        let found = instance_models(&r, &[t.0.join("game")]);
        let want: BTreeSet<String> = [
            "sha256:cc".to_string(),
            c2_mods::recipe::sha256(b"synthetic"),
        ]
        .into();
        assert_eq!(found, want);
    }
}
