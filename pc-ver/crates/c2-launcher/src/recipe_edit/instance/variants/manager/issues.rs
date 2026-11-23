//! The Variant manager's skins with issues (docs/SPECIES-VARIANTS.md D53):
//! what needs the user's decision, worked out on every frame from the
//! recipe's answers, so the list changes as soon as one is given.
//!
//! - Candidates the registry could not place (a probable skin, or a
//!   model with no entry in a source of several species). A model-only
//!   skin of a single-species add-on is placed automatically and is not
//!   listed.
//! - Skins taken out of a species (`pending`), and own entries for a model
//!   that still need a template.
//! - Lost IDs not rebound or dismissed.
//! - Not every entry is a defect: a model no entry uses is optional content
//!   (leaving it out is what the source does), listed apart and not counted
//!   as needing a decision ([`Issue::optional`]); one physical model is one
//!   row however many candidates name it ([`dedupe_models`]); answers the
//!   recipe already holds are never listed ([`left_out`] counts the models
//!   it excludes). Grouping by cause is in [`groups`].
//! - For a recipe not yet reviewed for 0.8.0 (`[settings.species]
//!   reviewed`): each change the registry made in the last build that the
//!   recipe has no answer for. Each answer is saved in the recipe.

use c2_formats::mee::MenuIdentity;
use c2_mods::species::confirm::Kind;
use c2_mods::species::review::Review;
use c2_mods::species::settings::{Entry, SpeciesSettings};
use c2_mods::variants::Catalog;

/// Why a skin is listed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Why {
    /// No source declares it and the recipe has not placed it; the
    /// registry suggests a species for a probable skin.
    Unplaced { suggested: Option<String> },
    /// Taken out of its species; its place not chosen yet.
    Pending,
    /// On its own, but a model needs a template for its entry.
    NoTemplate,
    /// Its model moved or went away since an earlier build.
    Lost,
    /// 0.8.0: the registry changed how the hunt menu picks it.
    Identity {
        before: MenuIdentity,
        now: MenuIdentity,
    },
    /// 0.8.0: a model-only skin now spawns as a skin of this species.
    AutoSkin { species: String },
    /// 0.8.0: now a skin of this species (its record name).
    Grouped { species: String },
    /// 0.8.0: the recipe predates the registry and has no build to
    /// compare yet.
    NotBuilt,
}

impl Why {
    /// A change 0.8.0 made, rather than a skin without a place.
    pub(crate) fn is_review(&self) -> bool {
        matches!(
            self,
            Why::Identity { .. } | Why::AutoSkin { .. } | Why::Grouped { .. } | Why::NotBuilt
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Issue {
    /// The skin's ID (empty for [`Why::NotBuilt`]).
    pub id: String,
    pub source: String,
    pub label: String,
    pub model_only: bool,
    pub why: Why,
}

impl Issue {
    /// A model no entry uses, in a source of several species: optional
    /// content. Leaving it is source-faithful, so it is not a defect and
    /// does not ask for a decision.
    pub(crate) fn optional(&self) -> bool {
        self.model_only && matches!(self.why, Why::Unplaced { .. })
    }

    /// Needs the user's decision (everything but optional models).
    pub(crate) fn needs_decision(&self) -> bool {
        !self.optional()
    }
}

/// A skin ID's physical model: its source and model key without case,
/// repeated `/` or the `|qualifier` of a character that shares it. Two
/// candidates with the same one are the same file.
fn physical(id: &str) -> (String, String) {
    let (src, rest) = id.split_once(':').unwrap_or(("", id));
    let key = rest.split_once('|').map_or(rest, |(m, _)| m);
    let mut out = String::new();
    for c in key.to_lowercase().replace('\\', "/").chars() {
        if c == '/' && out.ends_with('/') {
            continue;
        }
        out.push(c);
    }
    (src.to_string(), out)
}

/// One row per physical model: a model-only candidate whose file a probable
/// skin of the same source already names is that skin's model, not a second
/// issue; repeated model-only rows of one file keep the first. Answers are
/// untouched (placing the probable skin uses the model).
fn dedupe_models(out: &mut Vec<Issue>) {
    let named: Vec<(String, String)> = out
        .iter()
        .filter(|i| !i.model_only && matches!(i.why, Why::Unplaced { .. }))
        .map(|i| physical(&i.id))
        .collect();
    let mut seen: Vec<(String, String)> = Vec::new();
    out.retain(|i| {
        if !i.optional() {
            return true;
        }
        let k = physical(&i.id);
        if named.contains(&k) || seen.contains(&k) {
            return false;
        }
        seen.push(k);
        true
    });
}

/// How many models this recipe leaves out on purpose (`entry = "unused"`),
/// for a note beside the list: an explicit decision, not an issue.
pub(crate) fn left_out(s: &SpeciesSettings, catalog: Option<&Catalog>) -> usize {
    catalog.map_or(0, |c| {
        c.species
            .iter()
            .flat_map(|src| &src.candidates)
            .filter(|c| s.skin_of(&c.id).and_then(|a| a.entry.clone()) == Some(Entry::Unused))
            .count()
    })
}

/// A name without case, spacing or a sex suffix (`Troodon (F)`,
/// `Troodon F`): what grouping compares.
pub(crate) fn base_name(name: &str) -> (String, bool) {
    let n = name.trim().to_lowercase();
    for suffix in ["(f)", "(m)", " f", " m", "_f", "_m"] {
        if let Some(b) = n.strip_suffix(suffix) {
            let b = b.trim_end();
            if !b.is_empty() {
                return (b.to_string(), true);
            }
        }
    }
    (n, false)
}

/// A model-only skin's model as people read it.
fn model_label(file: &str) -> String {
    file.rsplit('/').next().unwrap_or(file).to_string()
}

/// The skins with issues, in this order: unplaced and pending skins, lost
/// IDs, then the 0.8.0 review.
pub(crate) fn issues(
    s: &SpeciesSettings,
    catalog: Option<&Catalog>,
    review: Option<&Review>,
) -> Vec<Issue> {
    let mut out = Vec::new();
    let auto = |id: &str| {
        review.is_some_and(|r| {
            r.sources
                .iter()
                .flat_map(|s| &s.species)
                .any(|sp| sp.auto.iter().any(|a| a == id))
        })
    };
    for src in catalog.map_or(&[][..], |c| &c.species[..]) {
        for c in &src.candidates {
            let model_only = c.kind == Kind::ModelOnly;
            // Made secret where the registry puts it: answered.
            if super::needs::kept_secret(s, &c.id) {
                continue;
            }
            let why = match s.skin_of(&c.id).and_then(|a| a.entry.clone()) {
                Some(Entry::Pending) => Why::Pending,
                Some(Entry::Own)
                    if model_only && s.skin_of(&c.id).is_some_and(|a| a.like.is_none()) =>
                {
                    // The earlier "Not a skin" for a model: nothing to
                    // generate, nothing to ask.
                    if s.reject.contains(&c.id) {
                        continue;
                    }
                    Why::NoTemplate
                }
                Some(_) => continue,
                None if model_only && (src.species.len() == 1 || auto(&c.id)) => continue,
                None => Why::Unplaced {
                    suggested: c.suggested.as_ref().map(|x| x.0.clone()),
                },
            };
            out.push(Issue {
                id: c.id.clone(),
                source: src.source.clone(),
                label: c.label.clone(),
                model_only,
                why,
            });
        }
    }
    dedupe_models(&mut out);
    // Skins taken out of a species in the last build's view (not
    // candidates: those are listed above).
    for c in s.skins() {
        if c.entry != Some(Entry::Pending) || out.iter().any(|i| i.id == c.id) {
            continue;
        }
        let label = review
            .and_then(|r| {
                r.sources.iter().flat_map(|s| &s.species).find_map(|sp| {
                    sp.variants
                        .iter()
                        .find(|v| v.id == c.id)
                        .map(|v| v.name.clone())
                        .or_else(|| {
                            sp.models
                                .iter()
                                .find(|m| m.0 == c.id)
                                .map(|m| model_label(&m.1))
                        })
                })
            })
            .unwrap_or_else(|| c.id.clone());
        out.push(Issue {
            source: c.id.split(':').next().unwrap_or_default().to_string(),
            model_only: review.is_some_and(|r| {
                r.sources
                    .iter()
                    .flat_map(|s| &s.species)
                    .any(|sp| sp.models.iter().any(|m| m.0 == c.id))
            }),
            id: c.id,
            label,
            why: Why::Pending,
        });
    }
    let Some(review) = review else {
        if s.needs_review() {
            out.push(Issue {
                id: String::new(),
                source: String::new(),
                label: "Play or build this instance once to review what 0.8.0 changes in it".into(),
                model_only: false,
                why: Why::NotBuilt,
            });
        }
        return out;
    };
    for src in &review.sources {
        for l in &src.lost {
            if !s.answered_lost(&l.old.id.0) {
                out.push(Issue {
                    id: l.old.id.0.clone(),
                    source: src.id.clone(),
                    label: l.old.name.clone(),
                    model_only: false,
                    why: Why::Lost,
                });
            }
        }
    }
    if !s.needs_review() {
        return out;
    }
    let answered = |id: &str| s.skin_of(id).is_some_and(|c| c.entry.is_some());
    for src in &review.sources {
        for sp in &src.species {
            for v in &sp.variants {
                if let Some(before) = v.before {
                    if s.identity_of(&v.id).is_none() && !answered(&v.id) {
                        out.push(Issue {
                            id: v.id.clone(),
                            source: src.id.clone(),
                            label: v.name.clone(),
                            model_only: false,
                            why: Why::Identity {
                                before,
                                now: v.identity,
                            },
                        });
                    }
                }
                let grouped = sp.variants.len() >= 2
                    && !v.confirmed
                    && v.id != sp.default
                    && base_name(&v.name).0 != base_name(&sp.own_name).0;
                if grouped && !answered(&v.id) && !out.iter().any(|i| i.id == v.id) {
                    out.push(Issue {
                        id: v.id.clone(),
                        source: src.id.clone(),
                        label: v.name.clone(),
                        model_only: false,
                        why: Why::Grouped {
                            species: sp.id.clone(),
                        },
                    });
                }
            }
            for id in &sp.auto {
                if !answered(id) {
                    let file = sp.models.iter().find(|m| m.0 == *id).map(|m| m.1.as_str());
                    out.push(Issue {
                        id: id.clone(),
                        source: src.id.clone(),
                        label: file.map_or_else(|| id.clone(), model_label),
                        model_only: true,
                        why: Why::AutoSkin {
                            species: sp.id.clone(),
                        },
                    });
                }
            }
        }
    }
    out
}

pub(crate) mod groups;

#[cfg(test)]
mod tests;
