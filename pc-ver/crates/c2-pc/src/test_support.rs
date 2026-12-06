//! Helpers the tests share: scratch folders that are removed when the test
//! ends, and the user's own game for the tests that need it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The environment variable that makes a missing game a failure.
pub const REQUIRE_GAME: &str = "C2_REQUIRE_GAME";

/// A scratch folder in the system's temporary one, removed on drop (also
/// when the test panics). Links inside it are removed, not followed: a
/// folder of links to the user's game leaves the game as it was.
pub struct Scratch(PathBuf);

impl Scratch {
    /// A new, empty folder named after `name`, this process and a counter.
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("c2-{name}-{n}-{}", std::process::id()));
        remove(&dir);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        Scratch(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        remove(&self.0);
    }
}

/// Removes `dir` and what is in it. `remove_dir_all` unlinks a symbolic link
/// without entering it; a link given as `dir` itself is unlinked too.
fn remove(dir: &Path) {
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(dir);
        }
        Err(_) => {}
    }
}

/// The game folder named by `C2_ORIGINAL_DIR`. Without it the test says so
/// and has nothing to check, unless `C2_REQUIRE_GAME` is set (as in a run
/// meant to cover the game's tests), which makes that a failure.
pub fn original_game(test: &str) -> Option<PathBuf> {
    let game = std::env::var_os("C2_ORIGINAL_DIR").map(PathBuf::from);
    if game.is_none() {
        let why = "C2_ORIGINAL_DIR is not set";
        assert!(
            std::env::var_os(REQUIRE_GAME).is_none(),
            "{test}: {why} and {REQUIRE_GAME} is set"
        );
        eprintln!("SKIPPED {test}: {why}");
    }
    game
}

#[test]
fn a_scratch_folder_of_links_is_removed_without_touching_what_they_point_at() {
    let target = Scratch::new("support-target");
    std::fs::write(target.path().join("kept.txt"), "x").unwrap();
    let kept = target.path().join("kept.txt");
    let path = {
        let s = Scratch::new("support-links");
        std::fs::create_dir(s.path().join("inner")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(target.path(), s.path().join("inner/link")).unwrap();
        s.path().to_path_buf()
    };
    assert!(!path.exists(), "removed on drop");
    assert!(kept.is_file(), "the linked folder is left alone");
}
