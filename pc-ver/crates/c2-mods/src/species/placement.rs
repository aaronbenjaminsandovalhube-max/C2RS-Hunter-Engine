//! The user's skin placements and merges (docs/SPECIES-VARIANTS.md D53),
//! applied to the packed registry: `[[settings.species.skin]]` and
//! `[[settings.species.merge]]`.
//!
//! - **Merge:** species of one source become one species under the
//!   merge's ID and name. Each member's morphs are kept; single-sex
//!   variants pair into one morph by their model stem (`troo_jadef` and
//!   `troo_jadem` under `troo_jade`). Spawning and menu identity stay each
//!   member's own, so roamers stay roamers.
//! - **In a species** (any source, or a merge): a variant moves into it
//!   as a morph of its own, marked `confirmed`; a model-only skin is listed
//!   among its models (the build gives it an entry, [`super::skins`]).
//!   The variant keeps its stats, score and spawn rules; the build makes it
//!   picked with the species ([`identity_follows`]).
//! - **Own** or **pending:** a variant that shares its species with others
//!   becomes a species of its own (`<source>:own:<model key>`). Its menu
//!   identity is kept unless the recipe changes it.
//! - **Unused:** a variant moves into a species of its own marked
//!   `unused` (`<source>:unused:<model key>`): the build makes it never
//!   picked, the hunt load never spawns it, and the record and the Field
//!   Guide leave it out. Its block stays in `_RES.TXT`, so character
//!   indices and other mods' tables are unchanged.
//!
//! Nothing here touches a source's files: a placement is only how the
//! built game treats the skin.

use std::collections::BTreeMap;

use c2_formats::res_txt::{Block, ResTxt};

use super::confirm::model_only_id;
use super::packed::{Packed, PackedModel, PackedMorph, PackedSpecies, PackedVariant};
use super::settings::{Entry, MergeChoice, SpeciesSettings};
use super::{Candidate, KeyFrom, MorphId, Registry, Sex, SpeciesId, VariantId};

/// Where a variant is: `(source, species, morph, variant)` positions.
type At = (usize, usize, usize, usize);

fn locate(p: &Packed, id: &str) -> Option<At> {
    p.sources.iter().enumerate().find_map(|(si, s)| {
        s.species.iter().enumerate().find_map(|(pi, sp)| {
            sp.morphs.iter().enumerate().find_map(|(mi, m)| {
                m.variants
                    .iter()
                    .position(|v| v.id.0 == id)
                    .map(|vi| (si, pi, mi, vi))
            })
        })
    })
}

fn species_at(p: &Packed, id: &str) -> Option<(usize, usize)> {
    p.sources.iter().enumerate().find_map(|(si, s)| {
        s.species
            .iter()
            .position(|sp| sp.id.0 == id)
            .map(|pi| (si, pi))
    })
}

/// A model-only skin's source and model file, from the registries'
/// candidates.
fn model_only<'a>(registries: &[&'a Registry], id: &str) -> Option<(&'a str, &'a str)> {
    registries.iter().find_map(|r| {
        r.candidates.iter().find_map(|c| match c {
            Candidate::ModelOnly { file } if model_only_id(&r.source, file) == id => {
                Some((r.source.as_str(), file.as_str()))
            }
            _ => None,
        })
    })
}

/// A variant's model stem: `models/sec_hunt/troo_jadef.car` -> `troo_jadef`.
fn stem(v: &VariantId) -> String {
    let key = v.model_key();
    let name = key.rsplit('/').next().unwrap_or(key);
    name.trim_end_matches(".car").to_string()
}

/// Takes the variant at `at` out of its species. An emptied morph or
/// species is removed; a species that loses its default takes its first
/// remaining variant as the default.
fn take(p: &mut Packed, at: At) -> PackedVariant {
    let (si, pi, mi, vi) = at;
    let sp = &mut p.sources[si].species[pi];
    let v = sp.morphs[mi].variants.remove(vi);
    sp.morphs.retain(|m| !m.variants.is_empty());
    if sp.morphs.is_empty() {
        p.sources[si].species.remove(pi);
    } else if sp.default == v.id {
        if let Some(first) = sp.morphs.iter().flat_map(|m| &m.variants).next() {
            sp.default = first.id.clone();
        }
    }
    v
}

fn count(sp: &PackedSpecies) -> usize {
    sp.morphs.iter().map(|m| m.variants.len()).sum()
}

/// A species of its own for `v` in source `si`.
fn alone(p: &mut Packed, si: usize, v: PackedVariant, kind: &str, unused: bool) {
    let key = stem(&v.id);
    let id = SpeciesId(format!("{}:{kind}:{}", v.id.source(), v.id.model_key()));
    let sp = PackedSpecies {
        slot: None,
        category: None,
        name: v.name.clone(),
        default: v.id.clone(),
        morphs: vec![PackedMorph {
            id: MorphId::new(&id, &key),
            key,
            key_from: KeyFrom::VariantId,
            label: None,
            variants: vec![v],
        }],
        animal: None,
        menu_slot: None,
        models: Vec::new(),
        rarity: None,
        wild: None,
        named: None,
        unused,
        guide: None,
        id,
    };
    p.sources[si].species.push(sp);
}

/// Applies `settings`' merges, then its placements, then its secret marks
/// to `packed` (built from `registries`). Returns a note for each answer it
/// could not apply.
pub fn apply(
    packed: &mut Packed,
    registries: &[&Registry],
    settings: &SpeciesSettings,
) -> Vec<String> {
    let mut notes = Vec::new();
    for m in &settings.merge {
        if let Err(e) = merge(packed, m) {
            notes.push(format!("merge '{}': {e}", m.id));
        }
    }
    for c in &settings.skins() {
        let Some(entry) = &c.entry else { continue };
        let at = locate(packed, &c.id);
        match entry {
            Entry::Species(t) => {
                let Some((ti, tp)) = species_at(packed, t) else {
                    notes.push(format!("skin '{}': '{t}' is not in the game", c.id));
                    continue;
                };
                if let Some(at) = at {
                    if (at.0, at.1) == (ti, tp) {
                        continue;
                    }
                    let mut v = take(packed, at);
                    v.confirmed = true;
                    let Some((ti, tp)) = species_at(packed, t) else {
                        continue;
                    };
                    let target = &mut packed.sources[ti].species[tp];
                    let mut key = stem(&v.id);
                    if target.morphs.iter().any(|m| m.key == key) {
                        key = v.id.0.clone();
                    }
                    target.morphs.push(PackedMorph {
                        id: MorphId::new(&target.id, &key),
                        key,
                        key_from: KeyFrom::VariantId,
                        label: None,
                        variants: vec![v],
                    });
                } else if let Some((source, file)) = model_only(registries, &c.id) {
                    let prefix = packed
                        .sources
                        .iter()
                        .find(|s| s.id == source)
                        .and_then(|s| s.prefix.clone());
                    let key = super::model_key(file);
                    let file = match prefix {
                        Some(p) => format!("{p}/{key}"),
                        None => key,
                    };
                    let target = &mut packed.sources[ti].species[tp];
                    if !target.models.iter().any(|m| m.id.0 == c.id) {
                        target.models.push(PackedModel {
                            id: VariantId(c.id.clone()),
                            file,
                            index: None,
                            auto: false,
                            secret: false,
                        });
                    }
                } else {
                    notes.push(format!("skin '{}': not in the game", c.id));
                }
            }
            Entry::Own | Entry::Pending => {
                if let Some(at) = at {
                    if count(&packed.sources[at.0].species[at.1]) > 1 {
                        let v = take(packed, at);
                        alone(packed, at.0, v, "own", false);
                    }
                }
            }
            Entry::Unused => {
                if let Some(at) = at {
                    let v = take(packed, at);
                    alone(packed, at.0, v, "unused", true);
                }
            }
        }
    }
    mark_secrets(packed, settings);
    notes
}

/// Marks the skins `settings` keeps secret, variants and model-only skins
/// alike. Run again once generated entries are recorded.
pub fn mark_secrets(packed: &mut Packed, settings: &SpeciesSettings) {
    for sp in packed.sources.iter_mut().flat_map(|s| &mut s.species) {
        for v in sp.morphs.iter_mut().flat_map(|m| &mut m.variants) {
            v.secret = settings.secret(&v.id.0);
        }
        for m in &mut sp.models {
            m.secret = settings.secret(&m.id.0);
        }
    }
}

/// `m`'s species joined into one, in the place of its first member.
fn merge(p: &mut Packed, m: &MergeChoice) -> Result<(), String> {
    let source = m.id.split(':').next().unwrap_or_default();
    if !m.id.starts_with(&format!("{source}:merge:")) || source.is_empty() {
        return Err("the ID must be <source>:merge:<name>".into());
    }
    if let Some(other) = m
        .species
        .iter()
        .find(|s| s.split(':').next() != Some(source))
    {
        return Err(format!("'{other}' is not a species of '{source}'"));
    }
    let Some(si) = p.sources.iter().position(|s| s.id == source) else {
        return Err(format!("'{source}' is not in the game"));
    };
    let ps = &mut p.sources[si];
    let first = ps
        .species
        .iter()
        .position(|sp| m.species.contains(&sp.id.0));
    let members: Vec<PackedSpecies> = m
        .species
        .iter()
        .filter_map(|id| {
            let i = ps.species.iter().position(|sp| sp.id.0 == *id)?;
            Some(ps.species.remove(i))
        })
        .collect();
    let (Some(first), true) = (first, members.len() >= 2) else {
        // Put back what was taken: nothing changes.
        ps.species.extend(members);
        return Err("fewer than two of its species are in the game".into());
    };
    let id = SpeciesId(m.id.clone());
    let mut morphs: Vec<PackedMorph> = Vec::new();
    // Single-sex variants waiting for their pair, by morph key.
    let mut open: BTreeMap<String, usize> = BTreeMap::new();
    let unique = |morphs: &[PackedMorph], key: String| {
        let mut k = key.clone();
        let mut n = 2;
        while morphs.iter().any(|x| x.key == k) {
            k = format!("{key}-{n}");
            n += 1;
        }
        k
    };
    for sp in &members {
        for morph in &sp.morphs {
            if let [v] = morph.variants.as_slice() {
                if let Some((key, sex)) = sexed(v) {
                    let pair = open
                        .get(&key)
                        .copied()
                        .filter(|&i| morphs[i].variants.iter().all(|o| sex_of(o) != Some(sex)));
                    match pair {
                        Some(i) => {
                            morphs[i].variants.push(v.clone());
                            morphs[i].key_from = KeyFrom::FilePattern;
                            open.remove(&key);
                        }
                        None => {
                            let k = unique(&morphs, key.clone());
                            open.insert(key, morphs.len());
                            morphs.push(PackedMorph {
                                id: MorphId::new(&id, &k),
                                key: k,
                                ..morph.clone()
                            });
                        }
                    }
                    continue;
                }
            }
            let k = unique(&morphs, morph.key.clone());
            morphs.push(PackedMorph {
                id: MorphId::new(&id, &k),
                key: k,
                ..morph.clone()
            });
        }
    }
    let head = &members[0];
    let merged = PackedSpecies {
        slot: members.iter().find_map(|s| s.slot),
        category: None,
        name: m.name.clone(),
        default: head.default.clone(),
        morphs,
        animal: None,
        menu_slot: None,
        models: members.iter().flat_map(|s| s.models.clone()).collect(),
        rarity: None,
        wild: head.wild,
        named: Some(m.name.clone()),
        unused: false,
        guide: None,
        id,
    };
    let at = first.min(ps.species.len());
    ps.species.insert(at, merged);
    Ok(())
}

fn sex_of(v: &PackedVariant) -> Option<Sex> {
    v.sex
        .or_else(|| super::morph::split_sex(&crate::variants::canonical(&v.name)).1)
}

/// A single-sex variant's pairing key: its model stem without the sex
/// letter (`troo_jadef` -> `troo_jade`, `troodon_f` -> `troodon`).
fn sexed(v: &PackedVariant) -> Option<(String, Sex)> {
    let sex = sex_of(v)?;
    let s = stem(&v.id);
    let letter = match sex {
        Sex::Female => 'f',
        Sex::Male => 'm',
    };
    let base = s
        .strip_suffix(letter)
        .unwrap_or(&s)
        .trim_end_matches(['_', '-']);
    Some((
        if base.is_empty() {
            s.clone()
        } else {
            base.into()
        },
        sex,
    ))
}

/// The menu identities placements imply, for the build to apply before the
/// recipe's own corrections (which win): each variant placed in another
/// species, with the species whose identity it takes (a merge's members).
/// Model-only skins and variants already there are not listed.
///
/// Only `[[skin]]` placements: an earlier `[[confirm]]` keeps its original
/// meaning (names in the record and the Field Guide, never menu identity)
/// until the user converts it (D54).
pub fn identity_follows(
    packed: &Packed,
    settings: &SpeciesSettings,
) -> Vec<(VariantId, Vec<SpeciesId>)> {
    let mut out = Vec::new();
    for c in &settings.skin {
        let Some(Entry::Species(t)) = &c.entry else {
            continue;
        };
        let Some(at) = locate(packed, &c.id) else {
            continue;
        };
        let targets: Vec<SpeciesId> = match settings.merge_of(t) {
            Some(m) => m.species.iter().cloned().map(SpeciesId).collect(),
            None => vec![SpeciesId(t.clone())],
        };
        let here = &packed.sources[at.0].species[at.1].id;
        if targets.contains(here) {
            continue;
        }
        out.push((VariantId(c.id.clone()), targets));
    }
    out
}

/// The variants the recipe leaves out of the game.
pub fn unused(packed: &Packed, settings: &SpeciesSettings) -> Vec<VariantId> {
    settings
        .skins()
        .into_iter()
        .filter(|c| c.entry == Some(Entry::Unused))
        .filter(|c| locate(packed, &c.id).is_some())
        .map(|c| VariantId(c.id.clone()))
        .collect()
}

/// The hunt-menu names to hide because the recipe leaves out every variant
/// of their menu species; `menu` is the combined hunt menu in slot order.
pub fn hidden_names(
    packed: &Packed,
    settings: &SpeciesSettings,
    combined: &ResTxt,
    menu: &[String],
) -> Vec<String> {
    let blocks: &[Block] = combined.section("characters").map_or(&[], |s| &s.blocks);
    let mut out = Vec::new();
    for sp in packed.sources.iter().flat_map(|s| &s.species) {
        if sp.slot.is_none() {
            continue;
        }
        let vs: Vec<&PackedVariant> = sp.morphs.iter().flat_map(|m| &m.variants).collect();
        if vs.is_empty()
            || !vs
                .iter()
                .all(|v| settings.entry_of(&v.id.0) == Some(Entry::Unused))
        {
            continue;
        }
        for v in vs {
            let Some(b) = blocks.get(v.index) else {
                continue;
            };
            if let c2_formats::mee::MenuIdentity::Slot(k) = super::identity::today_of(b) {
                if let Some(name) = menu.get(k) {
                    if !out.contains(name) {
                        out.push(name.clone());
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
