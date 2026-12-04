//! The folders downloads are looked for in, and how one is added.

use std::path::PathBuf;

use super::Config;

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
}

#[cfg(test)]
mod tests {
    use super::*;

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
