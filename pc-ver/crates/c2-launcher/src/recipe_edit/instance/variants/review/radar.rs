//! Radar dot choices (`[[settings.species.radar]]`): the colour of a skin's
//! map dot or no dot at all, and a dinosaur that stays on the radar when the
//! hunter carries none. The game's own marks (an alt skin that shows purple)
//! otherwise decide.

use c2_mods::species::radar::Dot;
use c2_mods::species::settings::SpeciesSettings;
use eframe::egui::{self, RichText};

use super::Act;
use crate::theme;

/// The colour a skin's dot starts at when the player picks "Custom colour".
const START: [u8; 3] = [51, 140, 255];

fn label(d: Option<Dot>) -> &'static str {
    match d {
        None => "Same as the game's",
        Some(Dot::Color(_)) => "Custom colour",
        Some(Dot::None) => "No dot",
    }
}

/// "Radar dot" picker for skin `id`.
pub(in crate::recipe_edit::instance::variants) fn skin_dot_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    id: &str,
    acts: &mut Vec<Act>,
) {
    let current = s.radar_dot_of(id);
    ui.label(RichText::new("Radar dot").color(theme::dim()).small());
    egui::ComboBox::from_id_salt(("radar-dot", id))
        .width(150.0)
        .selected_text(label(current))
        .show_ui(ui, |ui| {
            for choice in [None, Some(Dot::Color(START)), Some(Dot::None)] {
                let same = std::mem::discriminant(&current.unwrap_or(Dot::None))
                    == std::mem::discriminant(&choice.unwrap_or(Dot::None))
                    && current.is_some() == choice.is_some();
                if ui.selectable_label(same, label(choice)).clicked() && !same {
                    acts.push(Act::RadarDot(id.into(), choice));
                }
            }
        })
        .response
        .on_hover_text(
            "The skin's dot on the map and radar: the game's own, a colour of your choice, or \
             none at all (whatever the radar and other settings say). Acts at the next build.",
        );
    if let Some(Dot::Color(rgb)) = current {
        let mut c = rgb;
        if ui.color_edit_button_srgb(&mut c).changed() {
            acts.push(Act::RadarDot(id.into(), Some(Dot::Color(c))));
        }
    }
}

/// "Always show on radar" for a dinosaur's species `ids`.
pub(in crate::recipe_edit::instance::variants) fn always_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    ids: &[String],
    acts: &mut Vec<Act>,
) {
    let on = ids.iter().any(|i| s.radar_always_of(i));
    let mut v = on;
    if ui
        .checkbox(&mut v, "Always show on radar")
        .on_hover_text(
            "Its dots stay on the map and radar even when the radar is off (a skin set to \
             \"No dot\" stays hidden). Acts at the next build.",
        )
        .changed()
    {
        for i in ids {
            acts.push(Act::RadarAlways(i.clone(), v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_mods::recipe::Recipe;

    #[test]
    fn the_pickers_answers_change_the_recipe_and_take_back() {
        let saved = Recipe::default();
        let mut r = saved.clone();
        let id = "anachronous:models/huntables/albino/aerosteonalb.car";
        let apply = |r: &mut Recipe, a| super::super::apply(r, vec![a], &mut None);
        apply(&mut r, Act::RadarDot(id.into(), Some(Dot::None)));
        apply(
            &mut r,
            Act::RadarAlways("anachronous:menu:aerosteon".into(), true),
        );
        let text = r.to_toml();
        assert!(text.contains("dot = \"none\""), "{text}");
        assert!(text.contains("always = true"), "{text}");
        apply(&mut r, Act::RadarDot(id.into(), None));
        apply(
            &mut r,
            Act::RadarAlways("anachronous:menu:aerosteon".into(), false),
        );
        assert_eq!(r, saved);
    }
}
