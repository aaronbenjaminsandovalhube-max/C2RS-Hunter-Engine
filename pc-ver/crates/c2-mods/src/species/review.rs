//! What a built game's species registry decided, for review in the
//! launcher (docs/SPECIES-VARIANTS.md D42): each source's species and
//! variants with the menu identity the built game gives them, and the
//! variant IDs lost since an earlier build (D21). The user's corrections go
//! into the recipe (`[settings.species]`) and act at the next build; this
//! only reads.

use std::path::Path;

use c2_formats::mee::MenuIdentity;
use c2_formats::res_txt::{Block, ResTxt};

use super::packed::Packed;
use super::rebind::Lost;

/// One built game's registry, as the launcher lists it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Review {
    pub sources: Vec<SourceReview>,
    /// Menu species a variant can be picked with: `(species ID, record
    /// name, combined slot)`, in slot order.
    pub menu_species: Vec<(String, String, usize)>,
    /// The built game's maps: `(number, name)`, for per-map weights.
    pub maps: Vec<(u32, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceReview {
    pub id: String,
    pub species: Vec<SpeciesReview>,
    pub lost: Vec<Lost>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpeciesReview {
    pub id: String,
    /// The record's and the Field Guide's name for it.
    pub name: String,
    /// Its source's own name for it (several species of a source may share
    /// one: Genesis's Troodon entries).
    pub own_name: String,
    pub menu_slot: Option<usize>,
    /// Its default variant's ID (§3.6).
    pub default: String,
    pub variants: Vec<VariantReview>,
    /// Its model-only skins: `(ID, file, given an entry so it spawns)`.
    pub models: Vec<(String, String, bool)>,
    /// The model-only skins given entries by default (a single-species
    /// add-on's, D44), not by the recipe.
    pub auto: Vec<String>,
    /// Left out of the game by the recipe (D53).
    pub unused: bool,
    /// Ambient wildlife or an aquatic animal (P12); none for a huntable.
    pub wild: Option<super::Wild>,
    /// The Variant manager's group by the game's rule, before a Field Guide
    /// class.
    pub category: super::category::Category,
    /// Its morphs (D1), each with its skins and their share of it in the
    /// mod's own split.
    pub morphs: Vec<MorphReview>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MorphReview {
    /// `<species>/<morph key>`: a weight key.
    pub id: String,
    /// Its label, else its raw key.
    pub label: String,
    /// `(variant ID, name, share of the morph)`.
    pub variants: Vec<(String, String, f64)>,
}

impl SpeciesReview {
    /// Whether a morph has two or more skins (sexes), so weighing by morph
    /// differs from weighing by skin.
    pub fn has_sexes(&self) -> bool {
        self.morphs.iter().any(|m| m.variants.len() >= 2)
    }

    /// What weighing by morph lists: each morph, then the model-only skins
    /// with an entry, as `(weight key, label)`.
    pub fn morph_rows(&self) -> Vec<(String, String)> {
        self.morphs
            .iter()
            .map(|m| {
                let split = if m.variants.len() >= 2 {
                    let parts: Vec<String> = m
                        .variants
                        .iter()
                        .map(|(_, name, share)| format!("{name} {:.0}%", share * 100.0))
                        .collect();
                    format!(" ({})", parts.join(", "))
                } else {
                    String::new()
                };
                (m.id.clone(), format!("{}{split}", m.label))
            })
            .chain(self.models.iter().filter(|m| m.2).map(|m| {
                let label = m.1.rsplit('/').next().unwrap_or(&m.1).to_string();
                (m.0.clone(), label)
            }))
            .collect()
    }

    /// Every skin custom rarity can weigh: its variants, then the model-only
    /// skins with an entry, as `(ID, label)`.
    pub fn skins(&self) -> Vec<(String, String)> {
        self.variants
            .iter()
            .map(|v| (v.id.clone(), v.name.clone()))
            .chain(self.models.iter().filter(|m| m.2).map(|m| {
                let label = m.1.rsplit('/').next().unwrap_or(&m.1).to_string();
                (m.0.clone(), label)
            }))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantReview {
    pub id: String,
    pub name: String,
    pub file: String,
    /// How the built game picks it.
    pub identity: MenuIdentity,
    /// In its species by the user's placement.
    pub confirmed: bool,
    /// Hidden in the Field Guide until found.
    pub secret: bool,
    /// Its identity before the registry changed it in this build (none:
    /// kept, or chosen by the recipe).
    pub before: Option<MenuIdentity>,
    /// The menu slot its source declares, when the recipe's identity
    /// answer picks it otherwise.
    pub declared: Option<usize>,
    /// The hunt-menu entry's name at that slot.
    pub declared_name: Option<String>,
    /// Its source's `basescore` (`S_v`).
    pub source_score: Option<f64>,
    /// Its `basescore` in the built game.
    pub built_score: f64,
}

/// Reads the registry of the built game in `huntdat` (its `SPECIES.TOML`
/// and `_RES.TXT`). `Ok(None)`: the build wrote no registry.
pub fn read(huntdat: &Path) -> Result<Option<Review>, String> {
    let Ok(text) = std::fs::read_to_string(huntdat.join("SPECIES.TOML")) else {
        return Ok(None);
    };
    let packed = Packed::parse(&text)?;
    let res = std::fs::read(huntdat.join("_RES.TXT")).map_err(|e| format!("_RES.TXT: {e}"))?;
    let res = ResTxt::parse(&String::from_utf8_lossy(&res)).map_err(|e| e.to_string())?;
    let mut out = review(&packed, &res);
    out.maps = maps(huntdat);
    Ok(Some(out))
}

/// `name` in `dir`, ignoring case.
fn find_ci(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
}

/// The built game's maps (`AREAS/AREAn.MAP`), named by the first line of
/// `MENU/TXT/AREAn.TXT` when it has one.
pub fn maps(huntdat: &Path) -> Vec<(u32, String)> {
    let Some(areas) = find_ci(huntdat, "AREAS") else {
        return Vec::new();
    };
    let text = find_ci(huntdat, "MENU").and_then(|m| find_ci(&m, "TXT"));
    (1..=99)
        .filter(|n| find_ci(&areas, &format!("AREA{n}.MAP")).is_some())
        .map(|n| {
            let name = text
                .as_deref()
                .and_then(|t| find_ci(t, &format!("AREA{n}.TXT")))
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|d| {
                    String::from_utf8_lossy(&d)
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| format!("Area {n}"));
            (n, name)
        })
        .collect()
}

/// A `menuSlot` value as an identity: its slot, -2 never picked, any
/// other negative roaming.
pub fn identity_of_slot(slot: i32) -> MenuIdentity {
    match slot {
        c2_formats::mee::MENU_SLOT_UNSELECTABLE => MenuIdentity::Unselectable,
        k if k >= 0 => MenuIdentity::Slot(k as usize),
        _ => MenuIdentity::Roaming,
    }
}

/// An identity as the `menuSlot` that gives it.
pub fn slot_of_identity(i: MenuIdentity) -> i32 {
    match i {
        MenuIdentity::Slot(k) => k as i32,
        MenuIdentity::Roaming => c2_formats::mee::MENU_SLOT_ROAMING,
        MenuIdentity::Unselectable => c2_formats::mee::MENU_SLOT_UNSELECTABLE,
    }
}

/// Whether character block `b` has a trophy spot: its own `tropinfo`, or a
/// `tropgroup` whose `trophytable` group has one (`c2_formats::mee`).
fn has_trophy_spot(b: &Block, res: &ResTxt) -> bool {
    if b.subs
        .iter()
        .any(|x| x.name.trim().eq_ignore_ascii_case("tropinfo"))
    {
        return true;
    }
    let Some(table) = res.section("trophytable") else {
        return false;
    };
    let groups: Vec<_> = table
        .subs
        .iter()
        .filter(|s| s.name.contains("trophygroup"))
        .collect();
    b.all("tropgroup")
        .map(c2_formats::res_txt::c_atoi)
        .any(|g| {
            usize::try_from(g)
                .ok()
                .and_then(|g| groups.get(g))
                .is_some_and(|s| s.block.subs.iter().any(|x| x.name.contains("tropinfo")))
        })
}

/// [`read`] from the parsed files.
pub fn review(packed: &Packed, res: &ResTxt) -> Review {
    let blocks: &[Block] = res.section("characters").map_or(&[], |s| &s.blocks);
    let mut out = Review::default();
    for s in &packed.sources {
        let species = s
            .species
            .iter()
            .map(|sp| {
                let name = sp.animal.clone().unwrap_or_else(|| sp.name.clone());
                if let Some(slot) = sp.menu_slot {
                    out.menu_species.push((sp.id.0.clone(), name.clone(), slot));
                }
                let variants: Vec<VariantReview> = sp
                    .morphs
                    .iter()
                    .flat_map(|m| &m.variants)
                    .map(|v| VariantReview {
                        id: v.id.0.clone(),
                        name: v.name.clone(),
                        file: v.file.clone(),
                        identity: blocks
                            .get(v.index)
                            .map_or(MenuIdentity::Roaming, super::identity::today_of),
                        confirmed: v.confirmed,
                        secret: v.secret,
                        before: v.before.map(identity_of_slot),
                        declared: v.declared,
                        declared_name: v.declared_name.clone(),
                        source_score: v.score,
                        built_score: blocks
                            .get(v.index)
                            .and_then(|b| b.get(&["basescore"]))
                            .map_or(0.0, |s| f64::from(c2_formats::res_txt::c_atof(s))),
                    })
                    .collect();
                let ai = sp
                    .morphs
                    .iter()
                    .flat_map(|m| &m.variants)
                    .find(|v| v.id == sp.default)
                    .and_then(|v| blocks.get(v.index))
                    .and_then(|b| b.get(&["ai"]))
                    .map_or(0, c2_formats::res_txt::c_atoi);
                let spot = sp
                    .morphs
                    .iter()
                    .flat_map(|m| &m.variants)
                    .filter_map(|v| blocks.get(v.index))
                    .any(|b| has_trophy_spot(b, res));
                let category = super::category::Category::of(
                    sp.wild,
                    ai,
                    &name,
                    spot || variants.iter().any(|v| v.built_score > 0.0),
                );
                SpeciesReview {
                    id: sp.id.0.clone(),
                    name,
                    own_name: sp.name.clone(),
                    menu_slot: sp.menu_slot,
                    default: sp.default.0.clone(),
                    models: sp
                        .models
                        .iter()
                        .map(|m| (m.id.0.clone(), m.file.clone(), m.index.is_some()))
                        .collect(),
                    auto: sp
                        .models
                        .iter()
                        .filter(|m| m.auto && m.index.is_some())
                        .map(|m| m.id.0.clone())
                        .collect(),
                    unused: sp.unused,
                    wild: sp.wild,
                    category,
                    morphs: sp
                        .morphs
                        .iter()
                        .map(|m| {
                            let split = super::weights::sex_split(m);
                            MorphReview {
                                id: m.id.0.clone(),
                                label: m.label.clone().unwrap_or_else(|| m.key.clone()),
                                variants: m
                                    .variants
                                    .iter()
                                    .zip(split)
                                    .map(|(v, (_, share))| (v.id.0.clone(), v.name.clone(), share))
                                    .collect(),
                            }
                        })
                        .collect(),
                    variants,
                }
            })
            .collect();
        out.sources.push(SourceReview {
            id: s.id.clone(),
            species,
            lost: s.lost.clone(),
        });
    }
    out.menu_species.sort_by_key(|(_, _, slot)| *slot);
    out
}

#[cfg(test)]
mod tests {
    use super::super::packed::{pack, record_names, Mapping};
    use super::super::{discover, Source};
    use super::*;

    #[test]
    fn a_built_game_is_listed_with_its_identities() {
        let res = ResTxt::parse(
            "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
             {\n name = 'Stegosaurus (F)'\n file = 'stego_f.car'\n ai = 10\n callNo = 0\n}\n\
             {\n name = 'Raptor'\n file = 'raptor.car'\n ai = 13\n menuSlot = -1\n}\n\
             {\n name = 'Troodon'\n file = 'troodon.car'\n ai = 13\n callNo = 0\n menuSlot = -2\n}\n}\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let menu = ["Stegosaurus".to_string()];
        let reg = discover(&Source {
            id: "base",
            res: &res,
            menu: &menu,
            areas: &[1],
            loose_models: &[],
            model: None,
        })
        .unwrap_or_else(|e| panic!("{e}"));
        let (mut p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
        record_names(&mut p, &res, &menu);
        let r = review(&p, &res);
        let ident = |name: &str| {
            r.sources[0]
                .species
                .iter()
                .flat_map(|s| &s.variants)
                .find(|v| v.name == name)
                .map(|v| v.identity)
        };
        assert_eq!(ident("Stegosaurus (F)"), Some(MenuIdentity::Slot(0)));
        assert_eq!(ident("Raptor"), Some(MenuIdentity::Roaming));
        assert_eq!(ident("Troodon"), Some(MenuIdentity::Unselectable));
        assert_eq!(
            r.menu_species,
            [(
                "base:menu:stegosaurus".to_string(),
                "Stegosaurus".to_string(),
                0
            )]
        );
    }
}
