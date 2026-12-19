//! Field Guide classes a recipe sets by hand
//! (`[[settings.species.class]]`, docs/SPECIES-VARIANTS.md D63) and the file
//! that carries them in a built game, `HUNTDAT/_GUIDE.TXT`.
//!
//! The file is written only when a recipe answers, apart from
//! `SPECIES.TOML`: builds from before it ignore it and read the registry as
//! ever. One record per line, fields separated by tabs; `;` at the start of
//! a line starts a comment. The species ID comes last, so it may hold
//! spaces.
//!
//! ```text
//! version 1
//! class   <huntable|aquatic|water_ambient|ambient|other> <species ID>
//! ```

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

pub const PATH: &str = "HUNTDAT/_GUIDE.TXT";
pub const VERSION: u32 = 1;

/// Which of the guide's ambient and aquatic classes a species is shown as.
/// It changes the guide's heading, filter, unlock and map count only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideClass {
    /// A huntable dinosaur: listed in the hunt menu.
    Huntable,
    /// An aquatic dinosaur: unlocked by a find, counted on its map.
    Aquatic,
    /// Listed from the start, under the aquatic filter.
    WaterAmbient,
    /// Land ambient wildlife, listed from the start.
    Ambient,
    /// The poacher and hunter entries: never listed in the hunt menu.
    Other,
}

impl GuideClass {
    pub const ALL: [GuideClass; 5] = [
        GuideClass::Huntable,
        GuideClass::Aquatic,
        GuideClass::WaterAmbient,
        GuideClass::Ambient,
        GuideClass::Other,
    ];

    /// Its word in a recipe, `_GUIDE.TXT` and `_SPECIES.TXT`.
    pub fn word(self) -> &'static str {
        match self {
            GuideClass::Huntable => "huntable",
            GuideClass::Aquatic => "aquatic",
            GuideClass::WaterAmbient => "water_ambient",
            GuideClass::Ambient => "ambient",
            GuideClass::Other => "other",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.word() == word)
    }
}

/// The file's text for `classes`: `(species ID, class)`.
pub fn to_text(classes: &[(String, GuideClass)]) -> String {
    let mut out = String::from("; Field Guide classes set by the recipe (D63)\n");
    out.push_str(&format!("version\t{VERSION}\n"));
    for (species, class) in classes {
        let species = species.replace(['\t', '\n', '\r'], " ");
        out.push_str(&format!("class\t{}\t{species}\n", class.word()));
    }
    out
}

/// Reads [`to_text`]'s form. A line it cannot read, or a file with no
/// version line, is an error: the reader then leaves every class to the game.
pub fn parse(text: &str) -> Result<Vec<(String, GuideClass)>, String> {
    let mut out = Vec::new();
    let mut versioned = false;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with(';') {
            continue;
        }
        let bad = || format!("{PATH} line {}: '{line}'", n + 1);
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["version", v] => {
                if v.parse() != Ok(VERSION) {
                    return Err(format!("{PATH}: version {v} (this build reads {VERSION})"));
                }
                versioned = true;
            }
            ["class", word, species] if versioned && !species.is_empty() => {
                let class = GuideClass::from_word(word).ok_or_else(bad)?;
                out.push((species.to_string(), class));
            }
            _ => return Err(bad()),
        }
    }
    if !versioned {
        return Err(format!("{PATH}: no version line"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_reads_back() {
        let classes: Vec<(String, GuideClass)> = [
            "base:aquatic:models/old fish.car",
            "a:ambient:b.car",
            "a:ambient:c.car",
            "a:huntable:d.car",
            "a:other:e.car",
        ]
        .iter()
        .map(|s| s.to_string())
        .zip(GuideClass::ALL)
        .collect();
        let text = to_text(&classes);
        assert_eq!(parse(&text), Ok(classes.clone()));
        assert_eq!(parse(&text.replace('\n', "\r\n")), Ok(classes));
        assert_eq!(parse(&to_text(&[])), Ok(Vec::new()));
    }

    #[test]
    fn a_file_with_only_the_original_classes_still_reads() {
        let text = "version\t1\nclass\taquatic\ta\nclass\twater_ambient\tb\nclass\tambient\tc\n";
        let got = parse(text).unwrap();
        let classes: Vec<GuideClass> = got.into_iter().map(|(_, c)| c).collect();
        assert_eq!(
            classes,
            [
                GuideClass::Aquatic,
                GuideClass::WaterAmbient,
                GuideClass::Ambient
            ]
        );
        assert_eq!(
            GuideClass::from_word("huntable"),
            Some(GuideClass::Huntable)
        );
        assert_eq!(GuideClass::from_word("other"), Some(GuideClass::Other));
    }

    #[test]
    fn a_file_it_cannot_read_is_an_error() {
        for text in [
            "",
            "class\taquatic\ta:ambient:b.car\n",
            "version\t2\n",
            "version\t1\nclass\tfish\ta:ambient:b.car\n",
            "version\t1\nclass\taquatic\n",
            "version\t1\nsomething\n",
            "\u{0}\u{1}",
        ] {
            assert!(parse(text).is_err(), "{text:?}");
        }
    }
}
