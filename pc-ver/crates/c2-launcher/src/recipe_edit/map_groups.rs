//! The recipe editor's Worlds table (`[[settings.dhc.map_groups]]`,
//! `c2_mods::map_group`): named sets of maps, with animals and weapons
//! exclusive to their maps. "World" is the players' name; the code says map
//! group (CLAUDE.md, "Terminology").

use c2_formats::dhc::{color_text, parse_color, WORLD_GREEN};
use c2_mods::map_group::MapGroup;
use c2_mods::variants::BASE;
use eframe::egui::{self, RichText};

use super::pick::names_menu;
use crate::app::help;
use crate::theme;

/// The names the game lists, for the pickers.
pub(super) struct Lists<'a> {
    pub areas: &'a [String],
    pub animals: &'a [String],
    pub weapons: &'a [String],
    /// The recipe's combined standalones' IDs (empty: no `game` picker).
    pub standalones: &'a [String],
}

/// A new group's name: "World N", the first not taken.
fn new_name(groups: &[MapGroup]) -> String {
    (1..)
        .map(|n| format!("World {n}"))
        .find(|n| !groups.iter().any(|g| g.name.trim().eq_ignore_ascii_case(n)))
        .unwrap_or_default()
}

fn game_ui(ui: &mut egui::Ui, i: usize, g: &mut MapGroup, standalones: &[String]) {
    let label = |id: &str| match id {
        "" => "No game".to_string(),
        BASE => "The base game".to_string(),
        id => id.to_string(),
    };
    egui::ComboBox::from_id_salt(("map-group-game", i))
        .selected_text(label(&g.game))
        .show_ui(ui, |ui| {
            for id in ["", BASE]
                .into_iter()
                .chain(standalones.iter().map(String::as_str))
            {
                ui.selectable_value(&mut g.game, id.to_string(), label(id));
            }
        });
    if g.game.is_empty() {
        g.game_animals = false;
    } else {
        ui.checkbox(&mut g.game_animals, "Its animals too");
    }
}

/// A World's hologram colour: a swatch that opens a picker, and Default
/// (back to green, the key left out) once one is set. `color` is the
/// recipe's `#rrggbb` text; empty or unreadable shows green.
fn color_ui(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, color: &mut String) {
    ui.push_id(salt, |ui| {
        ui.horizontal(|ui| {
            let mut rgb = parse_color(color).unwrap_or(WORLD_GREEN);
            if ui
                .color_edit_button_srgb(&mut rgb)
                .on_hover_text("The World's hologram colour")
                .changed()
            {
                *color = color_text(rgb);
            }
            if !color.is_empty() && ui.small_button("Default").clicked() {
                color.clear();
            }
        });
    });
}

/// The table: a row per World, then the button that adds one, then the
/// colour of the automatic "Other maps" World (`other_color`).
pub(super) fn map_groups_ui(
    ui: &mut egui::Ui,
    groups: &mut Vec<MapGroup>,
    other_color: &mut String,
    l: &Lists,
) {
    help(
        ui,
        "A World is a named set of maps, usually one modpack's. Animals and weapons made \
         exclusive to a World are left out of every other map's lists; the rest are offered \
         everywhere. Maps in no World are listed under \"Other maps\". A map belongs to one \
         World. Each World's hologram takes its colour; without one it is green.",
    );
    let mut remove = None;
    egui::Grid::new("map-groups")
        .striped(true)
        .num_columns(7)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for (i, g) in groups.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(140.0));
                color_ui(ui, ("map-group-color", i), &mut g.color);
                if l.standalones.is_empty() {
                    ui.label(RichText::new("No standalones").color(theme::dim()));
                } else {
                    ui.horizontal(|ui| game_ui(ui, i, g, l.standalones));
                }
                let more = if g.game.is_empty() {
                    "no maps"
                } else {
                    "no more maps"
                };
                names_menu(ui, ("map-group-maps", i), &mut g.maps, l.areas, more);
                names_menu(
                    ui,
                    ("map-group-animals", i),
                    &mut g.animals,
                    l.animals,
                    "no exclusive animals",
                );
                names_menu(
                    ui,
                    ("map-group-weapons", i),
                    &mut g.weapons,
                    l.weapons,
                    "no exclusive weapons",
                );
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        groups.remove(i);
    }
    if ui.button("Add a World").clicked() {
        let name = new_name(groups);
        groups.push(MapGroup {
            name,
            ..MapGroup::default()
        });
    }
    ui.horizontal(|ui| {
        ui.label("Other maps (the maps in no World):");
        color_ui(ui, "map-group-other-color", other_color);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_worlds_get_the_first_free_number() {
        let mut g = vec![MapGroup {
            name: "world 1".into(),
            ..MapGroup::default()
        }];
        assert_eq!(new_name(&g), "World 2");
        g.push(MapGroup {
            name: "World 3".into(),
            ..MapGroup::default()
        });
        assert_eq!(new_name(&g), "World 2");
        assert_eq!(new_name(&[]), "World 1");
    }

    /// The table is laid out in a headless frame and changes nothing.
    #[test]
    fn the_table_is_laid_out_without_changing_the_groups() {
        let s = |l: &[&str]| -> Vec<String> { l.iter().map(|x| x.to_string()).collect() };
        let (areas, animals, weapons, games) =
            (s(&["Ravan"]), s(&["Rex"]), s(&["Pistol"]), s(&["lost"]));
        let mut groups = vec![
            MapGroup {
                name: "Lost".into(),
                game: "lost".into(),
                game_animals: true,
                animals: s(&["Rex"]),
                ..MapGroup::default()
            },
            MapGroup {
                name: "Mine".into(),
                maps: s(&["Ravan"]),
                color: "#46d9ff".into(),
                ..MapGroup::default()
            },
        ];
        let mut other = String::new();
        let before = groups.clone();
        let ctx = egui::Context::default();
        for standalones in [&games[..], &[]] {
            let l = Lists {
                areas: &areas,
                animals: &animals,
                weapons: &weapons,
                standalones,
            };
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                map_groups_ui(ui, &mut groups, &mut other, &l)
            });
            out.textures_delta.clear();
        }
        assert_eq!(groups, before);
        assert!(other.is_empty(), "showing green writes nothing");
    }
}
