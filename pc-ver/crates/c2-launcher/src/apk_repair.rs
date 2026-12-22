//! What Fix missing does when the files extracted for a base game built
//! from an APK are gone, or were made by an older converter: whether the APK
//! the player assigned can build them again, and into which folder.

use std::path::{Path, PathBuf};

use crate::sources::{Sources, Title};

/// An assigned APK as found on disk; `hash` is `None` when the file is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Assigned {
    pub path: PathBuf,
    pub hash: Option<String>,
}

/// The extracted files as Fix missing left them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Files {
    /// There, from this converter (or a copy of them was found).
    Found,
    Gone,
    /// There and usable, but from an older converter.
    Older,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    /// Nothing to ask.
    Found,
    /// The assigned APK is the one the instance was built from.
    Rebuild { apk: PathBuf },
    /// No APK is assigned.
    NoApk,
    /// The assigned APK is no longer at its path.
    ApkGone { apk: PathBuf },
    /// The assigned APK is another version.
    ApkDifferent { apk: PathBuf },
}

/// `want` is the instance base's APK hash (`sha256:<hex>`).
pub(crate) fn decide(files: Files, want: &str, assigned: &[Assigned]) -> Decision {
    if files == Files::Found {
        return Decision::Found;
    }
    let want = want.trim();
    if let Some(a) = assigned.iter().find(|a| {
        a.hash
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(want))
    }) {
        return Decision::Rebuild {
            apk: a.path.clone(),
        };
    }
    if let Some(a) = assigned.iter().find(|a| a.hash.is_some()) {
        return Decision::ApkDifferent {
            apk: a.path.clone(),
        };
    }
    match assigned.first() {
        Some(a) => Decision::ApkGone {
            apk: a.path.clone(),
        },
        None => Decision::NoApk,
    }
}

/// What Fix missing asks about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Question {
    /// The instance.
    pub recipe: PathBuf,
    /// The hash of the APK its base is built from.
    pub want: String,
    pub files: Files,
    pub decision: Decision,
}

/// The state of the base game built from an APK; `gone`: no game was found.
pub(crate) fn base_files(gone: bool, game: Option<&Path>) -> Files {
    if gone {
        Files::Gone
    } else if game.is_some_and(c2_mods::mobile_base::built_by_older_converter) {
        Files::Older
    } else {
        Files::Found
    }
}

/// A game in `apk_base` that a rebuild from the APK `want` would only make
/// again: from that APK and this converter (another instance's rebuild).
pub(crate) fn current_copy(apk_base: &Path, want: &str) -> Option<PathBuf> {
    let base = c2_mods::recipe::Base {
        base: c2_mods::recipe::BaseInfo {
            apk: want.to_string(),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut games: Vec<PathBuf> = std::fs::read_dir(apk_base)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    games.sort();
    games.into_iter().find(|g| {
        c2_mods::recipe::check_apk(&base, g) == Some(true)
            && !c2_mods::mobile_base::built_by_older_converter(g)
            && crate::recipe_page::holds_game(g)
    })
}

/// The APKs assigned for the base `base_id`: its own game's, or (for a base
/// that is not one of the launcher's) every assigned APK.
pub(crate) fn assigned_paths(base_id: &str, sources: &Sources) -> Vec<PathBuf> {
    let apks = || Title::ALL.into_iter().filter(|t| t.is_apk());
    let own = apks().find(|t| t.base_id() == base_id);
    apks()
        .filter(|t| own.is_none_or(|o| o == *t))
        .filter_map(|t| sources.path(t).map(Path::to_path_buf))
        .collect()
}

/// Hashes the assigned APKs (hundreds of MiB: not for the UI thread).
pub(crate) fn inspect(paths: Vec<PathBuf>) -> Result<Vec<Assigned>, String> {
    paths
        .into_iter()
        .map(|path| {
            let hash = if path.is_file() {
                Some(c2_mods::recipe::sha256_file(&path).map_err(|e| {
                    format!(
                        "The assigned APK could not be read: {}: {e}",
                        path.display()
                    )
                })?)
            } else {
                None
            };
            Ok(Assigned { path, hash })
        })
        .collect()
}

/// Whether nothing would be overwritten by building into `dir`: it does not
/// exist, or is an empty folder (not a link to one).
pub(crate) fn is_free(dir: &Path) -> bool {
    match std::fs::symlink_metadata(dir) {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(m) => {
            m.is_dir() && std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none())
        }
    }
}

/// Where to rebuild: the `original` folder if it is free, else the first
/// free `name`, `name-2`, ... in `apk_base`.
pub(crate) fn rebuild_target(original: Option<&Path>, apk_base: &Path, name: &str) -> PathBuf {
    if let Some(dir) = original.filter(|d| is_free(d)) {
        return dir.to_path_buf();
    }
    let mut n = 2;
    let mut dir = apk_base.join(name);
    while !is_free(&dir) {
        dir = apk_base.join(format!("{name}-{n}"));
        n += 1;
    }
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apk(path: &str, hash: Option<&str>) -> Assigned {
        Assigned {
            path: path.into(),
            hash: hash.map(str::to_string),
        }
    }

    #[test]
    fn the_decision_follows_the_files_and_the_assigned_apk() {
        let path = || PathBuf::from("a.apk");
        let same = [apk("a.apk", Some("sha256:AB"))];
        for files in [Files::Gone, Files::Older] {
            assert_eq!(
                decide(files, "sha256:ab", &same),
                Decision::Rebuild { apk: path() }
            );
        }
        assert_eq!(decide(Files::Found, "sha256:ab", &same), Decision::Found);
        assert_eq!(decide(Files::Found, "sha256:ab", &[]), Decision::Found);
        assert_eq!(decide(Files::Gone, "sha256:ab", &[]), Decision::NoApk);
        assert_eq!(
            decide(Files::Gone, "sha256:ab", &[apk("a.apk", None)]),
            Decision::ApkGone { apk: path() }
        );
        assert_eq!(
            decide(Files::Gone, "sha256:ab", &[apk("a.apk", Some("sha256:cd"))]),
            Decision::ApkDifferent { apk: path() }
        );
        // Of two, the one that matches is used.
        let two = [apk("b.apk", None), apk("a.apk", Some("sha256:ab"))];
        assert_eq!(
            decide(Files::Gone, "sha256:ab", &two),
            Decision::Rebuild { apk: path() }
        );
    }

    #[test]
    fn a_base_takes_its_own_games_apk() {
        let mut s = Sources::default();
        s.remember(Title::DhcApk, Path::new("d.apk"));
        s.remember(Title::IceAgeApk, Path::new("i.apk"));
        assert_eq!(assigned_paths("ice-age-apk", &s), [PathBuf::from("i.apk")]);
        assert_eq!(assigned_paths("own-base", &s).len(), 2);
        s.forget(Title::IceAgeApk);
        assert!(assigned_paths("ice-age-apk", &s).is_empty());
    }

    #[test]
    fn a_folder_with_content_is_never_the_target() {
        let t = crate::publish::tests::Temp::new();
        let apk_base = t.0.join("apk-base");
        let original = t.0.join("mine");
        let target = |name: &str| rebuild_target(Some(&original), &apk_base, name);
        assert_eq!(target("game"), original, "absent");
        std::fs::create_dir(&original).unwrap();
        assert_eq!(target("game"), original, "empty");
        std::fs::write(original.join("keep"), b"keep").unwrap();
        assert_eq!(target("game"), apk_base.join("game"));
        for taken in ["game", "game-2"] {
            std::fs::create_dir_all(apk_base.join(taken).join("x")).unwrap();
        }
        assert_eq!(target("game"), apk_base.join("game-3"));
        assert_eq!(std::fs::read(original.join("keep")).unwrap(), b"keep");
        assert_eq!(rebuild_target(None, &apk_base, "new"), apk_base.join("new"));
        #[cfg(unix)]
        {
            std::fs::create_dir(t.0.join("empty")).unwrap();
            std::os::unix::fs::symlink(t.0.join("empty"), t.0.join("link")).unwrap();
            assert!(!is_free(&t.0.join("link")));
        }
    }
}
