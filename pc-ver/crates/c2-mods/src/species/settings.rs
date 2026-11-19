//! The species registry's per-instance settings (`[settings.species]` in a
//! recipe; docs/SPECIES-VARIANTS.md §5, D31, D36): the gate's level and the
//! user's answers to the registry's candidates.
//!
//! ```toml
//! [settings.species]
//! registry = "off"               # active (default) | shadow | off
//! [[settings.species.confirm]]   # a candidate the user accepted as a skin
//! candidate = "genesis:models/sec_hunt/troo_jadef.car"
//! species = "genesis:roam:models/sec_hunt/troodon_f.car"
//! [settings.species]
//! reject = ["saurophaganaxv2:variants/varianta/sauriantarget.car"]
//! ```
//!
//! Confirmations change what the Field Guide and the hunter's record call
//! an animal; never spawning, menu identity, stats or scores.

use serde::{Deserialize, Serialize};

/// How far the registry goes for one instance's builds. Active by default
/// (D40): a recipe without the key gets it, `registry = "off"` turns it off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RegistryMode {
    /// No registry.
    Off,
    /// `HUNTDAT/SPECIES.TOML` written beside the game; nothing reads it for
    /// play.
    Shadow,
    /// Also the registry's menu identities, the record's variant identity
    /// and the Field Guide's skins (the default).
    #[default]
    Active,
}

impl RegistryMode {
    pub fn is_off(&self) -> bool {
        *self == RegistryMode::Off
    }

    /// The default level, which a recipe leaves unwritten.
    pub fn is_default(&self) -> bool {
        *self == RegistryMode::default()
    }

    /// What people see.
    pub fn label(self) -> &'static str {
        match self {
            RegistryMode::Off => "Off",
            RegistryMode::Shadow => "Shadow (report only)",
            RegistryMode::Active => "Active (default)",
        }
    }
}

/// A candidate the user accepted: `candidate` (a probable variant's ID, or
/// a model-only skin's `<source>:<model key>`) is a skin of `species`, a
/// species of the same source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirm {
    pub candidate: String,
    pub species: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeciesSettings {
    #[serde(skip_serializing_if = "RegistryMode::is_default")]
    pub registry: RegistryMode,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub confirm: Vec<Confirm>,
    /// Candidates the user said are not skins (they stay their own
    /// species; the launcher stops asking).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reject: Vec<String>,
}

impl SpeciesSettings {
    pub fn is_empty(&self) -> bool {
        *self == SpeciesSettings::default()
    }

    /// The species `candidate` was confirmed into, if it was.
    pub fn confirmed(&self, candidate: &str) -> Option<&str> {
        self.confirm
            .iter()
            .find(|c| c.candidate == candidate)
            .map(|c| c.species.as_str())
    }

    pub fn rejected(&self, candidate: &str) -> bool {
        self.reject.iter().any(|r| r == candidate)
    }

    /// Confirms `candidate` into `species` (replacing an earlier answer).
    pub fn confirm(&mut self, candidate: &str, species: &str) {
        self.forget(candidate);
        self.confirm.push(Confirm {
            candidate: candidate.into(),
            species: species.into(),
        });
    }

    /// Rejects `candidate` (replacing an earlier answer).
    pub fn reject(&mut self, candidate: &str) {
        self.forget(candidate);
        self.reject.push(candidate.into());
    }

    /// Drops any answer for `candidate`: it is asked again.
    pub fn forget(&mut self, candidate: &str) {
        self.confirm.retain(|c| c.candidate != candidate);
        self.reject.retain(|r| r != candidate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_replace_each_other_and_round_trip() {
        let mut s = SpeciesSettings::default();
        assert!(s.is_empty());
        assert_eq!(s.registry, RegistryMode::Active);
        s.registry = RegistryMode::Off;
        s.confirm("g:troo_jadef.car", "g:roam:g:troodon_f.car");
        s.reject("s:variants/a.car");
        assert_eq!(
            s.confirmed("g:troo_jadef.car"),
            Some("g:roam:g:troodon_f.car")
        );
        s.reject("g:troo_jadef.car");
        assert_eq!(s.confirmed("g:troo_jadef.car"), None);
        assert!(s.rejected("g:troo_jadef.car"));
        s.confirm("s:variants/a.car", "s:menu:x");
        assert!(!s.rejected("s:variants/a.car"));
        let text = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
        assert!(text.contains("registry = \"off\""), "{text}");
        let back: SpeciesSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, s);
        assert_eq!(
            toml::to_string(&SpeciesSettings::default()).unwrap_or_default(),
            ""
        );
        // A recipe without the key is active; an explicit level is kept.
        let missing: SpeciesSettings = toml::from_str("").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(missing.registry, RegistryMode::Active);
        let shadow: SpeciesSettings =
            toml::from_str("registry = \"shadow\"").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(shadow.registry, RegistryMode::Shadow);
    }
}
