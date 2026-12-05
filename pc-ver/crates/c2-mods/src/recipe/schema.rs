//! The recipe file format's version (`[recipe] schema`) and the keys a
//! recipe holds that this build does not read.
//!
//! `schema` versions the file format only. A missing one is 1; a newer one
//! than [`SCHEMA`] is refused, naming both, rather than half-read. A recipe
//! is written as the oldest schema that holds what it uses
//! ([`Recipe::needed_schema`]), so older builds keep reading recipes that
//! use nothing new (docs/SPECIES-VARIANTS.md D4). The
//! author's `[recipe] version` is free text and is never compared.
//! Unknown keys load (an older build reading a newer recipe's additions)
//! and are reported as warnings. A recipe naming a path outside its own
//! folder is refused too ([`Recipe::check_paths`]).

use super::Recipe;

/// The newest recipe format this build reads.
pub const SCHEMA: u32 = 3;

/// The format a recipe is written as unless it needs a newer one.
pub const FIRST: u32 = 1;

/// Top-level sections set aside for later formats: accepted, reported as
/// not implemented, and ignored.
pub const RESERVED: &[&str] = &["missions"];

fn invalid(msg: String) -> toml::de::Error {
    <toml::de::Error as serde::de::Error>::custom(msg)
}

impl Recipe {
    /// The oldest schema that holds what this recipe uses: 3 for a lock on
    /// blood or the death animation, 2 for the species registry's score
    /// scaling (P6), custom rarity (P7), cross-mod links (P9) and skin
    /// placements and merges (D53), else 1. An older build refuses such a
    /// recipe instead of ignoring them: those change gameplay, and an older
    /// launcher saving a locked recipe would drop the lock.
    pub fn needed_schema(&self) -> u32 {
        if !self.settings.rules.locks.content().list().is_empty() {
            return 3;
        }
        let s = &self.settings.species;
        if s.score.is_empty() && s.rarity.is_empty() && s.link.is_empty() && !s.changes_gameplay() {
            FIRST
        } else {
            2
        }
    }

    /// Parses a recipe, with a warning for each key this build ignores
    /// (unknown or reserved). Errors on bad TOML, on a `schema` this build
    /// can't read and on a path [`Recipe::check_paths`] refuses.
    pub fn parse_checked(text: &str) -> Result<(Self, Vec<String>), toml::de::Error> {
        let de = toml::Deserializer::parse(text)?;
        let mut ignored = Vec::new();
        // `?` marks an `Option` in serde_ignored's paths; it is not a key.
        let r: Recipe =
            serde_ignored::deserialize(de, |p| ignored.push(p.to_string().replace(".?", "")))?;
        match r.recipe.schema {
            0 => {
                return Err(invalid(format!(
                    "[recipe] schema = 0 is not a recipe format (this build reads schema {SCHEMA})"
                )))
            }
            n if n > SCHEMA => {
                return Err(invalid(format!(
                    "[recipe] schema = {n} is newer than this build reads (schema {SCHEMA}); \
                     update c2rs to load this recipe"
                )))
            }
            _ => {}
        }
        r.check_paths().map_err(invalid)?;
        r.check_entries().map_err(invalid)?;
        let warnings = ignored
            .into_iter()
            .map(|p| {
                let top = p.split('.').next().unwrap_or_default();
                if RESERVED.contains(&top) {
                    format!("[{top}] is reserved for a later version and not implemented; ignored")
                } else {
                    format!("unknown key `{p}` ignored")
                }
            })
            .collect();
        Ok((r, warnings))
    }

    /// [`Recipe::load`] with the warnings of [`Recipe::parse_checked`].
    pub fn load_checked(path: &std::path::Path) -> Result<(Self, Vec<String>), crate::ModError> {
        let text = std::fs::read_to_string(path).map_err(|source| crate::ModError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse_checked(&text).map_err(|e| crate::ModError::Manifest {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: &str =
        "[recipe]\nid = \"r\"\nname = \"R\"\nversion = \"1\"\nbase = \"c2-vanilla\"\n";

    #[test]
    fn a_missing_schema_is_1_and_is_written() {
        let (r, w) = Recipe::parse_checked(MIN).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.recipe.schema, 1);
        assert!(w.is_empty(), "{w:?}");
        assert!(Recipe::default().to_toml().contains("schema = 1"));
        assert_eq!(Recipe::parse(&r.to_toml()).ok(), Some(r));
    }

    #[test]
    fn a_newer_schema_is_refused_naming_both() {
        let e = Recipe::parse(&format!("{MIN}schema = 4\n"))
            .err()
            .map(|e| e.to_string());
        let e = e.unwrap_or_default();
        assert!(e.contains("schema = 4") && e.contains("schema 3"), "{e}");
        assert!(Recipe::parse(&format!("{MIN}schema = 0\n")).is_err());
        assert!(Recipe::parse(&format!("{MIN}schema = 1\n")).is_ok());
        assert!(Recipe::parse(&format!("{MIN}schema = 2\n")).is_ok());
        assert!(Recipe::parse(&format!("{MIN}schema = 3\n")).is_ok());
    }

    #[test]
    fn a_blood_or_death_animation_lock_needs_schema_3() {
        for lock in ["blood", "death_animation"] {
            for v in [false, true] {
                let text = format!("{MIN}[settings.rules.locks]\n{lock} = {v}\n");
                let r = Recipe::parse(&text).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(r.needed_schema(), 3, "{lock} = {v}");
                let written = r.to_toml();
                assert!(written.contains("schema = 3"), "{written}");
                // Written over the player's file too, which an older build
                // then refuses to open.
                let kept = r.to_toml_over(&text);
                assert!(kept.contains("schema = 3"), "{kept}");
            }
        }
        // Raised over a file with comments and an older schema line: the
        // comments stay.
        let text = format!("# mine\n{MIN}schema = 1\n");
        let mut r = Recipe::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        r.settings.rules.locks.blood = Some(false);
        let kept = r.to_toml_over(&text);
        assert!(kept.starts_with("# mine"), "{kept}");
        assert!(kept.contains("schema = 3"), "{kept}");
        // Other locks need nothing new.
        let text = format!("{MIN}schema = 3\n[settings.rules.locks]\nteleport = true\n");
        let r = Recipe::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.needed_schema(), 1);
    }

    #[test]
    fn a_recipe_is_written_as_the_oldest_schema_that_holds_it() {
        let mut r = Recipe::parse(&format!("{MIN}schema = 2\n")).unwrap_or_else(|e| panic!("{e}"));
        assert!(r.to_toml().contains("schema = 1"), "nothing new used");
        r.settings
            .species
            .score
            .push(crate::species::settings::ScoreChoice {
                species: "a:menu:x".into(),
                target: Some(100.0),
                ..Default::default()
            });
        assert_eq!(r.needed_schema(), 2);
        let text = r.to_toml();
        assert!(text.contains("schema = 2"), "{text}");
        let back = Recipe::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back.settings.species.score, r.settings.species.score);
        // Skin placements change gameplay (D53); a secret mark and the
        // review marker do not.
        let mut r = Recipe::parse(MIN).unwrap_or_else(|e| panic!("{e}"));
        r.settings.species.set_secret("a:x.car", true);
        r.settings.species.mark_reviewed();
        assert_eq!(r.needed_schema(), 1);
        r.settings
            .species
            .set_entry("a:x.car", Some(crate::species::settings::Entry::Unused));
        assert_eq!(r.needed_schema(), 2);
    }

    #[test]
    fn unknown_keys_load_with_a_warning_each() {
        let text = format!(
            "{MIN}colour = \"red\"\n[settings]\nmenu = \"mod\"\nfuture = 3\n\
             [[mods]]\nid = \"m\"\ncredit = \"c\"\nurl = \"u\"\nextra = true\n\
             [mods.files]\n\"HUNTDAT/A.CAR\" = \"sha256:00\"\n"
        );
        let (r, w) = Recipe::parse_checked(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.settings.menu, "mod");
        assert_eq!(r.mods.len(), 1);
        assert_eq!(w.len(), 3, "{w:?}");
        for k in ["recipe.colour", "settings.future", "extra"] {
            assert!(w.iter().any(|x| x.contains(k)), "{k}: {w:?}");
        }
    }

    /// `[settings.flee]` and its animals hold the limits as plain keys
    /// (written flattened): read keys load, a mistyped one is reported.
    #[test]
    fn a_mistyped_flee_limit_is_reported() {
        let text = format!(
            "{MIN}[settings.flee]\nenabled = true\nmax_distance = 30\nmax_distnace = 1\n\
             [[settings.flee.animals]]\nname = \"Velociraptor\"\nmax_duration = 9\n\
             retrigger_lockuot = 2\n"
        );
        let (r, w) = Recipe::parse_checked(&text).unwrap_or_else(|e| panic!("{e}"));
        let f = r.settings.flee.unwrap_or_default();
        assert!(f.enabled);
        assert_eq!(f.limits.max_distance, Some(30));
        assert_eq!(f.animals[0].name, "Velociraptor");
        assert_eq!(f.animals[0].limits.max_duration, Some(9));
        assert_eq!(w.len(), 2, "{w:?}");
        for k in [
            "`settings.flee.max_distnace`",
            "`settings.flee.animals.0.retrigger_lockuot`",
        ] {
            assert!(w.iter().any(|x| x.contains(k)), "{k}: {w:?}");
        }
    }

    #[test]
    fn a_correct_flee_section_has_no_warnings() {
        let text = format!(
            "{MIN}[settings.flee]\nenabled = true\nmax_distance = 30\nmax_duration = 20\n\
             chase_extension = 10\nretrigger_lockout = 4\n[[settings.flee.animals]]\n\
             name = \"Velociraptor\"\nmax_distance = 40\nmax_duration = 9\n\
             chase_extension = 5\nretrigger_lockout = 2\n"
        );
        let (r, w) = Recipe::parse_checked(&text).unwrap_or_else(|e| panic!("{e}"));
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(Recipe::parse(&r.to_toml()).ok(), Some(r), "written as read");
    }

    #[test]
    fn missions_are_reserved_not_implemented() {
        let text = format!("{MIN}[missions]\nfirst = \"hunt a rex\"\n[[missions.list]]\nid = 1\n");
        let (r, w) = Recipe::parse_checked(&text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("[missions] is reserved") && w[0].contains("not implemented"));
        // Nothing of it is kept: saved again, the section is gone.
        assert!(!r.to_toml().contains("missions"));
    }
}
