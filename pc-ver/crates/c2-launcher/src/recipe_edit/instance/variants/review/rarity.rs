//! Custom rarity (P7, D45) and the editors it shares with links: one
//! distribution's percentages, and maps with their own weights. Weights are
//! by skin, or by morph keeping the mod's male/female split (D1).

use c2_mods::species::review::SpeciesReview;
use c2_mods::species::settings::{MapWeights, RarityChoice, SpeciesSettings, Weights};
use eframe::egui::{self, RichText};

use super::Act;
use crate::theme;

/// Equal shares of 100 over `rows`.
pub(super) fn equal(rows: &[(String, String)]) -> Weights {
    let share = 100.0 / rows.len().max(1) as f64;
    rows.iter().map(|(id, _)| (id.clone(), share)).collect()
}

/// One distribution's rows as percentages, then its total. Whether it
/// changed.
pub(super) fn weights_ui(ui: &mut egui::Ui, rows: &[(String, String)], w: &mut Weights) -> bool {
    let before = w.clone();
    for (id, label) in rows {
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(RichText::new(label).color(theme::text()));
            let v = w.entry(id.clone()).or_insert(0.0);
            ui.add(
                egui::DragValue::new(v)
                    .range(0.0..=100.0)
                    .speed(1.0)
                    .suffix(" %"),
            );
        });
    }
    // Keys no row shows (a morph after switching to skins) would count in
    // the total unseen.
    w.retain(|k, _| rows.iter().any(|(id, _)| id == k));
    let total: f64 = w.values().sum();
    let ok = (total - 100.0).abs() < 0.01;
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        let text = if ok {
            format!("Total {total:.0} %")
        } else {
            format!("Total {total:.1} %: must be 100 or the build is refused")
        };
        ui.label(RichText::new(text).color(if ok { theme::dim() } else { theme::gold() }));
    });
    *w != before
}

/// Maps with their own weights (by the built game's map number), each
/// with its distribution and Remove, then "Add a map…" (starting from
/// `base`). Whether they changed.
pub(super) fn maps_ui(
    ui: &mut egui::Ui,
    rows: &[(String, String)],
    base: &Weights,
    maps: &mut Vec<MapWeights>,
    all: &[(u32, String)],
) -> bool {
    let name = |n: u32| {
        all.iter()
            .find(|(a, _)| *a == n)
            .map_or(format!("Map {n}"), |(_, t)| format!("Map {n}: {t}"))
    };
    let mut changed = false;
    let mut remove = None;
    for (i, m) in maps.iter_mut().enumerate() {
        ui.push_id(("map", m.area), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                ui.label(RichText::new(name(m.area)).color(theme::sand()));
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
            });
            changed |= weights_ui(ui, rows, &mut m.weights);
        });
    }
    if let Some(i) = remove {
        maps.remove(i);
        changed = true;
    }
    let free: Vec<&(u32, String)> = all
        .iter()
        .filter(|(n, _)| !maps.iter().any(|m| m.area == *n))
        .collect();
    if !free.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            egui::ComboBox::from_id_salt("add-map")
                .selected_text("Add a map with its own weights…")
                .width(300.0)
                .show_ui(ui, |ui| {
                    for (n, _) in free {
                        if ui.selectable_label(false, name(*n)).clicked() {
                            maps.push(MapWeights {
                                area: *n,
                                weights: base.clone(),
                            });
                            changed = true;
                        }
                    }
                });
        });
    }
    changed
}

/// Custom rarity (P7): each skin's (or morph's) share of the species'
/// spawns, totalling 100, and maps with their own. Off: the mod's rarity.
pub(super) fn rarity_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    sp: &SpeciesReview,
    all_maps: &[(u32, String)],
    acts: &mut Vec<Act>,
) {
    let skins = sp.skins();
    if skins.len() < 2 {
        return;
    }
    let current = s.rarity_of(&sp.id).cloned();
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let mut on = current.is_some();
        if ui.checkbox(&mut on, "Custom rarity").changed() {
            let choice = on.then(|| RarityChoice {
                species: sp.id.clone(),
                weights: equal(&skins),
                maps: Vec::new(),
            });
            acts.push(Act::Rarity(sp.id.clone(), choice));
        }
        if current.is_some() {
            ui.label(
                RichText::new(
                    "A spawn the mod made as one skin can now be another. The species' total and \
                     where it spawns are unchanged, but a skin may now be met where or when the mod \
                     never put it. Untick to restore the mod's rarity.",
                )
                .color(theme::dim()),
            );
        }
    });
    let Some(mut c) = current.clone() else {
        return;
    };
    let by_morph = c
        .weights
        .keys()
        .chain(c.maps.iter().flat_map(|m| m.weights.keys()))
        .any(|k| {
            sp.morphs
                .iter()
                .any(|m| m.id == *k && m.variants.len() >= 2)
        });
    let mut morphs = by_morph;
    if sp.has_sexes() {
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            egui::ComboBox::from_id_salt("weigh-by")
                .width(340.0)
                .selected_text(if morphs {
                    "Weigh each morph (the mod's male/female split)"
                } else {
                    "Weigh each skin"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut morphs, false, "Weigh each skin");
                    ui.selectable_value(
                        &mut morphs,
                        true,
                        "Weigh each morph (the mod's male/female split)",
                    );
                });
        });
    }
    let rows = if morphs { sp.morph_rows() } else { skins };
    if morphs != by_morph {
        c.weights = equal(&rows);
        for m in &mut c.maps {
            m.weights = equal(&rows);
        }
    }
    weights_ui(ui, &rows, &mut c.weights);
    let base = c.weights.clone();
    maps_ui(ui, &rows, &base, &mut c.maps, all_maps);
    if Some(&c) != current.as_ref() {
        acts.push(Act::Rarity(sp.id.clone(), Some(c)));
    }
}
