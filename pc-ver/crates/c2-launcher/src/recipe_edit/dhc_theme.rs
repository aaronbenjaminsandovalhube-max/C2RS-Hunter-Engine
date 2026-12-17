//! The recipe editor's DHC OS theme (`[settings.dhc.theme]`,
//! `c2_formats::dhc_theme`): a colour for each slot of the terminal's menu,
//! with a live viewer of the main menu and the dinosaur and map carousels
//! that follows every change. A slot left alone keeps the player's own
//! colour theme (the game's Options).

use c2_formats::dhc::{color_text, parse_color};
use c2_formats::dhc_theme::{Group, Slot, SLOTS};
use c2_mods::dhc::Dhc;
use eframe::egui::{self, RichText};

use super::dhc_preview::{self, View};
use crate::app::help;
use crate::theme;

/// The viewer's width in points.
const PREVIEW_W: f32 = 480.0;

/// One slot's row: its colour button (the override, else the default), its
/// name, and a Default button once it is overridden. Whether it changed.
fn slot_row(ui: &mut egui::Ui, d: &mut Dhc, slot: &Slot) -> bool {
    let set = d.theme.get(slot.key).and_then(|v| parse_color(v));
    let mut rgb = set.unwrap_or(slot.default);
    let mut changed = false;
    ui.horizontal(|ui| {
        if ui
            .color_edit_button_srgb(&mut rgb)
            .on_hover_text(slot.about)
            .changed()
        {
            d.theme.insert(slot.key.into(), color_text(rgb));
            changed = true;
        }
        let name = RichText::new(slot.label);
        ui.label(if set.is_some() {
            name.color(theme::gold())
        } else {
            name.color(theme::text())
        })
        .on_hover_text(slot.about);
        if d.theme.contains_key(slot.key) && ui.small_button("Default").clicked() {
            d.theme.remove(slot.key);
            changed = true;
        }
    });
    changed
}

/// The slots' pickers, by group.
fn slots_ui(ui: &mut egui::Ui, d: &mut Dhc) {
    for g in Group::ALL {
        ui.label(RichText::new(g.label()).color(theme::sand()));
        for slot in SLOTS.iter().filter(|s| s.group == g) {
            slot_row(ui, d, slot);
        }
        ui.add_space(6.0);
    }
    if !d.theme.is_empty() && ui.button("Reset every colour").clicked() {
        d.theme.clear();
    }
}

/// The theme editor and its live viewer.
pub(super) fn theme_ui(ui: &mut egui::Ui, d: &mut Dhc) {
    help(
        ui,
        "Change any colour of the DHC OS menu. The viewer shows the main menu and the \
         dinosaur and map carousels, with placeholder names, and follows each change as \
         you make it. Saved in the recipe as [settings.dhc.theme]; a colour you leave \
         alone follows the player's own theme in the game's Options.",
    );
    let id = ui.make_persistent_id("dhc-theme-view");
    let mut view = ui.data_mut(|m| *m.get_temp_mut_or_default::<View>(id));
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(250.0);
            slots_ui(ui, d);
        });
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                for v in View::ALL {
                    ui.selectable_value(&mut view, v, v.label());
                }
            });
            dhc_preview::show(ui, &d.theme_overrides(), view, PREVIEW_W);
        });
    });
    ui.data_mut(|m| m.insert_temp(id, view));
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_formats::dhc_theme::find;

    #[test]
    fn the_viewer_names_only_real_slots() {
        // Every key the viewer asks for is a slot (an unknown one would draw
        // in the background's colour).
        let src = include_str!("dhc_preview.rs");
        for part in src.split("self.c(\"").skip(1) {
            let key = part.split('"').next().unwrap_or_default();
            assert!(c2_formats::dhc_theme::find(key).is_some(), "{key}");
        }
    }

    #[test]
    fn every_view_draws_and_the_recipe_keeps_the_colours() {
        let mut d = Dhc {
            enabled: true,
            ..Dhc::default()
        };
        d.theme.insert("hi".into(), "#ffd070".into());
        let before = d.clone();
        let ctx = egui::Context::default();
        for view in View::ALL {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                dhc_preview::show(ui, &d.theme_overrides(), view, PREVIEW_W);
                slots_ui(ui, &mut d.clone());
            });
            out.textures_delta.clear();
        }
        assert_eq!(d, before, "drawing changes nothing");
        let text = toml::to_string(&d).unwrap_or_default();
        assert!(
            text.contains("[theme]") && text.contains("hi = \"#ffd070\""),
            "{text}"
        );
        let back: Dhc = toml::from_str(&text).unwrap_or_default();
        assert_eq!(
            back.theme_overrides().get(find("hi").unwrap_or(0)),
            Some([0xff, 0xd0, 0x70])
        );
    }
}
