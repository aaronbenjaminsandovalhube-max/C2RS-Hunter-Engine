//! Walking a mod's folder on disk. Linked folders are followed only when
//! they stay inside the mod's root (a mod or one of its folders is often a
//! link to where it was unpacked); links that lead outside are skipped by
//! `DirBackend::new_confined`. A walk ends: a link back to a folder already
//! being walked, or to one holding it, is not entered, and depth and folder
//! count are limited.

use std::path::{Path, PathBuf};

/// How many folders down a walk goes; the folder given is 0.
const MAX_DEPTH: usize = 16;
/// How many folders one walk lists. Only links that fan out into each
/// other come near it.
const MAX_FOLDERS: usize = 4096;

/// The state of one recursive walk.
#[derive(Default)]
pub(crate) struct Walk {
    /// The real paths of the folders being walked, the top one first.
    chain: Vec<PathBuf>,
    listed: usize,
    /// Set when a limit left a folder out.
    pub(crate) cut_short: bool,
    /// The real path of the mod folder, when links must stay inside it.
    confine: Option<PathBuf>,
    /// Folders and files left out because a link led outside `confine`.
    pub(crate) escaped: Vec<PathBuf>,
}

impl Walk {
    /// A walk of the mod folder `dir` that does not follow a link to a
    /// folder or file outside it.
    pub(crate) fn confined(dir: &Path) -> Self {
        Self {
            confine: Some(dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())),
            ..Self::default()
        }
    }

    /// Whether `p` stays inside the folder a confined walk started in; a
    /// path that does not is recorded in `escaped`.
    pub(crate) fn allows(&mut self, p: &Path) -> bool {
        let Some(root) = &self.confine else {
            return true;
        };
        if !p.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return true;
        }
        match p.canonicalize() {
            Ok(real) if real.starts_with(root) => true,
            _ => {
                self.escaped.push(p.to_path_buf());
                false
            }
        }
    }

    /// Calls `visit` with what is in `dir`, sorted; `visit` recurses by
    /// calling this again for a folder in it. Not called for a folder that
    /// can't be read, one that leads back up the walk, or one past a limit.
    pub(crate) fn folder(&mut self, dir: &Path, visit: impl FnOnce(&mut Self, Vec<PathBuf>)) {
        let Ok(real) = dir.canonicalize() else {
            return;
        };
        if !self.chain.is_empty() && !self.allows(dir) {
            return;
        }
        if self.chain.iter().any(|c| c.starts_with(&real)) {
            return;
        }
        if self.chain.len() > MAX_DEPTH || self.listed >= MAX_FOLDERS {
            self.cut_short = true;
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        self.listed += 1;
        self.chain.push(real);
        visit(self, entries);
        self.chain.pop();
    }
}

/// Every file under `dir`, any folder deep (within [`Walk`]'s limits).
pub(crate) fn files(dir: &Path) -> Vec<PathBuf> {
    fn add(walk: &mut Walk, dir: &Path, out: &mut Vec<PathBuf>) {
        walk.folder(dir, |walk, entries| {
            for p in entries {
                if p.is_dir() {
                    add(walk, &p, out);
                } else {
                    out.push(p);
                }
            }
        });
    }
    let mut out = Vec::new();
    add(&mut Walk::default(), dir, &mut out);
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let d =
                std::env::temp_dir().join(format!("c2-mods-walk-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).expect("mkdir");
            Self(d)
        }

        fn file(&self, path: &str) {
            let p = self.0.join(path);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(p, b"x").expect("write");
        }

        #[cfg(unix)]
        fn link(&self, path: &str, target: &str) {
            let p = self.0.join(path);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::os::unix::fs::symlink(target, p).expect("link");
        }

        /// The files found under `dir`, relative to it.
        fn found(&self, dir: &str) -> Vec<String> {
            let top = self.0.join(dir);
            files(&top)
                .iter()
                .map(|p| {
                    p.strip_prefix(&top)
                        .expect("inside")
                        .to_string_lossy()
                        .replace('\\', "/")
                })
                .collect()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn lists_nested_files_in_order() {
        let t = Temp::new("nested");
        t.file("b/c/d.car");
        t.file("a.txt");
        assert_eq!(t.found(""), ["a.txt", "b/c/d.car"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_is_followed() {
        let t = Temp::new("linked");
        t.file("unpacked/CALL1.WAV");
        t.link("mod/SOUNDFX", "../unpacked");
        // Two names for one folder are both listed, as the game sees them.
        t.link("mod/SOUNDS", "../unpacked");
        assert_eq!(t.found("mod"), ["SOUNDFX/CALL1.WAV", "SOUNDS/CALL1.WAV"]);
    }

    #[cfg(unix)]
    #[test]
    fn links_back_up_the_walk_are_not_entered() {
        let t = Temp::new("loops");
        t.file("outside.car");
        t.file("mod/x.car");
        // To itself (twice, which would double at every level), and above
        // the folder walked.
        t.link("mod/one", ".");
        t.link("mod/two", ".");
        t.link("mod/up", "..");
        // Two folders linking to each other.
        t.file("mod/a/a.car");
        t.file("mod/b/b.car");
        t.link("mod/a/to-b", "../b");
        t.link("mod/b/to-a", "../a");
        assert_eq!(
            t.found("mod"),
            [
                "a/a.car",
                "a/to-b/b.car",
                "b/b.car",
                "b/to-a/a.car",
                "x.car"
            ]
        );
    }

    #[test]
    fn stops_at_the_depth_limit() {
        let t = Temp::new("deep");
        let deepest = "d/".repeat(MAX_DEPTH);
        t.file(&format!("{deepest}in.car"));
        t.file(&format!("{deepest}d/out.car"));
        assert_eq!(t.found(""), [format!("{deepest}in.car")]);
    }

    #[cfg(unix)]
    #[test]
    fn links_fanning_out_stop_at_the_folder_limit() {
        let t = Temp::new("fan");
        // Each level has two links to the next: 2^15 paths.
        for level in 0..15 {
            for name in ["l", "r"] {
                t.link(
                    &format!("level{level}/{name}"),
                    &format!("../level{}", level + 1),
                );
            }
        }
        t.file("level15/x.car");
        let mut walk = Walk::default();
        fn all(walk: &mut Walk, dir: &Path) {
            walk.folder(dir, |walk, entries| {
                for p in entries.iter().filter(|p| p.is_dir()) {
                    all(walk, p);
                }
            });
        }
        all(&mut walk, &t.0.join("level0"));
        assert_eq!(walk.listed, MAX_FOLDERS);
        assert!(walk.cut_short);
    }
}
