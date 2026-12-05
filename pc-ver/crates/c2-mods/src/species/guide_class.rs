//! The Field Guide classes the recipe sets by hand
//! (`[[settings.species.class]]`, docs/SPECIES-VARIANTS.md D63): which of
//! the three ambient and aquatic classes the guide shows a species as. The
//! guide's own rule reads the AI and score (`c2_core::dhc::guide::Find`), so
//! a wading animal can be filed as aquatic and a scoreless swimmer as
//! ambient wildlife.
//!
//! A class changes the guide only: heading, filter, unlock and map count.
//! AI, spawns, score, trophies, records, grouping and species IDs are the
//! build's own either way.
//!
//! A built game carries the answers in `HUNTDAT/_GUIDE.TXT`
//! ([`c2_formats::guide_class`]), never in `SPECIES.TOML`: a reader from
//! before them refuses a field it does not know, and would lose the registry.

use std::collections::BTreeSet;
use std::path::Path;

pub use c2_formats::guide_class::{GuideClass, PATH};
use c2_formats::species_reg::Registry as Cooked;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::packed::{Packed, PackedSpecies};
use super::settings::SpeciesSettings;

/// One species' class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassChoice {
    /// A species ID, of any source.
    pub species: String,
    #[serde(with = "word")]
    pub guide: GuideClass,
}

/// A [`GuideClass`] as its word (`c2-formats` has no serde).
mod word {
    use super::*;

    pub fn serialize<S: Serializer>(c: &GuideClass, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(c.word())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<GuideClass, D::Error> {
        let w = String::deserialize(d)?;
        GuideClass::from_word(&w).ok_or_else(|| {
            let words: Vec<&str> = GuideClass::ALL.iter().map(|c| c.word()).collect();
            serde::de::Error::custom(format!("guide '{w}': one of {}", words.join(", ")))
        })
    }
}

impl SpeciesSettings {
    /// The Field Guide class set for `species`, if any.
    pub fn class_of(&self, species: &str) -> Option<GuideClass> {
        self.class
            .iter()
            .find(|c| c.species == species)
            .map(|c| c.guide)
    }

    /// Sets `species`' class in its place in the list; `None` removes it
    /// (the game's rule again). Other species' answers are not touched.
    pub fn set_class(&mut self, species: &str, class: Option<GuideClass>) {
        let at = self.class.iter().position(|c| c.species == species);
        self.class.retain(|c| c.species != species);
        if let Some(guide) = class {
            let c = ClassChoice {
                species: species.into(),
                guide,
            };
            let at = at.unwrap_or(self.class.len()).min(self.class.len());
            self.class.insert(at, c);
        }
    }
}

fn species<'a>(packed: &'a Packed, id: &str) -> Option<&'a PackedSpecies> {
    packed
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|sp| sp.id.0 == id)
}

/// The answers of `choices` that an `active` build carries: those on an
/// ambient or aquatic species of `packed`. And a note for each that does
/// nothing; the recipe keeps every one of them.
pub fn select(
    packed: &Packed,
    choices: &[ClassChoice],
    active: bool,
) -> (Vec<(String, GuideClass)>, Vec<String>) {
    let mut classes = Vec::new();
    if choices.is_empty() {
        return (classes, Vec::new());
    }
    if !active {
        let note = format!(
            "Field Guide classes need the species registry active; {} not applied",
            choices.len()
        );
        return (classes, vec![note]);
    }
    let mut notes = Vec::new();
    let mut seen = BTreeSet::new();
    for c in choices {
        let id = &c.species;
        if !seen.insert(id.as_str()) {
            notes.push(format!(
                "Field Guide class of '{id}': answered twice; the first is used"
            ));
            continue;
        }
        match species(packed, id) {
            // `orphans::collapse` reads this wording.
            None => notes.push(format!("Field Guide class of '{id}': not in the game")),
            Some(sp) if sp.unused => notes.push(format!(
                "Field Guide class of '{id}': left out of the game by this recipe; not applied"
            )),
            Some(sp) if sp.wild.is_none() => notes.push(format!(
                "Field Guide class of '{id}': not an ambient or aquatic species; not applied"
            )),
            Some(_) => classes.push((id.clone(), c.guide)),
        }
    }
    (classes, notes)
}

/// Makes `huntdat`'s `_GUIDE.TXT` hold `classes`, removing it when there are
/// none. An earlier one, in any case of its name, is removed first, so
/// nothing is written through a link into a source's files.
pub fn write(huntdat: &Path, classes: &[(String, GuideClass)]) -> std::io::Result<()> {
    let name = PATH.rsplit('/').next().unwrap_or(PATH);
    match std::fs::read_dir(huntdat) {
        Ok(entries) => {
            for e in entries {
                let e = e?;
                if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
                    std::fs::remove_file(e.path())?;
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && classes.is_empty() => return Ok(()),
        Err(e) => return Err(e),
    }
    if classes.is_empty() {
        return Ok(());
    }
    std::fs::write(
        huntdat.join(name),
        c2_formats::guide_class::to_text(classes),
    )
}

/// Sets the classes of `file` (a `_GUIDE.TXT`'s bytes) on `cooked`, the
/// registry cooked from `packed`: on every character of each species. An
/// answer for a species that is not ambient or aquatic there is ignored. An
/// unreadable file changes nothing.
pub fn cook_in(cooked: &mut Cooked, packed: &Packed, file: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(file).map_err(|e| format!("{PATH}: {e}"))?;
    for (id, class) in c2_formats::guide_class::parse(text)? {
        let Some(sp) = species(packed, &id).filter(|sp| sp.wild.is_some() && !sp.unused) else {
            continue;
        };
        let own: BTreeSet<usize> = sp
            .morphs
            .iter()
            .flat_map(|m| &m.variants)
            .map(|v| v.index)
            .collect();
        for c in cooked
            .characters
            .iter_mut()
            .filter(|c| own.contains(&c.index))
        {
            c.guide = Some(class);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
