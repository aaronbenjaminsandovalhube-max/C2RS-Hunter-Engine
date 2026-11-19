//! Add-ons as registry sources (docs/SPECIES-VARIANTS.md §3.2, D29).
//!
//! **Where provenance survives.** The combined `_RES.TXT` a build writes
//! carries no source for its characters, but the build itself knows it:
//! [`Pack::merged`]'s `applied` lists each mod's changes in order, and each
//! mod's `variant_origin` is its stable recipe source ID (and collection
//! child folder). Base characters keep their indices, an add-on's
//! replacement takes the replaced character's index, and new characters
//! are appended in load order; later build steps only append keys. So the
//! registry reads add-ons from the in-memory [`Pack`] at build time and
//! leaves the combine's output unchanged.
//!
//! **Scope.** An add-on's characters are the blocks it adds or replaces,
//! exactly as it wrote them. Grouping stays inside the add-on (§3.4).
//! Relationships with other sources (a replaced base character, a shared
//! name, a model file another source also provides) are reported, never
//! grouped.

use std::collections::{BTreeMap, BTreeSet};

use c2_formats::res_txt::{Block, ResTxt, Section};

use super::{discover, model_key, Registry, Source, SpeciesError};
use crate::pack::Pack;
use crate::res_merge::{block_id, Change};

/// One add-on as a registry source.
#[derive(Debug, Clone)]
pub struct AddonSource {
    pub registry: Registry,
    /// The ID comes from the recipe (source ID and collection child), so it
    /// survives load-order changes. `false`: made up from a folder name
    /// (ad-hoc `--mod` builds), stable only between identical runs.
    pub stable_id: bool,
    /// `(index in the add-on's characters, index in the combined game)`
    /// for the characters that are still in the combined game.
    pub indices: Vec<(usize, usize)>,
    pub relations: Vec<Relation>,
}

/// A relationship with another source: reported for the user, never used
/// to group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Relation {
    /// The add-on's character replaces combined character `combined`
    /// (`replaced`, as the game it builds on names it).
    Replaces {
        character: usize,
        combined: usize,
        replaced: String,
    },
    /// A later source changed the same character; this one's block is not
    /// in the combined game.
    Superseded { character: usize, by: String },
    /// Its model file is also provided by other sources; `winner` supplies
    /// the bytes the game loads.
    SharedModel {
        character: usize,
        file: String,
        providers: Vec<String>,
        winner: String,
    },
    /// Another source has a character with the same name. Never grouped
    /// automatically (D24); a cross-mod link is the user's choice.
    SharedName { character: usize, other: String },
}

impl AddonSource {
    /// The registry report, then the ID's stability and every relationship
    /// with another source (none of them groups anything).
    pub fn report(&self) -> String {
        use std::fmt::Write as _;
        let mut out = super::report::text(&self.registry);
        if !self.stable_id {
            let _ = writeln!(
                out,
                "  ID made up from a folder name (no recipe): stable only between identical runs"
            );
        }
        let name = |i: usize| {
            self.registry
                .characters
                .get(i)
                .map_or_else(String::new, |c| format!("{} '{}'", c.id, c.name))
        };
        if !self.relations.is_empty() {
            let _ = writeln!(
                out,
                "  relationships with other sources (reported, never grouped):"
            );
        }
        for r in &self.relations {
            let line = match r {
                Relation::Replaces {
                    character,
                    combined,
                    replaced,
                } => format!(
                    "{} replaces combined #{combined} '{replaced}'",
                    name(*character)
                ),
                Relation::Superseded { character, by } => {
                    format!(
                        "{} is not in the combined game: '{by}' changed the same character later",
                        name(*character)
                    )
                }
                Relation::SharedModel {
                    character,
                    file,
                    providers,
                    winner,
                } => format!(
                    "{}: model `{file}` also comes from {}; the game loads '{winner}''s",
                    name(*character),
                    providers.join(", ")
                ),
                Relation::SharedName { character, other } => {
                    format!(
                        "{}: '{other}' has a character with the same name",
                        name(*character)
                    )
                }
            };
            let _ = writeln!(out, "    {line}");
        }
        out
    }
}

/// The registry source ID of a mod: `recipe-id` or `recipe-id/child`.
pub(crate) fn source_id(
    origin: &Option<(String, Option<String>)>,
    fallback: &str,
) -> (String, bool) {
    let clean = |s: &str| {
        s.trim()
            .to_ascii_lowercase()
            .replace([':', '|', '/', '\\'], "-")
    };
    match origin {
        Some((id, None)) => (clean(id), true),
        Some((id, Some(child))) => (format!("{}/{}", clean(id), clean(child)), true),
        None => (clean(fallback), false),
    }
}

/// The game's menu names (huntables), from its `_MENU.TXT` or `_RES.TXT`.
fn menu_names(pack: &Pack) -> Vec<String> {
    let read = |p: &str| {
        pack.vfs
            .read(p)
            .ok()
            .and_then(|d| ResTxt::parse(&String::from_utf8_lossy(&d)).ok())
    };
    let menu = read("HUNTDAT/_MENU.TXT").unwrap_or_else(|| pack.merged.res.clone());
    c2_formats::menu_txt::MenuData::from_res(&menu)
        .huntables
        .into_iter()
        .map(|h| h.name)
        .collect()
}

fn areas(pack: &Pack) -> Vec<u32> {
    (1..=99)
        .filter(|n| {
            pack.vfs
                .resolve(&format!("HUNTDAT/AREAS/AREA{n}.MAP"))
                .is_some()
        })
        .collect()
}

/// The merged game with `blocks` as its characters: the add-on's own
/// blocks, read against the combined game's spawn and pack tables (the
/// groups its links name).
fn as_source_res(merged: &ResTxt, blocks: Vec<Block>) -> ResTxt {
    let mut res = merged.clone();
    res.sections
        .retain(|s| !s.name.eq_ignore_ascii_case("characters"));
    res.sections.push(Section {
        name: "characters".into(),
        blocks,
        entries: Vec::new(),
        subs: Vec::new(),
    });
    res
}

/// Each combined `characters` index's owner (mod ID, its change number),
/// and each mod's character changes with the combined index they target,
/// replayed from the merge.
type Replay = (
    BTreeMap<usize, (String, usize)>,
    BTreeMap<String, Vec<(Block, usize)>>,
);

/// Replays the merge's character placement: base characters keep their
/// indices, a replacement takes the replaced one's, new ones are appended
/// once per name in load order.
fn replay(pack: &Pack) -> Replay {
    let base_len = pack
        .vanilla_res
        .section("characters")
        .map_or(0, |s| s.blocks.len());
    let mut added: Vec<String> = Vec::new();
    let mut owner: BTreeMap<usize, (String, usize)> = BTreeMap::new();
    let mut per_mod: BTreeMap<String, Vec<(Block, usize)>> = BTreeMap::new();
    for (m, c) in &pack.merged.applied {
        let (block, at) = match c {
            Change::Add { section, block } if section.eq_ignore_ascii_case("characters") => {
                let id = block_id(block).unwrap_or_default();
                let i = match added.iter().position(|a| *a == id) {
                    Some(i) => i,
                    None => {
                        added.push(id);
                        added.len() - 1
                    }
                };
                (block, base_len + i)
            }
            Change::Modify {
                section,
                index,
                block,
                ..
            } if section.eq_ignore_ascii_case("characters") => (block, *index),
            _ => continue,
        };
        let list = per_mod.entry(m.clone()).or_default();
        list.push((block.clone(), at));
        owner.insert(at, (m.clone(), list.len() - 1));
    }
    (owner, per_mod)
}

/// A mod's character that a later mod changed, so its block is not in the
/// combined game (today's merge: the later one wins).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Superseded {
    /// The mod's source ID (recipe ID, or its folder's).
    pub source: String,
    /// The character's name as the mod writes it.
    pub name: String,
    /// The later mod's source ID.
    pub by: String,
}

/// Every mod character of `pack` a later mod replaced (huntable or not),
/// in load order. Reported only; the merge is unchanged.
pub fn superseded(pack: &Pack) -> Vec<Superseded> {
    let (owner, per_mod) = replay(pack);
    let id_of = |mod_id: &str| {
        pack.mods
            .iter()
            .find(|m| m.manifest.info.id == mod_id)
            .map_or_else(
                || mod_id.to_string(),
                |m| source_id(&m.variant_origin, &m.manifest.info.id).0,
            )
    };
    let mut out = Vec::new();
    for m in &pack.mods {
        let Some(changes) = per_mod.get(&m.manifest.info.id) else {
            continue;
        };
        for (i, (b, at)) in changes.iter().enumerate() {
            match owner.get(at) {
                Some((om, oi)) if *om == m.manifest.info.id && *oi == i => {}
                Some((om, _)) if *om != m.manifest.info.id => {
                    let s = Superseded {
                        source: id_of(&m.manifest.info.id),
                        name: b
                            .get(&["name"])
                            .map(|n| n.trim().trim_matches('\'').trim().to_string())
                            .unwrap_or_default(),
                        by: id_of(om),
                    };
                    // Same-name skins of one mod are one line.
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// Every add-on of `pack` as a source, in load order.
pub fn discover_addons(pack: &Pack) -> Vec<Result<AddonSource, SpeciesError>> {
    let base_len = pack
        .vanilla_res
        .section("characters")
        .map_or(0, |s| s.blocks.len());
    let (owner, mut per_mod) = replay(pack);
    let menu = menu_names(pack);
    let areas = areas(pack);
    let layers = pack.vfs.layers();
    let ids: BTreeMap<&str, String> = pack
        .mods
        .iter()
        .map(|m| {
            let (id, _) = source_id(&m.variant_origin, &m.manifest.info.id);
            (m.manifest.info.id.as_str(), id)
        })
        .collect();
    let name_of = |layer: usize| -> String {
        if layer < pack.bases {
            crate::variants::BASE.to_string()
        } else {
            pack.mods
                .get(layer - pack.bases)
                .and_then(|m| ids.get(m.manifest.info.id.as_str()).cloned())
                .unwrap_or_else(|| layers[layer].name.clone())
        }
    };

    let mut out = Vec::new();
    let mut names_seen: Vec<(String, String)> = Vec::new();
    for (mi, m) in pack.mods.iter().enumerate() {
        let layer = pack.bases + mi;
        let (id, stable_id) = source_id(&m.variant_origin, &m.manifest.info.id);
        let changes = per_mod.remove(&m.manifest.info.id).unwrap_or_default();
        let blocks: Vec<Block> = changes.iter().map(|(b, _)| b.clone()).collect();
        let res = as_source_res(&pack.merged.res, blocks);
        let own_names: BTreeSet<String> = changes.iter().filter_map(|(b, _)| block_id(b)).collect();
        let my_menu: Vec<String> = menu
            .iter()
            .filter(|n| own_names.contains(&crate::variants::canonical(n)))
            .fold(Vec::new(), |mut v, n| {
                if !v.iter().any(|x: &String| x.eq_ignore_ascii_case(n)) {
                    v.push(n.clone());
                }
                v
            });
        // Its own spelling of each file, for its own copy's bytes.
        let own: BTreeMap<String, String> = m
            .files
            .iter()
            .map(|f| (c2_vfs::key(f), f.clone()))
            .collect();
        let read = |file: &str| -> Option<Vec<u8>> {
            let k = c2_vfs::key(&format!("HUNTDAT/{}", model_key(file)));
            let spelled = own.get(&k)?;
            layers.get(layer)?.backend.read(spelled).ok()
        };
        let used: BTreeSet<String> = changes
            .iter()
            .filter_map(|(b, _)| b.get(&["file"]).map(model_key))
            .collect();
        let loose: Vec<String> = m
            .files
            .iter()
            .filter(|f| f.to_ascii_lowercase().ends_with(".car"))
            .filter_map(|f| {
                let k = c2_vfs::key(f);
                let rel = k.strip_prefix("huntdat/").unwrap_or(&k).to_string();
                (!used.contains(&rel) && !rel.contains("hunter")).then_some(f.clone())
            })
            .collect();
        let registry = match discover(&Source {
            id: &id,
            res: &res,
            menu: &my_menu,
            areas: &areas,
            loose_models: &loose,
            model: Some(&read),
        }) {
            Ok(r) => r,
            Err(e) => {
                out.push(Err(e));
                continue;
            }
        };
        let mut indices = Vec::new();
        let mut relations = Vec::new();
        for (i, (b, at)) in changes.iter().enumerate() {
            // Relationships matter for animals; a hunter's are the build's
            // own business (`merge_hunters`).
            if !super::HUNTABLE.contains(&super::ai_of(b)) {
                if owner
                    .get(at)
                    .is_some_and(|(om, oi)| *om == m.manifest.info.id && *oi == i)
                {
                    indices.push((i, *at));
                }
                continue;
            }
            match owner.get(at) {
                Some((om, oi)) if *om == m.manifest.info.id && *oi == i => indices.push((i, *at)),
                Some((om, _)) => relations.push(Relation::Superseded {
                    character: i,
                    by: ids.get(om.as_str()).cloned().unwrap_or_else(|| om.clone()),
                }),
                None => {}
            }
            if *at < base_len {
                let replaced = pack
                    .vanilla_res
                    .section("characters")
                    .and_then(|s| s.blocks.get(*at))
                    .and_then(block_id)
                    .unwrap_or_default();
                relations.push(Relation::Replaces {
                    character: i,
                    combined: *at,
                    replaced,
                });
            }
            if let Some(file) = b.get(&["file"]).map(model_key) {
                if let Some(r) = pack.vfs.resolve(&format!("HUNTDAT/{file}")) {
                    let mods: Vec<usize> = r
                        .providers
                        .iter()
                        .copied()
                        .filter(|&l| l >= pack.bases)
                        .collect();
                    if mods.len() > 1 || (mods.len() == 1 && mods[0] != layer) {
                        relations.push(Relation::SharedModel {
                            character: i,
                            file,
                            providers: r.providers.iter().map(|&l| name_of(l)).collect(),
                            winner: name_of(r.layer),
                        });
                    }
                }
            }
            let name = block_id(b).unwrap_or_default();
            let base_has = pack.vanilla_res.section("characters").is_some_and(|s| {
                s.blocks
                    .iter()
                    .enumerate()
                    .any(|(k, x)| k != *at && block_id(x).as_deref() == Some(&name))
            });
            if base_has {
                relations.push(Relation::SharedName {
                    character: i,
                    other: crate::variants::BASE.into(),
                });
            }
            for (other, n) in &names_seen {
                if *n == name && *other != id {
                    relations.push(Relation::SharedName {
                        character: i,
                        other: other.clone(),
                    });
                }
            }
        }
        for (b, _) in &changes {
            names_seen.push((id.clone(), block_id(b).unwrap_or_default()));
        }
        out.push(Ok(AddonSource {
            registry,
            stable_id,
            indices,
            relations,
        }));
    }
    out
}

/// Carries merge indices onto the game a build finally writes, where later
/// steps (a recipe's `skip`) may have removed characters. Those steps only
/// remove blocks and keep the order, so the kept blocks are matched in
/// order by name and file. Returns the moved pairs and the source
/// characters whose combined block is gone.
pub fn follow(
    indices: &[(usize, usize)],
    merged: &ResTxt,
    written: &ResTxt,
) -> (Vec<(usize, usize)>, Vec<usize>) {
    let blocks = |r: &ResTxt| -> Vec<(String, String)> {
        r.section("characters")
            .map(|s| s.blocks.as_slice())
            .unwrap_or_default()
            .iter()
            .map(|b| {
                (
                    block_id(b).unwrap_or_default(),
                    b.get(&["file"]).map(model_key).unwrap_or_default(),
                )
            })
            .collect()
    };
    let (before, after) = (blocks(merged), blocks(written));
    let mut moved: Vec<Option<usize>> = vec![None; before.len()];
    let mut j = 0;
    for (i, b) in before.iter().enumerate() {
        if after.get(j) == Some(b) {
            moved[i] = Some(j);
            j += 1;
        }
    }
    let mut kept = Vec::new();
    let mut lost = Vec::new();
    for &(c, at) in indices {
        match moved.get(at).copied().flatten() {
            Some(n) => kept.push((c, n)),
            None => lost.push(c),
        }
    }
    (kept, lost)
}

/// Two sources with one ID (a collision the build must not resolve
/// silently): `(id, how many)`.
pub fn id_collisions(sources: &[String]) -> Vec<(String, usize)> {
    let mut n: BTreeMap<&str, usize> = BTreeMap::new();
    for s in sources {
        *n.entry(s.as_str()).or_default() += 1;
    }
    n.into_iter()
        .filter(|(_, c)| *c > 1)
        .map(|(s, c)| (s.to_string(), c))
        .collect()
}

#[cfg(test)]
mod tests;
