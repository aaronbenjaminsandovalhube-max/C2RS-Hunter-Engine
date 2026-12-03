//! The paths a recipe names: its own patch files and its base's hash list.
//! A shared recipe is untrusted, so one naming anything outside its own
//! folder does not load.

use std::path::PathBuf;

use super::Recipe;

/// A file a recipe names inside its own folder (a `[[patches]] patch`): the
/// rules of [`c2_vfs::is_safe_relative_path`] (the same on Windows and Unix,
/// `\` a separator), and it must name a file, not a folder.
pub fn recipe_file_path(p: &str) -> Option<PathBuf> {
    // `.`, `a/` and `a/.` pass the safety check but name folders.
    let names_a_file = !matches!(p.rsplit(['/', '\\']).next(), Some("" | "."));
    (names_a_file && c2_vfs::is_safe_relative_path(p)).then(|| {
        p.split(['/', '\\'])
            .filter(|part| !part.is_empty() && *part != ".")
            .collect()
    })
}

/// A base id names `bases/<id>.toml`: one safe file name, no folders.
pub fn is_base_id(id: &str) -> bool {
    !id.contains(['/', '\\']) && recipe_file_path(id).is_some()
}

impl Recipe {
    /// Checks the paths a recipe names, its base and its patches; the error
    /// describes the first one that is refused.
    pub fn check_paths(&self) -> Result<(), String> {
        let base = &self.recipe.base;
        if !base.is_empty() && !is_base_id(base) {
            return Err(format!(
                "[recipe] base = {base:?} must be a base id: the name of a file in bases/, \
                 without folders"
            ));
        }
        match self
            .patches
            .iter()
            .find(|p| recipe_file_path(&p.patch).is_none())
        {
            Some(p) => Err(format!(
                "[[patches]] patch = {:?} must name a file inside the recipe's folder (a \
                 relative path: no \"..\", drive, absolute path or reserved name)",
                p.patch
            )),
            None => Ok(()),
        }
    }

    /// Checks the add-ons, overlays and standalones: each needs an `id`
    /// that no other has, and files (an entry without any does nothing, so
    /// a build that silently skipped it would hide a mistake). The error
    /// describes the first problem.
    pub fn check_entries(&self) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        for (kind, m, _) in super::entries(self) {
            let table = match kind {
                "mod" => "[[mods]]",
                "overlay" => "[[overlays]]",
                _ => "[[standalones]]",
            };
            if m.id.trim().is_empty() {
                return Err(format!("{table} entry without an id"));
            }
            if !seen.insert(m.id.to_lowercase()) {
                return Err(format!(
                    "{table} id = {:?} is used by more than one entry; each add-on, overlay and \
                     standalone needs its own id",
                    m.id
                ));
            }
            if m.files.is_empty() {
                return Err(format!(
                    "{table} id = {:?} lists no files, so it would do nothing; list its files \
                     (`c2-pc recipe new` pins them) or remove the entry",
                    m.id
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// A recipe naming `value` as its base or as a patch (a JSON string is a
    /// TOML basic string, so any text can be written).
    fn with_base(value: &str) -> Result<Recipe, String> {
        let text = format!("[recipe]\nid = \"r\"\nbase = {value:?}\n");
        Recipe::parse(&text).map_err(|e| e.to_string())
    }

    fn with_patch(value: &str) -> Result<Recipe, String> {
        let text =
            format!("[recipe]\nid = \"r\"\n[[patches]]\ntarget = \"T\"\npatch = {value:?}\n");
        Recipe::parse(&text).map_err(|e| e.to_string())
    }

    #[test]
    fn an_entry_needs_a_unique_id_and_files() {
        const OK: &str = "[[mods]]\nid = \"a\"\n[mods.files]\n\"HUNTDAT/A.CAR\" = \"sha256:00\"\n";
        let load = |extra: &str| {
            Recipe::parse(&format!("[recipe]\nid = \"r\"\n{OK}{extra}")).map_err(|e| e.to_string())
        };
        assert!(load("").is_ok());
        let empty = load("[[mods]]\nid = \"b\"\n").err().unwrap_or_default();
        assert!(
            empty.contains("\"b\"") && empty.contains("lists no files"),
            "{empty}"
        );
        let files = "[mods.files]\n\"HUNTDAT/B.CAR\" = \"sha256:00\"\n";
        // The same id twice, in any case, and across add-ons and overlays.
        for dup in ["[[mods]]\nid = \"A\"\n", "[[overlays]]\nid = \"a\"\n"] {
            let text = if dup.starts_with("[[mods") {
                format!("{dup}{files}")
            } else {
                format!("{dup}[overlays.files]\n\"HUNTDAT/B.CAR\" = \"sha256:00\"\n")
            };
            let e = load(&text).err().unwrap_or_default();
            assert!(e.contains("more than one entry"), "{dup}: {e}");
        }
        let e = load(&format!("[[mods]]\n{files}"))
            .err()
            .unwrap_or_default();
        assert!(e.contains("without an id"), "{e}");
        let ok =
            load("[[overlays]]\nid = \"b\"\n[overlays.files]\n\"HUNTDAT/B.CAR\" = \"sha256:00\"\n");
        assert!(ok.is_ok(), "{ok:?}");
    }

    #[test]
    fn unsafe_patch_paths_are_refused() {
        for p in [
            "../x.patch",
            "/abs/x.patch",
            r"\x.patch",
            "C:/x.patch",
            "C:x.patch",
            "//server/s/x.patch",
            r"\\server\s\x.patch",
            r"..\x.patch",
            r"a\..\..\x.patch",
            "a/CON.patch",
            "a/x.patch.",
            "a/x.patch ",
            "a/x.patch:ads",
            ".",
            "./",
            "a/",
            r"a\",
            "a/.",
            "",
        ] {
            let e = with_patch(p).err().unwrap_or_default();
            assert!(
                e.contains("must name a file inside") && e.contains(&format!("{p:?}")),
                "{p:?}: {e:?}"
            );
        }
        for (p, want) in [
            ("fix.patch", "fix.patch"),
            (
                "patches/ultimate-c2/res-balance.patch",
                "patches/ultimate-c2/res-balance.patch",
            ),
            ("./a/b.patch", "a/b.patch"),
            (r"a\b.patch", "a/b.patch"),
        ] {
            assert!(with_patch(p).is_ok(), "{p:?}");
            assert_eq!(recipe_file_path(p).as_deref(), Some(Path::new(want)));
        }
    }

    #[test]
    fn unsafe_base_ids_are_refused() {
        for id in ["../x", "a/b", r"a\b", "/abs", "C:x", "CON", "x.", "."] {
            let e = with_base(id).err().unwrap_or_default();
            assert!(
                e.contains("must be a base id") && e.contains(&format!("{id:?}")),
                "{id:?}: {e:?}"
            );
            assert!(!is_base_id(id), "{id:?}");
        }
        for id in ["", "c2-vanilla", "dinosaur-hunter-apk", "C2 Vanilla"] {
            assert!(with_base(id).is_ok(), "{id:?}");
        }
        assert!(!is_base_id(""), "no base is not a base id");
    }

    #[test]
    fn a_loaded_file_is_checked_too() {
        let dir = std::env::temp_dir().join(format!("c2rs-recipe-paths-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        let file = dir.join("r.toml");
        std::fs::write(&file, "[recipe]\nid = \"r\"\nbase = \"../x\"\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let (load, checked) = (Recipe::load(&file), Recipe::load_checked(&file));
        std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        for e in [load.err(), checked.err()] {
            let e = e.map(|e| e.to_string()).unwrap_or_default();
            assert!(
                e.contains("r.toml") && e.contains("must be a base id"),
                "{e}"
            );
        }
    }
}
