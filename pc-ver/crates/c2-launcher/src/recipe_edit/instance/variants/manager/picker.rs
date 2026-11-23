//! Choosing a species (docs/SPECIES-VARIANTS.md D53): a search box over
//! every species of the last build, each labelled with its mod in
//! parentheses (the base game as "base game"; same-named species of one
//! source told apart by their default model). A source's gendered entries
//! (Genesis's `Troodon (F)` and `Troodon (M)`) are one gender-neutral
//! choice, `Troodon (Genesis)`; choosing it merges them into one species
//! (`[[settings.species.merge]]`), each entry kept as its own morph and sex.

use c2_mods::species::review::{Review, SpeciesReview};
use c2_mods::species::settings::{MergeChoice, SpeciesSettings};
use eframe::egui::{self, RichText};

use super::issues::base_name;
use crate::theme;

/// One choice.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Choice {
    /// A species ID; for a group not merged yet, the merge it would make.
    pub id: String,
    pub label: String,
    pub source: String,
    /// The merge to add when chosen (a group not merged yet).
    pub merge: Option<MergeChoice>,
}

/// A source's name as the picker shows it; the base game is "base game".
pub(crate) fn source_label(names: &[(String, String)], source: &str) -> Option<String> {
    Some(if source == "base" {
        "base game".to_string()
    } else {
        names
            .iter()
            .find(|(id, _)| id == source)
            .map_or_else(|| source.to_string(), |(_, n)| n.clone())
    })
}

/// A species' default model's file name without its extension.
fn model_stem(sp: &SpeciesReview) -> String {
    let file = sp
        .variants
        .iter()
        .find(|v| v.id == sp.default)
        .or(sp.variants.first())
        .map_or("", |v| v.file.as_str());
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    name.rsplit_once('.').map_or(name, |(s, _)| s).to_string()
}

/// Tells equal labels apart: `name (source, model)`, then `#n` for any
/// still equal.
fn tell_apart(out: &mut [Choice], hints: &[String]) {
    let labels: Vec<String> = out.iter().map(|c| c.label.clone()).collect();
    for i in 0..out.len() {
        if labels.iter().filter(|l| **l == labels[i]).count() < 2 || hints[i].is_empty() {
            continue;
        }
        out[i].label = match labels[i].strip_suffix(')') {
            Some(head) => format!("{head}, {})", hints[i]),
            None => format!("{} ({})", labels[i], hints[i]),
        };
    }
    let labels: Vec<String> = out.iter().map(|c| c.label.clone()).collect();
    let mut seen: std::collections::BTreeMap<&str, usize> = Default::default();
    for (i, l) in labels.iter().enumerate() {
        let n = seen.entry(l).or_insert(0);
        *n += 1;
        if *n > 1 {
            out[i].label = format!("{l} #{n}");
        }
    }
}

/// `name (source)`, or `name` for the base game.
pub(crate) fn labelled(name: &str, source: Option<&str>) -> String {
    match source {
        Some(s) => format!("{} ({s})", name.trim()),
        None => name.trim().to_string(),
    }
}

/// Lowercase letters and digits joined by `-`.
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Every species a skin can be placed in, in the build's order; `names`
/// gives each source's name (`(id, name)`).
pub(crate) fn choices(
    review: &Review,
    s: &SpeciesSettings,
    names: &[(String, String)],
) -> Vec<Choice> {
    let mut out: Vec<Choice> = Vec::new();
    let mut hints: Vec<String> = Vec::new();
    for src in &review.sources {
        let label = source_label(names, &src.id);
        let live: Vec<_> = src.species.iter().filter(|sp| !sp.unused).collect();
        for sp in &live {
            let base = base_name(&sp.own_name).0;
            let same: Vec<&str> = live
                .iter()
                .filter(|o| base_name(&o.own_name).0 == base)
                .map(|o| o.id.as_str())
                .collect();
            let gendered = same.len() >= 2
                && live
                    .iter()
                    .filter(|o| base_name(&o.own_name).0 == base)
                    .any(|o| base_name(&o.own_name).1);
            if !gendered {
                out.push(Choice {
                    id: sp.id.clone(),
                    label: labelled(&sp.own_name, label.as_deref()),
                    source: src.id.clone(),
                    merge: None,
                });
                hints.push(model_stem(sp));
                continue;
            }
            // The group, once, where its first member is.
            if same.first() != Some(&sp.id.as_str()) {
                continue;
            }
            let neutral = neutral_name(&sp.own_name);
            let existing = same
                .iter()
                .find_map(|id| s.merged_into(id))
                .map(|m| m.id.clone());
            let id = existing
                .clone()
                .unwrap_or_else(|| format!("{}:merge:{}", src.id, slug(&neutral)));
            out.push(Choice {
                merge: existing.is_none().then(|| MergeChoice {
                    id: id.clone(),
                    name: neutral.clone(),
                    species: same.iter().map(|x| x.to_string()).collect(),
                }),
                id,
                label: labelled(&neutral, label.as_deref()),
                source: src.id.clone(),
            });
            hints.push(model_stem(sp));
        }
    }
    tell_apart(&mut out, &hints);
    out
}

/// `Troodon (F)` -> `Troodon`, keeping the name's own case.
pub(super) fn neutral_name(name: &str) -> String {
    let n = name.trim();
    for suffix in [
        "(F)", "(M)", "(f)", "(m)", " F", " M", " f", " m", "_F", "_M", "_f", "_m",
    ] {
        if let Some(b) = n.strip_suffix(suffix) {
            let b = b.trim_end();
            if !b.is_empty() {
                return b.to_string();
            }
        }
    }
    n.to_string()
}

/// The search box and the matching choices; returns the one clicked.
/// `selected` is highlighted.
pub(crate) fn ui<'a>(
    ui: &mut egui::Ui,
    salt: &str,
    search: &mut String,
    all: &'a [Choice],
    selected: Option<&str>,
) -> Option<&'a Choice> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label("Search");
        ui.add(egui::TextEdit::singleline(search).desired_width(220.0));
    });
    let needle = search.trim().to_lowercase();
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .max_height(180.0)
        .show(ui, |ui| {
            let mut any = false;
            for c in all
                .iter()
                .filter(|c| needle.is_empty() || c.label.to_lowercase().contains(&needle))
            {
                any = true;
                let mut text = c.label.clone();
                if c.merge.is_some() {
                    text.push_str("  · joins its male and female entries");
                }
                if ui
                    .selectable_label(selected == Some(c.id.as_str()), text)
                    .clicked()
                {
                    picked = Some(c);
                }
            }
            if !any {
                ui.label(RichText::new("No species matches").color(theme::dim()));
            }
        });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_mods::species::review::{SourceReview, SpeciesReview};

    fn sp(id: &str, name: &str) -> SpeciesReview {
        SpeciesReview {
            id: id.into(),
            name: name.into(),
            own_name: name.into(),
            ..Default::default()
        }
    }

    fn review() -> Review {
        Review {
            sources: vec![
                SourceReview {
                    id: "base".into(),
                    species: vec![sp("base:menu:trex", "T-Rex")],
                    lost: Vec::new(),
                },
                SourceReview {
                    id: "genesis".into(),
                    species: vec![
                        sp("genesis:menu:stego", "Stegosaurus"),
                        sp("genesis:roam:tf.car", "Troodon (F)"),
                        sp("genesis:roam:tm.car", "Troodon (M)"),
                        sp("genesis:roam:tjf.car", "Troodon (F)"),
                    ],
                    lost: Vec::new(),
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn mods_are_named_and_gendered_entries_are_one_choice() {
        let names = [("genesis".to_string(), "Genesis".to_string())];
        let s = SpeciesSettings::default();
        let c = choices(&review(), &s, &names);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "T-Rex (base game)",
                "Stegosaurus (Genesis)",
                "Troodon (Genesis)"
            ]
        );
        let troodon = &c[2];
        assert_eq!(troodon.id, "genesis:merge:troodon");
        let m = troodon.merge.as_ref().expect("a merge to make");
        assert_eq!(m.name, "Troodon");
        assert_eq!(
            m.species,
            [
                "genesis:roam:tf.car",
                "genesis:roam:tm.car",
                "genesis:roam:tjf.car"
            ]
        );
        // Once merged, the group is that merge.
        let mut s = SpeciesSettings::default();
        s.set_merge(m.clone());
        let c = choices(&review(), &s, &names);
        assert_eq!(c[2].id, "genesis:merge:troodon");
        assert!(c[2].merge.is_none());
    }

    #[test]
    fn same_named_species_are_told_apart_by_their_model() {
        use c2_mods::species::review::VariantReview;
        let two = |id: &str, file: &str| {
            let mut s = sp(id, "Proceratosaurus");
            s.default = format!("{id}-v");
            s.variants = vec![VariantReview {
                id: s.default.clone(),
                name: "Proceratosaurus".into(),
                file: file.into(),
                identity: c2_formats::mee::MenuIdentity::Roaming,
                confirmed: false,
                secret: false,
                before: None,
                declared: None,
                declared_name: None,
                source_score: None,
                built_score: 0.0,
            }];
            s
        };
        let r = Review {
            sources: vec![SourceReview {
                id: "fk".into(),
                species: vec![
                    two("fk:a", "ANIMALS/X//proc.car"),
                    two("fk:b", "ANIMALS/Y/tartaurus.car"),
                    two("fk:c", "ANIMALS/Y/tartaurus.car"),
                ],
                lost: Vec::new(),
            }],
            ..Default::default()
        };
        let names = [("fk".to_string(), "Fallen Kings".to_string())];
        let c = choices(&r, &SpeciesSettings::default(), &names);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Proceratosaurus (Fallen Kings, proc)",
                "Proceratosaurus (Fallen Kings, tartaurus)",
                "Proceratosaurus (Fallen Kings, tartaurus) #2"
            ]
        );
    }
}
