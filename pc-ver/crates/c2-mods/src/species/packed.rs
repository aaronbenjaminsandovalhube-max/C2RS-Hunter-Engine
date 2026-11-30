//! The packed registry, version 2 (docs/SPECIES-VARIANTS.md §3.9, P4):
//! `HUNTDAT/SPECIES.TOML`, written beside the version 1 `VARIANTS.TOML`.
//!
//! **Shadow mode.** It is written only when a build asks for it
//! (`--species-registry`), so packs stay byte-identical by default (R14).
//! The runtime reads it to check it against the hunt it loaded and logs
//! the result; menus, spawning, records and saves never read it.

use serde::{Deserialize, Serialize};

use super::facts::SourceLink;
use super::morph::{KeyFrom, Sex};
use super::rebind::{Known, Lost};
use super::{model_key, Kind, MorphId, Registry, SpeciesId, VariantId};
use c2_formats::res_txt::{Block, ResTxt};

pub const PATH: &str = "HUNTDAT/SPECIES.TOML";
pub const VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Packed {
    pub version: u32,
    /// Written by a build with the registry active: the record, the Field
    /// Guide and menu identity act on it. A shadow build's file is report
    /// only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub active: bool,
    pub sources: Vec<PackedSource>,
    /// Cross-mod links (P9), by combined character index.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<super::links::PackedLink>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedSource {
    pub id: String,
    /// The combine's prefix of its files (`mods/<slug>`, lower case; nested
    /// when a combined game was combined again); none for the base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// Its characters were placed by the merge (an add-on), not by prefix.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_merge: bool,
    pub dialect: bool,
    pub species: Vec<PackedSpecies>,
    /// Every huntable as the registry knew it, for the next build's rebind
    /// proposals.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known: Vec<Known>,
    /// Variant IDs an earlier build had and this one lacks, not yet
    /// answered by the recipe ([`super::rebind::lost`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<Lost>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedSpecies {
    pub id: SpeciesId,
    /// The source's own menu slot; none for a roamer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<usize>,
    /// The menu slot its source declares for a roamer through `radar`
    /// marks (a category entry): identity only, never a species binding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<usize>,
    pub name: String,
    pub default: VariantId,
    pub morphs: Vec<PackedMorph>,
    /// The name the hunter's record and the Field Guide use for it: its
    /// combined hunt-menu entry, or a roamer's default variant's name
    /// ([`record_names`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animal: Option<String>,
    /// The combined hunt-menu slot it is picked by (menu species), for the
    /// Field Guide's file of that slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu_slot: Option<usize>,
    /// Model-only skins the user confirmed: listed, never spawned by the
    /// source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<PackedModel>,
    /// Custom rarity (P7), by combined character index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<super::rarity::PackedRarity>,
    /// Ambient wildlife or an aquatic animal (P12); none for a huntable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wild: Option<super::Wild>,
    /// The recipe's name for it (a merge, D53), used by the record and the
    /// Field Guide unless a hunt-menu entry names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named: Option<String>,
    /// Left out of the game by the recipe (D53): never spawned, never
    /// picked, not in the record or the Field Guide.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unused: bool,
    /// The Field Guide class the recipe sets for it
    /// ([`super::guide_class`]). Written only when set: a build without an
    /// answer writes the same file as before.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "super::guide_class::optional_word"
    )]
    pub guide: Option<super::guide_class::GuideClass>,
}

/// A model-only skin the user confirmed (a model file with no entry).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedModel {
    /// `<source>:<model key>`.
    pub id: VariantId,
    /// The combined game's file, under `HUNTDAT/`.
    pub file: String,
    /// The entry the build gave it (a copy of the default's, D44); none:
    /// listed only, never spawned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    /// Given by default (its source has one huntable species), not
    /// confirmed by the user.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// Hidden in the Field Guide until found (D53).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedMorph {
    pub id: MorphId,
    pub key: String,
    pub key_from: KeyFrom,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub variants: Vec<PackedVariant>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackedVariant {
    pub id: VariantId,
    /// Index in the combined game's `characters`.
    pub index: usize,
    /// Index in the source's own `characters`.
    pub source_index: usize,
    /// The combined game's name and file for it (the check's identity).
    pub name: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sex: Option<Sex>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub weak_id: bool,
    pub token: u64,
    /// Lost IDs the user rebound to this one (D21): their trophies and
    /// found skins are this variant's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<VariantId>,
    /// Its source's top-level `basescore` (`S_v`, §3.7), for the launcher's
    /// score scaling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    /// The source's links, which the combined block must still have.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<SourceLink>,
    /// In this species by the user's placement, not the source's
    /// evidence.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
    /// Hidden in the Field Guide until found (D53).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    /// Its menu identity before the registry changed it in this build, as
    /// a `menuSlot` (its slot, -1 roaming, -2 never picked); none when the
    /// registry kept it or the recipe chose it. For the launcher's review of
    /// what 0.8.0 changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<i32>,
    /// The menu slot its source declares for it when the recipe's identity
    /// answer picks it otherwise (kept as answered, shown for review).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared: Option<usize>,
    /// The hunt-menu entry's name at that slot (a category such as "Large
    /// Carnivores" has no species to name it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_name: Option<String>,
    /// The combined hunt menu slot whose picture (`MENU/PICS/DINO<n + 1>.TGA`)
    /// was drawn for this variant's model: the default of that menu
    /// species before the recipe's placements (D56, [`menu_pictures`]). It
    /// stays with the variant wherever the recipe places it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu: Option<usize>,
}

impl Packed {
    pub fn parse(text: &str) -> Result<Self, String> {
        let p: Packed = toml::from_str(text).map_err(|e| e.to_string())?;
        if p.version != VERSION {
            return Err(format!(
                "{PATH}: version {} (this build reads {VERSION})",
                p.version
            ));
        }
        Ok(p)
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string(self).map_err(|e| e.to_string())
    }
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('\'').trim().to_string()
}

/// The combined characters that came from under `prefix` (or from the
/// base when `None`): `(index, model key relative to the source, name,
/// top-level AI)`.
fn combined_of(blocks: &[Block], prefix: Option<&str>) -> Vec<(usize, String, String, i32)> {
    blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            let file = b.get(&["file"]).map(model_key).unwrap_or_default();
            let rel = match prefix {
                Some(p) => file
                    .strip_prefix(&format!("{}/", p.to_ascii_lowercase()))?
                    .to_string(),
                None if file.starts_with("mods/") => return None,
                None => file,
            };
            let name = b.get(&["name"]).map(unquote).unwrap_or_default();
            let ai = b.get(&["ai"]).map(c2_formats::res_txt::c_atoi).unwrap_or(0);
            Some((i, rel, name, ai))
        })
        .collect()
}

/// How a source's characters are found in the combined game.
#[derive(Debug, Clone, Copy)]
pub enum Mapping<'a> {
    /// A source whose characters keep their order in the combined game
    /// (the base, or a single source being reviewed), under the combine's
    /// file prefix (`None`: unprefixed). Its variants take blocks in
    /// *source* order, and a block must have the variant's model and
    /// top-level AI, so same-model twins keep their own blocks.
    Prefix(Option<&'a str>),
    /// `(source character, combined index)` from the merge itself (add-ons,
    /// [`super::addon::AddonSource::indices`]).
    Indices(&'a [(usize, usize)]),
    /// `(source character, combined index)` from the combiner's own
    /// provenance ([`Registry::combined`], carried to the written game), for
    /// a standalone under `prefix`. The block there must have the
    /// variant's model and top-level AI (the independent source facts);
    /// one that does not is left out with a note, never searched for.
    Combined {
        prefix: Option<&'a str>,
        indices: &'a [(usize, usize)],
    },
}

/// Why `block` (combined character `at`) cannot be `v` of `reg`, or none:
/// its model (relative to `prefix`) and top-level AI are the source's own.
/// An original-engine source's AI is converted by the combine, so only its
/// model is compared.
fn source_facts(
    reg: &Registry,
    v: &super::VariantEntry,
    block: &Block,
    prefix: Option<&str>,
) -> Option<String> {
    let file = block.get(&["file"]).map(model_key).unwrap_or_default();
    let rel = match prefix {
        Some(p) => file.strip_prefix(&format!("{}/", p.to_ascii_lowercase())),
        None => Some(file.as_str()),
    };
    if rel != Some(model_key(&v.model).as_str()) {
        return Some(format!("its model is '{file}', the source's '{}'", v.model));
    }
    let ai = block.get(&["ai"]).map(c2_formats::res_txt::c_atoi);
    let own = reg.characters.get(v.character).map(|c| c.ai);
    if reg.dialect && ai != own {
        return Some(format!("its AI is {ai:?}, the source's {own:?}"));
    }
    None
}

/// Maps `sources` onto the combined `_RES.TXT`. Indices from the merge are
/// claimed first, so a replaced base character is never also mapped to the
/// base. A combined standalone's characters are placed by the combiner's own
/// source-to-combined indices ([`Mapping::Combined`]); the others by
/// [`Mapping`]'s rules. A variant with no block, or whose block disagrees
/// with the source's model or AI, is left out and named in the notes.
pub fn pack(sources: &[(&Registry, Mapping<'_>)], combined: &ResTxt) -> (Packed, Vec<String>) {
    let blocks: &[Block] = combined.section("characters").map_or(&[], |s| &s.blocks);
    let mut notes = Vec::new();
    let mut claimed = vec![false; blocks.len()];
    for (_, m) in sources {
        if let Mapping::Indices(list) = m {
            for &(_, at) in *list {
                if let Some(c) = claimed.get_mut(at) {
                    *c = true;
                }
            }
        }
    }
    let mut out = Packed {
        version: VERSION,
        active: false,
        sources: Vec::new(),
        links: Vec::new(),
    };
    for (reg, mapping) in sources {
        let pool = match mapping {
            Mapping::Prefix(prefix) => combined_of(blocks, *prefix),
            _ => Vec::new(),
        };
        // Each variant's combined index, found in source order (twins of
        // one model keep their own blocks) and claimed.
        let mut order: Vec<&super::VariantEntry> = reg
            .species
            .iter()
            .flat_map(|s| &s.morphs)
            .flat_map(|m| &m.subvariants)
            .collect();
        order.sort_by_key(|v| v.character);
        let mut at_of: std::collections::BTreeMap<usize, usize> = Default::default();
        let mut refused: std::collections::BTreeMap<usize, String> = Default::default();
        let mut cursor = 0;
        for v in order {
            let found = match mapping {
                Mapping::Indices(list) => list
                    .iter()
                    .find(|(c, _)| *c == v.character)
                    .map(|&(_, at)| at)
                    .filter(|&at| at < blocks.len()),
                Mapping::Combined { prefix, indices } => {
                    let at = indices
                        .iter()
                        .find(|(c, _)| *c == v.character)
                        .map(|&(_, at)| at);
                    match at.and_then(|at| blocks.get(at).map(|b| (at, b))) {
                        None => None,
                        // An add-on's replacement of this character claimed
                        // it first: the source's own block is gone, which is
                        // not a wrong mapping.
                        Some((at, _)) if claimed[at] => {
                            refused.insert(
                                v.character,
                                format!("combined character {at} is already another's"),
                            );
                            None
                        }
                        Some((at, b)) => match source_facts(reg, v, b, *prefix) {
                            Some(why) => {
                                refused.insert(
                                    v.character,
                                    format!("combined character {at} is not it ({why})"),
                                );
                                None
                            }
                            None => Some(at),
                        },
                    }
                }
                Mapping::Prefix(_) => {
                    let key = model_key(&v.model);
                    let canon = crate::variants::canonical(&v.name);
                    let own_ai = reg.characters.get(v.character).map(|c| c.ai);
                    let fits = |j: usize, by_name: bool| {
                        !claimed[pool[j].0]
                            && pool[j].1 == key
                            && (!reg.dialect || Some(pool[j].3) == own_ai)
                            && (!by_name
                                || crate::variants::canonical(&pool[j].2).starts_with(&canon))
                    };
                    // In source order: from after the last block taken,
                    // then anywhere (a block the combine removed).
                    let ahead = |by_name: bool| (cursor..pool.len()).find(|&j| fits(j, by_name));
                    let any = |by_name: bool| (0..pool.len()).find(|&j| fits(j, by_name));
                    let j = ahead(true).or_else(|| any(true)).or_else(|| ahead(false));
                    j.inspect(|&j| cursor = j + 1).map(|j| pool[j].0)
                }
            };
            if let Some(at) = found {
                claimed[at] = true;
                at_of.insert(v.character, at);
            }
        }
        let mut species = Vec::new();
        for s in &reg.species {
            let mut morphs = Vec::new();
            for m in &s.morphs {
                let mut variants = Vec::new();
                for v in &m.subvariants {
                    let found = at_of.get(&v.character).copied();
                    let Some(index) = found else {
                        notes.push(match refused.get(&v.character) {
                            Some(why) => format!("{}: {why}; left out", v.id),
                            None => format!("{}: not in the combined game", v.id),
                        });
                        continue;
                    };
                    claimed[index] = true;
                    let field = |k: &str| blocks[index].get(&[k]).map(unquote).unwrap_or_default();
                    variants.push(PackedVariant {
                        id: v.id.clone(),
                        index,
                        source_index: v.character,
                        name: field("name"),
                        file: field("file"),
                        sex: v.sex,
                        weak_id: v.weak_id,
                        token: v.trophy_token,
                        aliases: Vec::new(),
                        score: Some(v.score.base),
                        links: v.rules.clone(),
                        confirmed: false,
                        secret: false,
                        before: None,
                        declared: None,
                        declared_name: None,
                        menu: None,
                    });
                }
                if !variants.is_empty() {
                    morphs.push(PackedMorph {
                        id: m.id.clone(),
                        key: m.key.clone(),
                        key_from: m.key_from,
                        label: m.label.clone(),
                        variants,
                    });
                }
            }
            if morphs.is_empty() {
                continue;
            }
            species.push(PackedSpecies {
                id: s.id.clone(),
                slot: match s.kind {
                    Kind::Menu { slot } => Some(slot),
                    Kind::Roaming | Kind::Wild(_) => None,
                },
                category: s.category,
                name: s.display_name.clone(),
                default: s.default.clone(),
                morphs,
                animal: None,
                menu_slot: None,
                models: Vec::new(),
                rarity: None,
                wild: match s.kind {
                    Kind::Wild(w) => Some(w),
                    _ => None,
                },
                named: None,
                unused: false,
                guide: None,
            });
        }
        out.sources.push(PackedSource {
            id: reg.source.clone(),
            prefix: match mapping {
                Mapping::Prefix(p) | Mapping::Combined { prefix: p, .. } => p.map(str::to_string),
                Mapping::Indices(_) => None,
            },
            from_merge: matches!(mapping, Mapping::Indices(_)),
            dialect: reg.dialect,
            species,
            known: super::rebind::known(reg),
            lost: Vec::new(),
        });
    }
    (out, notes)
}

/// Sets each species' [`PackedSpecies::animal`]: the name the record and
/// the Field Guide use. A menu species takes the combined hunt-menu entry
/// (`menu`, in slot order) its own variants share today, and that slot as
/// its `menu_slot`; any other species the recipe's name for it (a merge),
/// else its default variant's combined name (else its first variant's). A
/// species the recipe left out has none. Names are unique: a name an earlier species
/// already has (sources in build order: the base, standalones, add-ons) is
/// followed by ` (<source>)`, then ` (<source> 2)` and so on, so unrelated
/// species never share a record or a Field Guide file (R4).
/// Gives each menu species' default variant the combined menu slot whose
/// picture was drawn for it (`PackedVariant::menu`, D56), from `merged`
/// (the merge's `_RES.TXT`, before the registry's menu identities). Call it
/// before the recipe's placements move variants. A slot more than one
/// species' default answers to gives its picture to none of them.
pub fn menu_pictures(packed: &mut Packed, merged: &ResTxt) {
    let blocks: &[Block] = merged.section("characters").map_or(&[], |s| &s.blocks);
    let dialect = c2_formats::mee::is_dialect(merged);
    let mut by_slot: std::collections::BTreeMap<usize, Vec<VariantId>> = Default::default();
    for sp in packed.sources.iter().flat_map(|s| &s.species) {
        if sp.slot.is_none() {
            continue;
        }
        let Some(d) = sp
            .morphs
            .iter()
            .flat_map(|m| &m.variants)
            .find(|v| v.id == sp.default)
        else {
            continue;
        };
        let Some(b) = blocks.get(d.index) else {
            continue;
        };
        let slot = if dialect {
            match super::identity::today_of(b) {
                c2_formats::mee::MenuIdentity::Slot(k) => Some(k),
                _ => None,
            }
        } else {
            // An original-engine game: the slot is the AI - 10
            // (`Characters.cpp`).
            b.get(&["ai"])
                .map(c2_formats::res_txt::c_atoi)
                .and_then(|ai| usize::try_from(ai - 10).ok())
                .filter(|k| *k < 20)
        };
        if let Some(k) = slot {
            by_slot.entry(k).or_default().push(d.id.clone());
        }
    }
    for v in packed
        .sources
        .iter_mut()
        .flat_map(|s| &mut s.species)
        .flat_map(|sp| &mut sp.morphs)
        .flat_map(|m| &mut m.variants)
    {
        v.menu = by_slot
            .iter()
            .find(|(_, ids)| ids.len() == 1 && ids[0] == v.id)
            .map(|(k, _)| *k);
    }
}

pub fn record_names(packed: &mut Packed, combined: &ResTxt, menu: &[String]) {
    let blocks: &[Block] = combined.section("characters").map_or(&[], |s| &s.blocks);
    let name_of = |i: usize| {
        blocks
            .get(i)
            .and_then(|b| b.get(&["name"]))
            .map(unquote)
            .filter(|n| !n.is_empty())
    };
    for sp in packed.sources.iter_mut().flat_map(|s| &mut s.species) {
        let variants = || sp.morphs.iter().flat_map(|m| &m.variants);
        let from_menu = sp.slot.and_then(|_| {
            let slots: std::collections::BTreeSet<usize> = variants()
                .filter(|v| !v.confirmed)
                .filter_map(|v| match super::identity::today_of(blocks.get(v.index)?) {
                    c2_formats::mee::MenuIdentity::Slot(k) => Some(k),
                    _ => None,
                })
                .collect();
            match slots.iter().collect::<Vec<_>>().as_slice() {
                [k] => menu.get(**k).map(|n| (**k, n.trim().to_string())),
                _ => None,
            }
        });
        sp.menu_slot = from_menu.as_ref().map(|(k, _)| *k);
        let from_menu = from_menu.map(|(_, n)| n);
        if sp.unused {
            sp.animal = None;
            sp.menu_slot = None;
            continue;
        }
        let animal = from_menu
            .or_else(|| sp.named.clone())
            .or_else(|| {
                variants()
                    .find(|v| v.id == sp.default)
                    .and_then(|v| name_of(v.index))
            })
            .or_else(|| variants().next().and_then(|v| name_of(v.index)));
        sp.animal = animal;
    }
    let mut taken: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for s in &mut packed.sources {
        for sp in &mut s.species {
            let Some(a) = sp.animal.clone() else { continue };
            let free = |n: &String| !taken.contains(&crate::variants::canonical(n));
            let mut name = a.clone();
            if !free(&name) {
                name = format!("{a} ({})", s.id);
            }
            let mut n = 2;
            while !free(&name) {
                name = format!("{a} ({} {n})", s.id);
                n += 1;
            }
            taken.insert(crate::variants::canonical(&name));
            sp.animal = Some(name);
        }
    }
}

/// The base game's own provenance: its characters keep their indices in the
/// merged game (it is combined first, add-ons replace in place), so source
/// character `c` is combined character `c` until the build's later steps
/// move it ([`super::addon::follow`]). Other sources have none of their own.
pub fn base_indices(reg: &Registry) -> Option<Vec<(usize, usize)>> {
    (reg.source == crate::variants::BASE)
        .then(|| (0..reg.characters.len()).map(|c| (c, c)).collect())
}

/// The combine's prefix for `reg` in `combined`: the `mods/<slug>` path
/// (nested `mods/a/mods/b` when a combined game was combined again) under
/// which most of its model keys appear. `None` when its files are not
/// prefixed (the base game) or not there at all.
pub fn infer_prefix(reg: &Registry, combined: &ResTxt) -> Option<String> {
    let blocks: &[Block] = combined.section("characters").map_or(&[], |s| &s.blocks);
    let keys: std::collections::BTreeSet<String> = reg
        .characters
        .iter()
        .map(|c| c.id.model_key().to_string())
        .collect();
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for b in blocks {
        let file = b.get(&["file"]).map(model_key).unwrap_or_default();
        let starts = file
            .match_indices("mods/")
            .map(|(i, _)| i)
            .filter(|&i| i == 0 || file[..i].ends_with('/'));
        for i in starts {
            let rest = &file[i + "mods/".len()..];
            if let Some((slug, rel)) = rest.split_once('/') {
                if keys.contains(rel) {
                    let prefix = format!("{}mods/{slug}", &file[..i]);
                    *counts.entry(prefix).or_default() += 1;
                }
            }
        }
    }
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(s, _)| s)
}

/// What the load-time check found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Check {
    pub variants: usize,
    pub mismatches: Vec<String>,
    /// Sources [`check_sources`] could not hold to their own registry (none
    /// was given, or two share the ID): their variants passed only the
    /// plain [`check`]. A warning, not a mismatch: every build path packs
    /// from the registries it passes, so this marks a caller's slip.
    pub unverified: Vec<String>,
}

/// [`check`], and each variant also against its source's own facts
/// (`regs`: the registries it was packed from, which no combined block
/// supplied): the source character it claims, its model and top-level AI,
/// that no combined character is two variants', and that the source's
/// characters keep their order in the combined game. The order is the
/// check that does not rest on the block's own fields: twins of one name,
/// model and AI differ only by position. Add-on sources are placed by the
/// merge (their blocks may be changed by it, and a replacement keeps the
/// replaced character's place) and keep the plain check. A source with no
/// registry among `regs` is named in [`Check::unverified`].
pub fn check_sources(packed: &Packed, regs: &[&Registry], combined: &ResTxt) -> Check {
    let blocks: &[Block] = combined.section("characters").map_or(&[], |s| &s.blocks);
    let mut out = check(packed, combined);
    let mut seen: std::collections::BTreeMap<usize, &VariantId> = Default::default();
    for s in &packed.sources {
        let mut own = regs.iter().filter(|r| r.source == s.id);
        let (first, second) = (own.next(), own.next());
        let has_variants = s.species.iter().any(|sp| !sp.morphs.is_empty());
        let mut placed: Vec<(usize, usize, &VariantId)> = Vec::new();
        // Only a source it can hold to one registry is checked against it.
        let reg = match (first, second) {
            _ if s.from_merge => None,
            (None, _) => {
                if has_variants {
                    out.unverified
                        .push(format!("{}: no registry of its own to check against", s.id));
                }
                None
            }
            (Some(_), Some(_)) => {
                out.unverified
                    .push(format!("{}: more than one registry has this ID", s.id));
                None
            }
            (Some(r), None) => Some(*r),
        };
        for sp in &s.species {
            for v in sp.morphs.iter().flat_map(|m| &m.variants) {
                if let Some(other) = seen.insert(v.index, &v.id) {
                    out.mismatches.push(format!(
                        "{}: combined character {} is also {other}'s",
                        v.id, v.index
                    ));
                }
                let Some(reg) = reg else { continue };
                let Some(entry) = reg
                    .species
                    .iter()
                    .flat_map(|s| &s.morphs)
                    .flat_map(|m| &m.subvariants)
                    .find(|e| e.id == v.id)
                else {
                    out.mismatches
                        .push(format!("{}: not in its source's registry", v.id));
                    continue;
                };
                if entry.character != v.source_index {
                    out.mismatches.push(format!(
                        "{}: source character {} packed as {}",
                        v.id, entry.character, v.source_index
                    ));
                    continue;
                }
                placed.push((entry.character, v.index, &v.id));
                if let Some(b) = blocks.get(v.index) {
                    if let Some(why) = source_facts(reg, entry, b, s.prefix.as_deref()) {
                        out.mismatches.push(format!(
                            "{}: character {} is not its source's character {} ({why})",
                            v.id, v.index, v.source_index
                        ));
                    }
                }
            }
        }
        // The combine appends a source's characters in its own order,
        // dropping some: later source characters sit at later combined
        // ones. Gaps are fine; a crossing is a swap.
        placed.sort();
        for w in placed.windows(2) {
            let ((c0, at0, id0), (c1, at1, id1)) = (w[0], w[1]);
            if c0 < c1 && at1 <= at0 {
                out.mismatches.push(format!(
                    "{id1}: source character {c1} is combined character {at1}, not after \
                     {id0}'s {at0} (source character {c0}): the source's order is not kept"
                ));
            }
        }
    }
    out
}

/// Checks `packed` against the combined `_RES.TXT` a hunt loaded: each
/// variant's character still has its name and file; every source link
/// without an area condition is still there under some condition (kinds
/// and ratios: the combine renumbers groups and slots, ties links to its
/// areas, and drops area links of areas a recipe leaves out); and the
/// variants of one menu species share today's menu slot. Read only.
pub fn check(packed: &Packed, combined: &ResTxt) -> Check {
    let blocks: &[Block] = combined.section("characters").map_or(&[], |s| &s.blocks);
    let norm = |s: &str| model_key(s);
    let shape = |l: &[SourceLink], required: bool| {
        let mut v: Vec<(super::LinkKind, i64)> = l
            .iter()
            .filter(|l| !required || !l.condition.contains("area"))
            .map(|l| (l.kind, (f64::from(l.ratio) * 1e4).round() as i64))
            .collect();
        v.sort();
        v
    };
    // Every required link (multiset) is among the available ones.
    let kept = |required: Vec<(super::LinkKind, i64)>,
                mut available: Vec<(super::LinkKind, i64)>| {
        required
            .iter()
            .all(|r| match available.iter().position(|a| a == r) {
                Some(i) => {
                    available.swap_remove(i);
                    true
                }
                None => false,
            })
    };
    let mut out = Check::default();
    for s in packed.sources.iter() {
        for sp in &s.species {
            let mut slots = std::collections::BTreeSet::new();
            for v in sp.morphs.iter().flat_map(|m| &m.variants) {
                out.variants += 1;
                let slot_checked = sp.slot.is_some() && !v.confirmed;
                let Some(b) = blocks.get(v.index) else {
                    out.mismatches
                        .push(format!("{}: character {} missing", v.id, v.index));
                    continue;
                };
                let name = b.get(&["name"]).map(unquote).unwrap_or_default();
                let file = b.get(&["file"]).map(unquote).unwrap_or_default();
                if name != v.name || norm(&file) != norm(&v.file) {
                    out.mismatches.push(format!(
                        "{}: character {} is '{name}' ({file}), packed '{}' ({})",
                        v.id, v.index, v.name, v.file
                    ));
                    continue;
                }
                if !kept(shape(&v.links, true), shape(&super::facts::links(b), false)) {
                    out.mismatches
                        .push(format!("{}: spawn links differ from the source's", v.id));
                }
                if slot_checked {
                    let resolved = c2_formats::mee::resolve(
                        b,
                        &c2_formats::mee::Hunt {
                            area: Some(0),
                            time: u8::MAX,
                            picked: c2_formats::bits::Bits::NONE,
                        },
                    );
                    slots.insert(c2_formats::mee::menu_slot(Some(b), &resolved));
                }
            }
            if slots.len() > 1 {
                out.mismatches.push(format!(
                    "{}: its variants have today's menu slots {slots:?}",
                    sp.id
                ));
            }
        }
    }
    out
}
