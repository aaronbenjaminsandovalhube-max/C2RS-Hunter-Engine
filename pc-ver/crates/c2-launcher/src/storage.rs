//! Disk use of launcher-owned folders and removal of leftover install backups.
//!
//! Only two kinds of path are ever removed, both recognised by name: reserved
//! install transactions (`.c2rs-install-*`, see `publish.rs`) and the output
//! staging and backup folders `.c2rs-<kind>-<nonce>` / `.c2rs-<kind>-old-<nonce>`
//! (see `windows::replace_generated`). Anything else, including every
//! user-selected game folder, is only measured, never deleted.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// A folder the launcher owns and how much space it takes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub label: String,
    pub path: PathBuf,
    pub bytes: u64,
}

/// Total size of the files under `path`. Symlinks are counted as links and
/// never followed; unreadable entries count as zero.
pub(crate) fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    fs::read_dir(path)
        .map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

/// `.c2rs-install-*`, `.c2rs-<kind>-<digits>` or `.c2rs-<kind>-old-<digits>`.
pub(crate) fn is_leftover_name(name: &str) -> bool {
    if name.starts_with(".c2rs-install-") {
        return true;
    }
    let Some(rest) = name.strip_prefix(".c2rs-") else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    // `kind` is "Windows" or "Android"; the nonce is all digits.
    ["Windows-", "Android-"].iter().any(|kind| {
        rest.strip_prefix(kind)
            .is_some_and(|r| digits(r) || r.strip_prefix("old-").is_some_and(digits))
    })
}

/// Leftovers directly inside each of `roots` (not recursive).
pub(crate) fn find_leftovers(roots: &[PathBuf]) -> Vec<Entry> {
    let mut found: Vec<Entry> = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let real_dir = e.file_type().is_ok_and(|t| t.is_dir());
            if real_dir && is_leftover_name(&name) && !found.iter().any(|f| f.path == path) {
                found.push(Entry {
                    bytes: dir_size(&path),
                    label: name,
                    path,
                });
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// Remove one leftover found by [`find_leftovers`]. Re-checks the name and
/// that it is a real directory, so a stale list can never remove anything else.
pub(crate) fn remove_leftover(path: &Path) -> io::Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let real_dir = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir());
    if !real_dir || !is_leftover_name(&name) {
        return Err(io::Error::other(format!(
            "{} is not a launcher leftover",
            path.display()
        )));
    }
    fs::remove_dir_all(path)
}

/// Sizes of the data folder's top-level folders, largest first.
pub(crate) fn data_usage(data: &Path) -> Vec<Entry> {
    let mut out: Vec<Entry> = fs::read_dir(data)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with(".c2rs-"))
        .map(|e| Entry {
            label: e.file_name().to_string_lossy().into_owned(),
            bytes: dir_size(&e.path()),
            path: e.path(),
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    out
}

/// "1.4 GiB", "320 MiB", "12 KiB".
pub(crate) fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::publish::tests::Temp;

    #[test]
    fn names_match_only_known_leftovers() {
        for yes in [
            ".c2rs-install-game",
            ".c2rs-Windows-123",
            ".c2rs-Windows-old-123",
            ".c2rs-Android-old-9",
        ] {
            assert!(is_leftover_name(yes), "{yes}");
        }
        for no in [
            "game",
            ".c2rs-windows-package",
            ".c2rs-Windows-old-",
            ".c2rs-Windows-old-12x",
            ".c2rs-Other-1",
            "c2rs-install-x",
            ".c2rs-",
        ] {
            assert!(!is_leftover_name(no), "{no}");
        }
    }

    #[test]
    fn finds_and_removes_only_leftovers() {
        let t = Temp::new();
        fs::create_dir_all(t.0.join(".c2rs-Windows-old-5/inner")).unwrap();
        fs::write(t.0.join(".c2rs-Windows-old-5/inner/f"), [0u8; 100]).unwrap();
        fs::create_dir_all(t.0.join(".c2rs-install-g/previous")).unwrap();
        fs::create_dir_all(t.0.join("game")).unwrap();
        fs::write(t.0.join("game/keep"), b"keep").unwrap();
        // a file with a leftover name is not a leftover
        fs::write(t.0.join(".c2rs-Windows-7"), b"x").unwrap();

        let found = find_leftovers(&[t.0.clone(), t.0.clone(), t.0.join("missing")]);
        assert_eq!(found.len(), 2);
        assert_eq!(found.iter().map(|e| e.bytes).sum::<u64>(), 100);
        for e in &found {
            remove_leftover(&e.path).unwrap();
        }
        assert!(find_leftovers(std::slice::from_ref(&t.0)).is_empty());
        assert!(t.0.join("game/keep").exists());
        assert!(remove_leftover(&t.0.join("game")).is_err());
        assert!(t.0.join("game/keep").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_with_a_leftover_name_is_neither_listed_nor_followed() {
        let t = Temp::new();
        fs::create_dir_all(t.0.join("user-game")).unwrap();
        fs::write(t.0.join("user-game/save"), b"data").unwrap();
        let link = t.0.join(".c2rs-Windows-old-1");
        std::os::unix::fs::symlink(t.0.join("user-game"), &link).unwrap();
        assert!(find_leftovers(std::slice::from_ref(&t.0)).is_empty());
        assert!(remove_leftover(&link).is_err());
        assert!(t.0.join("user-game/save").exists());
    }

    #[test]
    fn usage_is_sorted_and_skips_leftovers() {
        let t = Temp::new();
        fs::create_dir_all(t.0.join("small")).unwrap();
        fs::create_dir_all(t.0.join("big")).unwrap();
        fs::create_dir_all(t.0.join(".c2rs-install-x")).unwrap();
        fs::write(t.0.join("small/a"), [0u8; 10]).unwrap();
        fs::write(t.0.join("big/a"), [0u8; 1000]).unwrap();
        let u = data_usage(&t.0);
        assert_eq!(
            u.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
            ["big", "small"]
        );
        assert_eq!(u[0].bytes, 1000);
    }

    #[test]
    fn sizes_read_plainly() {
        assert_eq!(human(512), "512 B");
        assert_eq!(human(1536), "1.5 KiB");
        assert_eq!(human(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }
}
