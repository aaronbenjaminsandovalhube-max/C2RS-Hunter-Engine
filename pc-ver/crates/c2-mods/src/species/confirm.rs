//! The user's answers to the registry's candidates (docs/SPECIES-VARIANTS.md
//! §3.4, D36): what the launcher asks, and how a confirmation changes the
//! packed registry.
//!
//! A source can't declare every skin (§3.4 lists what counts as evidence),
//! so the registry offers candidates and the user confirms or rejects
//! them, per instance (`[settings.species]`):
//!
//! - **Probable:** a character with the name and AI of a species of its
//!   source but none of S1-S3 (Genesis's secondary roster, Anachronous's
//!   `rauisuchus2`). Confirmed, it becomes a skin of that species: it
//!   spawns as before and is found like any other skin.
//! - **Model only:** a model file of the source that no entry uses
//!   (Saurophaganax Variant A/B/C). Confirmed, it is listed as a skin of the
//!   species; the source never spawns it, so it stays undiscovered.
//!
//! Confirmations are applied to the packed form only ([`apply`]), never to
//! the registry the build's menu identity is resolved from: spawning, menu
//! slots, stats and scores do not change. Confirming across sources is
//! refused (D24).

use super::packed::{Packed, PackedModel, PackedMorph};
use super::settings::SpeciesSettings;
use super::{model_key, Candidate, Registry, SpeciesId, VariantId};

/// What a candidate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Probable,
    ModelOnly,
}

/// One candidate as the launcher lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateView {
    /// What `[settings.species]` stores: the variant's ID, or
    /// `<source>:<model key>` for a model-only skin.
    pub id: String,
    pub kind: Kind,
    /// The character's name, or the model file.
    pub label: String,
    /// The species the registry suggests (a probable's same-name species).
    pub suggested: Option<SpeciesId>,
}

/// A source's candidates, in the registry's order.
pub fn candidates(reg: &Registry) -> Vec<CandidateView> {
    reg.candidates
        .iter()
        .map(|c| match c {
            Candidate::Probable {
                species, variant, ..
            } => CandidateView {
                id: variant.0.clone(),
                kind: Kind::Probable,
                label: reg
                    .characters
                    .iter()
                    .find(|ch| ch.id == *variant)
                    .map_or_else(|| variant.0.clone(), |ch| ch.name.clone()),
                suggested: Some(species.clone()),
            },
            Candidate::ModelOnly { file } => CandidateView {
                id: model_only_id(&reg.source, file),
                kind: Kind::ModelOnly,
                label: model_key(file),
                suggested: None,
            },
        })
        .collect()
}

/// A model-only skin's ID: `<source>:<model key>`.
pub fn model_only_id(source: &str, file: &str) -> String {
    format!("{source}:{}", model_key(file))
}

/// Applies `settings`' confirmations to `packed` (built from `registries`):
/// a probable variant moves into the confirmed species as a morph of its
/// own, marked `confirmed`; a model-only skin is added to the species'
/// `models`, its file under the source's combined prefix. Returns a note
/// for each confirmation it could not apply (an unknown candidate or
/// species, another source's species). Rejections change nothing.
pub fn apply(
    packed: &mut Packed,
    registries: &[&Registry],
    settings: &SpeciesSettings,
) -> Vec<String> {
    let mut notes = Vec::new();
    for c in &settings.confirm {
        let source = VariantId(c.candidate.clone()).source().to_string();
        let Some(reg) = registries.iter().find(|r| r.source == source) else {
            notes.push(format!("confirmed '{}': no source '{source}'", c.candidate));
            continue;
        };
        let Some(view) = candidates(reg).into_iter().find(|v| v.id == c.candidate) else {
            notes.push(format!(
                "confirmed '{}': not a candidate of '{source}'",
                c.candidate
            ));
            continue;
        };
        let Some(ps) = packed.sources.iter_mut().find(|s| s.id == source) else {
            notes.push(format!(
                "confirmed '{}': '{source}' is not in the game",
                c.candidate
            ));
            continue;
        };
        let Some(target) = ps.species.iter().position(|s| s.id.0 == c.species) else {
            notes.push(format!(
                "confirmed '{}': '{}' is not a species of '{source}' in the game",
                c.candidate, c.species
            ));
            continue;
        };
        match view.kind {
            Kind::Probable => {
                let found = ps.species.iter().enumerate().find_map(|(si, sp)| {
                    sp.morphs.iter().enumerate().find_map(|(mi, m)| {
                        m.variants
                            .iter()
                            .position(|v| v.id.0 == c.candidate)
                            .map(|vi| (si, mi, vi))
                    })
                });
                let Some((si, mi, vi)) = found else {
                    notes.push(format!("confirmed '{}': not in the game", c.candidate));
                    continue;
                };
                if si == target {
                    continue;
                }
                let mut v = ps.species[si].morphs[mi].variants.remove(vi);
                v.confirmed = true;
                let key =
                    v.id.model_key()
                        .rsplit('/')
                        .next()
                        .unwrap_or_default()
                        .trim_end_matches(".car")
                        .to_string();
                let t = &mut ps.species[target];
                t.morphs.push(PackedMorph {
                    id: super::MorphId::new(&t.id, &key),
                    key,
                    key_from: super::KeyFrom::VariantId,
                    label: None,
                    variants: vec![v],
                });
                // The source species it left, when nothing else is in it.
                let left = &mut ps.species[si];
                left.morphs.retain(|m| !m.variants.is_empty());
                if left.morphs.is_empty() {
                    ps.species.remove(si);
                }
            }
            Kind::ModelOnly => {
                let key = view.label.clone();
                let file = match &ps.prefix {
                    Some(p) => format!("{p}/{key}"),
                    None => key,
                };
                let t = &mut ps.species[target];
                if !t.models.iter().any(|m| m.id.0 == c.candidate) {
                    t.models.push(PackedModel {
                        id: VariantId(c.candidate.clone()),
                        file,
                        index: None,
                        auto: false,
                    });
                }
            }
        }
    }
    notes.extend(apply_rebinds(packed, settings));
    notes
}

/// Adds each confirmed rebind's old ID to its new variant's aliases (D21).
/// A rebind is refused, with a note, across sources, when the new ID is not
/// in the game, or when the old one still is (nothing was lost).
fn apply_rebinds(packed: &mut Packed, settings: &SpeciesSettings) -> Vec<String> {
    let mut notes = Vec::new();
    let present = |p: &Packed, id: &str| {
        p.sources
            .iter()
            .flat_map(|s| &s.species)
            .flat_map(|sp| &sp.morphs)
            .flat_map(|m| &m.variants)
            .any(|v| v.id.0 == id)
    };
    for r in &settings.rebind {
        let (old, new) = (VariantId(r.old.clone()), VariantId(r.new.clone()));
        if old.source() != new.source() {
            notes.push(format!(
                "rebind '{}' -> '{}': another source's variant",
                r.old, r.new
            ));
            continue;
        }
        if present(packed, &r.old) {
            notes.push(format!(
                "rebind '{}': still in the game, not applied",
                r.old
            ));
            continue;
        }
        let target = packed
            .sources
            .iter_mut()
            .flat_map(|s| &mut s.species)
            .flat_map(|sp| &mut sp.morphs)
            .flat_map(|m| &mut m.variants)
            .find(|v| v.id == new);
        match target {
            Some(v) if !v.aliases.contains(&old) => v.aliases.push(old),
            Some(_) => {}
            None => notes.push(format!(
                "rebind '{}': '{}' is not in the game",
                r.old, r.new
            )),
        }
    }
    notes
}

#[cfg(test)]
mod tests;
