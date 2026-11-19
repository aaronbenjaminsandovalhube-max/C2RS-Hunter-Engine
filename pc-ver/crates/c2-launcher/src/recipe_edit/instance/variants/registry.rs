//! The species registry part of the Variant manager
//! (docs/SPECIES-VARIANTS.md D31, D36): the instance's registry level and
//! the user's answers to its candidates. Answers go straight into the
//! recipe (`[settings.species]`), which saves them.
//!
//! A candidate is a character the mod gives a species' name without saying
//! it belongs to it, or a model file no entry uses. Confirmed, it is a skin
//! of the chosen species in the Field Guide and the hunter's record; it
//! never changes where, when or how often anything spawns.

use c2_mods::recipe::Recipe;
use c2_mods::species::confirm::Kind;
use c2_mods::species::settings::RegistryMode;
use c2_mods::variants::{Catalog, SourceSpecies};
use eframe::egui::{self, RichText};

use crate::app::help;
use crate::theme;

/// An answer a row asks for. Applied after the rows are drawn.
enum Act {
    Confirm(String, String),
    Reject(String),
    Forget(String),
}

/// The registry level and, once the catalog is read, the candidates.
pub(super) fn section_ui(ui: &mut egui::Ui, r: &mut Recipe, catalog: Option<&Catalog>) {
    let mode = r.settings.species.registry;
    let open = mode != RegistryMode::Off;
    egui::CollapsingHeader::new(
        RichText::new(format!("Species registry ({})", mode.label())).color(if open {
            theme::gold()
        } else {
            theme::sand()
        }),
    )
    .default_open(false)
    .show(ui, |ui| {
        help(
            ui,
            "Active (the default): animals that only share another one's call number stop \
             counting as that animal (Genesis's Troodon and Stegosaurus), the hunter's record \
             keeps the skin of every kill, and the DHC OS Field Guide lists every skin the mods \
             declare and the ones you confirm below. Skins spawn as each mod made them either \
             way. Shadow only writes a report; Off leaves the registry out. 3DS and Wii U builds \
             leave it out for now.",
        );
        ui.horizontal(|ui| {
            let s = &mut r.settings.species;
            ui.label("Registry");
            egui::ComboBox::from_id_salt("species-registry-mode")
                .selected_text(s.registry.label())
                .show_ui(ui, |ui| {
                    for m in [
                        RegistryMode::Off,
                        RegistryMode::Shadow,
                        RegistryMode::Active,
                    ] {
                        ui.selectable_value(&mut s.registry, m, m.label());
                    }
                });
        });
        ui.add_space(6.0);
        let Some(catalog) = catalog else {
            return;
        };
        if catalog.species.is_empty() {
            help(
                ui,
                "No skin candidates: every skin of these mods is declared by the mod.",
            );
            return;
        }
        help(
            ui,
            "Skin candidates: pick the species each is a skin of, or say it is not one. A model \
             with no entry gets a copy of its species' default entry and spawns as that species' \
             skin, sharing its spawns; in a mod with one animal (an add-on's alternate skins) \
             that happens by default unless you say \"Not a skin\".",
        );
        let mut acts = Vec::new();
        for src in &catalog.species {
            source_ui(ui, &r.settings.species, src, &mut acts);
        }
        let s = &mut r.settings.species;
        for a in acts {
            match a {
                Act::Confirm(c, sp) => s.confirm(&c, &sp),
                Act::Reject(c) => s.reject(&c),
                Act::Forget(c) => s.forget(&c),
            }
        }
    });
}

/// One source's candidates.
fn source_ui(
    ui: &mut egui::Ui,
    s: &c2_mods::species::settings::SpeciesSettings,
    src: &SourceSpecies,
    acts: &mut Vec<Act>,
) {
    let answered = src
        .candidates
        .iter()
        .filter(|c| s.confirmed(&c.id).is_some() || s.rejected(&c.id))
        .count();
    let name_of = |id: &str| {
        src.species
            .iter()
            .find(|(i, _)| i == id)
            .map_or(id.to_string(), |(_, n)| n.clone())
    };
    egui::CollapsingHeader::new(format!(
        "{} — {} candidates, {answered} answered",
        src.source_name,
        src.candidates.len()
    ))
    .id_salt(("species-source", &src.source))
    .default_open(answered < src.candidates.len())
    .show(ui, |ui| {
        for c in &src.candidates {
            ui.push_id(&c.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let kind = match c.kind {
                        Kind::Probable => "same name, not declared by the mod",
                        Kind::ModelOnly => "model with no entry",
                    };
                    ui.label(RichText::new(&c.label).color(theme::text()));
                    ui.label(RichText::new(format!("({kind})")).color(theme::dim()));
                    let current = s.confirmed(&c.id);
                    let by_default = c.kind == Kind::ModelOnly && src.species.len() == 1;
                    let shown = match (current.clone(), s.rejected(&c.id)) {
                        (Some(sp), _) => format!("Skin of {}", name_of(&sp)),
                        (None, true) => "Not a skin".to_string(),
                        (None, false) if by_default => src
                            .species
                            .first()
                            .map_or("Skin of…".to_string(), |(_, n)| {
                                format!("Skin of {n} (by default)")
                            }),
                        (None, false) => "Skin of…".to_string(),
                    };
                    egui::ComboBox::from_id_salt("skin-of")
                        .width(220.0)
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            // The suggested species first.
                            let mut order: Vec<&(String, String)> = src.species.iter().collect();
                            order.sort_by_key(|(id, _)| {
                                c.suggested.as_ref().map(|x| x.0 != *id).unwrap_or(true)
                            });
                            for (id, name) in order {
                                let suggested = c.suggested.as_ref().is_some_and(|x| x.0 == *id);
                                let text = if suggested {
                                    format!("{name} (suggested)")
                                } else {
                                    name.clone()
                                };
                                if ui
                                    .selectable_label(current.as_deref() == Some(id.as_str()), text)
                                    .clicked()
                                {
                                    acts.push(Act::Confirm(c.id.clone(), id.clone()));
                                }
                            }
                        });
                    if ui.small_button("Not a skin").clicked() {
                        acts.push(Act::Reject(c.id.clone()));
                    }
                    if (current.is_some() || s.rejected(&c.id)) && ui.small_button("Undo").clicked()
                    {
                        acts.push(Act::Forget(c.id.clone()));
                    }
                });
            });
        }
    });
}
