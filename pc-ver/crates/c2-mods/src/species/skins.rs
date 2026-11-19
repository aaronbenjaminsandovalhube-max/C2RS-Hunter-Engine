//! Entries for model-only skins (docs/SPECIES-VARIANTS.md D44): a model file
//! a source ships without an entry (Saurophaganax's Variant A/B/C,
//! Indoraptor's `indo_alt.car`) gets a copy of its species' default entry
//! with that model, so the skin spawns.
//!
//! **Which.** A model-only skin the user confirmed into a species, and,
//! unless the user said "Not a skin", every model-only skin of a source with
//! one huntable species (an add-on's alternate skins: the species is not in
//! doubt). Other sources' unused models stay candidates.
//!
//! **Spawning.** The copy keeps the default entry's name, stats, slot and
//! spawn rules, but never spawns by them: at hunt load the default and its
//! copies form a registry skin group, and each spawn of the default draws
//! its skin from the herd's skin stream (`c2_core::dino::variants`), equal
//! shares by default. The species' count and placement do not change.

use c2_formats::res_txt::{Block, ResTxt};

use super::confirm::model_only_id;
use super::packed::Packed;
use super::settings::SpeciesSettings;
use super::{model_key, Candidate, Registry, SpeciesId, VariantId};

/// A model-only skin given an entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Generated {
    /// `<source>:<model key>`.
    pub id: VariantId,
    pub species: SpeciesId,
    /// The model, under `HUNTDAT/`.
    pub file: String,
    /// The new character's index in the built game.
    pub index: usize,
    /// Given by default (a single-species source), not by a confirmation.
    pub auto: bool,
}

/// The model-only skins to give entries: `(source, skin ID, model key,
/// species, auto)`.
pub fn chosen(
    registries: &[&Registry],
    settings: &SpeciesSettings,
) -> Vec<(String, VariantId, String, SpeciesId, bool)> {
    let mut out = Vec::new();
    for reg in registries {
        for c in &reg.candidates {
            let Candidate::ModelOnly { file } = c else {
                continue;
            };
            let id = model_only_id(&reg.source, file);
            if settings.rejected(&id) {
                continue;
            }
            let (species, auto) = match settings.confirmed(&id) {
                Some(sp) => (SpeciesId(sp.to_string()), false),
                // Ambient and aquatic species don't count: an add-on's
                // own wildlife leaves its one dinosaur alone.
                None => {
                    let mut hunt = reg
                        .species
                        .iter()
                        .filter(|s| !matches!(s.kind, super::Kind::Wild(_)));
                    match (hunt.next(), hunt.next()) {
                        (Some(only), None) => (only.id.clone(), true),
                        _ => continue,
                    }
                }
            };
            if !reg.species.iter().any(|s| s.id == species) {
                continue;
            }
            out.push((
                reg.source.clone(),
                VariantId(id),
                model_key(file),
                species,
                auto,
            ));
        }
    }
    out
}

/// Appends to `res` (the built game) a copy of each chosen skin's species'
/// default entry with the skin's model; `packed` maps the default
/// variants onto `res`, and `exists` says whether a `HUNTDAT/` file is in
/// the game. Returns the skins given entries and a note for each left out.
pub fn generate(
    packed: &Packed,
    chosen: &[(String, VariantId, String, SpeciesId, bool)],
    res: &mut ResTxt,
    exists: impl Fn(&str) -> bool,
) -> (Vec<Generated>, Vec<String>) {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let Some(chars) = res
        .sections
        .iter_mut()
        .find(|s| s.name.eq_ignore_ascii_case("characters"))
    else {
        return (out, notes);
    };
    for (source, id, key, species, auto) in chosen {
        let Some(ps) = packed.sources.iter().find(|s| s.id == *source) else {
            continue;
        };
        let Some(sp) = ps.species.iter().find(|s| s.id == *species) else {
            notes.push(format!(
                "skin {id}: its species {species} is not in the game"
            ));
            continue;
        };
        let Some(default) = sp
            .morphs
            .iter()
            .flat_map(|m| &m.variants)
            .find(|v| v.id == sp.default)
        else {
            notes.push(format!(
                "skin {id}: {species} has no default variant in the game"
            ));
            continue;
        };
        let file = match &ps.prefix {
            Some(p) => format!("{p}/{key}"),
            None => key.clone(),
        };
        if !exists(&file) {
            notes.push(format!("skin {id}: model {file} is not in the game"));
            continue;
        }
        let Some(mut b) = chars.blocks.get(default.index).cloned() else {
            continue;
        };
        set_model(&mut b, &file);
        out.push(Generated {
            id: id.clone(),
            species: species.clone(),
            file,
            index: chars.blocks.len(),
            auto: *auto,
        });
        chars.blocks.push(b);
    }
    (out, notes)
}

/// `b`'s model is `file`; per-area models of the default are dropped, so
/// the skin is the skin everywhere.
fn set_model(b: &mut Block, file: &str) {
    fn drop_files(b: &mut Block) {
        for s in &mut b.subs {
            s.block
                .entries
                .retain(|e| !e.key.eq_ignore_ascii_case("file"));
            drop_files(&mut s.block);
        }
    }
    drop_files(b);
    let value = format!("'{file}'");
    match b
        .entries
        .iter_mut()
        .find(|e| e.key.eq_ignore_ascii_case("file"))
    {
        Some(e) => e.value = value,
        None => b.entries.push(c2_formats::res_txt::Entry {
            key: "file".into(),
            value,
        }),
    }
}

/// Records `generated` in `packed`: each as a model-only skin of its
/// species (added if a confirmation did not already list it) with its
/// character index.
pub fn record(packed: &mut Packed, generated: &[Generated]) {
    for g in generated {
        let Some(sp) = packed
            .sources
            .iter_mut()
            .flat_map(|s| &mut s.species)
            .find(|s| s.id == g.species)
        else {
            continue;
        };
        match sp.models.iter_mut().find(|m| m.id == g.id) {
            Some(m) => {
                m.index = Some(g.index);
                m.auto = g.auto;
            }
            None => sp.models.push(super::packed::PackedModel {
                id: g.id.clone(),
                file: g.file.clone(),
                index: Some(g.index),
                auto: g.auto,
            }),
        }
    }
}

#[cfg(test)]
mod tests;
