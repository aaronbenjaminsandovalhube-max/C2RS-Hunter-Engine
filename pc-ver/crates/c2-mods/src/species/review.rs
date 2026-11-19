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
    pub menu_slot: Option<usize>,
    /// Its default variant's ID (§3.6).
    pub default: String,
    pub variants: Vec<VariantReview>,
    /// Its model-only skins: `(ID, file, given an entry so it spawns)`.
    pub models: Vec<(String, String, bool)>,
}

impl SpeciesReview {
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
    /// In its species by the user's confirmation.
    pub confirmed: bool,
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
    Ok(Some(review(&packed, &res)))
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
                SpeciesReview {
                    id: sp.id.0.clone(),
                    name,
                    menu_slot: sp.menu_slot,
                    default: sp.default.0.clone(),
                    models: sp
                        .models
                        .iter()
                        .map(|m| (m.id.0.clone(), m.file.clone(), m.index.is_some()))
                        .collect(),
                    variants: sp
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
                            source_score: v.score,
                            built_score: blocks
                                .get(v.index)
                                .and_then(|b| b.get(&["basescore"]))
                                .map_or(0.0, |s| f64::from(c2_formats::res_txt::c_atof(s))),
                        })
                        .collect(),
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
