//! Weights by skin or by morph (docs/SPECIES-VARIANTS.md D1, §3.5): a
//! custom rarity or a link weighs skins by variant ID, model-only skins by
//! their ID, and morphs by morph ID (`<species>/<morph key>`). A morph's
//! weight is split over its subvariants by the source's own split, so a
//! Genesis morph keeps the mod's male/female ratio.

use super::packed::{PackedMorph, PackedSpecies};
use super::rarity::Weight;
use super::settings::Weights;

/// Each subvariant's share of its morph, in the mod's own proportion: the
/// sum of its unconditioned spawn and pack ratios, else of all its links,
/// else equal shares. Shares total 1.
pub fn sex_split(m: &PackedMorph) -> Vec<(usize, f64)> {
    let sum = |plain: bool| -> Vec<f64> {
        m.variants
            .iter()
            .map(|v| {
                v.links
                    .iter()
                    .filter(|l| !plain || l.condition.is_empty())
                    .map(|l| f64::from(l.ratio.max(0.0)))
                    .sum()
            })
            .collect()
    };
    let n = m.variants.len().max(1) as f64;
    let mut parts = sum(true);
    if parts.iter().sum::<f64>() <= 0.0 {
        parts = sum(false);
    }
    let total: f64 = parts.iter().sum();
    m.variants
        .iter()
        .zip(parts)
        .map(|(v, p)| {
            let share = if total > 0.0 { p / total } else { 1.0 / n };
            (v.index, share)
        })
        .collect()
}

/// What is wrong with a distribution's keys.
#[derive(Debug, Clone, PartialEq)]
pub enum Bad {
    /// No skin or morph of these species has the ID.
    Unknown(String),
    /// A morph and one of its own subvariants are both weighed.
    Twice(String),
}

impl Bad {
    pub fn text(&self) -> String {
        match self {
            Bad::Unknown(id) => format!("'{id}' is not one of its skins or morphs in the game"),
            Bad::Twice(id) => format!("morph '{id}' is weighed along with one of its own skins"),
        }
    }
}

/// `w` by combined character index over `species`: a skin's weight as
/// given, a morph's split by [`sex_split`].
pub fn expand(species: &[&PackedSpecies], w: &Weights) -> Result<Vec<Weight>, Bad> {
    let mut out: Vec<Weight> = Vec::new();
    for (key, &weight) in w {
        let variant = species
            .iter()
            .flat_map(|sp| sp.morphs.iter().flat_map(|m| &m.variants))
            .find(|v| v.id.0 == *key)
            .map(|v| v.index);
        let model = || {
            species
                .iter()
                .flat_map(|sp| &sp.models)
                .find(|m| m.id.0 == *key)
                .and_then(|m| m.index)
        };
        if let Some(index) = variant.or_else(model) {
            out.push(Weight { index, weight });
            continue;
        }
        let morph = species
            .iter()
            .flat_map(|sp| &sp.morphs)
            .find(|m| m.id.0 == *key)
            .ok_or_else(|| Bad::Unknown(key.clone()))?;
        if morph.variants.iter().any(|v| w.contains_key(&v.id.0)) {
            return Err(Bad::Twice(key.clone()));
        }
        out.extend(sex_split(morph).into_iter().map(|(index, share)| Weight {
            index,
            weight: weight * share,
        }));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::facts::{LinkKind, SourceLink};
    use super::super::morph::{KeyFrom, Sex};
    use super::super::packed::{PackedMorph, PackedSpecies, PackedVariant};
    use super::super::{MorphId, SpeciesId, VariantId};
    use super::*;

    fn link(condition: &str, ratio: f32) -> SourceLink {
        SourceLink {
            condition: condition.into(),
            kind: LinkKind::Spawn,
            group: Some(0),
            ratio,
        }
    }

    fn variant(id: &str, index: usize, sex: Sex, links: Vec<SourceLink>) -> PackedVariant {
        PackedVariant {
            id: VariantId(id.into()),
            index,
            source_index: index,
            name: id.into(),
            file: id.into(),
            sex: Some(sex),
            weak_id: false,
            token: index as u64,
            aliases: Vec::new(),
            score: None,
            links,
            confirmed: false,
            secret: false,
            before: None,
            declared: None,
            declared_name: None,
            menu: None,
        }
    }

    fn species() -> PackedSpecies {
        let morph = |key: &str, f: PackedVariant, m: PackedVariant| PackedMorph {
            id: MorphId(format!("g:menu:stego/{key}")),
            key: key.into(),
            key_from: KeyFrom::FilePattern,
            label: None,
            variants: vec![f, m],
        };
        PackedSpecies {
            id: SpeciesId("g:menu:stego".into()),
            slot: Some(0),
            category: None,
            name: "Stegosaurus".into(),
            default: VariantId("g:stego_f.car".into()),
            morphs: vec![
                morph(
                    "stego",
                    variant("g:stego_f.car", 1, Sex::Female, vec![link("", 0.75)]),
                    variant("g:stego_m.car", 2, Sex::Male, vec![link("", 0.75)]),
                ),
                morph(
                    "moj",
                    // Only conditioned links: those decide, 3 to 1.
                    variant(
                        "g:stego_mojf.car",
                        3,
                        Sex::Female,
                        vec![link("overwrite char0", 0.75)],
                    ),
                    variant(
                        "g:stego_mojm.car",
                        4,
                        Sex::Male,
                        vec![link("overwrite char0", 0.25)],
                    ),
                ),
            ],
            animal: Some("Stegosaurus".into()),
            menu_slot: Some(0),
            models: Vec::new(),
            rarity: None,
            wild: None,
            named: None,
            unused: false,
            guide: None,
        }
    }

    #[test]
    fn a_morph_keeps_the_mods_sex_split() {
        let sp = species();
        let w: Weights = [
            ("g:menu:stego/stego".to_string(), 60.0),
            ("g:menu:stego/moj".to_string(), 40.0),
        ]
        .into();
        let got = expand(&[&sp], &w).unwrap_or_else(|e| panic!("{e:?}"));
        let by: Vec<(usize, f64)> = got.iter().map(|w| (w.index, w.weight)).collect();
        assert_eq!(by, [(3, 30.0), (4, 10.0), (1, 30.0), (2, 30.0)]);
    }

    #[test]
    fn skins_and_morphs_mix_but_never_overlap() {
        let sp = species();
        let mixed: Weights = [
            ("g:menu:stego/stego".to_string(), 50.0),
            ("g:stego_mojf.car".to_string(), 50.0),
        ]
        .into();
        assert_eq!(expand(&[&sp], &mixed).map(|w| w.len()), Ok(3));
        let twice: Weights = [
            ("g:menu:stego/stego".to_string(), 50.0),
            ("g:stego_m.car".to_string(), 50.0),
        ]
        .into();
        assert!(matches!(expand(&[&sp], &twice), Err(Bad::Twice(_))));
        let unknown: Weights = [("g:menu:stego/none".to_string(), 100.0)].into();
        assert!(matches!(expand(&[&sp], &unknown), Err(Bad::Unknown(_))));
    }
}
