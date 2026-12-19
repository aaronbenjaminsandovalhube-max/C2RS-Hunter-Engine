//! The species registry (docs/SPECIES-VARIANTS.md §3): which characters of
//! one source are one species, its morphs and subvariants, each variant's
//! stable identity, the source's own rules and scores, and grouping
//! candidates the user may confirm later.
//!
//! **Shadow mode (§5).** The registry is built and reported only. Menus,
//! spawning, records, trophies and saves keep reading the existing paths;
//! nothing here changes a character, a name or the character order.
//!
//! Grouping stays inside one source and rests on what the source declares
//! (§3.4): S1 menu binding, S2 slot condition, S3 shared selection. Same
//! names, rigs, models or spawn slots across sources never group anything.

pub mod addon;
pub mod category;
pub mod cautions;
pub mod confirm;
pub mod convert;
pub mod cooked;
pub mod estimates;
mod facts;
mod group;
pub mod guide_class;
pub mod identity;
mod ids;
pub mod links;
mod morph;
pub mod orphans;
pub mod packed;
pub mod pipeline;
pub mod placement;
pub mod preview;
pub mod radar;
pub mod rarity;
pub mod rebind;
pub mod report;
pub mod review;
pub mod score;
pub mod scores;
pub mod settings;
pub mod skins;
pub mod source;
pub mod weights;

use c2_formats::res_txt::{c_atoi, Block, ResTxt};

pub use facts::{links, Cell, LinkKind, ScoreFacts, SourceLink};
pub use ids::{disk_key, is_placeholder, model_key, trophy_token, MorphId, SpeciesId, VariantId};
pub use morph::{KeyFrom, Sex};

/// Huntable land animals have AI 10 to 29 (as `variants::catalog`).
const HUNTABLE: std::ops::Range<i32> = 10..30;

/// An animal outside the huntables the registry also keeps (D8, P12):
/// ambient wildlife (AI 1 to 9) and a dialect game's waders and swimmers
/// (AI 30 to 34: brachiosaurs, fish, Mosasaurus, Ichthyornis; its land
/// brachiosaur and anything later stay out, as on the consoles). They get
/// species, skins, rarity, links and record names, never a menu identity.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Wild {
    Ambient,
    Aquatic,
}

impl Wild {
    pub fn of(ai: i32) -> Option<Self> {
        match ai {
            1..=9 => Some(Wild::Ambient),
            30..=34 => Some(Wild::Aquatic),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Wild::Ambient => "ambient",
            Wild::Aquatic => "aquatic",
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SpeciesError {
    /// Two characters of one source end with the same ID (§3.2). Never
    /// resolved silently.
    #[error("source '{origin}': characters {first} and {second} both have ID {id}")]
    Collision {
        origin: String,
        id: VariantId,
        first: String,
        second: String,
    },
    #[error("source '{origin}': menu entries {first} and {second} share the name '{name}'")]
    MenuNameTwice {
        origin: String,
        name: String,
        first: usize,
        second: usize,
    },
}

/// One source as the registry reads it: its own files, never the combined
/// game's.
pub struct Source<'a> {
    /// The recipe source ID (`base`, a standalone ID, an add-on ID).
    pub id: &'a str,
    /// The source's own `_RES.TXT`.
    pub res: &'a ResTxt,
    /// Its huntable menu names in slot order (slot `i` = `menu[i]`).
    pub menu: &'a [String],
    /// Area numbers it has maps for (eligibility, `Hunt::area`).
    pub areas: &'a [u32],
    /// Model files (HUNTDAT-relative) no character names: `ModelOnly`
    /// candidates (§3.4).
    pub loose_models: &'a [String],
    /// Reads a model by its `file` value, for fingerprints and rig evidence.
    pub model: Option<ModelReader<'a>>,
}

/// Reads a model's bytes by its `file` value.
pub type ModelReader<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// The registry of one source.
#[derive(Debug, Clone, PartialEq)]
pub struct Registry {
    pub source: String,
    /// A Modder's Edition dialect game (decimal scores, spawn tables).
    pub dialect: bool,
    /// Every `characters` block, in source order.
    pub characters: Vec<CharacterInfo>,
    pub species: Vec<SpeciesEntry>,
    pub candidates: Vec<Candidate>,
    /// Menu entries no character binds to: `(slot, name)`.
    pub unbound_menu: Vec<(usize, String)>,
    /// Where a combine put each character: `(index in `characters`, index in
    /// the combined game)`, by the combiner's own provenance. Set by a build
    /// that combined this source as a standalone; none otherwise.
    pub combined: Option<Vec<(usize, usize)>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CharacterInfo {
    pub id: VariantId,
    /// The ID rests on source order (`#n`, §3.2).
    pub weak_id: bool,
    /// As the block writes it (unquoted).
    pub name: String,
    pub ai: i32,
    pub huntable: bool,
    /// Change detection only, never identity: the block and the model bytes.
    pub fingerprint: u64,
    /// The model's topology (vertices, faces, frames per animation), when
    /// the model could be read. Supporting evidence only.
    pub rig: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Bound to a menu slot of its source.
    Menu { slot: usize },
    /// No menu slot picks it.
    Roaming,
    /// Ambient wildlife or an aquatic animal (P12).
    Wild(Wild),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpeciesEntry {
    pub id: SpeciesId,
    pub kind: Kind,
    /// The source's menu name, or the default variant's name for a roamer.
    pub display_name: String,
    pub ai: i32,
    /// A roamer's menu slot declared by its source through `radar` marks
    /// (a category entry such as "Large Carnivores"): identity only, never
    /// a species binding.
    pub category: Option<usize>,
    pub morphs: Vec<Morph>,
    /// §3.6.
    pub default: VariantId,
    pub grouping: Grouping,
}

impl SpeciesEntry {
    /// Every variant, morph by morph.
    pub fn variants(&self) -> impl Iterator<Item = &VariantEntry> {
        self.morphs.iter().flat_map(|m| &m.subvariants)
    }

    pub fn variant(&self, id: &VariantId) -> Option<&VariantEntry> {
        self.variants().find(|v| &v.id == id)
    }

    pub fn default_variant(&self) -> Option<&VariantEntry> {
        self.variant(&self.default)
    }

    /// What `v` is compared with (§3.8): the default morph's subvariant of
    /// the same sex when there is one (male with male), else the default.
    pub fn comparison_base(&self, v: &VariantEntry) -> Option<&VariantEntry> {
        let default = self.default_variant()?;
        let morph = self
            .morphs
            .iter()
            .find(|m| m.subvariants.iter().any(|s| s.id == self.default))?;
        Some(
            v.sex
                .and_then(|sex| morph.subvariants.iter().find(|s| s.sex == Some(sex)))
                .unwrap_or(default),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Morph {
    pub id: MorphId,
    /// A raw identifier: the file-name residue or the variant's model stem.
    pub key: String,
    /// Where the key came from. A file-pattern key is a suggestion, not a
    /// fact about the animal.
    pub key_from: KeyFrom,
    /// A user-defined display label; none until the user names it.
    pub label: Option<String>,
    pub subvariants: Vec<VariantEntry>,
}

impl Morph {
    /// The user's label, else the raw key.
    pub fn display(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.key)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantEntry {
    pub id: VariantId,
    /// Index in the source's `characters` section.
    pub character: usize,
    pub name: String,
    pub sex: Option<Sex>,
    pub weak_id: bool,
    /// The `file` value as written.
    pub model: String,
    /// Why it belongs to its species (empty for a lone roamer).
    pub binding: Vec<Evidence>,
    /// Supporting evidence against the species' default (never sufficient).
    pub support: Vec<Support>,
    /// The source's spawn and pack links, read only.
    pub rules: Vec<SourceLink>,
    /// Where the source's tables can spawn it; `None` when it has no spawn
    /// tables (placed the original way).
    pub eligible: Option<Vec<Cell>>,
    pub score: ScoreFacts,
    pub fingerprint: u64,
    pub trophy_token: u64,
    /// The block with no area, time or slot condition applied.
    pub unpicked: Block,
    /// The block with its species' slot picked (menu species only).
    pub picked: Option<Block>,
}

/// Evidence the source declares (any one confirms a group).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evidence {
    /// S1: `callNo` (or `menuSlot`) names the slot, and the name is the
    /// menu name (optionally with a sex suffix).
    MenuBinding { slot: usize },
    /// S2: an `overwrite`/`addition charN` for a slot S1 binds to a
    /// same-name character.
    SlotCondition { slot: usize },
    /// S3: same name and the same pack group, or the same spawn group under
    /// the same condition.
    SharedSelection {
        kind: LinkKind,
        group: usize,
        condition: String,
    },
    /// The only character with the menu name, without S1 (original-engine
    /// games): binds the menu entry, never a group.
    NameOnly,
}

/// Evidence that supports a grouping but never makes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Support {
    /// The block is identical apart from file, score and radar colour.
    SameRulesApartFromSkin,
    /// The model file names share a stem.
    FilePattern,
    /// Purple radar (165, 0, 200), a rare-skin convention.
    RareRadar,
    /// The models have the same topology and animation frames.
    SameRig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grouping {
    Single,
    Confirmed { evidence: Vec<Evidence> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Candidate {
    /// Same name and AI as `species`, without S1-S3. Needs the user's
    /// confirmation; until then it stays its own species.
    Probable {
        species: SpeciesId,
        variant: VariantId,
        support: Vec<Support>,
    },
    /// A model file with no entry (a skin a readme may describe).
    ModelOnly { file: String },
}

/// The registry of `src`.
pub fn discover(src: &Source<'_>) -> Result<Registry, SpeciesError> {
    let blocks: &[Block] = src.res.section("characters").map_or(&[], |s| &s.blocks);
    let chars: Vec<group::Char> = blocks
        .iter()
        .enumerate()
        .map(|(i, b)| group::Char::read(i, b))
        .collect();
    let assigned = ids::assign(
        src.id,
        &chars
            .iter()
            .map(|c| ids::IdInput {
                key: c.key.clone(),
                area_model: c.area_model.clone(),
                name: c.canon.clone(),
            })
            .collect::<Vec<_>>(),
    )
    .map_err(|(a, b, id)| SpeciesError::Collision {
        origin: src.id.into(),
        id,
        first: describe(&chars[a]),
        second: describe(&chars[b]),
    })?;
    let mut seen = std::collections::BTreeMap::new();
    for (slot, name) in src.menu.iter().enumerate() {
        if let Some(first) = seen.insert(crate::variants::canonical(name), slot) {
            return Err(SpeciesError::MenuNameTwice {
                origin: src.id.into(),
                name: name.clone(),
                first,
                second: slot,
            });
        }
    }

    let models: Vec<Option<Vec<u8>>> = chars
        .iter()
        .map(|c| src.model.and_then(|read| read(&c.file)))
        .collect();
    let characters: Vec<CharacterInfo> = chars
        .iter()
        .zip(&assigned)
        .zip(&models)
        .map(|((c, a), m)| CharacterInfo {
            id: a.id.clone(),
            weak_id: a.weak,
            name: c.name.clone(),
            ai: c.ai,
            huntable: HUNTABLE.contains(&c.ai),
            fingerprint: fingerprint(&blocks[c.index], m.as_deref()),
            rig: m.as_deref().and_then(rig),
        })
        .collect();

    let dialect = c2_formats::mee::is_dialect(src.res);
    let grouped = group::group(&chars, src.menu);
    let mut elig = facts::Eligibility::new(src.res, src.areas, dialect);
    let mut species = Vec::new();
    for d in &grouped.species {
        let slot = match d.kind {
            Kind::Menu { slot } => Some(slot),
            Kind::Roaming | Kind::Wild(_) => None,
        };
        // Eligibility and the picked score read the source's own tables:
        // "picked" is the species' menu slot, or the category slot its
        // `radar` marks declare (the engine's reading, `mee::menu_slot`).
        // Recipe answers do not change either.
        let pick = slot.or(d.category);
        let mut variants: Vec<VariantEntry> = d
            .members
            .iter()
            .map(|(i, binding)| {
                let c = &chars[*i];
                let raw = &blocks[*i];
                let (unpicked, picked) = facts::contexts(raw, pick);
                VariantEntry {
                    id: assigned[*i].id.clone(),
                    character: *i,
                    name: c.name.clone(),
                    sex: c.sex,
                    weak_id: assigned[*i].weak,
                    model: c.file.clone(),
                    binding: binding.clone(),
                    support: Vec::new(),
                    rules: c.links.clone(),
                    eligible: elig.cells(*i, raw, pick),
                    score: ScoreFacts::read(raw, &unpicked, picked.as_ref()),
                    fingerprint: characters[*i].fingerprint,
                    trophy_token: trophy_token(&assigned[*i].id),
                    unpicked,
                    picked,
                }
            })
            .collect();
        let default = default_of(&variants, slot);
        let Some(d_index) = variants.iter().position(|v| v.id == default) else {
            continue;
        };
        let d_char = variants[d_index].character;
        for v in &mut variants {
            if v.character != d_char {
                v.support = group::support(&chars, &characters, blocks, d_char, v.character);
            }
        }
        let id = match d.kind {
            Kind::Menu { .. } => {
                SpeciesId::menu(src.id, &crate::variants::canonical(&d.display_name))
            }
            Kind::Roaming => SpeciesId::roaming(&default),
            Kind::Wild(w) => SpeciesId::wild(w, &default),
        };
        let evidence: Vec<Evidence> = variants
            .iter()
            .flat_map(|v| v.binding.iter().cloned())
            .filter(|e| *e != Evidence::NameOnly)
            .fold(Vec::new(), |mut all, e| {
                if !all.contains(&e) {
                    all.push(e);
                }
                all
            });
        let grouping = if variants.len() > 1 {
            Grouping::Confirmed { evidence }
        } else {
            Grouping::Single
        };
        species.push(SpeciesEntry {
            morphs: morph::morphs(&id, variants),
            id,
            kind: d.kind,
            display_name: d.display_name.clone(),
            ai: chars[d_char].ai,
            category: d.category,
            default,
            grouping,
        });
    }

    let mut candidates: Vec<Candidate> = grouped
        .probable
        .iter()
        // Spawns only on areas the game lacks: never seen, nothing to place.
        .filter(|p| !facts::only_on_missing_areas(&chars[p.character].links, src.areas))
        .filter_map(|p| {
            let target = species.get(p.species)?;
            let d = target.default_variant()?.character;
            Some(Candidate::Probable {
                species: target.id.clone(),
                variant: assigned[p.character].id.clone(),
                support: group::support(&chars, &characters, blocks, d, p.character),
            })
        })
        .collect();
    let mut used = std::collections::BTreeSet::new();
    for b in blocks {
        files(b, &mut used);
    }
    for f in src.loose_models {
        if is_non_species(f) {
            continue;
        }
        if !used.contains(&disk_key(f)) {
            candidates.push(Candidate::ModelOnly { file: f.clone() });
        }
    }
    Ok(Registry {
        source: src.id.into(),
        dialect,
        characters,
        species,
        candidates,
        unbound_menu: grouped.unbound_menu,
        combined: None,
    })
}

/// A loose model that is no animal: the player's hunters or a `blank.car`
/// placeholder a source replaces per area.
fn is_non_species(file: &str) -> bool {
    let key = disk_key(file);
    key.starts_with("hunters/") || is_placeholder(&key)
}

/// Every `file` a block names, its conditions' too, as model keys.
fn files(b: &Block, out: &mut std::collections::BTreeSet<String>) {
    for f in b.all("file") {
        out.insert(disk_key(f));
    }
    for s in &b.subs {
        files(&s.block, out);
    }
}

fn describe(c: &group::Char) -> String {
    format!("#{} '{}' ({})", c.index, c.name, c.file)
}

/// §3.6: the first S1-bound variant whose links are active when its slot is
/// picked, else the first S1-bound one, else the first in source order.
fn default_of(variants: &[VariantEntry], slot: Option<usize>) -> VariantId {
    let s1 = |v: &&VariantEntry| {
        slot.is_some_and(|k| v.binding.contains(&Evidence::MenuBinding { slot: k }))
    };
    let active = |v: &&VariantEntry| {
        v.eligible
            .as_ref()
            .is_none_or(|cells| cells.iter().any(|c| c.picked))
    };
    variants
        .iter()
        .filter(s1)
        .find(active)
        .or_else(|| variants.iter().find(s1))
        .or_else(|| variants.first())
        .map(|v| v.id.clone())
        .unwrap_or_else(|| VariantId(String::new()))
}

/// A model's topology as a hash: vertex and face counts, and each
/// animation's frame count.
fn rig(data: &[u8]) -> Option<u64> {
    let car = c2_formats::car::parse(data).ok()?;
    let mut parts: Vec<u8> = Vec::new();
    for n in [car.mesh.vertices.len(), car.mesh.faces.len()]
        .into_iter()
        .chain(car.animations.iter().map(|a| a.frames))
    {
        parts.extend_from_slice(&(n as u64).to_le_bytes());
    }
    Some(ids::fnv(&[&parts]))
}

/// Change detection: the block apart from its top-level `file` (a moved
/// model changes the ID, not the content), and the model bytes.
fn fingerprint(b: &Block, model: Option<&[u8]>) -> u64 {
    let mut b = b.clone();
    b.entries
        .retain(|e| !e.key.trim().eq_ignore_ascii_case("file"));
    ids::fnv(&[
        c2_formats::res_txt::write_block(&b).as_bytes(),
        model.unwrap_or_default(),
    ])
}

/// The top-level `ai` of a raw block (0 when absent).
fn ai_of(b: &Block) -> i32 {
    b.get(&["ai"]).map_or(0, c_atoi)
}

#[cfg(test)]
mod mapping_tests;
#[cfg(test)]
mod tests;
