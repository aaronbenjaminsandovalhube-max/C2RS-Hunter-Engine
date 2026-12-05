//! Radar dot choices (`[[settings.species.radar]]`): the colour of a skin's
//! map dot or no dot at all, a dinosaur that stays on the radar when the
//! hunter carries none, and a dinosaur whose skins all share its default
//! skin's colour. The game's own marks (an alt skin that shows purple)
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

/// "Radar dot" picker for skin `id`. `shared`: the skin takes its
/// dinosaur's colour ("All skins have same radar colour" on a skin other
/// than the default), so a colour of its own is not offered.
pub(in crate::recipe_edit::instance::variants) fn skin_dot_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    id: &str,
    shared: bool,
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
                let offered = !shared || !matches!(choice, Some(Dot::Color(_)));
                let r = ui
                    .add_enabled_ui(offered, |ui| ui.selectable_label(same, label(choice)))
                    .inner
                    .on_disabled_hover_text(SHARED);
                if r.clicked() && !same {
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
        let r = ui
            .add_enabled_ui(!shared, |ui| ui.color_edit_button_srgb(&mut c))
            .inner
            .on_disabled_hover_text(SHARED);
        if r.changed() {
            acts.push(Act::RadarDot(id.into(), Some(Dot::Color(c))));
        }
    }
}

const SHARED: &str = "All skins of this dinosaur have the same radar colour: its default \
                      skin's. Set a colour on that skin, or untick the box.";

/// "All skins have same radar colour" for a dinosaur's species `ids`.
pub(in crate::recipe_edit::instance::variants) fn same_color_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    ids: &[String],
    acts: &mut Vec<Act>,
) {
    let mut v = ids.iter().any(|i| s.radar_same_color_of(i));
    if ui
        .checkbox(&mut v, "All skins have same radar colour")
        .on_hover_text(
            "Every skin's dot takes the colour of the dinosaur's default skin (its own, or the \
             one you set on it) instead of its own, such as an albino's purple. Whether a skin \
             shows, and its \"?\", stay its own. Acts at the next build.",
        )
        .changed()
    {
        for i in ids {
            acts.push(Act::RadarSameColor(i.clone(), v));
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
        apply(
            &mut r,
            Act::RadarSameColor("anachronous:menu:aerosteon".into(), true),
        );
        let text = r.to_toml();
        assert!(text.contains("dot = \"none\""), "{text}");
        assert!(text.contains("always = true"), "{text}");
        assert!(text.contains("same_color = true"), "{text}");
        apply(&mut r, Act::RadarDot(id.into(), None));
        apply(
            &mut r,
            Act::RadarAlways("anachronous:menu:aerosteon".into(), false),
        );
        apply(
            &mut r,
            Act::RadarSameColor("anachronous:menu:aerosteon".into(), false),
        );
        assert_eq!(r, saved);
    }
}
