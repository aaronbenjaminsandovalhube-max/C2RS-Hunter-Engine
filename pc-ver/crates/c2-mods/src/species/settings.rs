//! The species registry's per-instance settings (`[settings.species]` in a
//! recipe; docs/SPECIES-VARIANTS.md §5, D31, D36): the gate's level and the
//! user's answers to the registry's candidates.
//!
//! ```toml
//! [settings.species]
//! registry = "off"               # active (default) | shadow | off
//! version = 1                    # this section's format (missing: written before 0.8.0)
//! reviewed = "0.8.0"             # the release whose changes the user reviewed
//! [[settings.species.skin]]      # the user's answer for one skin (D53)
//! id = "saurophaganaxv2:variants/varianta/sauriantarget.car"
//! entry = "saurophaganaxv2:menu:saurophaganax"  # a species ID (any source), or
//! #       "own" | "unused" | "pending"
//! secret = true                  # hidden in the Field Guide until found
//! like = "base:menu:velociraptor"   # "own" for a model-only skin: whose entry it copies
//! name = "Saurophaganax A"       # "own": its menu entry's name
//! [[settings.species.merge]]     # one source's species joined into one (gendered entries)
//! id = "genesis:merge:troodon"
//! name = "Troodon"
//! species = ["genesis:roam:models/sec_hunt/troodon_f.car", "genesis:roam:models/sec_hunt/troodon_m.car"]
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
//! [[settings.species.radar]]     # radar dots (docs/DECISIONS.md, radar dots)
//! id = "anachronous:models/huntables/albino/aerosteonalb.car"  # a skin, or a species ID
//! dot = "none"                   # | "#f064f0" (none: the skin's own dot)
//! always = true                  # on the radar even without the radar equipment
//! [[settings.species.radar]]
//! id = "anachronous:menu:aerosteon"  # a species ID
//! same_color = true              # all its skins in its default skin's radar colour
//! [[settings.species.class]]     # an ambient or aquatic species' Field Guide class
//! species = "genesis:aquatic:models/fish/fish.car"
//! guide = "aquatic"              # | "water_ambient" | "ambient" (none: the game's rule)
//! ```
//!
//! `[[skin]]` replaces the earlier `[[confirm]]` and `reject` keys, which
//! still load and are kept as written: a confirmation is a skin placed in
//! its species, a rejection a skin on its own (`own`); changing that skin's
//! answer moves it into `[[skin]]`. Placing a skin in a species
//! ([`super::placement`]) lists it there in the Field Guide and the record;
//! a skin with an entry of its own is also picked with that species (a
//! roaming species keeps it roaming), and keeps its own stats, score and
//! spawn rules. A rebind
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

/// The format of `[settings.species]` this build writes. A recipe without
/// `version` was written before 0.8.0.
pub const SETTINGS_VERSION: u32 = 1;

/// The release whose behaviour changes the launcher asks the user to
/// review in a recipe not yet reviewed for it (`reviewed`).
pub const REVIEW_FOR: &str = "0.8.0";

/// The answer to the review of earlier `[[confirm]]` keys (D54).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LegacyConfirm {
    /// Keep their original meaning: names only, never menu identity.
    Kept,
}

/// Where the user put a skin (D53).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// In this species (a `SpeciesId`, of any source, or a merge's ID).
    Species(String),
    /// On its own: its own species and, for a model-only skin, its own
    /// roaming entry (needs `like`).
    Own,
    /// Not in the built game: never spawned, never picked, not listed.
    Unused,
    /// Taken out of its species, its place not chosen yet: built as its
    /// own species and listed among the skins with issues.
    Pending,
}

impl Entry {
    fn word(&self) -> &str {
        match self {
            Entry::Species(s) => s,
            Entry::Own => "own",
            Entry::Unused => "unused",
            Entry::Pending => "pending",
        }
    }
}

impl Serialize for Entry {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.word())
    }
}

impl<'de> Deserialize<'de> for Entry {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Ok(match s.as_str() {
            "own" => Entry::Own,
            "unused" => Entry::Unused,
            "pending" => Entry::Pending,
            _ if s.contains(':') => Entry::Species(s),
            _ => {
                return Err(serde::de::Error::custom(format!(
                    "skin entry '{s}': a species ID, \"own\", \"unused\" or \"pending\""
                )))
            }
        })
    }
}

/// The user's answer for one skin: a variant's ID, or a model-only skin's
/// `<source>:<model key>`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SkinChoice {
    pub id: String,
    /// Where it goes; none: where the registry puts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<Entry>,
    /// Hidden in the Field Guide's skins until the hunter finds it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    /// `own` for a model-only skin: the species whose default entry its
    /// entry copies (stats, spawn rules).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub like: Option<String>,
    /// `own`: the name of its entry (else the model's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl SkinChoice {
    fn is_empty(&self) -> bool {
        self.entry.is_none() && !self.secret && self.like.is_none() && self.name.is_none()
    }
}

/// Species of one source joined into one (D53): each member's morphs and
/// sexes kept, sexed pairs under one morph. Spawning and menu identity stay
/// each member's own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MergeChoice {
    /// `<source>:merge:<slug>`, fixed when made.
    pub id: String,
    pub name: String,
    pub species: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeciesSettings {
    #[serde(skip_serializing_if = "RegistryMode::is_default")]
    pub registry: RegistryMode,
    /// This section's format ([`SETTINGS_VERSION`]); 0: written before
    /// 0.8.0.
    #[serde(skip_serializing_if = "is_zero")]
    pub version: u32,
    /// The release whose changes the user reviewed for this recipe
    /// ([`REVIEW_FOR`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<String>,
    /// Where the user put each skin, and which skins stay secret.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skin: Vec<SkinChoice>,
    /// Species of one source joined into one (gendered entries).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub merge: Vec<MergeChoice>,
    /// The earlier form of a placement in a species: still read, and kept
    /// as written until that skin's answer changes (then it is a `[[skin]]`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub confirm: Vec<Confirm>,
    /// The earlier form of "on its own" (`own`), kept the same way.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reject: Vec<String>,
    /// The user's answer to the review of the earlier `[[confirm]]` keys
    /// (D54): `"kept"` keeps their original meaning and stops asking.
    /// Viewing the review sets nothing; converting moves them into
    /// `[[skin]]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_confirm: Option<LegacyConfirm>,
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
    /// Field Guide classes set by hand ([`super::guide_class`]): the guide
    /// only, so they need no newer schema.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub class: Vec<super::guide_class::ClassChoice>,
    /// Radar dot choices ([`super::radar`]): a skin's dot colour or none, a
    /// dinosaur's "always on the radar" and "all skins in one colour".
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub radar: Vec<super::radar::RadarChoice>,
}

impl SpeciesSettings {
    pub fn is_empty(&self) -> bool {
        *self == SpeciesSettings::default()
    }

    /// The user's answer for skin `id`, if any: its `[[skin]]`, else an
    /// earlier `confirm` or `reject`.
    pub fn skin_of(&self, id: &str) -> Option<std::borrow::Cow<'_, SkinChoice>> {
        use std::borrow::Cow;
        if let Some(c) = self.skin.iter().find(|c| c.id == id) {
            return Some(Cow::Borrowed(c));
        }
        let entry = match self.confirm.iter().find(|c| c.candidate == id) {
            Some(c) => Entry::Species(c.species.clone()),
            None if self.reject.iter().any(|r| r == id) => Entry::Own,
            None => return None,
        };
        Some(Cow::Owned(SkinChoice {
            id: id.into(),
            entry: Some(entry),
            ..Default::default()
        }))
    }

    /// Every skin answer, the earlier keys' included (a `[[skin]]` for the
    /// same skin wins).
    pub fn skins(&self) -> Vec<SkinChoice> {
        let mut out = self.skin.clone();
        let ids = self
            .confirm
            .iter()
            .map(|c| c.candidate.as_str())
            .chain(self.reject.iter().map(String::as_str));
        for id in ids {
            if !out.iter().any(|c| c.id == id) {
                if let Some(c) = self.skin_of(id) {
                    out.push(c.into_owned());
                }
            }
        }
        out
    }

    /// Where the user put skin `id`, if they did.
    pub fn entry_of(&self, id: &str) -> Option<Entry> {
        self.skin_of(id).and_then(|c| c.entry.clone())
    }

    /// Whether skin `id` stays hidden in the Field Guide until found.
    pub fn secret(&self, id: &str) -> bool {
        self.skin.iter().any(|c| c.id == id && c.secret)
    }

    fn edit_skin(&mut self, id: &str, f: impl FnOnce(&mut SkinChoice)) {
        let i = match self.skin.iter().position(|c| c.id == id) {
            Some(i) => i,
            None => {
                // An earlier key's answer moves into `[[skin]]`.
                let c = self.skin_of(id).map_or_else(
                    || SkinChoice {
                        id: id.into(),
                        ..Default::default()
                    },
                    |c| c.into_owned(),
                );
                self.skin.push(c);
                self.skin.len() - 1
            }
        };
        self.confirm.retain(|c| c.candidate != id);
        self.reject.retain(|r| r != id);
        f(&mut self.skin[i]);
        if self.skin[i].is_empty() {
            self.skin.remove(i);
        }
    }

    /// Puts skin `id` at `entry` (`None`: where the registry puts it). An
    /// entry other than `own` drops the `own` template and name.
    pub fn set_entry(&mut self, id: &str, entry: Option<Entry>) {
        self.edit_skin(id, |c| {
            if entry != Some(Entry::Own) {
                c.like = None;
                c.name = None;
            }
            c.entry = entry;
        });
    }

    /// Gives skin `id` its own entry, copying `like`'s (a model-only skin)
    /// under `name`.
    pub fn set_own(&mut self, id: &str, like: Option<String>, name: Option<String>) {
        self.edit_skin(id, |c| {
            c.entry = Some(Entry::Own);
            c.like = like;
            c.name = name.filter(|n| !n.trim().is_empty());
        });
    }

    /// Sets whether skin `id` stays hidden in the Field Guide until found.
    pub fn set_secret(&mut self, id: &str, secret: bool) {
        self.edit_skin(id, |c| c.secret = secret);
    }

    /// The species skin `id` was placed in, if it was.
    pub fn confirmed(&self, id: &str) -> Option<String> {
        match self.entry_of(id) {
            Some(Entry::Species(s)) => Some(s),
            _ => None,
        }
    }

    /// Whether the user kept skin `id` out of every species (its own,
    /// unused, or pending).
    pub fn rejected(&self, id: &str) -> bool {
        matches!(
            self.entry_of(id),
            Some(Entry::Own | Entry::Unused | Entry::Pending)
        )
    }

    /// Places `candidate` in `species` (replacing an earlier answer).
    pub fn confirm(&mut self, candidate: &str, species: &str) {
        self.set_entry(candidate, Some(Entry::Species(species.into())));
    }

    /// Keeps `candidate` on its own (replacing an earlier answer).
    pub fn reject(&mut self, candidate: &str) {
        self.set_entry(candidate, Some(Entry::Own));
    }

    /// Drops any placement for `candidate`: it is asked again.
    pub fn forget(&mut self, candidate: &str) {
        self.set_entry(candidate, None);
    }

    /// The merge with ID `id`, if any.
    pub fn merge_of(&self, id: &str) -> Option<&MergeChoice> {
        self.merge.iter().find(|m| m.id == id)
    }

    /// The merge `species` is in, if any.
    pub fn merged_into(&self, species: &str) -> Option<&MergeChoice> {
        self.merge
            .iter()
            .find(|m| m.species.iter().any(|s| s == species))
    }

    /// Adds or replaces a merge (by ID); one with fewer than two species
    /// is removed, and skins placed in it go back to the registry's place.
    pub fn set_merge(&mut self, m: MergeChoice) {
        self.merge.retain(|x| x.id != m.id);
        if m.species.len() >= 2 {
            self.merge.push(m);
        } else {
            let id = m.id;
            for c in &mut self.skin {
                if c.entry.as_ref() == Some(&Entry::Species(id.clone())) {
                    c.entry = None;
                }
            }
            self.skin.retain(|c| !c.is_empty());
            self.confirm.retain(|c| c.species != id);
        }
    }

    /// Converts every earlier `confirm` and `reject` into `[[skin]]`
    /// answers with the same place (D54). A converted confirmation of a
    /// skin with an entry of its own is then picked with its species too;
    /// nothing else changes. Clears the "kept" answer.
    pub fn convert_legacy(&mut self) {
        let confirms = std::mem::take(&mut self.confirm);
        let rejects = std::mem::take(&mut self.reject);
        for c in confirms {
            if !self.skin.iter().any(|s| s.id == c.candidate) {
                self.set_entry(&c.candidate, Some(Entry::Species(c.species)));
            }
        }
        for id in rejects {
            if !self.skin.iter().any(|s| s.id == id) {
                self.set_entry(&id, Some(Entry::Own));
            }
        }
        self.legacy_confirm = None;
    }

    /// Whether the recipe still needs the user's review of [`REVIEW_FOR`]'s
    /// changes: it was not reviewed for that release or a later one.
    pub fn needs_review(&self) -> bool {
        !self
            .reviewed
            .as_deref()
            .is_some_and(|r| release(r) >= release(REVIEW_FOR))
    }

    /// Marks the recipe as written by this format and reviewed for
    /// [`REVIEW_FOR`].
    pub fn mark_reviewed(&mut self) {
        self.version = SETTINGS_VERSION;
        self.reviewed = Some(REVIEW_FOR.into());
    }

    /// Whether any answer goes beyond what the earlier `confirm` and
    /// `reject` keys said (recipe schema 2, so older builds refuse the
    /// recipe rather than ignore it): a skin placed in another source's
    /// species or a merge, left out, or given its own entry from a
    /// template; or a merge. A placement within its source, on its own or
    /// pending stays schema 1.
    pub fn changes_gameplay(&self) -> bool {
        let source = |id: &str| id.split(':').next().unwrap_or_default().to_string();
        !self.merge.is_empty()
            || self
                .confirm
                .iter()
                .any(|c| source(&c.species) != source(&c.candidate))
            || self.skin.iter().any(|c| match &c.entry {
                Some(Entry::Species(t)) => source(t) != source(&c.id) || t.contains(":merge:"),
                Some(Entry::Unused) => true,
                Some(Entry::Own) => c.like.is_some(),
                Some(Entry::Pending) | None => false,
            })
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

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A release's numbers (`0.8.0` -> `[0, 8, 0]`); a part that is not a
/// number counts as 0.
fn release(v: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for (o, p) in out
        .iter_mut()
        .zip(v.trim().trim_start_matches('v').split('.'))
    {
        *o = p.trim().parse().unwrap_or(0);
    }
    out
}

#[cfg(test)]
mod tests;
