//! The Variant manager's hierarchy as data (docs/SPECIES-VARIANTS.md D53):
//! source mod, then menu dinosaur, then its skins. Built on every frame
//! from the preview's registry and the recipe's answers; nothing here is
//! stored, so the recipe stays the one source of truth.
//!
//! A skin's source is the mod it came from (the prefix of its stable ID); the
//! dinosaur it is listed under is the one it spawns and is picked as. The
//! two differ after a placement across sources, and moving a skin never
//! changes its source.

use c2_mods::species::category::Category;
use c2_mods::species::review::{Review, SpeciesReview};
use c2_mods::species::settings::SpeciesSettings;

use super::issues::{base_name, Issue};
use super::picker::{neutral_name, Choice};

/// The list's filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Filter {
    #[default]
    All,
    NeedsReview,
    Modified,
}

/// One skin of a dinosaur.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Skin {
    /// The registry's stable ID (never the display name).
    pub id: String,
    pub label: String,
    /// The mod it came from.
    pub origin: String,
    pub model_only: bool,
    /// Its species' default skin (the one whose radar colour "All skins
    /// have same radar colour" gives the others).
    pub default: bool,
    pub secret: bool,
    /// The recipe has an answer for it (a placement, a secret mark or a
    /// menu identity).
    pub modified: bool,
    /// Something about it waits for a decision.
    pub review: bool,
}

/// One dinosaur of the hunt menu (a gendered pair of one source is one).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Dino {
    /// The species it stands for, the first the one answers use.
    pub species: Vec<String>,
    pub name: String,
    pub menu_slot: Option<usize>,
    /// The group it is listed under: the game's rule, then its Field Guide
    /// class.
    pub category: Category,
    /// The default skin's score in the built game.
    pub score: Option<f64>,
    pub custom_rarity: bool,
    pub skins: Vec<Skin>,
    pub modified: bool,
    pub review: bool,
}

/// One source with its dinosaurs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Source {
    pub id: String,
    pub name: String,
    pub dinos: Vec<Dino>,
    /// Species the recipe left out of the game.
    pub left_out: usize,
}

impl Dino {
    pub fn skin_count(&self) -> usize {
        self.skins.len()
    }

    /// Matches the lowercase `needle` on the dinosaur's or a skin's name.
    pub fn matches(&self, needle: &str) -> bool {
        needle.is_empty()
            || self.name.to_lowercase().contains(needle)
            || self
                .skins
                .iter()
                .any(|s| s.label.to_lowercase().contains(needle))
    }

    /// Whether `filter` lists it.
    pub fn passes(&self, filter: Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::NeedsReview => self.review,
            Filter::Modified => self.modified,
        }
    }
}

impl Source {
    /// The dinosaurs `filter` and `needle` (lowercase) list. A search that
    /// names the source lists all of its dinosaurs.
    pub fn shown(&self, filter: Filter, needle: &str) -> Vec<&Dino> {
        let by_source = !needle.is_empty() && self.name.to_lowercase().contains(needle);
        self.dinos
            .iter()
            .filter(|d| d.passes(filter) && (by_source || d.matches(needle)))
            .collect()
    }

    /// [`Source::shown`] split into the manager's groups, in their order;
    /// a group with no dinosaur is left out.
    pub fn grouped(&self, filter: Filter, needle: &str) -> Vec<(Category, Vec<&Dino>)> {
        let shown = self.shown(filter, needle);
        Category::ALL
            .into_iter()
            .map(|c| {
                (
                    c,
                    shown.iter().copied().filter(|d| d.category == c).collect(),
                )
            })
            .filter(|(_, ds): &(Category, Vec<&Dino>)| !ds.is_empty())
            .collect()
    }
}

fn source_of(id: &str) -> &str {
    id.split(':').next().unwrap_or_default()
}

fn skin_label(file: &str) -> String {
    file.rsplit('/').next().unwrap_or(file).to_string()
}

fn skins_of(sp: &SpeciesReview, s: &SpeciesSettings, waiting: &[&str]) -> Vec<Skin> {
    let skin = |id: &str, label: String, model_only: bool| Skin {
        id: id.into(),
        label,
        origin: source_of(id).into(),
        model_only,
        default: !model_only && id == sp.default,
        secret: s.secret(id),
        modified: s.skin_of(id).is_some()
            || s.identity_of(id).is_some()
            || s.radar_dot_of(id).is_some(),
        review: waiting.contains(&id),
    };
    sp.variants
        .iter()
        .map(|v| skin(&v.id, v.name.clone(), false))
        .chain(sp.models.iter().map(|m| skin(&m.0, skin_label(&m.1), true)))
        .collect()
}

/// The hierarchy of `review`. `names` gives each source's name; `issues`
/// are the skins waiting for a decision.
pub(crate) fn build(
    review: &Review,
    s: &SpeciesSettings,
    issues: &[Issue],
    names: &[(String, String)],
) -> Vec<Source> {
    let waiting: Vec<&str> = issues
        .iter()
        .filter(|i| i.needs_decision())
        .map(|i| i.id.as_str())
        .collect();
    let mut out = Vec::new();
    for src in &review.sources {
        let live: Vec<&SpeciesReview> = src.species.iter().filter(|sp| !sp.unused).collect();
        let mut dinos: Vec<Dino> = Vec::new();
        let mut grouped: Vec<&str> = Vec::new();
        for sp in &live {
            if grouped.contains(&sp.id.as_str()) {
                continue;
            }
            // A gendered pair (Troodon (F), Troodon (M)) is one dinosaur,
            // the way the picker offers it.
            let base = base_name(&sp.own_name).0;
            let same: Vec<&&SpeciesReview> = live
                .iter()
                .filter(|o| base_name(&o.own_name).0 == base)
                .collect();
            let gendered = same.len() >= 2 && same.iter().any(|o| base_name(&o.own_name).1);
            let members: Vec<&SpeciesReview> = if gendered {
                same.into_iter().copied().collect()
            } else {
                vec![sp]
            };
            grouped.extend(members.iter().map(|m| m.id.as_str()));
            let name = if gendered {
                neutral_name(&sp.own_name)
            } else {
                sp.name.clone()
            };
            let skins: Vec<Skin> = members
                .iter()
                .flat_map(|m| skins_of(m, s, &waiting))
                .collect();
            let first = members[0];
            let score = first
                .variants
                .iter()
                .find(|v| v.id == first.default)
                .map(|v| v.built_score);
            let ids: Vec<String> = members.iter().map(|m| m.id.clone()).collect();
            dinos.push(Dino {
                modified: skins.iter().any(|k| k.modified)
                    || ids.iter().any(|i| {
                        s.score_of(i).is_some()
                            || s.rarity_of(i).is_some()
                            || s.class_of(i).is_some()
                            || s.radar_always_of(i)
                            || s.radar_same_color_of(i)
                    })
                    || s.merged_into(&ids[0]).is_some()
                    || s.merge_of(&ids[0]).is_some(),
                review: skins.iter().any(|k| k.review),
                custom_rarity: ids.iter().any(|i| s.rarity_of(i).is_some()),
                menu_slot: members.iter().find_map(|m| m.menu_slot),
                category: first.category.with_class(s.class_of(&first.id)),
                species: ids,
                name,
                score,
                skins,
            });
        }
        out.push(Source {
            id: src.id.clone(),
            name: super::source_name(names, &src.id),
            left_out: src.species.len() - live.len(),
            dinos,
        });
    }
    out
}

/// The picker's choice that stands for `d` (its merge when the group is or
/// would be merged).
pub(crate) fn choice_for<'a>(
    all: &'a [Choice],
    s: &SpeciesSettings,
    d: &Dino,
) -> Option<&'a Choice> {
    let merged = d.species.iter().find_map(|i| s.merged_into(i));
    all.iter().find(|c| {
        d.species.iter().any(|i| {
            c.id == *i
                || c.merge
                    .as_ref()
                    .is_some_and(|m| m.species.iter().any(|x| x == i))
        }) || merged.is_some_and(|m| m.id == c.id)
    })
}

/// Where a skin is now, as the Add variant list shows it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Status {
    /// No species lists it yet.
    Unassigned,
    /// Waits for a decision.
    NeedsReview,
    /// In another dinosaur of the list (its name).
    Elsewhere(String),
    /// Already in this dinosaur.
    Here,
}

/// One skin the Add variant list offers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pick {
    pub id: String,
    pub label: String,
    pub origin: String,
    pub model_only: bool,
    pub status: Status,
    /// Moving it leaves its dinosaur without a skin (hidden from the menu).
    pub empties: bool,
}

/// Every detected skin for adding to `target` (species IDs), the
/// unassigned and the ones needing review first, then those elsewhere,
/// the ones already there last (not selectable).
pub(crate) fn candidates(sources: &[Source], issues: &[Issue], target: &Dino) -> Vec<Pick> {
    let mut out: Vec<Pick> = Vec::new();
    for src in sources {
        for d in &src.dinos {
            for k in &d.skins {
                let status = if d.species == target.species {
                    Status::Here
                } else if k.review {
                    Status::NeedsReview
                } else {
                    Status::Elsewhere(d.name.clone())
                };
                out.push(Pick {
                    id: k.id.clone(),
                    label: k.label.clone(),
                    origin: k.origin.clone(),
                    model_only: k.model_only,
                    empties: d.skin_count() == 1 && status != Status::Here,
                    status,
                });
            }
        }
    }
    // Skins no species lists: candidates and ones taken out.
    for i in issues {
        if i.id.is_empty() || out.iter().any(|p| p.id == i.id) {
            continue;
        }
        if matches!(
            i.why,
            super::issues::Why::Unplaced { .. }
                | super::issues::Why::Pending
                | super::issues::Why::NoTemplate
        ) {
            out.push(Pick {
                id: i.id.clone(),
                label: i.label.clone(),
                origin: i.source.clone(),
                model_only: i.model_only,
                status: Status::Unassigned,
                empties: false,
            });
        }
    }
    out.sort_by(|a, b| {
        let rank = |p: &Pick| match p.status {
            Status::Unassigned => 0,
            Status::NeedsReview => 1,
            Status::Elsewhere(_) => 2,
            Status::Here => 3,
        };
        rank(a).cmp(&rank(b))
    });
    out
}

#[cfg(test)]
mod tests;
