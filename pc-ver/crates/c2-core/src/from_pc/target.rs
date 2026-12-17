//! What each device takes from the PC: which builds, where they go, and which
//! files a build of that kind may write. The list of files comes from the
//! network, so anything not named here is refused: a build cannot write a
//! save, another app, or a file outside its place.

use alloc::{format, string::String};

use c2_formats::cooked::{parse_pack_header, parse_pack_index, PACK_HEADER_LEN};
use c2_net::lan::PackageKind;
use c2_net::{PackIdentity, INFO_PATH};

use super::pairing::{read_exact, read_small};
use super::remote::Build;
use super::{Card, Kind, RunningApp};

/// The folder, inside the place a build goes, that a download is gathered in.
pub(crate) const STAGE: &str = "c2rs-download";
const WIIU_APPS: &str = "wiiu/apps";
const MAX_INFO: usize = 64 << 10;
const MAX_INDEX: usize = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A 3DS: packs go in the app's own folder, where it looks for them.
    N3ds {
        /// From the card's root, such as `3ds/c2rs`.
        dir: String,
        /// A New 3DS or 2DS, which also takes `n3ds` packs.
        new_model: bool,
        /// The pack versions this app reads.
        oldest: u32,
        newest: u32,
    },
    /// A Wii U: an install goes in `wiiu/apps/<folder>/`.
    WiiU {
        /// The folder of the app that is running: its app file is left alone.
        running: String,
    },
    /// Android: the card is the app's files folder.
    Android,
    /// A console app's replacement, prepared beside the running one
    /// (`update`).
    App(RunningApp),
}

/// `path` inside `base`; either may be the card's root (empty).
pub(crate) fn join(base: &str, path: &str) -> String {
    match (base.is_empty(), path.is_empty()) {
        (true, _) => path.into(),
        (_, true) => base.into(),
        _ => format!("{base}/{path}"),
    }
}

fn starts_with_folder(path: &str, folder: &str) -> bool {
    path.split_once('/')
        .is_some_and(|(top, _)| top.eq_ignore_ascii_case(folder))
}

/// An `INFO.TXT` line's value.
pub(crate) fn info_value<'a>(info: &'a str, key: &str) -> Option<&'a str> {
    info.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim())
    })
}

/// A pack's `C2RS/INFO.TXT`, after checking that the whole pack is there.
pub(crate) fn pack_info(card: &mut dyn Card, path: &str) -> Result<String, String> {
    let bad = || String::from("not a whole pack");
    let Kind::File(size) = card.kind(path)? else {
        return Err(bad());
    };
    let mut head = [0; PACK_HEADER_LEN];
    read_exact(card, path, 0, &mut head)?;
    let (count, index_len) = parse_pack_header(&head).map_err(|_| bad())?;
    if index_len > MAX_INDEX || count > index_len / 10 {
        return Err(bad());
    }
    let mut index = alloc::vec![0; index_len];
    read_exact(card, path, PACK_HEADER_LEN as u64, &mut index)?;
    let entries = parse_pack_index(&index, count).map_err(|_| bad())?;
    if entries
        .iter()
        .any(|e| u64::from(e.offset) + u64::from(e.size) > size)
    {
        return Err(bad());
    }
    let info = entries
        .iter()
        .find(|e| e.name == INFO_PATH)
        .ok_or_else(bad)?;
    if info.size as usize > MAX_INFO {
        return Err(bad());
    }
    let mut text = alloc::vec![0; info.size as usize];
    read_exact(card, path, info.offset.into(), &mut text)?;
    String::from_utf8(text).map_err(|_| bad())
}

impl Target {
    pub(crate) fn kind(&self) -> PackageKind {
        match self {
            Self::N3ds { .. } => PackageKind::N3dsPack,
            Self::WiiU { .. } => PackageKind::WiiUInstall,
            Self::Android => PackageKind::AndroidGame,
            Self::App(_) => PackageKind::ConsoleApp,
        }
    }

    /// Why this build cannot be used here, if it cannot.
    pub(crate) fn refuses(&self, build: &Build) -> Option<&'static str> {
        match self {
            Self::App(_) => None,
            Self::N3ds {
                new_model: false, ..
            } if build.target.eq_ignore_ascii_case("n3ds") => Some("New 3DS only"),
            _ if build.areas.trim().is_empty() => Some("no areas"),
            _ => None,
        }
    }

    /// The folder the build's file paths are relative to.
    pub(crate) fn base(&self, build: &Build) -> String {
        match self {
            Self::N3ds { dir, .. } => dir.clone(),
            Self::WiiU { .. } => format!("{WIIU_APPS}/{}", build.folder),
            Self::Android => String::new(),
            Self::App(app) => app.work(),
        }
    }

    /// Whether a build of this kind may write `path` (already known to be a
    /// safe relative path).
    pub(crate) fn accepts(&self, build: &Build, path: &str) -> bool {
        match self {
            Self::N3ds { .. } => {
                !path.contains('/') && path.to_ascii_lowercase().ends_with(".c2pk")
            }
            Self::WiiU { .. } => {
                starts_with_folder(path, "HUNTDAT")
                    || ["FILES.TXT", "INFO.TXT"]
                        .iter()
                        .any(|n| path.eq_ignore_ascii_case(n))
                    || self.is_app_file(build, path)
            }
            Self::Android => {
                path.starts_with("game/")
                    || path == "balance.toml"
                    || path == "offer-survival"
                    || path == "offer-multiplayer"
            }
            Self::App(app) => path == app.staged_name(),
        }
    }

    /// A Wii U install's app (`<folder>.wuhb` or `.rpx`).
    pub(crate) fn is_app_file(&self, build: &Build, path: &str) -> bool {
        matches!(self, Self::WiiU { .. })
            && ["wuhb", "rpx"]
                .iter()
                .any(|e| path.eq_ignore_ascii_case(&format!("{}.{e}", build.folder)))
    }

    /// Whether the app file at `path` is the one in use, which a game
    /// download leaves as it is: the app is replaced only by its own update,
    /// which can undo it.
    pub(crate) fn keeps_app_file(&self, card: &mut dyn Card, build: &Build, path: &str) -> bool {
        let Self::WiiU { running } = self else {
            return false;
        };
        self.is_app_file(build, path)
            && build.folder.eq_ignore_ascii_case(running)
            && matches!(card.kind(&join(&self.base(build), path)), Ok(Kind::File(_)))
    }

    /// The file that says what is installed, among a build's own.
    pub(crate) fn info_file(&self) -> Option<&'static str> {
        match self {
            Self::N3ds { .. } | Self::App(_) => None,
            Self::WiiU { .. } => Some("INFO.TXT"),
            Self::Android => Some("game/C2RS/INFO.TXT"),
        }
    }

    /// Refuses to put a Wii U install into another homebrew app's folder.
    pub(crate) fn check_place(&self, card: &mut dyn Card, build: &Build) -> Result<(), String> {
        if !matches!(self, Self::WiiU { .. }) {
            return Ok(());
        }
        let base = self.base(build);
        let ours = read_small(card, &join(&base, "INFO.TXT"), MAX_INFO)
            .is_some_and(|i| info_value(&i, "wiiu").is_some());
        if ours {
            return Ok(());
        }
        let other_app = card.list(&base)?.iter().any(|(name, folder)| {
            let lower = name.to_ascii_lowercase();
            let app = [".rpx", ".wuhb", ".elf"].iter().any(|e| lower.ends_with(e));
            !folder && (lower == "meta.xml" || app && !self.is_app_file(build, name))
        });
        if other_app {
            return Err(format!("{base} belongs to another app"));
        }
        Ok(())
    }

    /// Where the same build is already on the card: its identity matches.
    pub(crate) fn installed(&self, card: &mut dyn Card, build: &Build) -> bool {
        let Some(wanted) = build.identity else {
            return false;
        };
        let same = |info: &str| {
            PackIdentity::parse(info) == Some(wanted)
                && info_value(info, "areas").is_none_or(|a| a == build.areas)
        };
        match self {
            Self::N3ds { dir, .. } => {
                let Ok(files) = card.list(dir) else {
                    return false;
                };
                files.iter().any(|(name, folder)| {
                    !folder
                        && name.to_ascii_lowercase().ends_with(".c2pk")
                        && pack_info(card, &join(dir, name)).is_ok_and(|i| {
                            same(&i) && info_value(&i, "target").unwrap_or("") == build.target
                        })
                })
            }
            _ => self.info_file().is_some_and(|f| {
                read_small(card, &join(&self.base(build), f), MAX_INFO).is_some_and(|i| same(&i))
            }),
        }
    }
}
