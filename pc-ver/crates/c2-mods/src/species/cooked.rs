//! An active build's registry as play needs it (docs/SPECIES-VARIANTS.md
//! P11): `SPECIES.TOML` cooked into `c2_formats::species_reg`, which
//! `c2_core::dino::registry::apply` acts on at hunt load. The PC game cooks
//! it in memory; `c2-cook` writes it into console packs as
//! `HUNTDAT/_SPECIES.TXT`.

use c2_formats::species_reg::{Character, Group, GroupKind, Member, Registry};

use super::packed::{Packed, PackedSpecies, PackedVariant};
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

/// Cooks `p`. Order matters: identities, then every species' generated
/// skin entries, custom rarity, and links, each replacing the members of
/// the ones before.
pub fn cook(p: &Packed) -> Registry {
    let mut out = Registry::default();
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
