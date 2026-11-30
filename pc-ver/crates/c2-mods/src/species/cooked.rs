//! An active build's registry as play needs it (docs/SPECIES-VARIANTS.md
//! P11): `SPECIES.TOML` cooked into `c2_formats::species_reg`, which
//! `c2_core::dino::registry::apply` acts on at hunt load. The PC game cooks
//! it in memory; `c2-cook` writes it into console packs as
//! `HUNTDAT/_SPECIES.TXT`.

use c2_formats::species_reg::{Character, Group, GroupKind, Member, Registry, Skin, SkinSet};

use super::packed::{Packed, PackedMorph, PackedSpecies, PackedVariant};
use super::{trophy_token, VariantId};

/// Whether a species has two or more skins (its variants and confirmed
/// model-only skins): its kills keep the skin.
pub fn has_skins(sp: &PackedSpecies) -> bool {
    sp.morphs.iter().map(|m| m.variants.len()).sum::<usize>() + sp.models.len() >= 2
}

fn variants(sp: &PackedSpecies) -> impl Iterator<Item = &PackedVariant> {
    sp.morphs.iter().flat_map(|m| &m.variants)
}

fn default_of(sp: &PackedSpecies) -> Option<&PackedVariant> {
    variants(sp).find(|v| v.id == sp.default)
}

/// Model-only skins with an entry: `(index, ID)`.
fn copies(sp: &PackedSpecies) -> impl Iterator<Item = (usize, &VariantId)> {
    sp.models.iter().filter_map(|m| Some((m.index?, &m.id)))
}

fn member(index: usize, token: u64, skin: &str) -> Member {
    Member {
        index,
        token,
        skin: skin.to_string(),
        ..Default::default()
    }
}

/// What the Field Guide calls a variant: its morph's label (else its raw
/// key, D19) and its sex.
fn skin_name(m: &PackedMorph, v: &PackedVariant) -> String {
    let morph = m.label.as_deref().unwrap_or(&m.key);
    match v.sex {
        Some(super::Sex::Female) => format!("{morph} (F)"),
        Some(super::Sex::Male) => format!("{morph} (M)"),
        None => morph.to_string(),
    }
}

/// The Field Guide's skin sets: one per species with two or more skins,
/// under the record's name for it. Variants come in morph order, then the
/// model-only skins (never spawned by the source unless the build gave one
/// an entry; the guide keeps those never found as `???`).
pub fn skin_sets(p: &Packed) -> Vec<SkinSet> {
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
                    secret: v.secret,
                    menu: v.menu,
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
                    secret: m.secret,
                    menu: None,
                }
            }));
            Some(SkinSet { animal, skins })
        })
        .collect()
}

/// Cooks `p`. Order matters: identities, then every species' generated
/// skin entries, custom rarity, and links, each replacing the members of
/// the ones before.
pub fn cook(p: &Packed) -> Registry {
    let mut out = Registry {
        skin_sets: skin_sets(p),
        ..Registry::default()
    };
    let species = || p.sources.iter().flat_map(|s| &s.species);
    // Identity (D13): kills under the species' name, the variant as the
    // skin when it has two or more; trophies by the variant's token and its
    // rebound IDs' tokens.
    for sp in species() {
        let Some(animal) = &sp.animal else { continue };
        let skins = has_skins(sp);
        for v in variants(sp) {
            out.characters.push(Character {
                index: v.index,
                token: v.token,
                aliases: v.aliases.iter().map(trophy_token).collect(),
                animal: animal.clone(),
                skin: if skins { v.id.0.clone() } else { String::new() },
                // The record guard's base comes from the written game's
                // `_RES.TXT` (`Registry::set_bases`), not from this file.
                base: None,
                // From `_GUIDE.TXT` (`guide_class::cook_in`).
                guide: None,
            });
        }
    }
    // A converted recipe card's trophies stay found (D50).
    for (index, token) in p.links.iter().flat_map(|l| &l.trophies) {
        if let Some(c) = out.characters.iter_mut().find(|c| c.index == *index) {
            c.aliases.push(*token);
        }
    }
    // Generated skin entries (D44): the default and its copies, equal
    // shares; the copies never spawn by their own rules.
    for sp in species() {
        let (Some(animal), Some(default)) = (&sp.animal, default_of(sp)) else {
            continue;
        };
        let copies: Vec<_> = copies(sp).collect();
        if copies.is_empty() {
            continue;
        }
        let mut members = vec![member(default.index, default.token, &default.id.0)];
        members.extend(copies.iter().map(|(i, id)| Member {
            identity: true,
            ..member(*i, trophy_token(id), &id.0)
        }));
        out.groups.push(Group {
            kind: GroupKind::Skins,
            owner: default.index,
            label: sp.id.0.clone(),
            animal: animal.clone(),
            weights: members.iter().map(|m| (m.index, 1.0)).collect(),
            members,
            maps: Vec::new(),
        });
    }
    // Custom rarity (P7): every variant keeps its own spawns; generated
    // entries never spawn on their own.
    for sp in species() {
        let (Some(rarity), Some(default)) = (&sp.rarity, default_of(sp)) else {
            continue;
        };
        let mut members: Vec<Member> = variants(sp)
            .map(|v| Member {
                own_spawns: true,
                ..member(v.index, v.token, &v.id.0)
            })
            .collect();
        members.extend(copies(sp).map(|(i, id)| member(i, trophy_token(id), &id.0)));
        let w = |ws: &[super::rarity::Weight]| ws.iter().map(|w| (w.index, w.weight)).collect();
        out.groups.push(Group {
            kind: GroupKind::Rarity,
            owner: default.index,
            label: sp.id.0.clone(),
            animal: sp.animal.clone().unwrap_or_default(),
            members,
            weights: w(&rarity.weights),
            maps: rarity
                .maps
                .iter()
                .map(|m| (m.area, w(&m.weights)))
                .collect(),
        });
    }
    // Characters the recipe left out (D53): never spawned.
    for sp in species().filter(|s| s.unused) {
        for v in variants(sp) {
            out.groups.push(Group {
                kind: GroupKind::Unused,
                owner: v.index,
                label: sp.id.0.clone(),
                animal: String::new(),
                members: vec![member(v.index, v.token, &v.id.0)],
                weights: Vec::new(),
                maps: Vec::new(),
            });
        }
    }
    // Cross-mod links (P9): the owner's variants keep their own spawns;
    // the members' skins take the owner's menu slot.
    let find = |id: &super::SpeciesId| species().find(|s| s.id == *id);
    for l in &p.links {
        let Some(owner) = find(&l.owner) else {
            continue;
        };
        let Some(default) = default_of(owner) else {
            continue;
        };
        let mut members = Vec::new();
        let linked = std::iter::once((owner, true))
            .chain(l.members.iter().filter_map(find).map(|m| (m, false)));
        for (sp, is_owner) in linked {
            for v in variants(sp) {
                members.push(Member {
                    own_spawns: is_owner,
                    take_slot: !is_owner,
                    ..member(v.index, v.token, &v.id.0)
                });
            }
            for (i, id) in copies(sp) {
                members.push(Member {
                    take_slot: !is_owner,
                    ..member(i, trophy_token(id), &id.0)
                });
            }
        }
        let w = |ws: &[super::rarity::Weight]| ws.iter().map(|w| (w.index, w.weight)).collect();
        out.groups.push(Group {
            kind: GroupKind::Link,
            owner: default.index,
            label: l.id.clone(),
            animal: owner.animal.clone().unwrap_or_default(),
            members,
            weights: w(&l.weights),
            maps: l.maps.iter().map(|m| (m.area, w(&m.weights))).collect(),
        });
    }
    out
}
