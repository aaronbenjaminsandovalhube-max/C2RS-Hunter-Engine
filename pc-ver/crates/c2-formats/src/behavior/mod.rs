//! `HUNTDAT/_BEHAVIOR.TXT`: Advanced Dinosaur Behavior settings (not in the
//! original game; design in `docs/BEHAVIOR.md`). The launcher writes it from
//! a recipe's `[settings.behavior]`; the engine reads it at the start of a
//! hunt. A game without the file plays the original's behaviour.
//!
//! Two parts, each switched on by its own global key:
//!
//! - **Awareness** (`awareness 1`): an animal half-notices the hunter before
//!   it is alarmed, walks over to look, and a predator that loses him goes
//!   to where it last knew him to be and searches.
//! - **Creature behavior** (`behavior 1`): per-animal archetypes and
//!   capabilities ([`archetype`]), sense multipliers and detection ranges,
//!   friend and foe lists, and the species that are its juveniles.
//!
//! One setting per line, `key value`; `;` starts a comment. Keys before the
//! first `animal` line are global; an `animal <name>` line (the name as
//! `_RES.TXT` gives it, case ignored) starts a section whose keys apply to
//! that animal only. Unset awareness keys inherit the global value, then
//! the built-in default; an unset capability comes from the archetype, and
//! without one the animal keeps its original behavior.
//!
//! ```text
//! awareness 1            ; the awareness part is on
//! behavior 1             ; the creature behavior part is on
//! suspicion 160          ; half-notices up to this percent of the alarm threshold
//! investigate_after 2    ; seconds of suspicion before it goes to look
//! search 20              ; seconds a predator searches (and a look may last)
//! animal Velociraptor
//! search 40
//! archetype pack_hunter
//! can scavenge 0         ; a capability switched off (1: on)
//! sight 120              ; sense multipliers, percent of its own
//! hearing 150
//! smell_range 30         ; detection range caps, cells
//! friend Velociraptor    ; one name per line
//! foe Allosaurus
//! animal Parasaurolophus
//! juvenile Para Juvenile ; a species that is its young (one per line)
//! juvenile_scale 85      ; members below this percent of its largest size are young
//! hunter_start wary      ; the hunter relationship: wary, trusted or friendly
//! hunter_eligible 1      ; quiet company moves it up (coexistence trust)
//! hunter_time 300        ; seconds of quiet company to friendly (trusted at half)
//! hunter_reset reset     ; what a threat does: reset, pause or decay
//! hunter_predator_ok 0   ; a carnivore needs this as well
//! ```

#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};

pub mod archetype;

pub use archetype::{Archetype, CapSet, Capability};

/// The path the settings are read from.
pub const PATH: &str = "HUNTDAT/_BEHAVIOR.TXT";

/// Built-in values, used where neither the animal nor the file sets one.
pub const DEFAULT_SUSPICION: u32 = 160;
pub const DEFAULT_INVESTIGATE: u32 = 2;
pub const DEFAULT_SEARCH: u32 = 20;

/// Accepted ranges (percent, seconds, seconds); values are clamped. A
/// suspicion of 100 leaves no band below the alarm threshold: the animal
/// never half-notices.
pub const SUSPICION_RANGE: (u32, u32) = (100, 300);
pub const INVESTIGATE_RANGE: (u32, u32) = (0, 30);
pub const SEARCH_RANGE: (u32, u32) = (0, 300);
/// Sense multipliers, percent of the species' own `_RES.TXT` value.
pub const SENSE_RANGE: (u32, u32) = (25, 400);
/// Detection range caps, cells.
pub const DETECT_RANGE: (u32, u32) = (1, 255);
/// Juvenile size threshold, percent of the species' largest size.
pub const JUVENILE_SCALE_RANGE: (u32, u32) = (10, 99);
/// Seconds of quiet company to friendly (trusted at half).
pub const HUNTER_TIME_RANGE: (u32, u32) = (10, 3600);
pub const DEFAULT_HUNTER_TIME: u32 = 300;

/// How an animal stands toward the hunter (`docs/BEHAVIOR.md` 2.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// The original behavior.
    #[default]
    Wary,
    /// Quiet company alone no longer alarms it; it keeps near him.
    Trusted,
    /// Standing or walking near it does not alarm it either; it keeps closer.
    Friendly,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Wary, Level::Trusted, Level::Friendly];

    pub fn name(self) -> &'static str {
        match self {
            Level::Wary => "wary",
            Level::Trusted => "trusted",
            Level::Friendly => "friendly",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        let s = s.trim();
        Self::ALL
            .into_iter()
            .find(|l| l.name().eq_ignore_ascii_case(s))
    }
}

/// What a threat action does to the trust an animal has built up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Reset {
    /// Back to its starting level, progress lost.
    #[default]
    Reset,
    /// Progress and level kept.
    Pause,
    /// A quarter of the time to friendly lost.
    Decay,
}

impl Reset {
    pub const ALL: [Reset; 3] = [Reset::Reset, Reset::Pause, Reset::Decay];

    pub fn name(self) -> &'static str {
        match self {
            Reset::Reset => "reset",
            Reset::Pause => "pause",
            Reset::Decay => "decay",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        let s = s.trim();
        Self::ALL
            .into_iter()
            .find(|r| r.name().eq_ignore_ascii_case(s))
    }
}

/// One animal's relationship with the hunter (`hunter_*` keys); `None`:
/// the default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hunter {
    /// Its level at the start of a hunt (default wary).
    pub start: Option<Level>,
    /// Quiet company moves it up (coexistence trust).
    pub eligible: Option<bool>,
    /// A carnivore may be trusted or friendly at all.
    pub predator_ok: Option<bool>,
    /// Seconds of quiet company to friendly.
    pub time: Option<u32>,
    pub reset: Option<Reset>,
}

impl Hunter {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Values brought into their accepted ranges.
    pub fn clamped(self) -> Hunter {
        let (lo, hi) = HUNTER_TIME_RANGE;
        Hunter {
            time: self.time.map(|t| t.clamp(lo, hi)),
            ..self
        }
    }

    /// The level it starts at when it has any relationship with the hunter
    /// at all: `None` unless it is eligible for coexistence or starts above
    /// wary, and for a `carnivore` only with `predator_ok`. The engine and
    /// the Field Guide share this rule.
    pub fn accepts(&self, carnivore: bool) -> Option<Level> {
        let start = self.start.unwrap_or_default();
        let any = self.eligible == Some(true) || start > Level::Wary;
        (any && (!carnivore || self.predator_ok == Some(true))).then_some(start)
    }

    /// Seconds of quiet company to friendly.
    pub fn time_s(&self) -> u32 {
        self.time.unwrap_or(DEFAULT_HUNTER_TIME)
    }

    fn lines(&self, out: &mut String) {
        if let Some(l) = self.start {
            out.push_str(&format!("hunter_start {}\n", l.name()));
        }
        for (key, v) in [
            ("hunter_eligible", self.eligible),
            ("hunter_predator_ok", self.predator_ok),
        ] {
            if let Some(v) = v {
                out.push_str(&format!("{key} {}\n", u8::from(v)));
            }
        }
        if let Some(t) = self.time {
            out.push_str(&format!("hunter_time {t}\n"));
        }
        if let Some(r) = self.reset {
            out.push_str(&format!("hunter_reset {}\n", r.name()));
        }
    }
}

/// One animal's awareness values: `None` inherits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Awareness {
    /// Percent of the alarm threshold up to which it half-notices.
    pub suspicion: Option<u32>,
    /// Seconds it stays suspicious before it goes to look.
    pub investigate_after: Option<u32>,
    /// Seconds a search (or a look) lasts.
    pub search: Option<u32>,
}

impl Awareness {
    /// Whether nothing is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Every unset field of `self` taken from `base`.
    pub fn over(self, base: Awareness) -> Awareness {
        Awareness {
            suspicion: self.suspicion.or(base.suspicion),
            investigate_after: self.investigate_after.or(base.investigate_after),
            search: self.search.or(base.search),
        }
    }

    /// Values brought into their accepted ranges.
    pub fn clamped(self) -> Awareness {
        let c = |v: Option<u32>, r: (u32, u32)| v.map(|v| v.clamp(r.0, r.1));
        Awareness {
            suspicion: c(self.suspicion, SUSPICION_RANGE),
            investigate_after: c(self.investigate_after, INVESTIGATE_RANGE),
            search: c(self.search, SEARCH_RANGE),
        }
    }

    /// Every field set: the file's value, else the built-in default
    /// (suspicion, investigate_after, search).
    pub fn resolved(self) -> [u32; 3] {
        [
            self.suspicion.unwrap_or(DEFAULT_SUSPICION),
            self.investigate_after.unwrap_or(DEFAULT_INVESTIGATE),
            self.search.unwrap_or(DEFAULT_SEARCH),
        ]
    }

    fn set(&mut self, key: &str, value: u32) -> bool {
        match key {
            "suspicion" => self.suspicion = Some(value),
            "investigate_after" => self.investigate_after = Some(value),
            "search" => self.search = Some(value),
            _ => return false,
        }
        true
    }

    fn lines(&self, out: &mut String) {
        for (key, v) in [
            ("suspicion", self.suspicion),
            ("investigate_after", self.investigate_after),
            ("search", self.search),
        ] {
            if let Some(v) = v {
                out.push_str(&format!("{key} {v}\n"));
            }
        }
    }
}

/// One animal's senses: multipliers on its own sight, hearing and smell
/// (percent; above 100 senses farther), and caps on how far each reaches
/// (cells). `None`: its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Senses {
    pub sight: Option<u32>,
    pub hearing: Option<u32>,
    pub smell: Option<u32>,
    pub sight_range: Option<u32>,
    pub hearing_range: Option<u32>,
    pub smell_range: Option<u32>,
}

impl Senses {
    const KEYS: [&'static str; 6] = [
        "sight",
        "hearing",
        "smell",
        "sight_range",
        "hearing_range",
        "smell_range",
    ];

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn fields(&self) -> [Option<u32>; 6] {
        [
            self.sight,
            self.hearing,
            self.smell,
            self.sight_range,
            self.hearing_range,
            self.smell_range,
        ]
    }

    fn field_mut(&mut self, key: &str) -> Option<&mut Option<u32>> {
        Some(match key {
            "sight" => &mut self.sight,
            "hearing" => &mut self.hearing,
            "smell" => &mut self.smell,
            "sight_range" => &mut self.sight_range,
            "hearing_range" => &mut self.hearing_range,
            "smell_range" => &mut self.smell_range,
            _ => return None,
        })
    }

    /// Values brought into their accepted ranges.
    pub fn clamped(self) -> Senses {
        let m = |v: Option<u32>| v.map(|v| v.clamp(SENSE_RANGE.0, SENSE_RANGE.1));
        let r = |v: Option<u32>| v.map(|v| v.clamp(DETECT_RANGE.0, DETECT_RANGE.1));
        Senses {
            sight: m(self.sight),
            hearing: m(self.hearing),
            smell: m(self.smell),
            sight_range: r(self.sight_range),
            hearing_range: r(self.hearing_range),
            smell_range: r(self.smell_range),
        }
    }
}

/// One animal's section.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Animal {
    /// Its resource name (as `_RES.TXT` gives it).
    pub name: String,
    pub awareness: Awareness,
    pub archetype: Option<Archetype>,
    /// Capabilities switched on or off explicitly (one entry each).
    pub caps: Vec<(Capability, bool)>,
    pub senses: Senses,
    /// Animals it herds, flees and defends with (animal-to-animal only).
    pub friends: Vec<String>,
    /// Animals it hunts (a carnivore) or flees or charges (a herbivore).
    pub foes: Vec<String>,
    /// Species that are its young: they herd with it and count as its
    /// juveniles (`juveniles` capability).
    pub juveniles: Vec<String>,
    /// Its own members below this percent of its largest size count as
    /// juveniles (`juveniles` capability).
    pub juvenile_scale: Option<u32>,
    /// Its relationship with the hunter.
    pub hunter: Hunter,
}

impl Animal {
    pub fn named(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Whether it sets nothing.
    pub fn is_empty(&self) -> bool {
        self.awareness.is_empty() && !self.has_behavior()
    }

    /// Whether it sets anything of the creature behavior part.
    pub fn has_behavior(&self) -> bool {
        self.archetype.is_some()
            || !self.caps.is_empty()
            || !self.senses.is_empty()
            || !self.friends.is_empty()
            || !self.foes.is_empty()
            || !self.juveniles.is_empty()
            || self.juvenile_scale.is_some()
            || !self.hunter.is_empty()
    }

    /// Its explicit switch for `cap`.
    pub fn cap(&self, cap: Capability) -> Option<bool> {
        self.caps.iter().find(|(c, _)| *c == cap).map(|(_, on)| *on)
    }

    /// Sets (`Some`) or clears its explicit switch for `cap`.
    pub fn set_cap(&mut self, cap: Capability, on: Option<bool>) {
        self.caps.retain(|(c, _)| *c != cap);
        if let Some(on) = on {
            self.caps.push((cap, on));
            self.caps.sort_by_key(|(c, _)| *c);
        }
    }

    /// Whether it lists `other` as a friend (`true`) or a foe (`false`).
    pub fn relation(&self, other: &str) -> Option<bool> {
        let is = |n: &String| n.trim().eq_ignore_ascii_case(other.trim());
        if self.friends.iter().any(is) {
            Some(true)
        } else if self.foes.iter().any(is) {
            Some(false)
        } else {
            None
        }
    }

    fn lines(&self, out: &mut String) {
        self.awareness.lines(out);
        if let Some(a) = self.archetype {
            out.push_str(&format!("archetype {}\n", a.name()));
        }
        for (c, on) in &self.caps {
            out.push_str(&format!("can {} {}\n", c.name(), u8::from(*on)));
        }
        for (key, v) in Senses::KEYS.iter().zip(self.senses.fields()) {
            if let Some(v) = v {
                out.push_str(&format!("{key} {v}\n"));
            }
        }
        for f in &self.friends {
            out.push_str(&format!("friend {f}\n"));
        }
        for f in &self.foes {
            out.push_str(&format!("foe {f}\n"));
        }
        for j in &self.juveniles {
            out.push_str(&format!("juvenile {j}\n"));
        }
        if let Some(v) = self.juvenile_scale {
            out.push_str(&format!("juvenile_scale {v}\n"));
        }
        self.hunter.lines(out);
    }

    /// Whether it lists `other` as one of its juvenile species.
    pub fn lists_juvenile(&self, other: &str) -> bool {
        self.juveniles
            .iter()
            .any(|n| n.trim().eq_ignore_ascii_case(other.trim()))
    }
}

/// The herd one animal keeps ([`Behavior::herd_of`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Herd {
    /// The species it herds with (its own name when it herds with its
    /// kind).
    pub mates: Vec<String>,
    /// The species that are its young.
    pub young: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Behavior {
    /// The awareness part is on.
    pub awareness: bool,
    /// The creature behavior part (archetypes, capabilities, senses,
    /// friends and foes) is on.
    pub enabled: bool,
    pub global: Awareness,
    /// Per-animal sections, by resource name.
    pub animals: Vec<Animal>,
}

impl Behavior {
    /// The section of the animal called `name`.
    pub fn animal(&self, name: &str) -> Option<&Animal> {
        let name = name.trim();
        self.animals
            .iter()
            .find(|a| a.name.trim().eq_ignore_ascii_case(name))
    }

    /// The awareness values for the animal called `name`: its own, then the
    /// global ones, then the built-in defaults.
    pub fn for_animal(&self, name: &str) -> [u32; 3] {
        let own = self.animal(name).map(|a| a.awareness).unwrap_or_default();
        own.over(self.global).resolved()
    }

    /// The archetype of the animal called `name`: its own, else `auto`
    /// (auto mode's guess, when that is on). `None` with the creature
    /// behavior part off.
    pub fn archetype(&self, name: &str, auto: Option<Archetype>) -> Option<Archetype> {
        if !self.enabled {
            return None;
        }
        self.animal(name).and_then(|a| a.archetype).or(auto)
    }

    /// Whether the animal called `name` has `cap`: its explicit switch,
    /// else its archetype's default ([`Self::archetype`]). `None`: neither
    /// says, and it keeps its original behavior.
    pub fn capability(&self, name: &str, cap: Capability, auto: Option<Archetype>) -> Option<bool> {
        if !self.enabled {
            return None;
        }
        self.animal(name)
            .and_then(|a| a.cap(cap))
            .or_else(|| self.archetype(name, auto).map(|a| a.defaults().has(cap)))
    }

    /// The senses of the animal called `name` (all `None` with the creature
    /// behavior part off).
    pub fn senses(&self, name: &str) -> Senses {
        match self.animal(name) {
            Some(a) if self.enabled => a.senses,
            _ => Senses::default(),
        }
    }

    /// The hunter relationship of the animal called `name` (phase 5; the
    /// default with the creature behavior part off).
    pub fn hunter(&self, name: &str) -> Hunter {
        match self.animal(name) {
            Some(a) if self.enabled => a.hunter,
            _ => Hunter::default(),
        }
    }

    /// The herd the animal called `name` keeps (herding, phase 2), among
    /// the animals `all`: the species it herds with (itself, mutual
    /// friends that herd, and adults that list it as their young), and
    /// its own young. `None` with the part off, or when it herds with no
    /// one. The engine's rule is `c2_core::dino::herding::Herding::new`.
    pub fn herd_of(&self, name: &str, all: &[String]) -> Option<Herd> {
        let herds = |n: &str| self.capability(n, Capability::Herd, None) == Some(true);
        let raises =
            |n: &str| herds(n) && self.capability(n, Capability::Juveniles, None) == Some(true);
        let lists =
            |a: &str, j: &str| raises(a) && self.animal(a).is_some_and(|x| x.lists_juvenile(j));
        let friend = |a: &str, b: &str| self.animal(a).and_then(|x| x.relation(b)) == Some(true);
        let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
        let mut h = Herd::default();
        for o in all {
            let mate = if same(o, name) {
                herds(name)
            } else {
                herds(name) && herds(o) && friend(name, o) && friend(o, name) || lists(o, name)
            };
            if mate {
                h.mates.push(o.clone());
            }
            if !same(o, name) && lists(name, o) {
                h.young.push(o.clone());
            }
        }
        (!h.mates.is_empty() || !h.young.is_empty()).then_some(h)
    }

    fn animal_mut(&mut self, name: &str) -> usize {
        match self
            .animals
            .iter()
            .position(|a| a.name.trim().eq_ignore_ascii_case(name.trim()))
        {
            Some(i) => i,
            None => {
                self.animals.push(Animal::named(name));
                self.animals.len() - 1
            }
        }
    }

    /// Reads the file. Unknown keys and bad values are skipped, so a newer
    /// file still loads; values are clamped into their ranges.
    pub fn parse(bytes: &[u8]) -> Self {
        Self::parse_report(bytes).0
    }

    /// [`Self::parse`], and a note for each line it skipped (an unknown
    /// key, archetype or capability, or a bad value).
    pub fn parse_report(bytes: &[u8]) -> (Self, Vec<String>) {
        let text = String::from_utf8_lossy(bytes);
        let mut f = Self::default();
        let mut skipped = Vec::new();
        let mut current: Option<usize> = None;
        for (n, line) in text.lines().enumerate() {
            let line = line.split(';').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (key, rest) = match line.split_once(char::is_whitespace) {
                Some((k, r)) => (k.to_ascii_lowercase(), r.trim()),
                None => (line.to_ascii_lowercase(), ""),
            };
            let mut skip = |why: &str| skipped.push(format!("line {}: {why}: {line}", n + 1));
            if key == "animal" {
                current = (!rest.is_empty()).then(|| f.animal_mut(rest));
                continue;
            }
            // Keys whose value is a name.
            if let Some(i) = current {
                let a = &mut f.animals[i];
                match key.as_str() {
                    "archetype" => {
                        match Archetype::from_name(rest) {
                            Some(t) => a.archetype = Some(t),
                            None => skip("unknown archetype"),
                        }
                        continue;
                    }
                    "can" => {
                        let mut it = rest.split_whitespace();
                        let cap = it.next().and_then(Capability::from_name);
                        let on = it.next().and_then(|v| v.parse::<u32>().ok());
                        match (cap, on) {
                            (Some(c), Some(on)) => a.set_cap(c, Some(on != 0)),
                            _ => skip("unknown capability or bad value"),
                        }
                        continue;
                    }
                    "friend" | "foe" | "juvenile" if !rest.is_empty() => {
                        let list = match key.as_str() {
                            "friend" => &mut a.friends,
                            "foe" => &mut a.foes,
                            _ => &mut a.juveniles,
                        };
                        if !list.iter().any(|x| x.eq_ignore_ascii_case(rest)) {
                            list.push(rest.into());
                        }
                        continue;
                    }
                    "hunter_start" => {
                        match Level::from_name(rest) {
                            Some(l) => a.hunter.start = Some(l),
                            None => skip("unknown hunter level"),
                        }
                        continue;
                    }
                    "hunter_reset" => {
                        match Reset::from_name(rest) {
                            Some(r) => a.hunter.reset = Some(r),
                            None => skip("unknown hunter reset"),
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            let Ok(v) = rest.parse::<u32>() else {
                skip("unknown key or bad value");
                continue;
            };
            let known = match (key.as_str(), current) {
                ("awareness", None) => {
                    f.awareness = v != 0;
                    true
                }
                ("behavior", None) => {
                    f.enabled = v != 0;
                    true
                }
                (_, None) => f.global.set(&key, v),
                (_, Some(i)) => {
                    let a = &mut f.animals[i];
                    match a.senses.field_mut(&key) {
                        Some(slot) => {
                            *slot = Some(v);
                            true
                        }
                        None if key == "juvenile_scale" => {
                            a.juvenile_scale = Some(v);
                            true
                        }
                        None if key == "hunter_eligible" => {
                            a.hunter.eligible = Some(v != 0);
                            true
                        }
                        None if key == "hunter_predator_ok" => {
                            a.hunter.predator_ok = Some(v != 0);
                            true
                        }
                        None if key == "hunter_time" => {
                            a.hunter.time = Some(v);
                            true
                        }
                        None => a.awareness.set(&key, v),
                    }
                }
            };
            if !known {
                skip("unknown key");
            }
        }
        f.global = f.global.clamped();
        for a in &mut f.animals {
            a.awareness = a.awareness.clamped();
            a.senses = a.senses.clamped();
            let (lo, hi) = JUVENILE_SCALE_RANGE;
            a.juvenile_scale = a.juvenile_scale.map(|v| v.clamp(lo, hi));
            a.hunter = a.hunter.clamped();
        }
        f.animals.retain(|a| !a.is_empty());
        (f, skipped)
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        let mut s = String::from("; Advanced behavior (from the recipe's [settings.behavior])\n");
        s.push_str(&format!("awareness {}\n", u8::from(self.awareness)));
        if self.enabled {
            s.push_str("behavior 1\n");
        }
        self.global.lines(&mut s);
        for a in self.animals.iter().filter(|a| !a.is_empty()) {
            s.push_str(&format!("animal {}\n", a.name));
            a.lines(&mut s);
        }
        s
    }
}

#[cfg(test)]
mod tests;
