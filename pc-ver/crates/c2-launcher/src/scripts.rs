//! Script mods (Lua): the `scripts` folder in the data folder, beside the
//! add-ons the launcher installs, one folder a mod. Settings lists them
//! with whether the game loads each (`c2-script`'s `manifest::scan`, the
//! game's own reader and checks, in its load order), and Play runs those
//! that load (`c2-pc play --script-mod`).

use std::path::{Path, PathBuf};

/// One folder in `scripts`, as Settings shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptEntry {
    pub dir: PathBuf,
    /// From its `mod.json` (the folder's name when it has none or does
    /// not read).
    pub name: String,
    pub version: String,
    /// Why the game does not load it; `None`: it loads.
    pub problem: Option<String>,
}

/// The script mods' folder: the one place that decides it.
pub fn dir() -> PathBuf {
    dir_in(crate::phone::host())
}

/// The folder for `host`: on the phone the app's `scripts` folder, the one
/// the game reads (`c2-android`), else `scripts` in the data folder.
fn dir_in(host: Option<&crate::phone::PhoneHost>) -> PathBuf {
    match host {
        Some(h) => h.scripts.clone(),
        None => crate::config::data_dir().join("scripts"),
    }
}

/// The folders in `dir` by name (not those starting with `.`), and whether
/// the game loads each, as `c2-script`'s `manifest::scan` judges them: its
/// `mod.json` and main file read, it asks for no newer API than the
/// game's, no mod before it in load order has its id, and the mods it
/// requires load.
pub fn list(dir: &Path) -> Vec<ScriptEntry> {
    c2_script::manifest::scan(dir)
        .into_iter()
        .map(|m| {
            // A read error starts with the folder, which Settings shows
            // above it.
            let at = format!("{}: ", m.dir.display());
            let problem = m
                .problem
                .map(|e| e.strip_prefix(&at).map_or(e.clone(), str::to_string));
            let (name, version) = match m.info {
                Some(i) => (i.name, i.version),
                None => (
                    m.dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    String::new(),
                ),
            };
            ScriptEntry {
                dir: m.dir,
                name,
                version,
                problem,
            }
        })
        .collect()
}

/// `--script-mod DIR` for each mod in `dir` that loads.
pub fn play_args(dir: &Path) -> Vec<String> {
    list(dir)
        .into_iter()
        .filter(|m| m.problem.is_none())
        .flat_map(|m| ["--script-mod".to_string(), m.dir.display().to_string()])
        .collect()
}

fn is_script_mod_dir(dir: &Path) -> bool {
    dir.join("mod.json").is_file() || dir.join("main.lua").is_file()
}

/// Whether `dir` is a script mod or contains script mods (`scripts/`).
pub fn dir_has_script_mods(dir: &Path) -> bool {
    if is_script_mod_dir(dir) {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(dir.join("scripts")) else {
        return false;
    };
    entries.flatten().any(|e| {
        let p = e.path();
        (p.is_dir() && is_script_mod_dir(&p))
            || (p.is_file()
                && p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lua")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safe_file::tests::Temp;

    fn add(root: &Path, folder: &str, json: Option<&str>, main: bool) {
        let d = root.join(folder);
        std::fs::create_dir_all(&d).unwrap();
        if let Some(j) = json {
            std::fs::write(d.join("mod.json"), j).unwrap();
        }
        if main {
            std::fs::write(d.join("main.lua"), "print('hi')").unwrap();
        }
    }

    #[test]
    fn the_folder_is_the_apps_on_the_phone_and_the_data_folders_on_desktop() {
        assert_eq!(dir_in(None), crate::config::data_dir().join("scripts"));
        let scripts = std::env::temp_dir().join("c2-phone-files").join("scripts");
        let host = crate::phone::PhoneHost {
            files: scripts.parent().unwrap().to_path_buf(),
            scripts: scripts.clone(),
            start_game: Box::new(|_| Ok(())),
        };
        assert_eq!(dir_in(Some(&host)), scripts);
    }

    #[test]
    fn the_folder_lists_each_mod_and_whether_it_loads() {
        let t = Temp::new("scripts-list");
        let root = &t.0;
        let json = |api: &str, requires: &str| {
            format!(r#"{{"name": "N", "version": "1.2", "api": {api}, "requires": [{requires}]}}"#)
        };
        add(root, "a-good", Some(&json(r#"{"script": 1}"#, "")), true);
        add(root, "b-newer", Some(&json(r#"{"script": 2}"#, "")), true);
        add(
            root,
            "c-no-main",
            Some(&json(r#"{"script": 1}"#, "")),
            false,
        );
        add(root, "d-bad-json", Some("{"), true);
        add(root, "e-needs-good", Some(&json("1", r#""a-good""#)), true);
        add(
            root,
            "f-needs-newer",
            Some(&json("1", r#""b-newer""#)),
            true,
        );
        add(
            root,
            "g-needs-f",
            Some(&json("1", r#""f-needs-newer""#)),
            true,
        );
        add(root, "h-needs-none", Some(&json("1", r#""x""#)), true);
        add(root, "i-no-json", None, true);
        add(root, ".hidden", None, true);
        let l = list(root);
        let names: Vec<_> = l
            .iter()
            .map(|m| m.dir.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 9, "{names:?}");
        assert!(!names.contains(&".hidden".to_string()));
        let problem = |i: usize| l[i].problem.clone().unwrap_or_default();
        assert_eq!((l[0].name.as_str(), l[0].version.as_str()), ("N", "1.2"));
        assert_eq!(l[0].problem, None);
        assert!(problem(1).contains("script API 2"), "{}", problem(1));
        assert!(problem(2).contains("main.lua"), "{}", problem(2));
        assert!(!problem(2).contains(&root.display().to_string()));
        assert!(problem(3).contains("mod.json"), "{}", problem(3));
        assert_eq!(l[3].name, "d-bad-json");
        assert_eq!(l[4].problem, None);
        assert_eq!(problem(5), "needs the mod b-newer, which does not load");
        assert_eq!(
            problem(6),
            "needs the mod f-needs-newer, which does not load"
        );
        assert_eq!(problem(7), "needs the mod x, which is missing");
        assert_eq!((l[8].name.as_str(), &l[8].problem), ("i-no-json", &None));
        // Play runs the three that load, by folder.
        let args = play_args(root);
        let dirs: Vec<_> = args.iter().skip(1).step_by(2).collect();
        assert!(args.iter().step_by(2).all(|a| a == "--script-mod"));
        assert_eq!(
            dirs,
            ["a-good", "e-needs-good", "i-no-json"]
                .map(|f| root.join(f).display().to_string())
                .iter()
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn no_folder_no_mods() {
        let t = Temp::new("scripts-none");
        assert!(list(&t.0.join("scripts")).is_empty());
        assert!(play_args(&t.0.join("scripts")).is_empty());
    }

    #[test]
    fn dir_has_script_mods_detects_direct_and_nested_scripts() {
        let t = Temp::new("scripts-detect");
        let plain = t.0.join("plain");
        let direct = t.0.join("direct");
        let nested = t.0.join("nested");
        let loose_lua = t.0.join("loose-lua");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::create_dir_all(&direct).unwrap();
        std::fs::create_dir_all(nested.join("scripts/mod-a")).unwrap();
        std::fs::create_dir_all(loose_lua.join("scripts")).unwrap();
        std::fs::write(direct.join("main.lua"), "").unwrap();
        std::fs::write(nested.join("scripts/mod-a/mod.json"), "{}").unwrap();
        std::fs::write(loose_lua.join("scripts/init.lua"), "").unwrap();

        assert!(!dir_has_script_mods(&plain));
        assert!(dir_has_script_mods(&direct));
        assert!(dir_has_script_mods(&nested));
        assert!(dir_has_script_mods(&loose_lua));
    }
}
