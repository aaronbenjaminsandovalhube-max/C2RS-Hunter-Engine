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

/// A drop-down of species with a search box at its top; `keep` says which
/// `(source, species)` it offers. Returns the species ID clicked.
fn species_combo(
    ui: &mut egui::Ui,
    salt: &str,
    text: &str,
    width: f32,
    all: &[(&str, &str, String)],
    keep: impl Fn(&str, &str) -> bool,
) -> Option<String> {
    let mut picked = None;
    let key = ui.scope_id().with((salt, "search"));
    // Closes on a click outside or a pick, not on a click in its search
    // box (owner's report 2026-12-17).
    egui::ComboBox::from_id_salt(salt)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .selected_text(text)
        .width(width)
        .show_ui(ui, |ui| {
            let mut search: String = ui.data_mut(|d| d.get_temp(key).unwrap_or_default());
            ui.add(egui::TextEdit::singleline(&mut search).hint_text("Search"));
            let needle = search.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    for (src, id, name) in all {
                        if !keep(src, id)
                            || !(needle.is_empty() || name.to_lowercase().contains(&needle))
                        {
                            continue;
                        }
                        if ui.selectable_label(false, name).clicked() {
                            picked = Some(id.to_string());
                            ui.close();
                        }
                    }
                });
            ui.data_mut(|d| d.insert_temp(key, search));
        });
    picked
}

/// The links: each with its members, weights and maps, then a new link.
/// `names` gives each source's name: species are `Name (mod)`, the base
/// game's unlabelled.
pub(super) fn links_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    review: &Review,
    names: &[(String, String)],
    acts: &mut Vec<Act>,
) {
    let all: Vec<(&str, &str, String)> = review
        .sources
        .iter()
        .flat_map(|src| {
            let label =
                (src.id != "base").then(|| super::super::manager::source_name(names, &src.id));
            src.species.iter().filter(|sp| !sp.unused).map(move |sp| {
                (
                    src.id.as_str(),
                    sp.id.as_str(),
                    match &label {
                        Some(l) => format!("{} ({l})", sp.name),
                        None => sp.name.clone(),
                    },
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
                        let members = l.members.clone();
                        if let Some(id) =
                            species_combo(ui, "add-member", "Add…", 240.0, &all, |src, id| {
                                Some(src) != owner_src && !members.iter().any(|m| m == id)
                            })
                        {
                            l.members.push(id);
                            changed = true;
                        }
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
            let taken: Vec<String> = links
                .iter()
                .flat_map(|l| std::iter::once(l.owner.clone()).chain(l.members.clone()))
                .collect();
            let new_owner = species_combo(
                ui,
                "new-link",
                "New link: choose the animal whose spawns are shared…",
                360.0,
                &all,
                |_, id| !taken.iter().any(|t| t == id),
            );
            if let Some((_, id, name)) = new_owner
                .as_deref()
                .and_then(|o| all.iter().find(|(_, i, _)| *i == o))
            {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Owner's report 2026-12-17: typing in a drop-down's search box
    /// closed the list. Clicking into the box and typing keeps it open;
    /// picking a species closes it.
    #[test]
    fn the_search_box_keeps_the_list_open() {
        let ctx = egui::Context::default();
        let all = [
            ("a", "a:alpha", "Alpha".to_string()),
            ("a", "a:beta", "Beta".to_string()),
        ];
        let mut button = egui::Rect::NOTHING;
        let mut picked = None;
        let mut frame = |events: Vec<egui::Event>, button: &mut egui::Rect| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let top = ui.cursor().min;
                    if let Some(p) = species_combo(ui, "t", "Choose", 260.0, &all, |_, _| true) {
                        picked = Some(p);
                    }
                    let below = ui.cursor().min.y - ui.spacing().item_spacing.y;
                    *button = egui::Rect::from_min_max(top, egui::pos2(top.x + 200.0, below));
                });
            });
            out.textures_delta.clear();
        };
        let click = |p: egui::Pos2| {
            [
                vec![egui::Event::PointerMoved(p)],
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                }],
                vec![egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
                vec![],
            ]
        };
        frame(vec![], &mut button);
        let b = button;
        for e in click(b.center()) {
            frame(e, &mut button);
        }
        assert!(egui::Popup::is_any_open(&ctx), "the list opens");
        // The search box is the list's first row, just under the button.
        for e in click(egui::pos2(b.min.x + 60.0, b.max.y + 16.0)) {
            frame(e, &mut button);
        }
        assert!(egui::Popup::is_any_open(&ctx), "a click in the search box");
        frame(vec![egui::Event::Text("be".into())], &mut button);
        frame(vec![], &mut button);
        assert!(egui::Popup::is_any_open(&ctx), "typing");
        assert_eq!(picked, None);
    }
}
