//! Custom rarity (docs/SPECIES-VARIANTS.md §3.5, D5, D23, P7): the recipe's
//! weights (`[[settings.species.rarity]]`) checked, then mapped onto the
//! built game's characters for `SPECIES.TOML`. At hunt load every variant
//! of such a species keeps spawning by its own rules, and each spawn redraws
//! its skin from these weights on the herd's skin stream, so the species'
//! spawn events, counts and placement stay the source's; only skins differ.
//! A skin may then be met where or when the mod never put it (the launcher
//! says so). Each skin keeps its own stats.

use serde::{Deserialize, Serialize};

use super::packed::Packed;
use super::settings::{RarityChoice, Weights};

/// One distribution by combined character index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weight {
    pub index: usize,
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackedMap {
    pub area: u32,
    pub weights: Vec<Weight>,
}

/// A species' custom rarity in the built game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackedRarity {
    pub weights: Vec<Weight>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<PackedMap>,
}

impl PackedRarity {
    /// The distribution on map `area` (its own, else the species').
    pub fn on(&self, area: Option<u32>) -> &[Weight] {
        area.and_then(|a| self.maps.iter().find(|m| m.area == a))
            .map_or(&self.weights[..], |m| &m.weights[..])
    }
}

fn total_ok(w: &Weights) -> bool {
    (w.values().sum::<f64>() - 100.0).abs() < 0.01 && w.values().all(|v| *v >= 0.0)
}

/// What is wrong with `choices` (R13): each distribution must total 100,
/// with no negative weight. One message per wrong distribution, naming the
/// species and the map. Empty: fine.
pub fn check(choices: &[RarityChoice]) -> Vec<String> {
    let mut out = Vec::new();
    for c in choices {
        if !total_ok(&c.weights) {
            out.push(format!(
                "custom rarity of '{}': the weights total {} (they must total 100)",
                c.species,
                c.weights.values().sum::<f64>()
            ));
        }
        for m in &c.maps {
            if !total_ok(&m.weights) {
                out.push(format!(
                    "custom rarity of '{}' on map {}: the weights total {} (they must total 100)",
                    c.species,
                    m.area,
                    m.weights.values().sum::<f64>()
                ));
            }
        }
    }
    out
}

/// Maps `choices` onto `packed` (after skin entries are recorded): each
/// weight's variant ID to its combined character, a model-only skin to its
/// generated entry. A choice naming an ID its species does not have in the
/// game is left out with a note (the species keeps the source's rarity).
pub fn apply(packed: &mut Packed, choices: &[RarityChoice]) -> Vec<String> {
    let mut notes = Vec::new();
    for c in choices {
        let Some(sp) = packed
            .sources
            .iter_mut()
            .flat_map(|s| &mut s.species)
            .find(|s| s.id.0 == c.species)
        else {
            notes.push(format!("custom rarity of '{}': not in the game", c.species));
            continue;
        };
        let index_of = |id: &str| {
            sp.morphs
                .iter()
                .flat_map(|m| &m.variants)
                .find(|v| v.id.0 == id)
                .map(|v| v.index)
                .or_else(|| {
                    sp.models
                        .iter()
                        .find(|m| m.id.0 == id)
                        .and_then(|m| m.index)
                })
        };
        let map = |w: &Weights| -> Result<Vec<Weight>, String> {
            w.iter()
                .map(|(id, &weight)| {
                    index_of(id)
                        .map(|index| Weight { index, weight })
                        .ok_or_else(|| id.clone())
                })
                .collect()
        };
        let mapped = map(&c.weights).and_then(|weights| {
            let maps = c
                .maps
                .iter()
                .map(|m| {
                    map(&m.weights).map(|weights| PackedMap {
                        area: m.area,
                        weights,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(PackedRarity { weights, maps })
        });
        match mapped {
            Ok(r) => sp.rarity = Some(r),
            Err(id) => notes.push(format!(
                "custom rarity of '{}': '{id}' is not one of its skins in the game; the source's rarity is kept",
                c.species
            )),
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(weights: &[(&str, f64)]) -> RarityChoice {
        RarityChoice {
            species: "a:menu:x".into(),
            weights: weights.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
            maps: Vec::new(),
        }
    }

    #[test]
    fn distributions_must_total_100_and_name_the_map() {
        assert!(check(&[choice(&[("a:n.car", 90.0), ("a:alb.car", 10.0)])]).is_empty());
        assert_eq!(check(&[choice(&[("a:n.car", 90.0)])]).len(), 1);
        assert_eq!(
            check(&[choice(&[("a:n.car", 110.0), ("a:alb.car", -10.0)])]).len(),
            1
        );
        let mut c = choice(&[("a:n.car", 100.0)]);
        c.maps.push(MapWeights {
            area: 7,
            weights: [("a:n.car".to_string(), 50.0)].into(),
        });
        let e = check(&[c]);
        assert!(e.len() == 1 && e[0].contains("map 7"), "{e:?}");
    }

    use super::super::settings::MapWeights;

    #[test]
    fn a_map_has_its_own_distribution_else_the_species() {
        let r = PackedRarity {
            weights: vec![Weight {
                index: 1,
                weight: 100.0,
            }],
            maps: vec![PackedMap {
                area: 3,
                weights: vec![Weight {
                    index: 2,
                    weight: 100.0,
                }],
            }],
        };
        assert_eq!(r.on(Some(3))[0].index, 2);
        assert_eq!(r.on(Some(1))[0].index, 1);
        assert_eq!(r.on(None)[0].index, 1);
    }
}
