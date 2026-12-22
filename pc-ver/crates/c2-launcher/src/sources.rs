//! Where the player's own copies of the base games are: Carnivores 2 and
//! Ice Age (PC folders) and Dinosaur Hunter and Ice Age (APKs). Chosen once
//! on the first-run screen (or found under one source folder), confirmed
//! game by game, and remembered in `launcher.toml`. The launcher reads and
//! hash-checks these; it never copies them (docs/DEVELOPMENT.md §2).
//!
//! The remembered APK is a build-only overlay for Android builds
//! ([`Sources::android_overlay`]); it is never applied to any other build.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::find_ci;
use crate::other_games::OtherGame;
use crate::source_text as text;

pub mod bundled;
pub mod scan;
#[cfg(test)]
mod tests;

pub use scan::{inspect, Pins};

/// One of the four base games.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Title {
    C2Pc,
    IceAgePc,
    DhcApk,
    IceAgeApk,
}

impl Title {
    pub const ALL: [Title; 4] = [
        Title::C2Pc,
        Title::IceAgePc,
        Title::DhcApk,
        Title::IceAgeApk,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Title::C2Pc => "Carnivores 2 (PC)",
            Title::IceAgePc => "Carnivores Ice Age (PC)",
            Title::DhcApk => "Carnivores Dinosaur Hunter (APK)",
            Title::IceAgeApk => "Carnivores Ice Age (APK)",
        }
    }

    /// The hash list in `recipes/bases/` of this game.
    pub fn base_id(self) -> &'static str {
        match self {
            Title::C2Pc => "c2-vanilla",
            Title::IceAgePc => "ice-age",
            Title::DhcApk => "dinosaur-hunter-apk",
            Title::IceAgeApk => "ice-age-apk",
        }
    }

    /// The game of an APK by the `game_id` its converter records.
    pub fn from_game_id(id: &str) -> Option<Self> {
        match id {
            "dinohunter-apk" => Some(Title::DhcApk),
            "iceage-apk" => Some(Title::IceAgeApk),
            _ => None,
        }
    }

    pub fn is_apk(self) -> bool {
        matches!(self, Title::DhcApk | Title::IceAgeApk)
    }

    /// The APK whose phone menus go over this PC game in an Android build.
    fn phone_kit(self) -> Option<Title> {
        match self {
            Title::C2Pc => Some(Title::DhcApk),
            Title::IceAgePc => Some(Title::IceAgeApk),
            _ => None,
        }
    }
}

/// A remembered path; for an APK also its size then, so a changed file is
/// noticed at start without hashing it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remembered {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

/// The remembered sources (`Config::sources`). The Other games are
/// `Config::other_games`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sources {
    /// The first-run screen has been dealt with (or skipped, or the user
    /// had the launcher before it existed).
    pub setup_done: bool,
    /// The folder last scanned.
    pub folder: Option<PathBuf>,
    pub paths: BTreeMap<Title, Remembered>,
}

/// What a build is for. Only Android uses a remembered APK; the other
/// variants exist so callers must say which build they ask for.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Build {
    Android,
    Windows,
    ThreeDs,
    WiiU,
}

/// Why a remembered path needs attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Missing,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub title: Title,
    pub path: PathBuf,
    pub why: Why,
}

impl Problem {
    pub fn message(&self) -> String {
        match self.why {
            Why::Missing => text::repair_missing(self.title.label(), &self.path),
            Why::Changed => text::repair_changed(self.title.label(), &self.path),
        }
    }
}

impl Sources {
    pub fn path(&self, t: Title) -> Option<&Path> {
        self.paths.get(&t).map(|r| r.path.as_path())
    }

    pub fn remember(&mut self, t: Title, path: &Path) {
        let size = t
            .is_apk()
            .then(|| std::fs::metadata(path).ok().map(|m| m.len()))
            .flatten();
        self.paths.insert(
            t,
            Remembered {
                path: path.to_path_buf(),
                size,
            },
        );
    }

    pub fn forget(&mut self, t: Title) {
        self.paths.remove(&t);
    }

    /// Remembered paths that are gone or no longer what they were. Cheap:
    /// nothing is hashed (the check runs on the UI thread at start).
    pub fn problems(&self) -> Vec<Problem> {
        self.paths
            .iter()
            .filter_map(|(t, r)| {
                let why = if !r.path.exists() {
                    Why::Missing
                } else if t.is_apk() {
                    let now = std::fs::metadata(&r.path).ok();
                    let same = now
                        .as_ref()
                        .is_some_and(|m| m.is_file() && r.size.is_none_or(|s| s == m.len()));
                    if same {
                        return None;
                    }
                    Why::Changed
                } else if find_ci(&r.path, "HUNTDAT").is_some() {
                    return None;
                } else {
                    Why::Changed
                };
                Some(Problem {
                    title: *t,
                    path: r.path.clone(),
                    why,
                })
            })
            .collect()
    }

    /// The remembered APK to lay over the PC base game `base` for a
    /// build: only for an Android build, and only while the file is there.
    /// Never for 3DS, Wii U or Windows builds, and never for a base that
    /// is itself an APK game.
    pub fn android_overlay(&self, build: Build, base: Title) -> Option<PathBuf> {
        if build != Build::Android {
            return None;
        }
        let apk = base.phone_kit()?;
        self.path(apk)
            .filter(|p| p.is_file())
            .map(Path::to_path_buf)
    }
}

/// A folder or APK the player named for a tile (`title`), or dropped
/// anywhere (`None`: it is recognised by its content).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub title: Option<Title>,
    pub path: PathBuf,
}

/// A recognised game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub title: Title,
    pub path: PathBuf,
    /// Matches the pinned hashes of the original.
    pub verified: bool,
    pub note: Option<String>,
    /// The tiles it was named for.
    pub asked: Vec<Title>,
}

/// A stand-alone game with its own executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standalone {
    pub name: String,
    pub folder: PathBuf,
    pub program: PathBuf,
}

/// What a look at the named paths and the source folder found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub found: Vec<Found>,
    pub others: Vec<Standalone>,
    /// Paths that could not be used, with why.
    pub skipped: Vec<String>,
}

fn same_file(a: &Path) -> PathBuf {
    std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf())
}

/// One entry per file or folder: the same path named for two tiles, or
/// found twice, is accepted once (its tiles are kept in a note).
pub fn dedupe(found: Vec<Found>) -> Vec<Found> {
    let mut out: Vec<(PathBuf, Found)> = Vec::new();
    for f in found {
        let key = same_file(&f.path);
        match out.iter_mut().find(|(k, _)| *k == key) {
            None => out.push((key, f)),
            Some((_, kept)) => {
                for a in f.asked {
                    if !kept.asked.contains(&a) {
                        kept.asked.push(a);
                    }
                }
                kept.verified |= f.verified;
                if kept.note.is_none() {
                    kept.note = f.note;
                }
            }
        }
    }
    out.into_iter()
        .map(|(_, mut f)| {
            if let Some(extra) = f.asked.iter().find(|a| **a != f.title) {
                if f.note.is_none() {
                    f.note = Some(text::also_chosen_for(extra.label()));
                }
            }
            f
        })
        .collect()
}

/// One game on the confirm screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub found: Found,
    pub on: bool,
    /// An instance already uses it.
    pub has_instance: bool,
}

/// One stand-alone game on the confirm screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherChoice {
    pub game: Standalone,
    pub on: bool,
}

/// The confirm screen: every game found with its Yes/No switch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Confirm {
    pub bases: Vec<Choice>,
    pub others: Vec<OtherChoice>,
    pub skipped: Vec<String>,
}

impl Confirm {
    /// `has_instance`: an instance already plays this game path;
    /// `known_other`: the program is already one of the Other games.
    /// Both start switched off.
    pub fn from_report(
        r: Report,
        has_instance: &dyn Fn(&Path) -> bool,
        known_other: &dyn Fn(&Path) -> bool,
    ) -> Self {
        Confirm {
            bases: r
                .found
                .into_iter()
                .map(|found| {
                    let has = has_instance(&found.path);
                    Choice {
                        found,
                        on: !has,
                        has_instance: has,
                    }
                })
                .collect(),
            others: r
                .others
                .into_iter()
                .map(|game| OtherChoice {
                    on: !known_other(&game.program),
                    game,
                })
                .collect(),
            skipped: r.skipped,
        }
    }

    pub fn toggle_base(&mut self, i: usize) {
        if let Some(c) = self.bases.get_mut(i) {
            c.on = !c.on;
        }
    }

    pub fn toggle_other(&mut self, i: usize) {
        if let Some(c) = self.others.get_mut(i) {
            c.on = !c.on;
        }
    }

    /// Instances to create: games switched on that no instance has.
    pub fn to_create(&self) -> Vec<&Found> {
        self.bases
            .iter()
            .filter(|c| c.on && !c.has_instance)
            .map(|c| &c.found)
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.bases.is_empty() && self.others.is_empty()
    }

    /// Keeps what is switched on: the paths in `sources` (the first one
    /// on for a title) and the stand-alone games as Other games. Returns
    /// the number of Other games added.
    pub fn commit(&self, sources: &mut Sources, others: &mut Vec<OtherGame>) -> usize {
        let mut done: Vec<Title> = Vec::new();
        for c in self.bases.iter().filter(|c| c.on) {
            if !done.contains(&c.found.title) {
                sources.remember(c.found.title, &c.found.path);
                done.push(c.found.title);
            }
        }
        let mut added = 0;
        for o in self.others.iter().filter(|o| o.on) {
            if others.iter().any(|g| g.program == o.game.program) {
                continue;
            }
            let id = unique_other_id(others, &crate::instances::id_from(&o.game.name));
            others.push(OtherGame {
                id,
                name: o.game.name.clone(),
                program: o.game.program.clone(),
                folder: Some(o.game.folder.clone()),
                ..Default::default()
            });
            added += 1;
        }
        added
    }
}

fn unique_other_id(others: &[OtherGame], base: &str) -> String {
    let mut id = base.to_string();
    let mut n = 2;
    while others.iter().any(|g| g.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Which PC game the folder `dir` is, if it is one (not a game built from
/// an APK, not the phone overlay).
pub fn pc_title(dir: &Path) -> Option<Title> {
    if find_ci(dir, "HUNTDAT").is_none()
        || crate::config::is_phone_game(dir)
        || crate::config::is_ui_overlay_only(dir)
    {
        return None;
    }
    Some(if c2_mods::ice_age::is_ice_age_dir(dir) {
        Title::IceAgePc
    } else {
        Title::C2Pc
    })
}

/// The name an instance made from `f` gets: its folder or APK.
pub fn instance_name(f: &Found) -> String {
    let n = if f.path.is_file() {
        f.path.file_stem()
    } else {
        f.path.file_name()
    };
    n.map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| f.title.label().to_string())
}

/// The first section of the changelog (the newest), for the what's-new
/// view.
pub fn latest_changes(changelog: &str) -> String {
    let mut out = String::new();
    let mut sections = 0;
    for line in changelog.lines() {
        if line.starts_with("## ") {
            sections += 1;
            if sections > 1 {
                break;
            }
        }
        if sections == 1 {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}
