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

use std::collections::BTreeSet;

pub use c2_formats::species_reg::GuideClass;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::packed::Packed;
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

/// [`word`] for an optional class (`SPECIES.TOML`).
pub(super) mod optional_word {
    use super::*;

    pub fn serialize<S: Serializer>(c: &Option<GuideClass>, s: S) -> Result<S::Ok, S::Error> {
        match c {
            Some(c) => word::serialize(c, s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<GuideClass>, D::Error> {
        word::deserialize(d).map(Some)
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

/// Writes `choices` onto `packed`'s ambient and aquatic species, for an
/// `active` build. Returns a note for each answer that does nothing; the
/// recipe keeps every one of them.
pub fn apply(packed: &mut Packed, choices: &[ClassChoice], active: bool) -> Vec<String> {
    if choices.is_empty() {
        return Vec::new();
    }
    if !active {
        return vec![format!(
            "Field Guide classes need the species registry active; {} not applied",
            choices.len()
        )];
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
        let species = packed
            .sources
            .iter_mut()
            .flat_map(|s| &mut s.species)
            .find(|sp| sp.id.0 == *id);
        match species {
            // `orphans::collapse` reads this wording.
            None => notes.push(format!("Field Guide class of '{id}': not in the game")),
            Some(sp) if sp.unused => notes.push(format!(
                "Field Guide class of '{id}': left out of the game by this recipe; not applied"
            )),
            Some(sp) if sp.wild.is_none() => notes.push(format!(
                "Field Guide class of '{id}': not an ambient or aquatic species; not applied"
            )),
            Some(sp) => sp.guide = Some(c.guide),
        }
    }
    notes
}

#[cfg(test)]
mod tests;
