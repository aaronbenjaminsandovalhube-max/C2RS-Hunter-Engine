//! What Fix missing does when the files extracted from an APK (a base game,
//! or the phone menu overlay) are gone, or a game's were made by an older
//! converter: whether the APK the player assigned can build them again, and
//! into which folder.

use std::path::{Path, PathBuf};

use c2_mods::mobile_base::{built_by_older_converter, marker_hash, UI_MARKER};
use c2_mods::recipe::{Located, RecipeMod};

use crate::sources::{Sources, Title};

pub(crate) mod addons;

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
    /// There, but not as the recipe pins them.
    Differ,
}

/// What an instance needs from an APK.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    /// Its base game, built from the APK with this hash (`sha256:<hex>`).
    Game { apk: String },
    /// This pinned phone menu overlay ([`is_menu_overlay`]).
    Overlay(Box<RecipeMod>),
}

impl Item {
    /// Whether it is made from the APK with the hash `apk`.
    fn made_from(&self, apk: &str) -> bool {
        match self {
            Item::Game { apk: want } => apk.eq_ignore_ascii_case(want.trim()),
            Item::Overlay(entry) => {
                marker_pin(entry).is_some_and(|pin| pin.eq_ignore_ascii_case(&marker_hash(apk)))
            }
        }
    }
}

/// The hash the overlay's marker is pinned with. The marker's text depends
/// on nothing but the APK, so the hash tells which APK that is.
fn marker_pin(entry: &RecipeMod) -> Option<&str> {
    let mut files = entry.files.iter();
    let (_, hash) = files.find(|(path, _)| path.eq_ignore_ascii_case(UI_MARKER))?;
    Some(hash)
}

/// Whether the overlay `entry` is the phone's menus made from an APK.
pub(crate) fn is_menu_overlay(entry: &RecipeMod) -> bool {
    marker_pin(entry).is_some()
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

pub(crate) fn decide(files: Files, item: &Item, assigned: &[Assigned]) -> Decision {
    if files == Files::Found {
        return Decision::Found;
    }
    if let Some(a) = assigned
        .iter()
        .find(|a| a.hash.as_deref().is_some_and(|h| item.made_from(h)))
    {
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
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Question {
    /// The instance.
    pub recipe: PathBuf,
    pub item: Item,
    pub files: Files,
    pub decision: Decision,
}

/// The state of the base game built from an APK; `gone`: no game was found.
pub(crate) fn base_files(gone: bool, game: Option<&Path>) -> Files {
    if gone {
        Files::Gone
    } else if game.is_some_and(built_by_older_converter) {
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
            && !built_by_older_converter(g)
            && crate::recipe_page::holds_game(g)
    })
}

/// A file that is not as a recipe pins it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Difference {
    pub file: String,
    pub expected: String,
    /// `None`: there is no such file.
    pub found: Option<String>,
    /// How many other files differ or are missing.
    pub others: usize,
}

impl Difference {
    /// The first of a checked folder's differences, a changed file before a
    /// missing one.
    pub fn first(l: &Located, entry: &RecipeMod) -> Option<Self> {
        let others = (l.mismatched.len() + l.missing.len()).checked_sub(1)?;
        let (file, expected, found) = match l.mismatched.first() {
            Some((file, want, got)) => (file.clone(), want.clone(), Some(got.clone())),
            None => {
                let file = l.missing.first()?;
                (file.clone(), entry.files.get(file)?.clone(), None)
            }
        };
        Some(Self {
            file,
            expected,
            found,
            others,
        })
    }
}

/// The APK games the base `base_id` can be from: its own, or (for a base that
/// is not one of the launcher's, and for an overlay) every one.
pub(crate) fn apk_titles(base_id: &str) -> impl Iterator<Item = Title> {
    let apks = || Title::ALL.into_iter().filter(|t| t.is_apk());
    let own = apks().find(|t| t.base_id() == base_id);
    apks().filter(move |t| own.is_none_or(|o| o == *t))
}

/// The APKs assigned in Settings for the base `base_id` ([`apk_titles`]).
pub(crate) fn assigned_paths(base_id: &str, sources: &Sources) -> Vec<PathBuf> {
    apk_titles(base_id)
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

/// How many new folders one rebuild offers, and how many names it looks at
/// to find them.
const NEW_FOLDERS: usize = 5;
const NAMES: u32 = 100;

/// Where a rebuild may go, best first: the `original` folder if it is free,
/// then free folders among `name`, `name-2`, ... in `built`.
pub(crate) fn rebuild_targets<'a>(
    original: Option<&'a Path>,
    built: &'a Path,
    name: &'a str,
) -> impl Iterator<Item = PathBuf> + 'a {
    let numbered = (1..=NAMES)
        .map(move |n| match n {
            1 => built.join(name),
            n => built.join(format!("{name}-{n}")),
        })
        .filter(move |dir| original != Some(dir.as_path()) && is_free(dir))
        .take(NEW_FOLDERS);
    let first = original.filter(|d| is_free(d)).map(Path::to_path_buf);
    first.into_iter().chain(numbered)
}

/// The first of [`rebuild_targets`]; with none, `name`, which the caller's
/// own checks then refuse.
pub(crate) fn rebuild_target(original: Option<&Path>, built: &Path, name: &str) -> PathBuf {
    let first = rebuild_targets(original, built, name).next();
    first.unwrap_or_else(|| built.join(name))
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
        let item = &Item::Game {
            apk: "sha256:ab".into(),
        };
        let same = [apk("a.apk", Some("sha256:AB"))];
        for files in [Files::Gone, Files::Older] {
            assert_eq!(
                decide(files, item, &same),
                Decision::Rebuild { apk: path() }
            );
        }
        assert_eq!(decide(Files::Found, item, &same), Decision::Found);
        assert_eq!(decide(Files::Found, item, &[]), Decision::Found);
        assert_eq!(decide(Files::Gone, item, &[]), Decision::NoApk);
        assert_eq!(
            decide(Files::Gone, item, &[apk("a.apk", None)]),
            Decision::ApkGone { apk: path() }
        );
        assert_eq!(
            decide(Files::Gone, item, &[apk("a.apk", Some("sha256:cd"))]),
            Decision::ApkDifferent { apk: path() }
        );
        // Of two, the one that matches is used.
        let two = [apk("b.apk", None), apk("a.apk", Some("sha256:ab"))];
        assert_eq!(
            decide(Files::Gone, item, &two),
            Decision::Rebuild { apk: path() }
        );
    }

    #[test]
    fn a_pinned_overlay_names_its_apk() {
        let apk_hash = "sha256:ab";
        let mut entry = RecipeMod::default();
        assert!(!is_menu_overlay(&entry));
        let pin = marker_hash(apk_hash);
        entry.files.insert(UI_MARKER.to_ascii_lowercase(), pin);
        assert!(is_menu_overlay(&entry));
        let item = Item::Overlay(Box::new(entry));
        let assigned = [
            apk("other.apk", Some("sha256:cd")),
            apk("a.apk", Some(apk_hash)),
        ];
        for files in [Files::Gone, Files::Differ] {
            assert_eq!(
                decide(files, &item, &assigned),
                Decision::Rebuild {
                    apk: "a.apk".into()
                }
            );
        }
        assert_eq!(
            decide(Files::Gone, &item, &assigned[..1]),
            Decision::ApkDifferent {
                apk: "other.apk".into()
            }
        );
        assert_eq!(decide(Files::Gone, &item, &[]), Decision::NoApk);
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
