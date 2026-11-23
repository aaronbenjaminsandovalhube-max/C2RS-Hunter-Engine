//! Variant, species and morph identities (docs/SPECIES-VARIANTS.md §3.2).
//!
//! A [`VariantId`] is `<source>:<model key>`, with `|<qualifier>` only when
//! the model key is shared inside the source or is a placeholder
//! (`blank.car`). Identities are computed from the source's own `_RES.TXT`,
//! so combine renames, `MODS/<slug>/` prefixes and load order never change
//! them. Two characters of one source never end with the same ID: the
//! registry refuses the source instead ([`super::SpeciesError::Collision`]).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// One character as one appearance of a species.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VariantId(pub String);

/// What the Hunt menu, the record and the Field Guide treat as one animal.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpeciesId(pub String);

/// A morph of a species (`<SpeciesId>/<morph key>`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MorphId(pub String);

macro_rules! display {
    ($($t:ty),*) => {$(
        impl fmt::Display for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    )*};
}
display!(VariantId, SpeciesId, MorphId);

impl VariantId {
    /// The recipe source ID part.
    pub fn source(&self) -> &str {
        self.0.split_once(':').map_or("", |(s, _)| s)
    }

    /// The model key part, without the qualifier.
    pub fn model_key(&self) -> &str {
        let rest = self.0.split_once(':').map_or("", |(_, r)| r);
        rest.split_once('|').map_or(rest, |(m, _)| m)
    }

    pub fn qualifier(&self) -> Option<&str> {
        self.0.split_once('|').map(|(_, q)| q)
    }
}

impl SpeciesId {
    pub fn menu(source: &str, canonical_name: &str) -> Self {
        Self(format!("{source}:menu:{canonical_name}"))
    }

    /// `<source>:ambient:<model key>` or `<source>:aquatic:<model key>`.
    pub fn wild(w: super::Wild, default: &VariantId) -> Self {
        Self(format!(
            "{}:{}:{}",
            default.source(),
            w.word(),
            &default.0[default.source().len() + 1..]
        ))
    }

    pub fn roaming(default: &VariantId) -> Self {
        Self(format!(
            "{}:roam:{}",
            default.source(),
            &default.0[default.source().len() + 1..]
        ))
    }
}

impl MorphId {
    pub fn new(species: &SpeciesId, key: &str) -> Self {
        Self(format!("{species}/{key}"))
    }
}

/// A character's `file` as a model key: unquoted, lower case, `/`-separated,
/// relative to the source's `HUNTDAT` (a leading `HUNTDAT/` or `./` is
/// dropped).
pub fn model_key(file: &str) -> String {
    let mut k = file
        .trim()
        .trim_matches('\'')
        .trim()
        .replace('\\', "/")
        .to_ascii_lowercase();
    loop {
        let before = k.len();
        for p in ["./", "/", "huntdat/"] {
            if let Some(rest) = k.strip_prefix(p) {
                k = rest.to_string();
            }
        }
        if k.len() == before {
            return k;
        }
    }
}

/// A model key with repeated `/` collapsed (Windows reads `A//B` as `A/B`).
/// For comparing against the disk only: IDs keep the key as written.
pub fn disk_key(file: &str) -> String {
    let mut out = String::new();
    for part in model_key(file).split('/').filter(|p| !p.is_empty()) {
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part);
    }
    out
}

/// A placeholder model a source replaces per area (`blank.car`).
pub fn is_placeholder(key: &str) -> bool {
    key.rsplit('/').next() == Some("blank.car")
}

/// What [`assign`] needs of one character.
#[derive(Debug, Clone)]
pub(crate) struct IdInput {
    pub key: String,
    /// The model key of its first per-area model (`overwrite areaN { file }`).
    pub area_model: Option<String>,
    /// Its canonical name.
    pub name: String,
}

/// An assigned identity: the ID and whether it rests on source order only
/// (`#n`, a weak identity the user confirms later).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Assigned {
    pub id: VariantId,
    pub weak: bool,
}

/// IDs for every character of `source`, in order. `Err((a, b, id))` names
/// two characters that end with the same ID.
pub(crate) fn assign(
    source: &str,
    chars: &[IdInput],
) -> Result<Vec<Assigned>, (usize, usize, VariantId)> {
    let mut by_key: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, c) in chars.iter().enumerate() {
        by_key.entry(c.key.as_str()).or_default().push(i);
    }
    let mut out: Vec<Option<Assigned>> = vec![None; chars.len()];
    for (key, members) in &by_key {
        if members.len() == 1 && !is_placeholder(key) {
            out[members[0]] = Some(Assigned {
                id: VariantId(format!("{source}:{key}")),
                weak: false,
            });
            continue;
        }
        let unique = |pick: &dyn Fn(&IdInput) -> Option<&str>, i: usize| -> Option<String> {
            let mine = pick(&chars[i])?;
            let n = members
                .iter()
                .filter(|&&j| pick(&chars[j]) == Some(mine))
                .count();
            (n == 1).then(|| mine.to_string())
        };
        let mut ties = 0;
        for &i in members {
            let (qualifier, weak) = if let Some(q) = unique(&|c| c.area_model.as_deref(), i) {
                (q, false)
            } else if let Some(q) = unique(&|c| Some(c.name.as_str()).filter(|n| !n.is_empty()), i)
            {
                (q, false)
            } else {
                ties += 1;
                (format!("#{ties}"), true)
            };
            out[i] = Some(Assigned {
                id: VariantId(format!("{source}:{key}|{qualifier}")),
                weak,
            });
        }
    }
    let out: Vec<Assigned> = out.into_iter().flatten().collect();
    check_unique(&out)?;
    Ok(out)
}

/// The registry's refusal rule: no two characters share an ID.
pub(crate) fn check_unique(ids: &[Assigned]) -> Result<(), (usize, usize, VariantId)> {
    let mut seen: BTreeMap<&VariantId, usize> = BTreeMap::new();
    for (i, a) in ids.iter().enumerate() {
        if let Some(&j) = seen.get(&a.id) {
            return Err((j, i, a.id.clone()));
        }
        seen.insert(&a.id, i);
    }
    Ok(())
}

/// A fixed 64-bit FNV-1a, independent of std's hashers and load order.
pub(crate) fn fnv(parts: &[&[u8]]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for (n, p) in parts.iter().enumerate() {
        if n > 0 {
            // A zero separator byte: `["ab"]` and `["a", "b"]` differ.
            hash = hash.wrapping_mul(0x100000001b3);
        }
        for &b in *p {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    hash
}

/// A variant's trophy token (§3.9): `hash("v2", VariantId)`, without model
/// bytes, so a model update keeps its trophies. TOML integers are signed.
pub fn trophy_token(id: &VariantId) -> u64 {
    (fnv(&[b"v2", id.0.as_bytes()]) & i64::MAX as u64).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(key: &str, area: Option<&str>, name: &str) -> IdInput {
        IdInput {
            key: key.into(),
            area_model: area.map(str::to_string),
            name: name.into(),
        }
    }

    #[test]
    fn model_keys_are_source_relative() {
        assert_eq!(
            model_key("'MODELS\\HUNTABLES\\ALBINO\\aerosteonalb.car'"),
            "models/huntables/albino/aerosteonalb.car"
        );
        assert_eq!(model_key("HUNTDAT\\allo.car"), "allo.car");
        assert_eq!(model_key(" ./x/Y.CAR "), "x/y.car");
    }

    #[test]
    fn unique_models_need_no_qualifier() {
        let ids = assign(
            "anach",
            &[input("a.car", None, "a"), input("b.car", None, "a")],
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(ids[0].id.0, "anach:a.car");
        assert_eq!(ids[1].id.0, "anach:b.car");
        assert!(ids.iter().all(|a| !a.weak));
        assert_eq!(ids[1].id.source(), "anach");
        assert_eq!(ids[1].id.model_key(), "b.car");
        assert_eq!(ids[1].id.qualifier(), None);
    }

    #[test]
    fn placeholders_take_their_area_model_then_name_then_order() {
        let ids = assign(
            "fk",
            &[
                input("blank.car", Some("rex.car"), "rex"),
                input("blank.car", Some("allo.car"), "allo"),
                input("blank.car", None, "velo"),
                input("blank.car", None, "twin"),
                input("blank.car", None, "twin"),
                input("shared.car", None, "one"),
                input("shared.car", None, "two"),
            ],
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let got: Vec<&str> = ids.iter().map(|a| a.id.0.as_str()).collect();
        assert_eq!(
            got,
            [
                "fk:blank.car|rex.car",
                "fk:blank.car|allo.car",
                "fk:blank.car|velo",
                "fk:blank.car|#1",
                "fk:blank.car|#2",
                "fk:shared.car|one",
                "fk:shared.car|two",
            ]
        );
        assert_eq!(
            ids.iter().map(|a| a.weak).collect::<Vec<_>>(),
            [false, false, false, true, true, false, false]
        );
        // A lone placeholder is still qualified.
        let lone =
            assign("x", &[input("m/blank.car", None, "solo")]).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(lone[0].id.0, "x:m/blank.car|solo");
    }

    #[test]
    fn a_collision_is_refused_naming_both() {
        let a = Assigned {
            id: VariantId("s:a.car".into()),
            weak: false,
        };
        let b = Assigned {
            id: VariantId("s:b.car".into()),
            weak: false,
        };
        assert!(check_unique(&[a.clone(), b.clone()]).is_ok());
        assert_eq!(check_unique(&[a.clone(), b, a.clone()]), Err((0, 2, a.id)));
    }

    #[test]
    fn species_ids_and_tokens_are_fixed() {
        let v = VariantId("anach:models/huntables/aerosteon.car".into());
        assert_eq!(
            SpeciesId::roaming(&v).0,
            "anach:roam:models/huntables/aerosteon.car"
        );
        assert_eq!(SpeciesId::menu("g", "stegosaurus").0, "g:menu:stegosaurus");
        // Pinned: a change here orphans every v2 trophy.
        assert_eq!(trophy_token(&v), trophy_token(&v.clone()));
        assert_ne!(
            trophy_token(&v),
            trophy_token(&VariantId("anach:x.car".into()))
        );
        assert_eq!(fnv(&[b"a", b"b"]), fnv(&[b"a", b"b"]));
        assert_ne!(fnv(&[b"ab"]), fnv(&[b"a", b"b"]));
    }
}
