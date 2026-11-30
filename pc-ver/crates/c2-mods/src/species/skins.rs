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
    /// The species it is a skin of, or its own entry's species
    /// (`<source>:own:<model key>`).
    pub species: SpeciesId,
    /// The model, under `HUNTDAT/`.
    pub file: String,
    /// The new character's index in the built game.
    pub index: usize,
    /// Given by default (a single-species source), not by a confirmation.
    pub auto: bool,
    /// An entry of its own (D53) under this name: it spawns by the copied
    /// rules and roams, rather than drawing from the species' spawns.
    pub own: Option<String>,
}

/// A model-only skin to give an entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    /// Its source (where its model file is).
    pub source: String,
    pub id: VariantId,
    pub key: String,
    /// The species it is listed in, or its own entry's.
    pub species: SpeciesId,
    /// The species whose default entry is copied (a merge's first member
    /// for a merge, which the game files don't know).
    pub template: SpeciesId,
    pub auto: bool,
    /// Its own entry's name.
    pub own: Option<String>,
}

/// A species to copy from: a merge's first member, else itself.
fn template(settings: &SpeciesSettings, species: &str) -> SpeciesId {
    SpeciesId(
        settings
            .merge_of(species)
            .and_then(|m| m.species.first())
            .map_or(species, String::as_str)
            .to_string(),
    )
}

/// The model-only skins to give entries: each placed in a species (of any
/// source), each given its own entry with a template (`like`), and, unless
/// the recipe answers otherwise, each of a source with one huntable
/// species.
pub fn chosen(registries: &[&Registry], settings: &SpeciesSettings) -> Vec<Pick> {
    use super::settings::Entry;
    let mut out = Vec::new();
    for reg in registries {
        for c in &reg.candidates {
            let Candidate::ModelOnly { file } = c else {
                continue;
            };
            let id = model_only_id(&reg.source, file);
            let key = model_key(file);
            let (species, tpl, auto, own) = match settings.entry_of(&id) {
                Some(Entry::Species(sp)) => {
                    (SpeciesId(sp.clone()), template(settings, &sp), false, None)
                }
                Some(Entry::Own) => {
                    let Some(choice) = settings.skin_of(&id) else {
                        continue;
                    };
                    let Some(like) = &choice.like else { continue };
                    let name = choice.name.clone().unwrap_or_else(|| {
                        key.rsplit('/')
                            .next()
                            .unwrap_or(&key)
                            .trim_end_matches(".car")
                            .to_string()
                    });
                    (
                        SpeciesId(format!("{}:own:{key}", reg.source)),
                        template(settings, like),
                        false,
                        Some(name),
                    )
                }
                Some(Entry::Unused | Entry::Pending) => continue,
                // Ambient and aquatic species don't count: an add-on's
                // own wildlife leaves its one dinosaur alone.
                None => {
                    let mut hunt = reg
                        .species
                        .iter()
                        .filter(|s| !matches!(s.kind, super::Kind::Wild(_)));
                    match (hunt.next(), hunt.next()) {
                        (Some(only), None) => (only.id.clone(), only.id.clone(), true, None),
                        _ => continue,
                    }
                }
            };
            out.push(Pick {
                source: reg.source.clone(),
                id: VariantId(id),
                key,
                species,
                template: tpl,
                auto,
                own,
            });
        }
    }
    out
}

/// Appends to `res` (the built game) a copy of each pick's template
/// species' default entry with the skin's model; `packed` maps the default
/// variants onto `res`, and `exists` says whether a `HUNTDAT/` file is in
/// the game. An own entry also takes its name and roams. Returns the skins
/// given entries and a note for each left out.
pub fn generate(
    packed: &Packed,
    chosen: &[Pick],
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
    for pick in chosen {
        let (id, species) = (&pick.id, &pick.template);
        let Some(sp) = packed
            .sources
            .iter()
            .flat_map(|s| &s.species)
            .find(|s| s.id == *species)
        else {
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
        let prefix = packed
            .sources
            .iter()
            .find(|s| s.id == pick.source)
            .and_then(|s| s.prefix.as_ref());
        let file = match prefix {
            Some(p) => format!("{p}/{}", pick.key),
            None => pick.key.clone(),
        };
        if !exists(&file) {
            notes.push(format!("skin {id}: model {file} is not in the game"));
            continue;
        }
        let Some(mut b) = chars.blocks.get(default.index).cloned() else {
            continue;
        };
        set_model(&mut b, &file);
        if let Some(name) = &pick.own {
            set_key(&mut b, "name", &format!("'{name}'"));
            set_key(
                &mut b,
                "menuSlot",
                &c2_formats::mee::MENU_SLOT_ROAMING.to_string(),
            );
        }
        out.push(Generated {
            id: id.clone(),
            species: pick.species.clone(),
            file,
            index: chars.blocks.len(),
            auto: pick.auto,
            own: pick.own.clone(),
        });
        chars.blocks.push(b);
    }
    (out, notes)
}

/// Sets `key` among `b`'s own keys (replacing one there).
fn set_key(b: &mut Block, key: &str, value: &str) {
    match b
        .entries
        .iter_mut()
        .find(|e| e.key.eq_ignore_ascii_case(key))
    {
        Some(e) => e.value = value.into(),
        None => b.entries.push(c2_formats::res_txt::Entry {
            key: key.into(),
            value: value.into(),
        }),
    }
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
    set_key(b, "file", &format!("'{file}'"));
}

/// Records `generated` in `packed`: each as a model-only skin of its
/// species (added if a placement did not already list it) with its
/// character index, or, for an own entry, as a species of its own in its
/// source.
pub fn record(packed: &mut Packed, generated: &[Generated]) {
    use super::packed::{PackedMorph, PackedSpecies, PackedVariant};
    for g in generated {
        if let Some(name) = &g.own {
            let Some(src) = packed.sources.iter_mut().find(|s| s.id == g.id.source()) else {
                continue;
            };
            if src.species.iter().any(|s| s.id == g.species) {
                continue;
            }
            let key = g
                .file
                .rsplit('/')
                .next()
                .unwrap_or(&g.file)
                .trim_end_matches(".car")
                .to_string();
            src.species.push(PackedSpecies {
                id: g.species.clone(),
                slot: None,
                category: None,
                name: name.clone(),
                default: g.id.clone(),
                morphs: vec![PackedMorph {
                    id: super::MorphId::new(&g.species, &key),
                    key,
                    key_from: super::KeyFrom::VariantId,
                    label: None,
                    variants: vec![PackedVariant {
                        id: g.id.clone(),
                        index: g.index,
                        source_index: g.index,
                        name: name.clone(),
                        file: g.file.clone(),
                        sex: None,
                        weak_id: false,
                        token: super::trophy_token(&g.id),
                        aliases: Vec::new(),
                        score: None,
                        links: Vec::new(),
                        confirmed: true,
                        secret: false,
                        before: None,
                        declared: None,
                        declared_name: None,
                        menu: None,
                    }],
                }],
                animal: None,
                menu_slot: None,
                models: Vec::new(),
                rarity: None,
                wild: None,
                named: Some(name.clone()),
                unused: false,
                guide: None,
            });
            continue;
        }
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
                secret: false,
            }),
        }
    }
}

#[cfg(test)]
mod tests;
