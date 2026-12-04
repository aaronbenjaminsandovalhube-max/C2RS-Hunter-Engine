//! A survival waves file (`survival-waves.txt`, not in the original game):
//! the scripted waves of Modded and Hardcore survival, written by the
//! launcher's "Edit waves" and read by the PC game. Classic survival keeps
//! its built-in list, which is [`DEFAULT`].
//!
//! One wave per line, animals by name (case ignored; the rest of the
//! entry), separated by commas; `name x2` sends two. `;` starts a comment
//! and blank lines are ignored. After the last wave, the last repeats.
//!
//! ```text
//! ; wave 1
//! Chasmosaurus x2
//! Chasmosaurus x2, Allosaurus
//! ```
//!
//! Names are matched against the game's animals by the game, which skips
//! the ones it does not have; parsing only reads the file.

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

/// The file's name, in the instance's data folder.
pub const FILE: &str = "survival-waves.txt";

/// The most animals one entry may send (a wave is capped lower anyway).
pub const MAX_COUNT: u32 = 64;

/// One entry of a wave: `count` animals named `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub count: u32,
}

/// The built-in list: Classic survival's 20 waves of five stock animals,
/// also the default waves file.
pub const DEFAULT: &str = "\
; Survival waves (Modded and Hardcore survival, scripted waves).
; One wave per line: animals by name, case ignored, separated by commas.
; \"Allosaurus x2\" sends two. Lines starting with ; are comments.
; After the last wave, the last one repeats. Names the game does not have
; are skipped; a wave left without animals is skipped.
Chasmosaurus x2
Chasmosaurus x3
Chasmosaurus x2, Allosaurus
Chasmosaurus x2, Allosaurus x2
Chasmosaurus x2, Allosaurus, Velociraptor
Chasmosaurus x2, Allosaurus x2, Velociraptor
Chasmosaurus x2, Allosaurus x2, Velociraptor x2
Chasmosaurus, Allosaurus x3, Velociraptor x2
Chasmosaurus, Allosaurus x2, Spinosaurus
Chasmosaurus, Allosaurus x2, Spinosaurus, Velociraptor
Chasmosaurus, Allosaurus x2, Spinosaurus, Velociraptor x2
Chasmosaurus, Velociraptor x2, Spinosaurus x2
Ceratosaurus x2
Allosaurus x3, Spinosaurus, Ceratosaurus
Velociraptor x6
Chasmosaurus, Allosaurus, Velociraptor, Spinosaurus, Ceratosaurus
Chasmosaurus x2, Velociraptor x2, Ceratosaurus x2
Allosaurus x2, Velociraptor x2, Spinosaurus x2
Allosaurus x6
Chasmosaurus, Allosaurus, Velociraptor x2, Spinosaurus x2, Ceratosaurus, Allosaurus
";

/// One entry: `name`, or `name xN` (N from 1; capped at [`MAX_COUNT`]).
/// `None` for an empty name or a count of 0.
fn entry(s: &str) -> Option<Entry> {
    let s = s.trim();
    let (name, count) = match s.rsplit_once(char::is_whitespace) {
        Some((name, n))
            if n.len() > 1
                && n.starts_with(['x', 'X'])
                && n[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            (name.trim(), n[1..].parse::<u32>().unwrap_or(MAX_COUNT))
        }
        _ => (s, 1),
    };
    (!name.is_empty() && count > 0).then(|| Entry {
        name: name.into(),
        count: count.min(MAX_COUNT),
    })
}

/// The waves, in order; lines without an entry are left out.
pub fn parse(text: &str) -> Vec<Vec<Entry>> {
    text.lines()
        .map(|l| l.split(';').next().unwrap_or(""))
        .map(|l| l.split(',').filter_map(entry).collect::<Vec<_>>())
        .filter(|w| !w.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, count: u32) -> Entry {
        Entry {
            name: name.into(),
            count,
        }
    }

    #[test]
    fn names_counts_comments_and_blank_lines() {
        let w = parse(
            "; a comment\n\n  chasmosaurus x2, Allosaurus  \nT-Rex X3 ; boss\n\
             Wild Boar\n   ; only a comment\n",
        );
        assert_eq!(
            w,
            [
                vec![e("chasmosaurus", 2), e("Allosaurus", 1)],
                vec![e("T-Rex", 3)],
                vec![e("Wild Boar", 1)],
            ]
        );
    }

    #[test]
    fn odd_entries_are_names_or_skipped() {
        // `x` without a number, or a word ending the name, is the name.
        assert_eq!(parse("Rex x\n"), [vec![e("Rex x", 1)]]);
        assert_eq!(parse("Max\n"), [vec![e("Max", 1)]]);
        // A count of 0, an empty name and empty entries are dropped; a
        // line with nothing left is no wave.
        assert_eq!(parse("Rex x0, , x2\nAllo x0\n"), [vec![e("x2", 1)]]);
        assert!(parse(",,\n;\n").is_empty());
        // Huge counts are capped.
        assert_eq!(parse("Rex x99999999999\n")[0][0].count, MAX_COUNT);
    }

    #[test]
    fn the_default_is_twenty_waves_of_five_animals() {
        let w = parse(DEFAULT);
        assert_eq!(w.len(), 20);
        let sizes: Vec<u32> = w.iter().map(|w| w.iter().map(|e| e.count).sum()).collect();
        assert_eq!(
            sizes,
            [2, 3, 3, 4, 4, 5, 6, 6, 4, 5, 6, 5, 2, 5, 6, 5, 6, 6, 6, 8]
        );
        let mut names: Vec<&str> = w.iter().flatten().map(|e| e.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names,
            [
                "Allosaurus",
                "Ceratosaurus",
                "Chasmosaurus",
                "Spinosaurus",
                "Velociraptor"
            ]
        );
    }
}
