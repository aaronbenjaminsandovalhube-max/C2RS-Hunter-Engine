//! Script-mod detection: the one rule the console builders (3DS, Wii U) use
//! to refuse a mod that carries Lua scripts, which the consoles never run.
//!
//! A folder or `.zip` is a script mod when its root (or the one folder
//! inside it that a mod may be wrapped in) has `main.lua` or `mod.json`, or a
//! `scripts/` folder holding a `.lua` file or a folder with `main.lua` or
//! `mod.json`. The launcher and `c2-cook` both call [`refusal`].

use std::path::Path;

/// Why `path` (a mod folder or `.zip`) counts as a script mod, or `None`.
/// A path that cannot be read counts as not a script mod: the loader
/// reports it with its own error.
pub fn script_mod_reason(path: &Path) -> Option<String> {
    if path.is_file() {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            return zip_reason(path);
        }
        return None;
    }
    folder_reason(path).or_else(|| {
        // A mod wrapped in one folder (as `pack.rs` allows for HUNTDAT).
        let mut dirs = std::fs::read_dir(path)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir());
        let (one, none_else) = (dirs.next()?, dirs.next().is_none());
        if !none_else {
            return None;
        }
        folder_reason(&one)
    })
}

/// The refusal message for `path`, or `None` when it may be built.
pub fn refusal(path: &Path) -> Option<String> {
    script_mod_reason(path).map(|why| {
        format!(
            "{} contains script mods ({why}), which are not supported on 3DS or Wii U",
            path.display()
        )
    })
}

fn has_file(dir: &Path, name: &str) -> bool {
    std::fs::read_dir(dir).is_ok_and(|rd| {
        rd.flatten().any(|e| {
            e.file_name().to_string_lossy().eq_ignore_ascii_case(name) && e.path().is_file()
        })
    })
}

fn is_script_mod_dir(dir: &Path) -> Option<&'static str> {
    if has_file(dir, "main.lua") {
        Some("main.lua")
    } else if has_file(dir, "mod.json") {
        Some("mod.json")
    } else {
        None
    }
}

fn folder_reason(dir: &Path) -> Option<String> {
    if let Some(f) = is_script_mod_dir(dir) {
        return Some(format!("{f} in the mod's top folder"));
    }
    let scripts = std::fs::read_dir(dir).ok()?.flatten().find(|e| {
        e.file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case("scripts")
            && e.path().is_dir()
    })?;
    std::fs::read_dir(scripts.path())
        .ok()?
        .flatten()
        .find_map(|e| {
            let p = e.path();
            if p.is_dir() {
                is_script_mod_dir(&p).map(|f| format!("scripts/{f} in a scripts folder"))
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lua")) {
                Some("a .lua file in scripts/".to_string())
            } else {
                None
            }
        })
}

/// Names inside an archive: `/`-separated, lower-cased.
fn zip_reason(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let archive = zip::ZipArchive::new(file).ok()?;
    if archive.len() > 100_000 {
        return None;
    }
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.name_for_index(i)?.ok())
        .map(|n| n.replace('\\', "/").to_ascii_lowercase())
        .collect();
    // The top folder, when every entry is under one.
    let top = names
        .first()
        .and_then(|n| n.split_once('/'))
        .map(|(t, _)| format!("{t}/"))
        .filter(|t| names.iter().all(|n| n.starts_with(t.as_str())));
    for prefix in std::iter::once(String::new()).chain(top) {
        let rest = names.iter().filter_map(|n| n.strip_prefix(prefix.as_str()));
        for n in rest {
            if n == "main.lua" || n == "mod.json" {
                return Some(format!("{n} in the archive"));
            }
            let Some(under) = n.strip_prefix("scripts/") else {
                continue;
            };
            if under.ends_with(".lua") && !under.contains('/') {
                return Some("a .lua file in scripts/".to_string());
            }
            if let Some((_, f)) = under.split_once('/') {
                if f == "main.lua" || f == "mod.json" {
                    return Some(format!("scripts/{f} in a scripts folder"));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct Temp(std::path::PathBuf);
    impl Temp {
        fn new(tag: &str) -> Self {
            let p =
                std::env::temp_dir().join(format!("c2-script-mod-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write(root: &Path, rel: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x").unwrap();
    }

    fn zip_of(path: &Path, names: &[&str]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for n in names {
            w.start_file(*n, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"x").unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn folder_mods_are_detected() {
        let t = Temp::new("folder");
        for (name, rel) in [
            ("direct", "main.lua"),
            ("json", "mod.json"),
            ("loose", "scripts/x.lua"),
            ("nested", "scripts/m/mod.json"),
            ("nested-main", "scripts/m/main.lua"),
            ("wrapped", "Wrapper/main.lua"),
            ("wrapped-scripts", "Wrapper/scripts/x.lua"),
        ] {
            write(&t.0.join(name), rel);
            assert!(script_mod_reason(&t.0.join(name)).is_some(), "{name}");
        }
        let msg = refusal(&t.0.join("direct")).unwrap();
        assert!(msg.contains("script mods"), "{msg}");
    }

    #[test]
    fn clean_folders_and_missing_paths_pass() {
        let t = Temp::new("clean");
        write(&t.0.join("clean"), "HUNTDAT/_RES.TXT");
        write(&t.0.join("clean"), "mod.toml");
        write(&t.0.join("clean"), "scripts/readme.txt");
        write(&t.0.join("two"), "A/HUNTDAT/_RES.TXT");
        write(&t.0.join("two"), "B/main.lua"); // two folders: not the wrapper layout
        assert!(script_mod_reason(&t.0.join("clean")).is_none());
        assert!(script_mod_reason(&t.0.join("two")).is_none());
        assert!(script_mod_reason(&t.0.join("absent")).is_none());
        assert!(refusal(&t.0.join("clean")).is_none());
    }

    #[test]
    fn zip_mods_are_detected() {
        let t = Temp::new("zip");
        let cases: [(&str, &[&str]); 5] = [
            ("direct", &["main.lua", "HUNTDAT/_RES.TXT"]),
            ("json", &["mod.json"]),
            ("loose", &["scripts/x.lua"]),
            ("nested", &["scripts/m/mod.json"]),
            ("wrapped", &["Wrapper/main.lua", "Wrapper/HUNTDAT/_RES.TXT"]),
        ];
        for (name, entries) in cases {
            let p = t.0.join(format!("{name}.zip"));
            zip_of(&p, entries);
            assert!(script_mod_reason(&p).is_some(), "{name}");
        }
        let ok = t.0.join("ok.zip");
        zip_of(&ok, &["HUNTDAT/_RES.TXT", "mod.toml", "scripts/readme.txt"]);
        assert!(script_mod_reason(&ok).is_none());
        let wrapped_ok = t.0.join("wrapped-ok.zip");
        zip_of(&wrapped_ok, &["W/HUNTDAT/_RES.TXT"]);
        assert!(script_mod_reason(&wrapped_ok).is_none());
    }
}
