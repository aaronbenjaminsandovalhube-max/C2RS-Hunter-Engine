//! Where the PC and Android game keeps the player's data. The game and the
//! launcher both take these paths from here, so a file one writes is the
//! file the other reads.

use std::path::{Path, PathBuf};

/// An instance's own settings, in its folder beside the saves: `key = value`
/// lines as in `c2rs.cfg`, holding only what the player chose for it.
pub const INSTANCE_SETTINGS: &str = "instance.cfg";

/// Per-user data directory: `$XDG_DATA_HOME/c2rs` (`~/.local/share/c2rs`),
/// `%APPDATA%\c2rs` on Windows, `~/Library/Application Support/c2rs` on macOS.
pub fn data_dir() -> PathBuf {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join("c2rs")
}

/// Instance `id`'s folder in the data folder `data`. The full ID is
/// hex-encoded, so punctuation and path separators cannot alias another
/// instance or escape the folder.
pub fn instance_dir(data: &Path, id: &str) -> PathBuf {
    let key: String = id.bytes().map(|b| format!("{b:02x}")).collect();
    data.join("instances").join(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_ids_preserve_identity_without_path_components() {
        let dir = |id| instance_dir(Path::new("data"), id);
        assert_eq!(dir("a/b"), Path::new("data/instances/612f62"));
        assert_ne!(dir("a/b"), dir("a-b"));
        assert_ne!(dir("one"), dir("two"));
        assert_eq!(dir("one"), dir("one"));
        let key = dir("../日本");
        assert_eq!(key.parent(), Some(Path::new("data/instances")));
        let key = key.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(key.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
