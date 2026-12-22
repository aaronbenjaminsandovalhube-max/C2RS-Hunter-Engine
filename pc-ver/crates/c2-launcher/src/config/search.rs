//! The folders downloads are looked for in, and how one is added.

use std::path::{Path, PathBuf};

use super::{data_dir, Config};

impl Config {
    /// Adds `dir` to the search folders. The first one added keeps the
    /// default folders that exist. Returns false when it is already listed.
    pub fn add_search_dir(&mut self, dir: PathBuf) -> bool {
        if self.search_dirs().contains(&dir) {
            return false;
        }
        if self.mod_dirs.is_empty() {
            self.mod_dirs = self.search_dirs();
        }
        self.mod_dirs.push(dir);
        true
    }

    /// Where Fix missing looks: the search folders, then what the launcher
    /// made from the player's APKs. The second part is not one of the
    /// player's folders, so Settings neither lists nor saves it.
    pub fn fix_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = self.search_dirs();
        dirs.extend(made_from_apks(&data_dir()));
        dirs
    }
}

/// The folder of each import (`mobile/<apk>`) and menu overlay
/// (`apk-ui/<apk>`) in `data`, without unfinished installs (`publish.rs`).
fn made_from_apks(data: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = ["mobile", "apk-ui"]
        .iter()
        .filter_map(|d| std::fs::read_dir(data.join(d)).ok())
        .flat_map(|rd| rd.flatten())
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn unfinished_installs_are_not_looked_in() {
        let t = crate::publish::tests::Temp::new();
        assert!(made_from_apks(&t.0).is_empty());
        for d in ["mobile/dh", "mobile/.c2rs-install-dh/data", "apk-ui/dh"] {
            std::fs::create_dir_all(t.0.join(d)).unwrap();
        }
        let want = ["apk-ui/dh", "mobile/dh"].map(|d| t.0.join(d));
        assert_eq!(made_from_apks(&t.0), want);
    }

    #[test]
    fn a_folder_is_added_once() {
        let mut cfg = Config {
            mod_dirs: vec![PathBuf::from("/mods")],
            ..Default::default()
        };
        assert!(cfg.add_search_dir(PathBuf::from("/more")));
        assert!(!cfg.add_search_dir(PathBuf::from("/more")));
        assert_eq!(cfg.search_dirs().len(), 2);
    }
}
