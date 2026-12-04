//! Scripted waves: a waves file ([`c2_formats::survival_waves`]) matched
//! against the survival's roster. Classic follows the built-in list
//! ([`c2_formats::survival_waves::DEFAULT`]); Modded and Hardcore follow the
//! instance's file when their waves are scripted ([`WaveSetup`]).

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

use c2_formats::rules::{SurvivalAnimals, SurvivalWaves};
use c2_formats::survival_waves::{self, Entry};

/// How Modded and Hardcore survival's waves are set up (the launcher's
/// instance setting); the default is the game as it was: waves bought from
/// every eligible animal. Classic ignores it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaveSetup {
    pub waves: SurvivalWaves,
    pub animals: SurvivalAnimals,
    /// The waves file's waves ([`survival_waves::parse`]); `None`: the
    /// built-in list. Consoles pass none.
    pub script: Option<Vec<Vec<Entry>>>,
}

impl WaveSetup {
    /// The instance's setup, with the waves file's `script` if there is one.
    pub fn new(setup: &c2_formats::rules::SurvivalSetup, script: Option<&str>) -> Self {
        Self {
            waves: setup.waves,
            animals: setup.animals,
            script: script.map(survival_waves::parse),
        }
    }
}

/// `script`'s waves as character types: each entry's animal found by
/// `find` (from its name), sent `count` times, in order. Names `find` does
/// not know are left out and listed once in `unknown`; a wave left without
/// an animal is dropped.
pub fn resolve(
    script: &[Vec<Entry>],
    find: impl Fn(&str) -> Option<usize>,
    unknown: &mut Vec<String>,
) -> Vec<Vec<usize>> {
    script
        .iter()
        .map(|wave| {
            let mut out = Vec::new();
            for e in wave {
                match find(e.name.trim()) {
                    Some(t) => out.extend(core::iter::repeat_n(t, e.count as usize)),
                    None if !unknown.iter().any(|u| u.eq_ignore_ascii_case(&e.name)) => {
                        unknown.push(e.name.clone());
                    }
                    None => {}
                }
            }
            out
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// Wave `n` (from 1) of the resolved `script`, at most `cap` animals;
/// every wave after the last is the last.
pub(super) fn wave(n: u32, script: &[Vec<usize>], cap: usize) -> Vec<usize> {
    let Some(last) = script.len().checked_sub(1) else {
        return Vec::new();
    };
    let i = (n.max(1) as usize - 1).min(last);
    script[i].iter().copied().take(cap).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::vec;

    /// The five stock animals as character types 10 to 14.
    fn stock(name: &str) -> Option<usize> {
        [
            "chasmosaurus",
            "allosaurus",
            "velociraptor",
            "spinosaurus",
            "ceratosaurus",
        ]
        .iter()
        .position(|n| n.eq_ignore_ascii_case(name))
        .map(|i| 10 + i)
    }

    fn builtin() -> Vec<Vec<usize>> {
        let mut unknown = Vec::new();
        let w = resolve(
            &survival_waves::parse(survival_waves::DEFAULT),
            stock,
            &mut unknown,
        );
        assert!(unknown.is_empty());
        w
    }

    #[test]
    fn the_list_has_twenty_waves_then_its_last_for_ever() {
        let s = builtin();
        assert_eq!(wave(1, &s, 8), [10, 10]);
        assert_eq!(wave(3, &s, 8), [10, 10, 11]);
        assert_eq!(wave(13, &s, 8), [14, 14]);
        assert_eq!(wave(15, &s, 8), [12; 6]);
        let last = [10, 11, 12, 12, 13, 13, 14, 11];
        assert_eq!(wave(20, &s, 8), last);
        assert_eq!(wave(21, &s, 8), last);
        assert_eq!(wave(500, &s, 8), last);
        // Counted by animal (`1C 2A 2R 2S 1Ce` and so on).
        let count = |n: u32, k: usize| wave(n, &s, 8).iter().filter(|&&t| t == 10 + k).count();
        assert_eq!([0, 1, 2, 3, 4].map(|k| count(8, k)), [1, 3, 2, 0, 0]);
        assert_eq!([0, 1, 2, 3, 4].map(|k| count(14, k)), [0, 3, 0, 1, 1]);
        assert_eq!([0, 1, 2, 3, 4].map(|k| count(19, k)), [0, 6, 0, 0, 0]);
        // The cap holds.
        assert_eq!(wave(20, &s, 6).len(), 6);
    }

    #[test]
    fn unknown_names_are_skipped_once_and_empty_waves_dropped() {
        let script = survival_waves::parse(
            "Mod Raptor x2, ALLOSAURUS\nUnicorn x3\n\nunicorn, mod raptor\nVelociraptor\n",
        );
        let find = |n: &str| match n.to_ascii_lowercase().as_str() {
            "mod raptor" => Some(7),
            "allosaurus" => Some(3),
            "velociraptor" => Some(4),
            _ => None,
        };
        let mut unknown = Vec::new();
        let s = resolve(&script, find, &mut unknown);
        // The second line has only unknown animals: it is no wave.
        assert_eq!(s, [vec![7, 7, 3], vec![7], vec![4]]);
        assert_eq!(unknown, ["Unicorn"]);
        assert_eq!(wave(2, &s, 8), [7]);
        assert_eq!(wave(9, &s, 8), [4], "the last repeats");
        // Nothing resolves: no wave at all.
        assert!(wave(1, &resolve(&script, |_| None, &mut unknown), 8).is_empty());
    }
}
