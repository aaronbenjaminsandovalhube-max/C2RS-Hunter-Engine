//! Looking at folders and APKs the player named, or found under a source
//! folder. Reading and hashing only: nothing is copied. Meant to run in a
//! background job (APKs are hundreds of MiB).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c2_mods::recipe::{check_game, Base, GameCheck};

use super::{Ask, Found, Report, Standalone, Title};
use crate::config::{find_ci, is_phone_game, is_ui_overlay_only};
use crate::source_text as text;

/// How many folders deep a source folder is looked through.
pub const SCAN_DEPTH: usize = 3;
/// Entries visited at most, so a huge disk can't stall a scan.
const SCAN_LIMIT: usize = 20_000;

/// The base games' hash lists (`recipes/bases/*.toml`), by title.
#[derive(Debug, Clone, Default)]
pub struct Pins(pub BTreeMap<Title, Base>);

impl Pins {
    /// The lists under `recipes_dir/bases`; titles whose list is missing or
    /// broken are left out.
    pub fn load(recipes_dir: &Path) -> Self {
        let bases = recipes_dir.join("bases");
        Pins(
            Title::ALL
                .into_iter()
                .filter_map(|t| {
                    // A list on disk wins; a missing or broken one falls back
                    // to the built-in copy (a phone has no `bases/` folder).
                    let on_disk =
                        std::fs::read_to_string(bases.join(format!("{}.toml", t.base_id())))
                            .ok()
                            .and_then(|text| Base::parse(&text).ok());
                    let base =
                        on_disk.or_else(|| Base::parse(super::bundled::text(t.base_id())?).ok())?;
                    Some((t, base))
                })
                .collect(),
        )
    }

    /// The APK title whose pinned hash is `hash`.
    fn apk_title(&self, hash: &str) -> Option<Title> {
        self.0
            .iter()
            .find(|(t, b)| t.is_apk() && b.base.apk.trim().eq_ignore_ascii_case(hash))
            .map(|(t, _)| *t)
    }
}

/// What a walk of a source folder turned up.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Candidates {
    pub dirs: Vec<PathBuf>,
    pub apks: Vec<PathBuf>,
}

fn is_apk(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("apk"))
}

/// Game folders (holding `HUNTDAT`, not looked into further) and APK files
/// under `root`, [`SCAN_DEPTH`] folders deep. Links and hidden folders are
/// not followed.
pub fn walk(root: &Path) -> Candidates {
    let mut out = Candidates::default();
    let mut level = vec![root.to_path_buf()];
    let mut seen = 0usize;
    for depth in 0..=SCAN_DEPTH {
        let mut next = Vec::new();
        for dir in &level {
            if find_ci(dir, "HUNTDAT").is_some_and(|h| h.is_dir()) {
                out.dirs.push(dir.clone());
                continue;
            }
            let Ok(rd) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                seen += 1;
                if seen > SCAN_LIMIT {
                    return out;
                }
                let Ok(t) = e.file_type() else { continue };
                if t.is_symlink() || e.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                let p = e.path();
                if t.is_dir() && depth < SCAN_DEPTH {
                    next.push(p);
                } else if t.is_file() && is_apk(&p) {
                    out.apks.push(p);
                }
            }
        }
        level = next;
    }
    out
}

/// The program that starts a game in `dir`: a `.exe` beside `HUNTDAT`,
/// leaving out installers and uninstallers.
pub fn program_in(dir: &Path) -> Option<PathBuf> {
    let mut exes: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            name.ends_with(".exe")
                && !["unins", "setup", "dxsetup", "vcredist", "dotnet"]
                    .iter()
                    .any(|skip| name.starts_with(skip))
        })
        .collect();
    exes.sort();
    exes.into_iter().next()
}

enum Kind {
    Base(Found),
    Other(Standalone),
    Skip(String),
}

/// What the game folder `dir` is.
fn classify_dir(dir: &Path, pins: &Pins) -> Kind {
    if find_ci(dir, "HUNTDAT").is_none() {
        return Kind::Skip(text::NOTE_NOT_GAME.into());
    }
    if is_ui_overlay_only(dir) || is_phone_game(dir) {
        return Kind::Skip(text::NOTE_PHONE_OVERLAY.into());
    }
    let title = if c2_mods::ice_age::is_ice_age_dir(dir) {
        Title::IceAgePc
    } else {
        Title::C2Pc
    };
    let found = |verified: bool, note: Option<&str>| Found {
        title,
        path: dir.to_path_buf(),
        verified,
        note: note.map(str::to_owned),
        asked: Vec::new(),
    };
    let Some(base) = pins.0.get(&title) else {
        return Kind::Base(found(false, Some(text::NOTE_UNCHECKED)));
    };
    match check_game(base, dir) {
        Ok(GameCheck::Matches(_)) => Kind::Base(found(true, None)),
        _ => match program_in(dir) {
            Some(program) => Kind::Other(Standalone {
                name: dir_name(dir),
                folder: dir.to_path_buf(),
                program,
            }),
            None => Kind::Base(found(false, Some(text::NOTE_DIFFERS))),
        },
    }
}

fn dir_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What the APK `apk` is, by its hash. `asked` is the tile it was given to.
fn classify_apk(apk: &Path, asked: Option<Title>, pins: &Pins) -> Result<Found, String> {
    let hash = c2_mods::recipe::sha256_file(apk).map_err(|_| text::NOTE_UNREADABLE.to_string())?;
    let (title, verified, note) = match (pins.apk_title(&hash), asked) {
        (Some(t), _) => (t, true, None),
        (None, Some(t)) if t.is_apk() => (t, false, Some(text::NOTE_APK_UNKNOWN.to_string())),
        _ => return Err(text::NOTE_APK_UNKNOWN.into()),
    };
    Ok(Found {
        title,
        path: apk.to_path_buf(),
        verified,
        note,
        asked: Vec::new(),
    })
}

/// Looks at what was named (`asks`) and, if given, everything under the
/// source folder `root`. `log` reports progress.
pub fn inspect(root: Option<&Path>, asks: &[Ask], pins: &Pins, log: &dyn Fn(String)) -> Report {
    let mut report = Report::default();
    let mut skip = |p: &Path, why: &str| report.skipped.push(format!("{}: {why}", p.display()));
    let mut found: Vec<Found> = Vec::new();
    for ask in asks {
        log(format!("Looking at {}", ask.path.display()));
        if ask.path.is_file() && is_apk(&ask.path) {
            match classify_apk(&ask.path, ask.title, pins) {
                Ok(f) => found.push(with_ask(f, ask.title)),
                Err(why) => skip(&ask.path, &why),
            }
        } else if ask.path.is_dir() {
            if ask.title.is_some_and(Title::is_apk) {
                skip(&ask.path, text::NOTE_NEEDS_APK);
                continue;
            }
            match classify_dir(&ask.path, pins) {
                Kind::Base(f) => found.push(with_ask(f, ask.title)),
                // Named on a tile: used as that title even though it differs.
                Kind::Other(s) => found.push(with_ask(
                    Found {
                        title: ask.title.unwrap_or(Title::C2Pc),
                        path: s.folder,
                        verified: false,
                        note: Some(text::NOTE_DIFFERS.into()),
                        asked: Vec::new(),
                    },
                    ask.title,
                )),
                Kind::Skip(why) => skip(&ask.path, &why),
            }
        } else {
            skip(&ask.path, text::NOTE_NOT_GAME);
        }
    }
    if let Some(root) = root {
        log(format!("Scanning {}", root.display()));
        let c = walk(root);
        for dir in c.dirs {
            match classify_dir(&dir, pins) {
                Kind::Base(f) => found.push(f),
                Kind::Other(s) => report.others.push(s),
                Kind::Skip(_) => {}
            }
        }
        for apk in c.apks {
            log(format!("Checking {}", apk.display()));
            if let Ok(f) = classify_apk(&apk, None, pins) {
                found.push(f);
            }
        }
    }
    report.found = super::dedupe(found);
    report
}

/// `f` found for a tile: a note when it is a different title than the tile's.
fn with_ask(mut f: Found, asked: Option<Title>) -> Found {
    if let Some(a) = asked {
        if a != f.title {
            f.note = Some(text::recognised_as(f.title.label(), a.label()));
        }
        f.asked.push(a);
    }
    f
}
