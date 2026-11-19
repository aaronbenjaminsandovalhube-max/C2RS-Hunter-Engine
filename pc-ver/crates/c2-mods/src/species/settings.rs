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
//! [[settings.species.rebind]]    # a moved model: the old ID is now this one
//! old = "anachronous:models/huntables/aerosteon.car"
//! new = "anachronous:models/huntables/aero/aerosteon.car"
//! [[settings.species.identity]]  # a menu identity the user corrected
//! variant = "anachronous:models/mapexc/carnotaurus.car"
//! menu = "roaming"               # or "unselectable", or { with = "<species ID>" }
//! [[settings.species.score]]     # a species' score, its skins keeping the author's ratios
//! species = "anachronous:menu:aerosteon"
//! target = 100                   # the default skin's new score
//! policy = "multiplicative"      # or "fixed_difference"
//! pins = { "anachronous:models/huntables/albino/aerosteonalb.car" = 300 }
//! [[settings.species.rarity]]    # custom rarity: each spawn's skin by these weights
//! species = "anachronous:menu:aerosteon"
//! weights = { "anachronous:models/huntables/aerosteon.car" = 90, "anachronous:models/huntables/albino/aerosteonalb.car" = 10 }
//! [[settings.species.link]]      # cross-mod link: members' skins spawn as the owner's
//! id = "link:carnotaurus"
//! owner = "anachronous:roam:models/mapexc/carnotaurus.car"
//! members = ["genesis:menu:carnotaurus"]
//! weights = {}                   # empty: seeded (each species an equal share)
//! [[settings.species.rarity.maps]]  # one map's own weights (the built game's map number)
//! area = 7
//! weights = { "anachronous:models/huntables/aerosteon.car" = 100 }
//! ```
//!
//! Confirmations change what the Field Guide and the hunter's record call
//! an animal; never spawning, menu identity, stats or scores. A rebind
//! (D21) keeps the old ID as an alias of the new one, so the old ID's
//! trophies and found skins follow it. An identity correction changes which
//! hunt-menu slot picks a character (D42); never its stats or spawn tables.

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

/// A rebind the user confirmed (D21): variant ID `old`, lost when its model
/// moved, is `new` of the same source.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rebind {
    pub old: String,
    pub new: String,
}

/// How the user wants a character picked from the hunt menu (D42).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MenuChoice {
    /// No slot picks it; offered as a roaming animal.
    Roaming,
    /// Never picked, never offered (`menuSlot = -2`); it still spawns by
    /// its own rules.
    Unselectable,
    /// Picked with this menu species (a `SpeciesId`): its combined slot.
    With(String),
}

/// A species' score the user set (§3.7, D16, P6): the default variant's new
/// score (`target`), the policy its other variants follow, and scores
/// pinned per variant. Stats never change.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ScoreChoice {
    pub species: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    #[serde(default, skip_serializing_if = "is_multiplicative")]
    pub policy: super::score::Policy,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pins: std::collections::BTreeMap<String, f64>,
}

fn is_multiplicative(p: &super::score::Policy) -> bool {
    *p == super::score::Policy::Multiplicative
}

impl ScoreChoice {
    /// Whether it changes nothing (no target, no pins).
    pub fn is_empty(&self) -> bool {
        self.target.is_none() && self.pins.is_empty()
    }
}

/// One distribution of custom rarity or a link: percentages by variant ID
/// (a model-only skin's ID too) or by morph ID (`<species>/<morph key>`,
/// split over its sexes by the mod's own ratio, D1), totalling 100.
pub type Weights = std::collections::BTreeMap<String, f64>;

/// Custom rarity for one species (§3.5, D5, P7): each spawn of any of its
/// variants redraws the skin from `weights` (or a map's own). Spawn counts,
/// placement and stats per skin stay the source's.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RarityChoice {
    pub species: String,
    pub weights: Weights,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<MapWeights>,
}

/// A cross-mod link (§3.5, P9): `members` (species of other sources) leave
/// the hunt menu and stop spawning by their own rules; each spawn of
/// `owner` draws its skin from the owner's and the members' skins by
/// `weights` (empty: seeded, each species an equal share split evenly over
/// its skins). `id` (`link:<slug>`) is fixed when made and never follows the
/// owner (F9).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LinkChoice {
    pub id: String,
    pub owner: String,
    pub members: Vec<String>,
    #[serde(default, skip_serializing_if = "Weights::is_empty")]
    pub weights: Weights,
    /// Maps with their own weights (by the built game's map number).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<MapWeights>,
    /// Trophy tokens of the recipe card it was converted from, by skin ID,
    /// so trophies taken with the card stay found (D50).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub trophies: std::collections::BTreeMap<String, u64>,
}

/// One map's own weights: `area` is the built game's map number (1 for
/// `AREA1`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MapWeights {
    pub area: u32,
    pub weights: Weights,
}

/// A menu identity the user corrected for one variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityChoice {
    pub variant: String,
    pub menu: MenuChoice,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
    /// Lost variant IDs the user rebound to a new one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rebind: Vec<Rebind>,
    /// Lost variant IDs the user said have no replacement (the launcher
    /// stops asking; their trophies stay hidden).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dismiss: Vec<String>,
    /// Menu identities the user corrected, by variant ID.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub identity: Vec<IdentityChoice>,
    /// Species scores the user set (recipe schema 2).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub score: Vec<ScoreChoice>,
    /// Custom rarity per species (recipe schema 2).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rarity: Vec<RarityChoice>,
    /// Cross-mod links (recipe schema 2).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub link: Vec<LinkChoice>,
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

    /// The ID lost variant `old` was rebound to, if it was.
    pub fn rebound(&self, old: &str) -> Option<&str> {
        self.rebind
            .iter()
            .find(|r| r.old == old)
            .map(|r| r.new.as_str())
    }

    /// Whether lost variant `old` has an answer (rebound or dismissed).
    pub fn answered_lost(&self, old: &str) -> bool {
        self.rebound(old).is_some() || self.dismiss.iter().any(|d| d == old)
    }

    /// Rebinds lost variant `old` to `new` (replacing an earlier answer).
    pub fn rebind(&mut self, old: &str, new: &str) {
        self.forget_lost(old);
        self.rebind.push(Rebind {
            old: old.into(),
            new: new.into(),
        });
    }

    /// Says lost variant `old` has no replacement.
    pub fn dismiss(&mut self, old: &str) {
        self.forget_lost(old);
        self.dismiss.push(old.into());
    }

    /// The menu identity the user chose for `variant`, if any.
    pub fn identity_of(&self, variant: &str) -> Option<&MenuChoice> {
        self.identity
            .iter()
            .find(|c| c.variant == variant)
            .map(|c| &c.menu)
    }

    /// Sets `variant`'s menu identity (`None`: the registry's again).
    pub fn set_identity(&mut self, variant: &str, menu: Option<MenuChoice>) {
        self.identity.retain(|c| c.variant != variant);
        if let Some(menu) = menu {
            self.identity.push(IdentityChoice {
                variant: variant.into(),
                menu,
            });
        }
    }

    /// The score choice for `species`, if any.
    pub fn score_of(&self, species: &str) -> Option<&ScoreChoice> {
        self.score.iter().find(|c| c.species == species)
    }

    /// Sets `species`' score choice; an empty one removes it (the source's
    /// scores again).
    pub fn set_score(&mut self, choice: ScoreChoice) {
        self.score.retain(|c| c.species != choice.species);
        if !choice.is_empty() {
            self.score.push(choice);
        }
    }

    /// The custom rarity of `species`, if it has one.
    pub fn rarity_of(&self, species: &str) -> Option<&RarityChoice> {
        self.rarity.iter().find(|c| c.species == species)
    }

    /// Sets `species`' custom rarity (`None`: the source's again, "Restore
    /// original").
    pub fn set_rarity(&mut self, species: &str, choice: Option<RarityChoice>) {
        self.rarity.retain(|c| c.species != species);
        if let Some(c) = choice {
            self.rarity.push(c);
        }
    }

    /// Drops any answer for lost variant `old`: it is asked again.
    pub fn forget_lost(&mut self, old: &str) {
        self.rebind.retain(|r| r.old != old);
        self.dismiss.retain(|d| d != old);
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

    #[test]
    fn identity_choices_round_trip_in_the_documented_form() {
        let text = "[[identity]]\nvariant = \"a:x.car\"\nmenu = \"roaming\"\n\
                    [[identity]]\nvariant = \"a:y.car\"\nmenu = { with = \"b:menu:carno\" }\n";
        let mut s: SpeciesSettings = toml::from_str(text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(s.identity_of("a:x.car"), Some(&MenuChoice::Roaming));
        assert_eq!(
            s.identity_of("a:y.car"),
            Some(&MenuChoice::With("b:menu:carno".into()))
        );
        s.set_identity("a:x.car", Some(MenuChoice::Unselectable));
        s.set_identity("a:y.car", None);
        let back: SpeciesSettings = toml::from_str(&toml::to_string(&s).unwrap_or_default())
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, s);
        assert_eq!(back.identity.len(), 1);
    }

    #[test]
    fn rebind_answers_replace_each_other_and_round_trip() {
        let mut s = SpeciesSettings::default();
        s.rebind("a:old.car", "a:new.car");
        assert_eq!(s.rebound("a:old.car"), Some("a:new.car"));
        s.dismiss("a:old.car");
        assert_eq!(s.rebound("a:old.car"), None);
        assert!(s.answered_lost("a:old.car"));
        s.rebind("a:old.car", "a:other.car");
        s.rebind("a:gone.car", "a:here.car");
        let text = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
        assert!(text.contains("[[rebind]]"), "{text}");
        let back: SpeciesSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, s);
        assert!(back.dismiss.is_empty());
        s.forget_lost("a:old.car");
        assert!(!s.answered_lost("a:old.car"));
    }
}
