//! Cross-mod links (P9, D47): species of different mods joined, the
//! members' skins drawn from the owner's spawns. Weights are seeded (each
//! species an equal share) unless set, and maps can have their own.

use c2_mods::species::review::{Review, SpeciesReview};
use c2_mods::species::settings::{LinkChoice, SpeciesSettings, Weights};
use eframe::egui::{self, RichText};

use super::rarity::{maps_ui, weights_ui};
use super::Act;
use crate::app::help;
use crate::theme;

fn species<'a>(review: &'a Review, id: &str) -> Option<&'a SpeciesReview> {
    review
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|s| s.id == id)
}

/// Every skin of the link's species, labelled with its animal.
fn rows(review: &Review, l: &LinkChoice) -> Vec<(String, String)> {
    std::iter::once(&l.owner)
        .chain(&l.members)
        .filter_map(|id| species(review, id))
        .flat_map(|sp| {
            sp.skins()
                .into_iter()
                .map(move |(id, label)| (id, format!("{label} ({})", sp.name)))
        })
        .collect()
}

/// The seeded weights the build gives a link without its own: each
/// species an equal share, split evenly over its skins.
fn seeded(review: &Review, l: &LinkChoice) -> Weights {
    let all: Vec<&SpeciesReview> = std::iter::once(&l.owner)
        .chain(&l.members)
        .filter_map(|id| species(review, id))
        .collect();
    let share = 100.0 / all.len().max(1) as f64;
    all.iter()
        .flat_map(|sp| {
            let skins = sp.skins();
            let each = share / skins.len().max(1) as f64;
            skins.into_iter().map(move |(id, _)| (id, each))
        })
        .collect()
}

/// The links: each with its members, weights and maps, then a new link.
pub(super) fn links_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    review: &Review,
    acts: &mut Vec<Act>,
) {
    let all: Vec<(&str, &str, String)> = review
        .sources
        .iter()
        .flat_map(|src| {
            src.species.iter().map(move |sp| {
                (
                    src.id.as_str(),
                    sp.id.as_str(),
                    format!("{} ({})", sp.name, src.id),
                )
            })
        })
        .collect();
    let label = |id: &str| {
        all.iter()
            .find(|(_, s, _)| *s == id)
            .map_or(id.to_string(), |(_, _, l)| l.clone())
    };
    egui::CollapsingHeader::new(format!("Cross-mod links ({})", s.link.len()))
        .id_salt("species-links")
        .default_open(false)
        .show(ui, |ui| {
            help(
                ui,
                "Join an animal of one mod with animals of other mods: the others leave the hunt \
                 menu and stop spawning on their own; each spawn of the first can be any of their \
                 skins, each with its own stats and score. Takes effect at the next build.",
            );
            let mut links = s.link.clone();
            let mut changed = false;
            let mut remove = None;
            for (i, l) in links.iter_mut().enumerate() {
                ui.push_id(("link", i), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(label(&l.owner)).color(theme::gold()));
                        ui.label(RichText::new("with").color(theme::dim()));
                        for m in &l.members {
                            ui.label(RichText::new(label(m)).color(theme::text()));
                        }
                        let owner_src = all.iter().find(|(_, id, _)| *id == l.owner).map(|x| x.0);
                        egui::ComboBox::from_id_salt("add-member")
                            .selected_text("Add…")
                            .show_ui(ui, |ui| {
                                for (src, id, name) in &all {
                                    if Some(*src) == owner_src || l.members.iter().any(|m| m == id)
                                    {
                                        continue;
                                    }
                                    if ui.selectable_label(false, name).clicked() {
                                        l.members.push(id.to_string());
                                        changed = true;
                                    }
                                }
                            });
                        if ui.small_button("Remove link").clicked() {
                            remove = Some(i);
                        }
                    });
                    if l.members.is_empty() {
                        return;
                    }
                    let rows = rows(review, l);
                    if l.weights.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new("Weights: seeded (each animal an equal share)")
                                    .color(theme::dim()),
                            );
                            if ui.small_button("Set weights").clicked() {
                                l.weights = seeded(review, l);
                                changed = true;
                            }
                        });
                    } else {
                        changed |= weights_ui(ui, &rows, &mut l.weights);
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            if ui.small_button("Back to seeded weights").clicked() {
                                l.weights.clear();
                                changed = true;
                            }
                        });
                    }
                    let base = if l.weights.is_empty() {
                        seeded(review, l)
                    } else {
                        l.weights.clone()
                    };
                    changed |= maps_ui(ui, &rows, &base, &mut l.maps, &review.maps);
                });
            }
            if let Some(i) = remove {
                links.remove(i);
                changed = true;
            }
            egui::ComboBox::from_id_salt("new-link")
                .selected_text("New link: choose the animal whose spawns are shared…")
                .width(360.0)
                .show_ui(ui, |ui| {
                    for (_, id, name) in &all {
                        let taken = links
                            .iter()
                            .any(|l| l.owner == *id || l.members.iter().any(|m| m == id));
                        if !taken && ui.selectable_label(false, name).clicked() {
                            let slug = c2_mods::manifest::slug(name);
                            let mut lid = format!("link:{slug}");
                            let mut n = 2;
                            while links.iter().any(|l| l.id == lid) {
                                lid = format!("link:{slug}-{n}");
                                n += 1;
                            }
                            links.push(LinkChoice {
                                id: lid,
                                owner: id.to_string(),
                                ..Default::default()
                            });
                            changed = true;
                        }
                    }
                });
            if links.iter().any(|l| l.members.is_empty()) {
                ui.label(
                    RichText::new(
                        "A link needs at least one member (Add…), or the build is refused.",
                    )
                    .color(theme::gold()),
                );
            }
            if changed {
                acts.push(Act::Links(links));
            }
        });
}
