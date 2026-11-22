//! A recipe's `[settings.behavior]` (the launcher's Advanced tab, "Advanced
//! Dinosaur Behavior and AI"): written into the built game as
//! `HUNTDAT/_BEHAVIOR.TXT` ([`c2_formats::behavior`]). Design:
//! `docs/BEHAVIOR.md`. Two parts, each with its own switch: awareness, and
//! creature behavior (archetypes, capabilities, senses, friends and foes).
//! One list of animals serves both.
//!
//! ```toml
//! [settings.behavior]
//! enabled = true           # creature behavior
//!
//! [settings.behavior.awareness]
//! enabled = true
//! suspicion = 160          # half-notices up to this percent of the alarm threshold
//! investigate_after = 2    # seconds of suspicion before it goes to look
//! search = 20              # seconds a predator searches where it lost the hunter
//!
//! [[settings.behavior.animals]]
//! name = "Velociraptor"
//! archetype = "pack_hunter"
//! capabilities = { scavenge = false }
//! senses = { sight = 1.2, hearing = 1.5, smell_range = 30 }
//! friends = ["Velociraptor"]
//! foes = ["Gallimimus"]
//! search = 40              # awareness keys; unset ones inherit the global value
//!
//! [[settings.behavior.animals]]
//! name = "Parasaurolophus"
//! archetype = "herd_grazer" # herds, with juveniles and circle defense
//! juveniles = ["Para Juvenile"]  # species that are its young
//! juvenile_scale = 85       # its members below 85% of its largest size are young
//! # The hunter relationship: quiet company (crouched, nearby, no shots or
//! # calls) for `time` seconds makes it friendly, trusted at half.
//! hunter = { start = "wary", eligible = true, time = 300, reset = "reset" }
//! ```
//!
//! Recipes written before creature behavior kept their per-animal awareness
//! values in `[[settings.behavior.awareness.animals]]`; those still load and
//! are saved in `[[settings.behavior.animals]]`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use c2_formats::behavior::{self as fmt, Archetype, Capability};
use c2_vfs::{MemBackend, Vfs};

/// One animal's sense settings: multipliers on its own sight, hearing and
/// smell (1.0: unchanged), and detection range caps in cells.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Senses {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sight: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hearing: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smell: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sight_range: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hearing_range: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smell_range: Option<u32>,
}

impl Senses {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The settings file's form (multipliers as percent).
    pub fn values(&self) -> fmt::Senses {
        let pct = |v: Option<f32>| v.map(|v| (v.max(0.0) * 100.0).round() as u32);
        fmt::Senses {
            sight: pct(self.sight),
            hearing: pct(self.hearing),
            smell: pct(self.smell),
            sight_range: self.sight_range,
            hearing_range: self.hearing_range,
            smell_range: self.smell_range,
        }
    }
}

/// One animal's relationship with the hunter (phase 5): `hunter = { ... }`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HunterRel {
    /// `wary` (default), `trusted` or `friendly`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// Quiet company moves it up (coexistence trust).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eligible: Option<bool>,
    /// A carnivore needs this to be trusted or friendly at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predator_ok: Option<bool>,
    /// Seconds of quiet company to friendly (trusted at half).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<u32>,
    /// What a threat does: `reset` (default), `pause` or `decay`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset: Option<String>,
}

impl HunterRel {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The settings file's form (unknown names left out; validation
    /// reports them).
    pub fn values(&self) -> fmt::Hunter {
        fmt::Hunter {
            start: self.start.as_deref().and_then(fmt::Level::from_name),
            eligible: self.eligible,
            predator_ok: self.predator_ok,
            time: self.time,
            reset: self.reset.as_deref().and_then(fmt::Reset::from_name),
        }
        .clamped()
    }
}

/// One animal's settings; absent keys inherit.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animal {
    /// The animal's resource name (as `_RES.TXT` gives it).
    pub name: String,
    /// Creature behavior: an archetype name ([`Archetype::name`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archetype: Option<String>,
    /// Creature behavior: capabilities switched on or off, by name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub capabilities: BTreeMap<String, bool>,
    #[serde(skip_serializing_if = "Senses::is_empty")]
    pub senses: Senses,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub friends: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub foes: Vec<String>,
    /// Creature behavior: species that are its young (herding, phase 2).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub juveniles: Vec<String>,
    /// Creature behavior: its members below this percent of its largest
    /// size are young.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub juvenile_scale: Option<u32>,
    /// Creature behavior: its relationship with the hunter (phase 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hunter: Option<HunterRel>,
    /// Awareness.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspicion: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub investigate_after: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<u32>,
}

impl Animal {
    pub fn named(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Its awareness values.
    pub fn values(&self) -> fmt::Awareness {
        fmt::Awareness {
            suspicion: self.suspicion,
            investigate_after: self.investigate_after,
            search: self.search,
        }
    }

    /// Whether it sets nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::named(&self.name)
    }

    /// The settings file's creature behavior values (unknown archetype
    /// and capability names left out; validation reports them).
    fn creature(&self, out: &mut fmt::Animal) {
        out.archetype = self.archetype.as_deref().and_then(Archetype::from_name);
        for (k, on) in &self.capabilities {
            if let Some(c) = Capability::from_name(k) {
                out.set_cap(c, Some(*on));
            }
        }
        out.senses = self.senses.values().clamped();
        let names = |v: &[String]| {
            v.iter()
                .map(|n| n.trim())
                .filter(|n| !n.is_empty())
                .map(String::from)
                .collect()
        };
        out.friends = names(&self.friends);
        out.foes = names(&self.foes);
        out.juveniles = names(&self.juveniles);
        let (lo, hi) = fmt::JUVENILE_SCALE_RANGE;
        out.juvenile_scale = self.juvenile_scale.map(|v| v.clamp(lo, hi));
        out.hunter = self
            .hunter
            .as_ref()
            .map(HunterRel::values)
            .unwrap_or_default();
    }

    /// Whether it sets anything of the creature behavior part.
    pub fn has_creature(&self) -> bool {
        self.archetype.is_some()
            || !self.capabilities.is_empty()
            || !self.senses.is_empty()
            || !self.friends.is_empty()
            || !self.foes.is_empty()
            || !self.juveniles.is_empty()
            || self.juvenile_scale.is_some()
            || self.hunter.as_ref().is_some_and(|h| !h.is_empty())
    }
}

/// `[settings.behavior.awareness]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Awareness {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspicion: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub investigate_after: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<u32>,
    /// Older recipes' per-animal values: read, moved into
    /// [`Behavior::animals`], never written.
    #[serde(skip_serializing)]
    pub animals: Vec<Animal>,
}

impl Awareness {
    pub fn values(&self) -> fmt::Awareness {
        fmt::Awareness {
            suspicion: self.suspicion,
            investigate_after: self.investigate_after,
            search: self.search,
        }
    }
}

/// `[settings.behavior]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, from = "Stored")]
pub struct Behavior {
    /// The creature behavior part is on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub awareness: Option<Awareness>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub animals: Vec<Animal>,
}

/// [`Behavior`] as a recipe stores it, before older per-animal awareness
/// values are moved.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Stored {
    enabled: bool,
    awareness: Option<Awareness>,
    animals: Vec<Animal>,
}

impl From<Stored> for Behavior {
    fn from(s: Stored) -> Self {
        let mut b = Behavior {
            enabled: s.enabled,
            awareness: s.awareness,
            animals: s.animals,
        };
        let old = b
            .awareness
            .as_mut()
            .map(|a| std::mem::take(&mut a.animals))
            .unwrap_or_default();
        for x in old {
            let slot = b.animal_mut(&x.name);
            slot.suspicion = slot.suspicion.or(x.suspicion);
            slot.investigate_after = slot.investigate_after.or(x.investigate_after);
            slot.search = slot.search.or(x.search);
        }
        b
    }
}

impl Behavior {
    fn awareness_on(&self) -> Option<&Awareness> {
        self.awareness.as_ref().filter(|a| a.enabled)
    }

    /// Whether any part is on.
    pub fn is_active(&self) -> bool {
        self.enabled || self.awareness_on().is_some()
    }

    /// The entry for the animal called `name`, added if missing.
    pub fn animal_mut(&mut self, name: &str) -> &mut Animal {
        let i = match self.animals.iter().position(|x| x.name == name) {
            Some(i) => i,
            None => {
                self.animals.push(Animal::named(name));
                self.animals.len() - 1
            }
        };
        &mut self.animals[i]
    }

    /// The entry for the animal called `name` (case ignored).
    pub fn animal(&self, name: &str) -> Option<&Animal> {
        self.animals
            .iter()
            .find(|x| x.name.trim().eq_ignore_ascii_case(name.trim()))
    }

    /// The settings file's form: only the parts that are on, and animals
    /// that change nothing left out.
    pub fn to_format(&self) -> fmt::Behavior {
        let aware = self.awareness_on();
        let animals = self
            .animals
            .iter()
            .filter(|x| !x.name.trim().is_empty())
            .map(|x| {
                let mut a = fmt::Animal::named(x.name.trim());
                if aware.is_some() {
                    a.awareness = x.values().clamped();
                }
                if self.enabled {
                    x.creature(&mut a);
                }
                a
            })
            .filter(|a| !a.is_empty())
            .collect();
        fmt::Behavior {
            awareness: aware.is_some(),
            enabled: self.enabled,
            global: aware.map(|a| a.values().clamped()).unwrap_or_default(),
            animals,
        }
    }

    /// The layer to put over a built game, when a part is on.
    pub fn layer(&self) -> Option<MemBackend> {
        if !self.is_active() {
            return None;
        }
        let mut m = MemBackend::new();
        m.insert(fmt::PATH, self.to_format().to_text().into_bytes());
        Some(m)
    }

    /// Puts the layer over `vfs` (nothing when off). True when it did.
    pub fn push(&self, vfs: &mut Vfs) -> bool {
        match self.layer() {
            Some(l) => {
                vfs.push("behavior settings", Box::new(l));
                true
            }
            None => false,
        }
    }
}

/// Sense multipliers a recipe may give (the file's percent range).
const SENSE_K: (f32, f32) = (
    fmt::SENSE_RANGE.0 as f32 / 100.0,
    fmt::SENSE_RANGE.1 as f32 / 100.0,
);

/// The recipe checks for `[settings.behavior]` (warnings only; see
/// [`crate::validate`]). `names`: the built game's, when known: animal
/// names are then checked, and with their AI numbers and prices so is a
/// pair of friends one of which hunts the other on `predation`'s food
/// chain.
pub fn check(
    b: &Behavior,
    predation: Option<&crate::predation::Predation>,
    names: Option<&crate::validate::Names>,
    warn: &mut dyn FnMut(String, String),
) {
    let root = "settings.behavior";
    let mut range = |at: String, v: fmt::Awareness| {
        for (key, v, (lo, hi)) in [
            ("suspicion", v.suspicion, fmt::SUSPICION_RANGE),
            (
                "investigate_after",
                v.investigate_after,
                fmt::INVESTIGATE_RANGE,
            ),
            ("search", v.search, fmt::SEARCH_RANGE),
        ] {
            if let Some(v) = v.filter(|v| !(lo..=hi).contains(v)) {
                warn(
                    format!("{at}.{key}"),
                    format!("{v} is outside {lo}..={hi}; {} is used", v.clamp(lo, hi)),
                );
            }
        }
    };
    if let Some(a) = &b.awareness {
        range(format!("{root}.awareness"), a.values());
    }
    for (i, x) in b.animals.iter().enumerate() {
        range(format!("{root}.animals[{i}]"), x.values());
    }
    let known = |n: &str| {
        names.is_none_or(|ns| {
            ns.animals
                .iter()
                .any(|a| a.trim().eq_ignore_ascii_case(n.trim()))
        })
    };
    if !b.enabled && b.animals.iter().any(Animal::has_creature) {
        warn(
            format!("{root}.enabled"),
            "creature behavior is off; archetypes, capabilities, senses, friends, foes, \
             juveniles and the hunter relationship are ignored"
                .into(),
        );
    }
    for (i, x) in b.animals.iter().enumerate() {
        let at = format!("{root}.animals[{i}]");
        if !x.name.trim().is_empty() && !known(&x.name) {
            warn(
                format!("{at}.name"),
                format!("the game has no animal named {:?}; skipped", x.name),
            );
        }
        if let Some(t) = x.archetype.as_deref() {
            if Archetype::from_name(t).is_none() {
                let all: Vec<&str> = Archetype::ALL.iter().map(|a| a.name()).collect();
                warn(
                    format!("{at}.archetype"),
                    format!("{t:?} is not an archetype ({}); ignored", all.join(", ")),
                );
            }
        }
        for k in x.capabilities.keys() {
            match Capability::from_name(k) {
                None => warn(
                    format!("{at}.capabilities.{k}"),
                    "not a capability; ignored".into(),
                ),
                Some(c) if !c.applied() => warn(
                    format!("{at}.capabilities.{k}"),
                    "not implemented yet; kept for a later version".into(),
                ),
                Some(_) => {}
            }
        }
        let s = &x.senses;
        for (key, v) in [
            ("sight", s.sight),
            ("hearing", s.hearing),
            ("smell", s.smell),
        ] {
            if let Some(v) = v.filter(|v| !(SENSE_K.0..=SENSE_K.1).contains(v)) {
                warn(
                    format!("{at}.senses.{key}"),
                    format!(
                        "{v} is outside {}..={}; {} is used",
                        SENSE_K.0,
                        SENSE_K.1,
                        v.clamp(SENSE_K.0, SENSE_K.1)
                    ),
                );
            }
        }
        let (lo, hi) = fmt::DETECT_RANGE;
        for (key, v) in [
            ("sight_range", s.sight_range),
            ("hearing_range", s.hearing_range),
            ("smell_range", s.smell_range),
        ] {
            if let Some(v) = v.filter(|v| !(lo..=hi).contains(v)) {
                warn(
                    format!("{at}.senses.{key}"),
                    format!(
                        "{v} is outside {lo}..={hi} cells; {} is used",
                        v.clamp(lo, hi)
                    ),
                );
            }
        }
        for (list, names_of) in [
            ("friends", &x.friends),
            ("foes", &x.foes),
            ("juveniles", &x.juveniles),
        ] {
            for (j, n) in names_of.iter().enumerate() {
                if !n.trim().is_empty() && !known(n) {
                    warn(
                        format!("{at}.{list}[{j}]"),
                        format!("the game has no animal named {n:?}; skipped"),
                    );
                }
            }
        }
        let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
        for (j, n) in x.juveniles.iter().enumerate() {
            if same(n, &x.name) {
                warn(
                    format!("{at}.juveniles[{j}]"),
                    "an animal cannot be its own juvenile; use juvenile_scale; ignored".into(),
                );
            }
        }
        if let Some(v) = x.juvenile_scale {
            let (lo, hi) = fmt::JUVENILE_SCALE_RANGE;
            if !(lo..=hi).contains(&v) {
                warn(
                    format!("{at}.juvenile_scale"),
                    format!("{v} is outside {lo}..={hi}; {} is used", v.clamp(lo, hi)),
                );
            }
        }
        if let Some(h) = &x.hunter {
            check_hunter(h, &format!("{at}.hunter"), warn);
        }
        for (j, n) in x.foes.iter().enumerate() {
            if x.friends.iter().any(|f| same(f, n)) {
                warn(
                    format!("{at}.foes[{j}]"),
                    format!(
                        "{n:?} is listed as both a friend and a foe; it is treated as a friend"
                    ),
                );
            } else if same(n, &x.name) {
                warn(
                    format!("{at}.foes[{j}]"),
                    "an animal cannot be its own foe; ignored".into(),
                );
            }
        }
        for (j, n) in x.friends.iter().enumerate() {
            let other = b.animal(n);
            if other.is_some_and(|o| o.foes.iter().any(|f| same(f, &x.name))) {
                warn(
                    format!("{at}.friends[{j}]"),
                    format!("{n:?} lists {:?} as a foe", x.name),
                );
            } else if let Some(who) = chain_hunter(predation, names, &x.name, n) {
                warn(
                    format!("{at}.friends[{j}]"),
                    format!(
                        "{who:?} hunts the other on the food chain; friends should not be \
                         predator and prey"
                    ),
                );
            }
        }
    }
}

/// The checks for one animal's `hunter` table.
fn check_hunter(h: &HunterRel, at: &str, warn: &mut dyn FnMut(String, String)) {
    if let Some(s) = h.start.as_deref() {
        if fmt::Level::from_name(s).is_none() {
            warn(
                format!("{at}.start"),
                format!("{s:?} is not a level (wary, trusted, friendly); wary is used"),
            );
        }
    }
    if let Some(r) = h.reset.as_deref() {
        if fmt::Reset::from_name(r).is_none() {
            warn(
                format!("{at}.reset"),
                format!("{r:?} is not a reset (reset, pause, decay); reset is used"),
            );
        }
    }
    if let Some(t) = h.time {
        let (lo, hi) = fmt::HUNTER_TIME_RANGE;
        if !(lo..=hi).contains(&t) {
            warn(
                format!("{at}.time"),
                format!("{t} is outside {lo}..={hi} s; {} is used", t.clamp(lo, hi)),
            );
        }
    }
}

/// Which of `a` and `b` hunts the other on `p`'s food chain (with
/// predation on, and the game's AI numbers and prices known).
fn chain_hunter<'a>(
    p: Option<&crate::predation::Predation>,
    names: Option<&crate::validate::Names>,
    a: &'a str,
    b: &'a str,
) -> Option<&'a str> {
    use c2_formats::predation::{chain_hunts, Diet};
    let p = p.filter(|p| p.enabled)?;
    let n = names.filter(|n| n.animal_facts.len() == n.animals.len())?;
    let f = p.to_format();
    let link = |name: &str| {
        let i = n
            .animals
            .iter()
            .position(|x| x.trim().eq_ignore_ascii_case(name.trim()))?;
        let (ai, price) = n.animal_facts[i];
        let tag = f.animal(name);
        let guess = Archetype::guess(ai?, false)?;
        let diet = tag.and_then(|t| t.diet).unwrap_or(if guess.predator() {
            Diet::Carnivore
        } else {
            Diet::Herbivore
        });
        Some(c2_formats::predation::Link {
            diet: Some(diet),
            defensive: tag.is_some_and(|t| t.defensive),
            pos: f.chain_pos(name),
            price: price.max(0),
        })
    };
    let (la, lb) = (link(a)?, link(b)?);
    let fights = f.carnivore_fights;
    if chain_hunts(la, lb, fights) {
        Some(a)
    } else if chain_hunts(lb, la, fights) {
        Some(b)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Behavior {
        toml::from_str(text).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_recipe_section_becomes_the_settings_file() {
        let b = parse(
            r#"
            [awareness]
            enabled = true
            search = 30
            [[animals]]
            name = "Raptor"
            suspicion = 250
            [[animals]]
            name = "Plain"
            "#,
        );
        let want = b.to_format();
        assert!(want.awareness);
        assert_eq!(want.animals.len(), 1, "unchanged animals are left out");
        let mut vfs = Vfs::new();
        assert!(b.push(&mut vfs));
        let back = fmt::Behavior::parse(&vfs.read(fmt::PATH).unwrap_or_default());
        assert_eq!(back, want);
        assert_eq!(back.for_animal("raptor"), [250, 2, 30]);
    }

    #[test]
    fn creature_behavior_reaches_the_file() {
        let b = parse(
            r#"
            enabled = true
            [[animals]]
            name = "Velociraptor"
            archetype = "pack_hunter"
            capabilities = { scavenge = false, teleport = true }
            senses = { sight = 1.25, smell_range = 30 }
            friends = ["Velociraptor", " "]
            foes = ["Gallimimus"]
            search = 40
            "#,
        );
        assert!(b.is_active());
        let f = b.to_format();
        assert!(f.enabled && !f.awareness);
        let a = f.animal("velociraptor").cloned().unwrap_or_default();
        assert_eq!(a.archetype, Some(Archetype::PackHunter));
        assert_eq!(
            a.caps,
            [(Capability::Scavenge, false)],
            "unknown names dropped"
        );
        assert_eq!(a.senses.sight, Some(125));
        assert_eq!(a.senses.smell_range, Some(30));
        assert_eq!(a.friends, ["Velociraptor"]);
        assert_eq!(a.foes, ["Gallimimus"]);
        assert!(a.awareness.is_empty(), "awareness is off");
        assert_eq!(fmt::Behavior::parse(f.to_text().as_bytes()), f);
    }

    #[test]
    fn juveniles_reach_the_file_and_bad_ones_are_reported() {
        let b = parse(
            r#"
            enabled = true
            [[animals]]
            name = "Para"
            archetype = "herd_grazer"
            juveniles = ["Para Juvenile", "Para", "Ghost"]
            juvenile_scale = 150
            "#,
        );
        let a = b.to_format().animal("para").cloned().unwrap_or_default();
        assert_eq!(a.juveniles, ["Para Juvenile", "Para", "Ghost"]);
        assert_eq!(a.juvenile_scale, Some(fmt::JUVENILE_SCALE_RANGE.1));
        let names = crate::validate::Names {
            animals: vec!["Para".into(), "Para Juvenile".into()],
            ..Default::default()
        };
        let mut warned = Vec::new();
        check(&b, None, Some(&names), &mut |at, _| warned.push(at));
        assert_eq!(
            warned,
            [
                "settings.behavior.animals[0].juveniles[2]",
                "settings.behavior.animals[0].juveniles[1]",
                "settings.behavior.animals[0].juvenile_scale",
            ]
        );
        let off = Behavior {
            enabled: false,
            ..b
        };
        let mut warned = Vec::new();
        check(&off, None, None, &mut |at, _| warned.push(at));
        assert!(warned.contains(&"settings.behavior.enabled".to_string()));
    }

    #[test]
    fn the_hunter_relationship_reaches_the_file_and_bad_names_are_reported() {
        let b = parse(
            r#"
            enabled = true
            [[animals]]
            name = "Para"
            hunter = { eligible = true, time = 60, reset = "decay" }
            [[animals]]
            name = "Rex"
            hunter = { start = "fond", reset = "forget", time = 5 }
            "#,
        );
        let f = b.to_format();
        let para = f.hunter("para");
        assert_eq!(para.eligible, Some(true));
        assert_eq!(para.time, Some(60));
        assert_eq!(para.reset, Some(fmt::Reset::Decay));
        let rex = f.hunter("rex");
        assert_eq!(
            (rex.start, rex.reset),
            (None, None),
            "unknown names dropped"
        );
        assert_eq!(rex.time, Some(fmt::HUNTER_TIME_RANGE.0));
        assert_eq!(fmt::Behavior::parse(f.to_text().as_bytes()), f);
        let mut warned = Vec::new();
        check(&b, None, None, &mut |at, _| warned.push(at));
        assert_eq!(
            warned,
            [
                "settings.behavior.animals[1].hunter.start",
                "settings.behavior.animals[1].hunter.reset",
                "settings.behavior.animals[1].hunter.time",
            ]
        );
        let back: Behavior = toml::from_str(&toml::to_string(&b).unwrap_or_default())
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, b, "the recipe round trip");
    }

    #[test]
    fn off_writes_nothing() {
        let b = parse("[awareness]\nenabled = false\nsearch = 30\n");
        assert!(!b.is_active());
        assert!(!b.push(&mut Vfs::new()));
        assert!(!Behavior::default().push(&mut Vfs::new()));
        let b = parse("[[animals]]\nname = \"Rex\"\narchetype = \"apex\"\n");
        assert!(!b.is_active(), "values without a switch on");
        assert!(!b.push(&mut Vfs::new()));
    }

    #[test]
    fn older_awareness_rows_move_into_the_animal_list() {
        let text = "[recipe]\nname = \"t\"\n[settings.behavior.awareness]\nenabled = true\n\
                    search = 15\n[[settings.behavior.awareness.animals]]\nname = \"Rex\"\n\
                    investigate_after = 5\n";
        let r: crate::recipe::Recipe = toml::from_str(text).unwrap_or_else(|e| panic!("{e}"));
        let b = r.settings.behavior.clone().unwrap_or_default();
        assert_eq!(b.awareness.as_ref().and_then(|a| a.search), Some(15));
        assert_eq!(b.animals[0].name, "Rex");
        assert_eq!(b.animals[0].investigate_after, Some(5));
        let saved = toml::to_string(&r).unwrap_or_default();
        assert!(
            saved.contains("[[settings.behavior.animals]]") && !saved.contains("awareness.animals"),
            "{saved}"
        );
        let back: crate::recipe::Recipe = toml::from_str(&saved).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back.settings.behavior, r.settings.behavior);
    }

    #[test]
    fn a_recipe_keeps_creature_behavior_through_save_and_load() {
        let text = "[recipe]\nname = \"t\"\n[settings.behavior]\nenabled = true\n\
                    [[settings.behavior.animals]]\nname = \"Rex\"\narchetype = \"apex\"\n\
                    foes = [\"Raptor\"]\ncapabilities = { search = true }\n\
                    senses = { hearing = 1.5 }\n";
        let r: crate::recipe::Recipe = toml::from_str(text).unwrap_or_else(|e| panic!("{e}"));
        let saved = toml::to_string(&r).unwrap_or_default();
        let back: crate::recipe::Recipe =
            toml::from_str(&saved).unwrap_or_else(|e| panic!("{saved}\n{e}"));
        assert_eq!(back.settings.behavior, r.settings.behavior);
        assert!(back.settings.behavior.is_some_and(|b| b.enabled));
    }
}
