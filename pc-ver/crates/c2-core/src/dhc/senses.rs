//! The Advanced DHC OS UI's sense bars: how sharp an animal's sight,
//! scent and hearing are, set against every other animal the game lists
//! (modded ones included). The hunt menu's own `Sight: ===^` lines, which
//! some games' descriptions carry, are dropped so the bars are the one
//! reading; the description's danger line is classed for its colour.

use alloc::string::String;
use alloc::vec::Vec;

/// An animal's senses as `_RES.TXT` gives them (`look`, `smell`, `hear`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Senses {
    pub sight: f32,
    pub scent: f32,
    pub hearing: f32,
}

/// The senses a bar shows, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sense {
    Sight,
    Scent,
    Hearing,
}

impl Sense {
    pub const ALL: [Sense; 3] = [Sense::Sight, Sense::Scent, Sense::Hearing];

    pub fn label(self) -> &'static str {
        match self {
            Sense::Sight => "SIGHT",
            Sense::Scent => "SCENT",
            Sense::Hearing => "HEARING",
        }
    }

    fn of(self, s: &Senses) -> f32 {
        match self {
            Sense::Sight => s.sight,
            Sense::Scent => s.scent,
            Sense::Hearing => s.hearing,
        }
    }
}

/// The least and greatest of each sense over a set of animals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ranges {
    min: [f32; 3],
    max: [f32; 3],
}

impl Ranges {
    /// The ranges over `all`; none for no animals.
    pub fn of<'a>(all: impl IntoIterator<Item = &'a Senses>) -> Option<Ranges> {
        let mut r: Option<Ranges> = None;
        for s in all {
            let r = r.get_or_insert(Ranges {
                min: [f32::MAX; 3],
                max: [f32::MIN; 3],
            });
            for (i, sense) in Sense::ALL.into_iter().enumerate() {
                let v = sense.of(s);
                r.min[i] = r.min[i].min(v);
                r.max[i] = r.max[i].max(v);
            }
        }
        r
    }

    /// How sensitive `s` is on `sense` among the animals: 0 for the least
    /// sensitive, 1 for the most; half where they are all alike.
    pub fn level(&self, sense: Sense, s: &Senses) -> f32 {
        let i = sense as usize;
        let span = self.max[i] - self.min[i];
        if span <= f32::EPSILON {
            0.5
        } else {
            ((sense.of(s) - self.min[i]) / span).clamp(0.0, 1.0)
        }
    }
}

/// Whether `line` is a hunt-menu sense meter (`Sight: ==={^`, also
/// `Scent`, `Smell`, `Hearing`): a label and a run of marks only.
pub fn is_sense_line(line: &str) -> bool {
    let Some((label, marks)) = line.split_once(':') else {
        return false;
    };
    let label = label.trim();
    let known = ["sight", "scent", "smell", "hearing", "hear", "look"];
    known.iter().any(|k| label.eq_ignore_ascii_case(k))
        && !marks.trim().is_empty()
        && marks
            .trim()
            .chars()
            .all(|c| matches!(c, '=' | '{' | '}' | '^' | '-' | '~' | '*' | '#' | '|' | ' '))
}

/// `lines` without the sense meters, and without the blank lines they
/// leave at the end.
pub fn without_meters(lines: &[String]) -> Vec<String> {
    let mut v: Vec<String> = lines
        .iter()
        .filter(|l| !is_sense_line(l))
        .cloned()
        .collect();
    while v.last().is_some_and(|l| l.trim().is_empty()) {
        v.pop();
    }
    v
}

/// What a description line says about the danger: `Some(false)` for "Not
/// dangerous", `Some(true)` for a warning, none for any other line.
pub fn danger_of(line: &str) -> Option<bool> {
    let l = line.trim().to_ascii_lowercase();
    if !l.contains("dangerous") {
        return None;
    }
    Some(!(l.contains("not dangerous") || l.contains("not very dangerous")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(sight: f32, scent: f32, hearing: f32) -> Senses {
        Senses {
            sight,
            scent,
            hearing,
        }
    }

    #[test]
    fn levels_span_the_listed_animals() {
        let all = [s(1.0, 0.2, 0.5), s(3.0, 0.4, 0.5), s(2.0, 0.3, 0.5)];
        let r = Ranges::of(&all).expect("ranges");
        assert_eq!(r.level(Sense::Sight, &all[0]), 0.0);
        assert_eq!(r.level(Sense::Sight, &all[1]), 1.0);
        assert_eq!(r.level(Sense::Sight, &all[2]), 0.5);
        // Everyone alike reads as the middle, not as empty or full.
        assert_eq!(r.level(Sense::Hearing, &all[0]), 0.5);
        assert!(Ranges::of(&[]).is_none());
    }

    #[test]
    fn a_sharper_modded_animal_lowers_the_rest() {
        let tyrant = s(2.0, 2.0, 2.0);
        let before = Ranges::of(&[tyrant, s(1.0, 1.0, 1.0)]).expect("ranges");
        assert_eq!(before.level(Sense::Sight, &tyrant), 1.0);
        let after = Ranges::of(&[tyrant, s(1.0, 1.0, 1.0), s(4.0, 4.0, 4.0)]).expect("ranges");
        assert!(after.level(Sense::Sight, &tyrant) < 0.5);
    }

    #[test]
    fn menu_meters_are_found_and_prose_is_kept() {
        for l in [
            "Sight: ==={^",
            "Scent: =={^^",
            " Hearing:  ===^ ",
            "sight: =",
        ] {
            assert!(is_sense_line(l), "{l}");
        }
        for l in [
            "Sight: poor",
            "Sight",
            "Name   : Allosaurus",
            "Hearing: ",
            "Diet: plants",
        ] {
            assert!(!is_sense_line(l), "{l}");
        }
        let text: Vec<String> = [
            "Not dangerous.",
            "",
            "Sight: ===^",
            "Scent: =={^",
            "Hearing: ={^^",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(without_meters(&text), ["Not dangerous."]);
    }

    #[test]
    fn danger_lines_are_classed() {
        assert_eq!(danger_of(" Not dangerous."), Some(false));
        assert_eq!(danger_of("Dangerous."), Some(true));
        assert_eq!(danger_of("Extremely dangerous!"), Some(true));
        assert_eq!(danger_of("Diet: plants"), None);
    }
}
