//! Morphs and sex subvariants (docs/SPECIES-VARIANTS.md D1, §3.4).
//!
//! Sexes pair into one morph by the name's sex suffix plus the file-name
//! pattern (`stego_<morph><sex>.car`). If pairing fails, each sex stands
//! as its own morph, so nothing is lost. A variant without a sex suffix is
//! its own morph. Morph keys stay raw identifiers: a key read from a file
//! name is a suggestion ([`KeyFrom::FilePattern`]), never a label.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::ids::{MorphId, SpeciesId};
use super::{Morph, VariantEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    Female,
    Male,
}

impl Sex {
    fn letter(self) -> char {
        match self {
            Sex::Female => 'f',
            Sex::Male => 'm',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyFrom {
    /// The residue of the model file names after the shared stem and the
    /// sex letter: a suggestion.
    FilePattern,
    /// The variant's own model stem (or full ID when stems clash).
    VariantId,
}

/// A canonical name without a recognised sex suffix: `stegosaurus (f)` →
/// (`stegosaurus`, female).
pub fn split_sex(canon: &str) -> (String, Option<Sex>) {
    for (suffix, sex) in [("(f)", Sex::Female), ("(m)", Sex::Male)] {
        if let Some(base) = canon.strip_suffix(suffix) {
            let base = base.trim_end();
            if !base.is_empty() {
                return (base.to_string(), Some(sex));
            }
        }
    }
    (canon.to_string(), None)
}

fn stem(file: &str) -> String {
    let key = super::model_key(file);
    let name = key.rsplit('/').next().unwrap_or(&key).to_string();
    name.rsplit_once('.')
        .map_or(name.clone(), |(s, _)| s.to_string())
}

/// The longest common prefix, cut back to its last `_` or `-` when it has
/// one (`stego_m` of `stego_mojf` and `stego_melaf` is not a stem).
fn shared_stem(stems: &[String]) -> String {
    let Some(first) = stems.first() else {
        return String::new();
    };
    let mut n = first.len();
    for s in &stems[1..] {
        n = n.min(
            first
                .bytes()
                .zip(s.bytes())
                .take_while(|(a, b)| a == b)
                .count(),
        );
    }
    let prefix = &first[..n];
    match prefix.rfind(['_', '-']) {
        Some(at) => prefix[..=at].to_string(),
        None => prefix.to_string(),
    }
}

/// The morph key a sexed variant's file suggests, if any.
fn sexed_key(stem: &str, shared: &str, sex: Sex) -> Option<String> {
    let rest = stem.strip_prefix(shared)?;
    let rest = rest.strip_suffix(sex.letter())?;
    Some(if rest.is_empty() {
        shared.trim_end_matches(['_', '-']).to_string()
    } else {
        rest.trim_matches(['_', '-']).to_string()
    })
    .filter(|k| !k.is_empty())
}

/// `variants` (source order) as morphs, in the order of their first
/// variant.
pub(crate) fn morphs(species: &SpeciesId, variants: Vec<VariantEntry>) -> Vec<Morph> {
    let stems: Vec<String> = variants.iter().map(|v| stem(&v.model)).collect();
    let sexed: Vec<String> = variants
        .iter()
        .zip(&stems)
        .filter(|(v, _)| v.sex.is_some())
        .map(|(_, s)| s.clone())
        .collect();
    let shared = if sexed.len() > 1 {
        shared_stem(&sexed)
    } else {
        String::new()
    };
    // A suggested key per sexed variant; a key pairs when it has exactly one
    // of each sex.
    let keys: Vec<Option<String>> = variants
        .iter()
        .zip(&stems)
        .map(|(v, s)| v.sex.and_then(|sex| sexed_key(s, &shared, sex)))
        .collect();
    let mut by_key: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (v, k) in variants.iter().zip(&keys) {
        if let (Some(k), Some(sex)) = (k, v.sex) {
            let e = by_key.entry(k.as_str()).or_default();
            match sex {
                Sex::Female => e.0 += 1,
                Sex::Male => e.1 += 1,
            }
        }
    }
    let paired = |k: &Option<String>| k.as_deref().is_some_and(|k| by_key.get(k) == Some(&(1, 1)));
    let stem_count = |s: &str| stems.iter().filter(|t| t.as_str() == s).count();

    let mut out: Vec<Morph> = Vec::new();
    let mut slot_of: BTreeMap<String, usize> = BTreeMap::new();
    for ((v, s), k) in variants.into_iter().zip(&stems).zip(&keys) {
        let (key, from) = if paired(k) {
            (k.clone().unwrap_or_default(), KeyFrom::FilePattern)
        } else if !s.is_empty() && stem_count(s) == 1 {
            (s.clone(), KeyFrom::VariantId)
        } else {
            (v.id.0.clone(), KeyFrom::VariantId)
        };
        match slot_of.get(&key) {
            Some(&m) if from == KeyFrom::FilePattern => out[m].subvariants.push(v),
            _ => {
                slot_of.insert(key.clone(), out.len());
                out.push(Morph {
                    id: MorphId::new(species, &key),
                    key,
                    key_from: from,
                    label: None,
                    subvariants: vec![v],
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sex_suffixes() {
        assert_eq!(
            split_sex("stegosaurus (f)"),
            ("stegosaurus".into(), Some(Sex::Female))
        );
        assert_eq!(
            split_sex("stegosaurus (m)"),
            ("stegosaurus".into(), Some(Sex::Male))
        );
        assert_eq!(split_sex("(m)"), ("(m)".into(), None));
        assert_eq!(split_sex("troodon"), ("troodon".into(), None));
    }

    #[test]
    fn stems_cut_back_to_a_separator() {
        let s = |v: &[&str]| shared_stem(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(s(&["stego_f", "stego_m", "stego_mojf"]), "stego_");
        assert_eq!(s(&["stego_mojf", "stego_melaf"]), "stego_");
        assert_eq!(s(&["rexf", "rexm"]), "rex");
        assert_eq!(
            sexed_key("stego_f", "stego_", Sex::Female).as_deref(),
            Some("stego")
        );
        assert_eq!(
            sexed_key("stego_mojm", "stego_", Sex::Male).as_deref(),
            Some("moj")
        );
        assert_eq!(sexed_key("stego_mojm", "stego_", Sex::Female), None);
        assert_eq!(
            sexed_key("rexf", "rex", Sex::Female).as_deref(),
            Some("rex")
        );
    }
}
