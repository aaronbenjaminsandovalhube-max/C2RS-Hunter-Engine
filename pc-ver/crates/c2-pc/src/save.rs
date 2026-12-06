//! Where the port keeps its own player saves (`trophy0N.sav`, one per
//! registered hunter). Instances start with their own empty roster; direct
//! launches retain the existing shared saves and first-run import.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use c2_formats::sav::{self, Save};

pub mod pending;
pub mod recovery;

/// Save slots (`trophy0%d.sav` has room for one digit).
pub const MAX_PLAYERS: i32 = 10;

/// A data directory for this run in place of the user's (`menu-parity`
/// writes saves into a scratch folder).
pub static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Set for a run that must start from an empty roster ([`isolate`]).
static NO_IMPORT: std::sync::OnceLock<()> = std::sync::OnceLock::new();

/// Keeps this run's player data in `dir` and imports no game folder's saves,
/// so nothing of any player's is read or written (`c2-pc regress`).
pub fn isolate(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
    let _ = NO_IMPORT.set(());
}

#[cfg(test)]
thread_local! {
    /// This test thread's own data folder ([`isolate_thread`]).
    static TEST_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Test seam: [`isolate`] for the calling test thread alone. Tests share one
/// process and each runs on a thread of their own, so the first folder a
/// process-wide setting got would be every later test's.
#[cfg(test)]
pub fn isolate_thread(dir: PathBuf) {
    TEST_DIR.with(|d| *d.borrow_mut() = Some(dir));
}

/// The data folder this run was given instead of the user's.
fn own_dir() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(d) = TEST_DIR.with(|d| d.borrow().clone()) {
        return Some(d);
    }
    DATA_DIR.get().cloned()
}

/// Per-user data directory: `$XDG_DATA_HOME/c2rs` (`~/.local/share/c2rs`),
/// `%APPDATA%\c2rs` on Windows, `~/Library/Application Support/c2rs` on macOS.
pub fn data_dir() -> PathBuf {
    if let Some(d) = own_dir() {
        return d;
    }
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

/// Recipe identity, also retained in portable instance packages.
pub static INSTANCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Encode the full instance ID, so punctuation and path separators cannot alias
/// another instance or escape the saves folder.
fn instance_key(id: &str) -> String {
    id.as_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

/// Direct launches keep the historical separate Ice Age shared profile.
pub static PROFILE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// Where this game's saves are: the data dir, or its profile's folder in it.
pub fn saves_dir() -> PathBuf {
    if let Some(id) = INSTANCE.get() {
        return data_dir().join("instances").join(instance_key(id));
    }
    match PROFILE.get() {
        Some(p) => data_dir().join(p),
        None => data_dir(),
    }
}

pub fn slot_path(reg: i32) -> PathBuf {
    saves_dir().join(format!("trophy0{reg}.sav"))
}

pub use c2_core::profile::new_player;

fn read(p: &Path) -> Option<Save> {
    sav::parse(&std::fs::read(p).ok()?).ok()
}

/// `trophy0N.sav` files in `dir` (case-insensitive), by slot.
fn find_saves(dir: &Path) -> Vec<(i32, PathBuf)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for p in entries.flatten().map(|e| e.path()) {
        let Some(n) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let n = n.to_ascii_lowercase();
        if let Some(d) = n
            .strip_prefix("trophy0")
            .and_then(|r| r.strip_suffix(".sav"))
            .and_then(|d| d.parse::<i32>().ok())
        {
            if (0..MAX_PLAYERS).contains(&d) {
                out.push((d, p));
            }
        }
    }
    out.sort();
    out
}

/// First run: copy the game's saves into our data dir.
fn import(game_dir: &Path) {
    #[cfg(test)]
    if TEST_DIR.with(|d| d.borrow().is_some()) {
        return;
    }
    if NO_IMPORT.get().is_some() || INSTANCE.get().is_some() || !find_saves(&saves_dir()).is_empty()
    {
        return;
    }
    for (reg, p) in find_saves(game_dir) {
        if let Some(mut s) = read(&p) {
            s.reg_number = reg;
            match store(&s) {
                Ok(()) => tracing::info!("imported {}", p.display()),
                Err(e) => tracing::warn!("{e:#}"),
            }
        }
    }
}

/// Every registered hunter, by slot; a hunt's save still waiting to be
/// written ([`pending`]) reads as written.
pub fn players(game_dir: &Path) -> Vec<Save> {
    import(game_dir);
    let mut players: Vec<Save> = find_saves(&saves_dir())
        .into_iter()
        .filter_map(|(reg, p)| {
            let mut s = read(&p)?;
            s.reg_number = reg;
            Some(s)
        })
        .collect();
    for room in pending::lock(pending::queue()).rooms_in(&saves_dir()) {
        players.retain(|s| s.reg_number != room.reg_number);
        players.push(room);
    }
    players.sort_by_key(|s| s.reg_number);
    players
}

/// Hunter `reg`, or a blank one.
pub fn load(game_dir: &Path, reg: i32) -> Save {
    players(game_dir)
        .into_iter()
        .find(|s| s.reg_number == reg)
        .unwrap_or_else(|| new_player("", reg, 0))
}

/// Writes `bytes` to `path` whole or not at all: into a file beside it,
/// then renamed over it, so a full disk or a killed game keeps the old file.
/// A linked file stays linked.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let written = std::fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written.with_context(|| format!("writing {}", path.display()))
}

pub fn store(s: &Save) -> Result<()> {
    let p = slot_path(s.reg_number);
    let written = store_at(&p, s);
    pending::lock(pending::queue()).newer_save(&p, s, written.is_ok());
    written
}

/// [`store`] to the file `p`.
pub fn store_at(p: &Path, s: &Save) -> Result<()> {
    write_whole(p, &sav::write(s))?;
    tracing::info!("saved {}", p.display());
    Ok(())
}

/// The hunter's record (`trophy0N.rec`, beside the save; see
/// `c2_core::record`).
pub fn load_record(reg: i32) -> c2_core::record::Record {
    let p = slot_path(reg).with_extension("rec");
    let mut r = std::fs::read_to_string(&p)
        .map(|t| c2_core::record::Record::parse(&t))
        .unwrap_or_default();
    pending::lock(pending::queue()).apply_records(&p, &mut r);
    r
}

/// The best survival score in the record file `p` (0: none, or unreadable).
pub fn best_score(p: &Path) -> i32 {
    read_record(p).map_or(0, |r| r.best_score)
}

/// The record file `p` (none: an empty one). One that is there but can't be
/// read is an error.
fn read_record(p: &Path) -> Result<c2_core::record::Record> {
    match std::fs::read_to_string(p) {
        Ok(t) => Ok(c2_core::record::Record::parse(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e).with_context(|| format!("reading {}", p.display())),
    }
}

/// Adds a finished hunt's lines to the record file `p`. A record that is
/// there but can't be read is left as it is.
pub fn add_to_record(p: &Path, lines: &c2_core::game::HuntRecord) -> Result<()> {
    let mut r = read_record(p)?;
    lines.clone().apply(&mut r);
    write_whole(p, r.write().as_bytes())
}

/// The first line of `MENU/TXT/AREAn.TXT` (the menus' name of map `n`).
pub fn area_title(game_dir: &Path, n: i32) -> String {
    let p = game_dir
        .join("HUNTDAT/MENU/TXT")
        .join(format!("AREA{n}.TXT"));
    let found = std::fs::read(&p).ok().or_else(|| {
        // Any case.
        let dir = std::fs::read_dir(game_dir).ok()?.flatten().find(|e| {
            e.file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("huntdat")
        })?;
        let menu = std::fs::read_dir(dir.path())
            .ok()?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("menu"))?;
        let txt = std::fs::read_dir(menu.path())
            .ok()?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("txt"))?;
        let f = std::fs::read_dir(txt.path()).ok()?.flatten().find(|e| {
            e.file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(&format!("AREA{n}.TXT"))
        })?;
        std::fs::read(f.path()).ok()
    });
    found
        .and_then(|d| {
            String::from_utf8_lossy(&d)
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| {
            if n > 0 {
                format!("Area {n}")
            } else {
                "-".into()
            }
        })
}

pub fn delete(reg: i32) -> Result<()> {
    let p = slot_path(reg);
    pending::lock(pending::queue()).forget(&p);
    std::fs::remove_file(&p).with_context(|| format!("deleting {}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::{add_to_record, instance_key, new_player, store_at};

    /// An empty folder of this test's own.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("c2-save-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        dir
    }

    fn lines() -> c2_core::game::HuntRecord {
        c2_core::game::HuntRecord {
            wave: 3,
            ..Default::default()
        }
    }

    #[test]
    fn a_record_that_cannot_be_read_is_not_written_over() {
        let dir = scratch("unreadable");
        let p = dir.join("trophy00.rec");
        std::fs::write(&p, [b'k', 0xff, 0xfe]).expect("a damaged record");
        assert!(add_to_record(&p, &lines()).is_err());
        assert_eq!(std::fs::read(&p).expect("kept"), [b'k', 0xff, 0xfe]);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn a_record_is_written_before_there_is_a_save_folder() {
        let dir = scratch("folder");
        let p = dir.join("none/yet/trophy00.rec");
        add_to_record(&p, &lines()).expect("written");
        let text = std::fs::read_to_string(&p).expect("a record");
        assert_eq!(c2_core::record::Record::parse(&text).best_wave, 3);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn a_save_that_fails_keeps_the_old_one() {
        let dir = scratch("atomic");
        let p = dir.join("trophy00.sav");
        store_at(&p, &new_player("kept", 0, 5)).expect("first save");
        let old = std::fs::read(&p).expect("saved");
        // The file beside it can't be made: the write fails before the save.
        std::fs::create_dir(dir.join("trophy00.sav.tmp")).expect("in the way");
        assert!(store_at(&p, &new_player("new", 0, 99)).is_err());
        assert_eq!(std::fs::read(&p).expect("still there"), old);
        std::fs::remove_dir(dir.join("trophy00.sav.tmp")).expect("cleared");
        store_at(&p, &new_player("new", 0, 99)).expect("saves again");
        assert_ne!(std::fs::read(&p).expect("saved"), old);
        let left: Vec<_> = std::fs::read_dir(&dir).expect("folder").collect();
        assert_eq!(left.len(), 1, "nothing left beside it");
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn instance_ids_preserve_identity_without_path_components() {
        assert_ne!(instance_key("a/b"), instance_key("a-b"));
        assert_ne!(instance_key("one"), instance_key("two"));
        assert!(instance_key("../日本")
            .chars()
            .all(|c| c.is_ascii_hexdigit()));
        assert_eq!(instance_key("one"), instance_key("one"));
    }
}
