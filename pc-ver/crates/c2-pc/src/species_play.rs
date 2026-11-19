//! What play reads from an active build's species registry
//! (docs/SPECIES-VARIANTS.md P5, D13, D30, D36): the record's names and
//! trophy identity for each character, the Field Guide's skin sets and
//! each species' default model. A shadow build's `SPECIES.TOML` is never read here, nor is any
//! file when the registry is off: today's behaviour is unchanged.

use std::path::Path;

use c2_core::dhc::guide::{Skin, SkinSet};
use c2_mods::species::packed::{self, Packed, PackedMorph, PackedVariant};

/// The pack's `SPECIES.TOML`, when an active build wrote it.
pub fn active_registry(huntdat: &Path) -> Option<Packed> {
    let path = crate::area_view::find_file(huntdat, "SPECIES.TOML")?;
    let p = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| Packed::parse(&t).ok())?;
    p.active.then_some(p)
}

/// Whether a species has two or more skins (its variants and confirmed
/// model-only skins).
fn has_skins(sp: &packed::PackedSpecies) -> bool {
    sp.morphs.iter().map(|m| m.variants.len()).sum::<usize>() + sp.models.len() >= 2
}

/// Each mapped character's identity in the hunter's saves (D13, §3.9): its
/// kills, scans and deaths are kept under its species' name, with its
/// variant ID as the skin when the species has two or more skins, and its
/// trophies carry its variant's token (and its rebound IDs' tokens, so
/// their trophies find it). A legacy variant group's own names and tokens
/// win. Spawning never reads them.
///
/// `area`: the hunt's map number, for a species' custom rarity on that map.
pub fn play_identity(huntdat: &Path, species: &mut [c2_core::dino::Species], area: Option<u32>) {
    let Some(p) = active_registry(huntdat) else {
        return;
    };
    let mut n = 0;
    for sp in p.sources.iter().flat_map(|s| &s.species) {
        let Some(animal) = &sp.animal else { continue };
        let skins = has_skins(sp);
        for v in sp.morphs.iter().flat_map(|m| &m.variants) {
            let Some(s) = species.get_mut(v.index).filter(|s| s.variant.is_none()) else {
                continue;
            };
            s.record_as = Some(c2_core::dino::variants::RecordAs {
                animal: animal.clone(),
                skin: if skins { v.id.0.clone() } else { String::new() },
            });
            s.trophy_id = Some(c2_core::dino::variants::TrophyId {
                token: v.token,
                aliases: v
                    .aliases
                    .iter()
                    .map(c2_mods::species::trophy_token)
                    .collect(),
            });
            n += 1;
        }
    }
    tracing::info!("species registry: {n} characters named for the record and trophies");
    skin_groups(&p, species);
    custom_groups(&p, species, area);
    link_groups(&p, species);
}

/// Cross-mod links (P9): the owner's default owns one registry group of
/// every linked skin. The owner's own variants keep spawning by their rules;
/// the members' and every generated entry never do. Members take the owner's
/// menu slot, so they count as its target and answer its call.
fn link_groups(p: &Packed, species: &mut [c2_core::dino::Species]) {
    use c2_core::dino::variants::Variant;
    let find = |id: &c2_mods::species::SpeciesId| {
        p.sources
            .iter()
            .flat_map(|s| &s.species)
            .find(|s| s.id == *id)
    };
    for l in &p.links {
        let Some(owner) = find(&l.owner) else {
            continue;
        };
        let Some(default) = owner
            .morphs
            .iter()
            .flat_map(|m| &m.variants)
            .find(|v| v.id == owner.default)
        else {
            continue;
        };
        if species
            .get(default.index)
            .is_none_or(|s| s.variant.as_ref().is_some_and(|v| !v.registry))
        {
            continue;
        }
        let slot = species[default.index].tuning.menu_slot;
        let total: f64 = l.weights.iter().map(|w| w.weight).sum();
        let choices: Vec<(usize, f64)> = l
            .weights
            .iter()
            .filter(|w| w.index < species.len() && w.weight > 0.0 && total > 0.0)
            .map(|w| (w.index, w.weight / total))
            .collect();
        let members = std::iter::once((owner, true))
            .chain(l.members.iter().filter_map(find).map(|m| (m, false)));
        for (sp, is_owner) in members {
            let skins = sp
                .morphs
                .iter()
                .flat_map(|m| &m.variants)
                .map(|v| (v.index, v.token, v.id.0.clone(), is_owner))
                .chain(sp.models.iter().filter_map(|m| {
                    Some((
                        m.index?,
                        c2_mods::species::trophy_token(&m.id),
                        m.id.0.clone(),
                        false,
                    ))
                }));
            for (i, token, skin, own) in skins {
                let Some(s) = species.get_mut(i) else {
                    continue;
                };
                s.variant = Some(Variant {
                    owner: default.index,
                    token,
                    skin,
                    choices: if i == default.index {
                        choices.clone()
                    } else {
                        Vec::new()
                    },
                    registry: true,
                    own_spawns: own,
                });
                if !is_owner {
                    s.tuning.menu_slot = slot;
                }
            }
        }
        tracing::info!(
            "species registry: {} links {} species",
            l.id,
            l.members.len() + 1
        );
    }
}

/// Custom rarity (P7): every variant of the species (and its generated skin
/// entries) in one registry group owned by its default. Real variants keep
/// spawning by their own rules (`own_spawns`); generated entries never do.
/// Each spawn redraws its skin from the map's weights on the skin stream.
fn custom_groups(p: &Packed, species: &mut [c2_core::dino::Species], area: Option<u32>) {
    use c2_core::dino::variants::Variant;
    let mut groups = 0;
    for sp in p.sources.iter().flat_map(|s| &s.species) {
        let Some(rarity) = &sp.rarity else { continue };
        let variants: Vec<&PackedVariant> = sp.morphs.iter().flat_map(|m| &m.variants).collect();
        let Some(default) = variants.iter().find(|v| v.id == sp.default) else {
            continue;
        };
        if species
            .get(default.index)
            .is_none_or(|s| s.variant.as_ref().is_some_and(|v| !v.registry))
        {
            continue;
        }
        let total: f64 = rarity.on(area).iter().map(|w| w.weight).sum();
        let choices: Vec<(usize, f64)> = rarity
            .on(area)
            .iter()
            .filter(|w| w.index < species.len() && w.weight > 0.0 && total > 0.0)
            .map(|w| (w.index, w.weight / total))
            .collect();
        let members = variants
            .iter()
            .map(|v| (v.index, v.token, v.id.0.clone(), true))
            .chain(sp.models.iter().filter_map(|m| {
                let token = c2_mods::species::trophy_token(&m.id);
                Some((m.index?, token, m.id.0.clone(), false))
            }));
        for (i, token, skin, own) in members {
            if let Some(s) = species.get_mut(i) {
                s.variant = Some(Variant {
                    owner: default.index,
                    token,
                    skin,
                    choices: if i == default.index {
                        choices.clone()
                    } else {
                        Vec::new()
                    },
                    registry: true,
                    own_spawns: own,
                });
            }
        }
        groups += 1;
    }
    if groups > 0 {
        tracing::info!("species registry: custom rarity for {groups} species");
    }
}

/// The registry's skin groups (D44): each species' default and the entries
/// the build gave its model-only skins. Each spawn of the default draws one
/// of them, equal shares, from the herd's skin stream; the copies never
/// spawn by their own rules. A default in a legacy `[[variants]]` group is
/// left to it.
fn skin_groups(p: &Packed, species: &mut [c2_core::dino::Species]) {
    use c2_core::dino::variants::{RecordAs, TrophyId, Variant};
    let mut groups = 0;
    for sp in p.sources.iter().flat_map(|s| &s.species) {
        let copies: Vec<(usize, &str)> = sp
            .models
            .iter()
            .filter_map(|m| Some((m.index?, m.id.0.as_str())))
            .filter(|(i, _)| *i < species.len())
            .collect();
        let Some(default) = sp
            .morphs
            .iter()
            .flat_map(|m| &m.variants)
            .find(|v| v.id == sp.default)
        else {
            continue;
        };
        let (Some(animal), false) = (&sp.animal, copies.is_empty()) else {
            continue;
        };
        if species
            .get(default.index)
            .is_none_or(|s| s.variant.as_ref().is_some_and(|v| !v.registry))
        {
            continue;
        }
        let members: Vec<usize> = std::iter::once(default.index)
            .chain(copies.iter().map(|(i, _)| *i))
            .collect();
        let share = 1.0 / members.len() as f64;
        let choices: Vec<(usize, f64)> = members.iter().map(|&i| (i, share)).collect();
        if let Some(s) = species.get_mut(default.index) {
            s.variant = Some(Variant {
                owner: default.index,
                token: default.token,
                skin: default.id.0.clone(),
                choices,
                registry: true,
                own_spawns: false,
            });
        }
        for (i, id) in copies {
            let token = c2_mods::species::trophy_token(&c2_mods::species::VariantId(id.into()));
            if let Some(s) = species.get_mut(i) {
                s.record_as = Some(RecordAs {
                    animal: animal.clone(),
                    skin: id.to_string(),
                });
                s.trophy_id = Some(TrophyId {
                    token,
                    aliases: Vec::new(),
                });
                s.variant = Some(Variant {
                    owner: default.index,
                    token,
                    skin: id.to_string(),
                    choices: Vec::new(),
                    registry: true,
                    own_spawns: false,
                });
            }
        }
        groups += 1;
    }
    if groups > 0 {
        tracing::info!("species registry: {groups} skin groups with generated skin entries");
    }
}

/// What the Field Guide calls a variant: its morph's label (else its raw
/// key, D19) and its sex.
fn skin_name(m: &PackedMorph, v: &PackedVariant) -> String {
    let morph = m.label.as_deref().unwrap_or(&m.key);
    match v.sex {
        Some(c2_mods::species::Sex::Female) => format!("{morph} (F)"),
        Some(c2_mods::species::Sex::Male) => format!("{morph} (M)"),
        None => morph.to_string(),
    }
}

/// The Field Guide's skin sets: one per species with two or more skins,
/// under the record's name for it. Variants come in morph order, then the
/// confirmed model-only skins (never spawned by the source, so never
/// found: the guide keeps them as `???`).
pub fn guide_skins(p: &Packed) -> Vec<SkinSet> {
    p.sources
        .iter()
        .flat_map(|s| &s.species)
        .filter(|sp| has_skins(sp))
        .filter_map(|sp| {
            let animal = sp.animal.clone()?;
            let mut skins: Vec<Skin> = sp
                .morphs
                .iter()
                .flat_map(|m| m.variants.iter().map(move |v| (m, v)))
                .map(|(m, v)| Skin {
                    id: v.id.0.clone(),
                    aliases: v.aliases.iter().map(|a| a.0.clone()).collect(),
                    name: skin_name(m, v),
                    file: v.file.clone(),
                })
                .collect();
            skins.extend(sp.models.iter().map(|m| {
                Skin {
                    id: m.id.0.clone(),
                    aliases: Vec::new(),
                    name: m
                        .file
                        .rsplit('/')
                        .next()
                        .unwrap_or_default()
                        .trim_end_matches(".car")
                        .to_string(),
                    file: m.file.clone(),
                }
            }));
            Some(SkinSet { animal, skins })
        })
        .collect()
}

/// The combined character index of the default variant of the species the
/// record and the Field Guide call `animal` (§3.6), for its model and
/// facts instead of a name lookup (F1, F4).
pub fn default_character(p: &Packed, animal: &str) -> Option<usize> {
    let sp = p.sources.iter().flat_map(|s| &s.species).find(|sp| {
        sp.animal
            .as_deref()
            .is_some_and(|a| a.trim().eq_ignore_ascii_case(animal.trim()))
    })?;
    let variants = || sp.morphs.iter().flat_map(|m| &m.variants);
    variants()
        .find(|v| v.id == sp.default)
        .or_else(|| variants().next())
        .map(|v| v.index)
}

/// The record's name for the species picked by combined hunt-menu slot
/// `slot`: the Field Guide's name for that slot's file, so its kills and
/// skins are found there even when two menu entries share a name.
pub fn menu_animal(p: &Packed, slot: usize) -> Option<&str> {
    p.sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|sp| sp.menu_slot == Some(slot))
        .and_then(|sp| sp.animal.as_deref())
}

/// The combined character index of the default variant of the species
/// picked by hunt-menu slot `slot` (§3.6): the hunt setup's portrait and
/// score line, instead of the first character with the menu's name.
pub fn default_for_slot(p: &Packed, slot: usize) -> Option<usize> {
    let sp = p
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|sp| sp.menu_slot == Some(slot))?;
    let variants = || sp.morphs.iter().flat_map(|m| &m.variants);
    variants()
        .find(|v| v.id == sp.default)
        .or_else(|| variants().next())
        .map(|v| v.index)
}

#[cfg(test)]
mod tests;
