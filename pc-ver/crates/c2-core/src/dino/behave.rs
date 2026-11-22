//! Creature behavior (an instance setting, `_BEHAVIOR.TXT`'s `behavior 1`;
//! not in the original): each species' archetype and capabilities, its
//! senses, and whom it lists as a friend or a foe. Design:
//! `docs/BEHAVIOR.md`, phase 1.
//!
//! No AI is changed. The senses scale the original's detection values
//! ([`Hunt::notice`], `MakeNoise`, and predation's animal-to-animal
//! check); capabilities and the friend and foe lists are folded into
//! predation's relation table ([`super::predation::Rules::with_behavior`])
//! and awareness's per-species values ([`super::aware::Rules::from_file`]).
//! Nothing here draws from the random stream.
//!
//! [`Hunt::notice`]: crate::game::Hunt

#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, vec, vec::Vec};

use c2_formats::behavior::{self as fmt, Archetype, Capability};

use super::Species;
use crate::CELL;

/// One species' senses: multipliers on its own sight, hearing and smell
/// values (above 1: it senses farther), and the farthest each reaches,
/// units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Senses {
    pub sight: f32,
    pub hearing: f32,
    pub smell: f32,
    pub sight_range: f32,
    pub hearing_range: f32,
    pub smell_range: f32,
}

impl Default for Senses {
    /// Its own senses, unchanged.
    fn default() -> Self {
        Self {
            sight: 1.0,
            hearing: 1.0,
            smell: 1.0,
            sight_range: f32::INFINITY,
            hearing_range: f32::INFINITY,
            smell_range: f32::INFINITY,
        }
    }
}

impl Senses {
    fn from_file(s: fmt::Senses) -> Self {
        let k = |v: Option<u32>| v.map_or(1.0, |p| p as f32 / 100.0);
        let r = |v: Option<u32>| v.map_or(f32::INFINITY, |c| c as f32 * CELL);
        Self {
            sight: k(s.sight),
            hearing: k(s.hearing),
            smell: k(s.smell),
            sight_range: r(s.sight_range),
            hearing_range: r(s.hearing_range),
            smell_range: r(s.smell_range),
        }
    }

    /// A sight detection value (below 1: it sees) at distance `d`, units.
    pub fn sight_k(&self, k: f32, d: f32) -> f32 {
        if d > self.sight_range {
            f32::INFINITY
        } else {
            k / self.sight
        }
    }

    /// A smell detection value at distance `d`.
    pub fn smell_k(&self, k: f32, d: f32) -> f32 {
        if d > self.smell_range {
            f32::INFINITY
        } else {
            k / self.smell
        }
    }

    /// How far a noise of reach `range` is heard: scaled by hearing, then
    /// capped.
    pub fn heard_within(&self, range: f32) -> f32 {
        (range * self.hearing).min(self.hearing_range)
    }
}

/// One species' resolved values.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Entry {
    pub archetype: Option<Archetype>,
    pub senses: Senses,
}

/// Every species' values (index = `Character::ctype`).
#[derive(Debug, Clone, Default)]
pub struct Rules {
    pub per_species: Vec<Entry>,
    /// Explicit capability switches per species.
    caps: Vec<Vec<(Capability, bool)>>,
    /// `ties[a * n + b]`: `a` lists `b` as a friend (`Some(true)`) or a
    /// foe.
    ties: Vec<Option<bool>>,
    /// The species each one lists as its juveniles (by type).
    pub juveniles: Vec<Vec<usize>>,
    /// Its own members below this percent of its largest size are young.
    pub juvenile_scale: Vec<Option<u32>>,
    /// Each species' relationship with the hunter (phase 5; `dino::trust`).
    pub hunter: Vec<fmt::Hunter>,
}

impl Rules {
    /// The rules from the settings file, for `species`. `None` when the
    /// creature behavior part is off.
    pub fn from_file(file: &fmt::Behavior, species: &[Species]) -> Option<Box<Self>> {
        if !file.enabled {
            return None;
        }
        let n = species.len();
        let own = |sp: &Species| file.animal(&sp.info.name);
        let per_species = species
            .iter()
            .map(|sp| Entry {
                archetype: file.archetype(&sp.info.name, None),
                senses: Senses::from_file(file.senses(&sp.info.name)),
            })
            .collect();
        let caps = species
            .iter()
            .map(|sp| own(sp).map(|a| a.caps.clone()).unwrap_or_default())
            .collect();
        let mut ties = vec![None; n * n];
        for (a, sa) in species.iter().enumerate() {
            let Some(listed) = own(sa) else { continue };
            for (b, sb) in species.iter().enumerate() {
                ties[a * n + b] = listed.relation(&sb.info.name);
            }
        }
        let juveniles = species
            .iter()
            .map(|sa| {
                let Some(listed) = own(sa) else {
                    return Vec::new();
                };
                (0..n)
                    .filter(|&b| listed.lists_juvenile(&species[b].info.name))
                    .collect()
            })
            .collect();
        let juvenile_scale = species
            .iter()
            .map(|sp| own(sp).and_then(|a| a.juvenile_scale))
            .collect();
        let hunter = species
            .iter()
            .map(|sp| file.hunter(&sp.info.name))
            .collect();
        Some(Box::new(Self {
            per_species,
            caps,
            ties,
            juveniles,
            juvenile_scale,
            hunter,
        }))
    }

    pub fn entry(&self, ctype: usize) -> Entry {
        self.per_species.get(ctype).copied().unwrap_or_default()
    }

    pub fn senses(&self, ctype: usize) -> Senses {
        self.entry(ctype).senses
    }

    /// Whether `ctype` has `cap`: its explicit switch, else `other` when
    /// set (another setting's explicit tag, as predation's `scavenger`),
    /// else its archetype's default, else `other`.
    pub fn resolve(&self, ctype: usize, cap: Capability, other: bool) -> bool {
        self.explicit(ctype, cap)
            .or(other.then_some(true))
            .or_else(|| self.entry(ctype).archetype.map(|a| a.defaults().has(cap)))
            .unwrap_or(other)
    }

    /// Whether `ctype` has `cap`: its explicit switch, else its
    /// archetype's default. `None`: it keeps its original behavior.
    pub fn capability(&self, ctype: usize, cap: Capability) -> Option<bool> {
        self.explicit(ctype, cap)
            .or_else(|| self.entry(ctype).archetype.map(|a| a.defaults().has(cap)))
    }

    fn explicit(&self, ctype: usize, cap: Capability) -> Option<bool> {
        self.caps
            .get(ctype)?
            .iter()
            .find(|(c, _)| *c == cap)
            .map(|(_, on)| *on)
    }

    /// Whether `a` lists `b` as a friend (`Some(true)`) or a foe.
    pub fn tie(&self, a: usize, b: usize) -> Option<bool> {
        let n = self.per_species.len();
        if a >= n || b >= n {
            return None;
        }
        self.ties[a * n + b]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn species(names: &[&str]) -> Vec<Species> {
        names
            .iter()
            .map(|n| crate::dino::predation::tests::species(n, crate::dino::ai::PARA, 0))
            .collect()
    }

    #[test]
    fn off_is_none() {
        let f = fmt::Behavior::parse(b"awareness 1\nanimal A\narchetype apex\n");
        assert!(Rules::from_file(&f, &species(&["A"])).is_none());
    }

    #[test]
    fn values_resolve_per_species() {
        let f = fmt::Behavior::parse(
            b"behavior 1\nanimal A\narchetype apex\ncan scavenge 0\nsight 200\n\
              sight_range 10\nfriend B\nfoe c\nanimal B\nhearing 50\n",
        );
        let r = Rules::from_file(&f, &species(&["A", "B", "C"])).unwrap_or_default();
        assert_eq!(r.entry(0).archetype, Some(Archetype::Apex));
        assert_eq!(r.capability(0, Capability::Scavenge), Some(false));
        assert_eq!(r.capability(0, Capability::Defend), Some(true));
        assert_eq!(r.capability(1, Capability::Defend), None, "the original");
        assert_eq!(
            (r.tie(0, 1), r.tie(0, 2), r.tie(1, 0)),
            (Some(true), Some(false), None)
        );
        let s = r.senses(0);
        assert_eq!(s.sight_k(1.0, 0.0), 0.5, "twice the sight: half the value");
        assert!(s.sight_k(0.1, 11.0 * CELL).is_infinite(), "past the range");
        assert_eq!(r.senses(1).heard_within(100.0), 50.0);
        assert_eq!(r.senses(2), Senses::default());
    }

    #[test]
    fn juveniles_resolve_to_species() {
        let f = fmt::Behavior::parse(
            b"behavior 1\nanimal A\njuvenile c\njuvenile Missing\njuvenile_scale 80\n",
        );
        let r = Rules::from_file(&f, &species(&["A", "B", "C"])).unwrap_or_default();
        assert_eq!(r.juveniles, [vec![2], vec![], vec![]]);
        assert_eq!(r.juvenile_scale, [Some(80), None, None]);
    }

    #[test]
    fn explicit_beats_another_settings_tag_beats_the_archetype() {
        let f = fmt::Behavior::parse(
            b"behavior 1\nanimal A\narchetype grazer\nanimal B\narchetype apex\n\
              can scavenge 0\nanimal C\n",
        );
        let r = Rules::from_file(&f, &species(&["A", "B", "C"])).unwrap_or_default();
        let s = Capability::Scavenge;
        assert!(r.resolve(0, s, true), "the tag over a grazer's default");
        assert!(!r.resolve(0, s, false), "a grazer does not scavenge");
        assert!(!r.resolve(1, s, true), "the explicit switch over the tag");
        assert!(
            r.resolve(2, s, true) && !r.resolve(2, s, false),
            "the tag alone"
        );
    }
}
