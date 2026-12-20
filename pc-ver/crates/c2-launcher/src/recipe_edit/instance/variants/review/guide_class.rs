//! The "Field Guide class" picker of an ambient or aquatic species
//! (`[[settings.species.class]]`, docs/SPECIES-VARIANTS.md D63). The guide
//! otherwise reads the class from the animal's AI and score, which files
//! some waders as aquatic and some swimmers as ambient wildlife.

use c2_mods::species::guide_class::GuideClass;
use c2_mods::species::review::SpeciesReview;
use c2_mods::species::settings::{RegistryMode, SpeciesSettings};
use eframe::egui::{self, RichText};

use super::{Act, Ctx};
use crate::theme;

/// What a choice is called; `None`: the game's own rule.
pub(super) fn label(class: Option<GuideClass>) -> &'static str {
    match class {
        None => "From the game",
        Some(GuideClass::Huntable) => "Huntable (found, listed in the hunt menu)",
        Some(GuideClass::Aquatic) => "Aquatic (found, counted on its maps)",
        Some(GuideClass::WaterAmbient) => "Water ambient (listed, aquatic filter)",
        Some(GuideClass::Ambient) => "Ambient wildlife (listed)",
        Some(GuideClass::Other) => "Other (poacher, hunter; not in the hunt menu)",
    }
}

/// Whether `sp` has the picker: an ambient or aquatic species, or one the
/// recipe already answers, so the answer can be taken back.
fn offered(s: &SpeciesSettings, sp: &SpeciesReview) -> bool {
    sp.wild.is_some() || s.class_of(&sp.id).is_some()
}

/// Why `sp`'s answer does nothing, if it does.
fn inert(s: &SpeciesSettings, sp: &SpeciesReview) -> Option<&'static str> {
    s.class_of(&sp.id)?;
    if sp.wild.is_none() {
        Some("Not applied: this is not an ambient or aquatic species.")
    } else if s.registry != RegistryMode::Active {
        Some("Not applied: the species registry is not Active.")
    } else {
        None
    }
}

/// The picker for `sp`, when it has one. `named`: say which species it is
/// (its dinosaur stands for several).
pub(in crate::recipe_edit::instance::variants) fn guide_class_ui(
    ui: &mut egui::Ui,
    ctx: &Ctx<'_>,
    sp: &SpeciesReview,
    named: bool,
    acts: &mut Vec<Act>,
) {
    if !offered(ctx.s, sp) {
        return;
    }
    let current = ctx.s.class_of(&sp.id);
    ui.push_id(("guide-class", &sp.id), |ui| {
        ui.horizontal_wrapped(|ui| {
            let what = if named {
                format!("Field Guide class of {}", sp.name)
            } else {
                "Field Guide class".to_string()
            };
            ui.label(RichText::new(what).color(theme::text()));
            egui::ComboBox::from_id_salt("class")
                .width(260.0)
                .selected_text(label(current))
                .show_ui(ui, |ui| {
                    for c in std::iter::once(None).chain(GuideClass::ALL.map(Some)) {
                        if ui.selectable_label(current == c, label(c)).clicked() && current != c {
                            acts.push(Act::GuideClass(sp.id.clone(), c));
                        }
                    }
                })
                .response
                .on_hover_text(
                    "The Field Guide only: its heading, filter, whether it must be found, and \
                     the maps' aquatic count. The animal itself is unchanged. Acts at the next \
                     build; consoles need the game built again.",
                );
        });
        if let Some(why) = inert(ctx.s, sp) {
            ui.label(RichText::new(why).color(theme::sand()).small());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_mods::recipe::Recipe;
    use c2_mods::species::Wild;

    fn species(wild: Option<Wild>) -> SpeciesReview {
        SpeciesReview {
            id: "base:aquatic:fish.car".into(),
            wild,
            ..Default::default()
        }
    }

    #[test]
    fn only_ambient_and_aquatic_species_or_answered_ones_have_the_picker() {
        let mut s = SpeciesSettings::default();
        for wild in [Wild::Ambient, Wild::Aquatic] {
            assert!(offered(&s, &species(Some(wild))));
        }
        let huntable = species(None);
        assert!(!offered(&s, &huntable));
        s.set_class(&huntable.id, Some(GuideClass::Ambient));
        assert!(offered(&s, &huntable));
        assert!(inert(&s, &huntable).is_some());
        assert_eq!(inert(&s, &species(Some(Wild::Aquatic))), None);
        s.registry = RegistryMode::Shadow;
        assert!(inert(&s, &species(Some(Wild::Aquatic))).is_some());
    }

    /// The picker's answer is a change of the recipe draft, so Save keeps it
    /// and Discard (the saved recipe) drops it.
    #[test]
    fn an_answer_changes_the_recipe_and_from_the_game_takes_it_back() {
        let saved = Recipe::default();
        let mut r = saved.clone();
        let apply = |r: &mut Recipe, c| {
            let act = Act::GuideClass("base:aquatic:fish.car".into(), c);
            super::super::apply(r, vec![act], &mut None);
        };
        apply(&mut r, Some(GuideClass::WaterAmbient));
        assert_ne!(r, saved);
        assert!(r.to_toml().contains("guide = \"water_ambient\""));
        apply(&mut r, None);
        assert_eq!(r, saved);
    }
}
