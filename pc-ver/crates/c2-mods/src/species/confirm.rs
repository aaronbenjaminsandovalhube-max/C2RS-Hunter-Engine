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
//!   `rauisuchus2`).
//! - **Model only:** a model file of the source that no entry uses
//!   (Saurophaganax Variant A/B/C).
//!
//! The answers are skin placements (`[[settings.species.skin]]`, D53),
//! applied by [`super::placement`]: in a species (any source, by the
//! user's explicit choice; never automatically, D24), on its own, or left
//! out. They act on the packed form and on menu identity only; a source's
//! files, stats, scores and spawn rules never change.

use super::packed::Packed;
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

/// Applies `settings`' answers to `packed` (built from `registries`): its
/// merges and skin placements ([`super::placement::apply`]), then its
/// rebinds. Returns a note for each answer it could not apply.
pub fn apply(
    packed: &mut Packed,
    registries: &[&Registry],
    settings: &SpeciesSettings,
) -> Vec<String> {
    let mut notes = super::placement::apply(packed, registries, settings);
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
