//! Where the port keeps its own player saves (`trophy0N.sav`, one per
//! registered hunter). Instances start with their own empty roster; direct
//! launches retain the existing shared saves and first-run import.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use c2_formats::sav::{self, Save};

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

/// Per-user data directory: `$XDG_DATA_HOME/c2rs` (`~/.local/share/c2rs`),
/// `%APPDATA%\c2rs` on Windows, `~/Library/Application Support/c2rs` on macOS.
pub fn data_dir() -> PathBuf {
    if let Some(d) = DATA_DIR.get() {
        return d.clone();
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

/// Every registered hunter, by slot.
pub fn players(game_dir: &Path) -> Vec<Save> {
    import(game_dir);
    find_saves(&saves_dir())
        .into_iter()
        .filter_map(|(reg, p)| {
            let mut s = read(&p)?;
            s.reg_number = reg;
            Some(s)
        })
        .collect()
}

/// Hunter `reg`, or a blank one.
pub fn load(game_dir: &Path, reg: i32) -> Save {
    players(game_dir)
        .into_iter()
        .find(|s| s.reg_number == reg)
        .unwrap_or_else(|| new_player("", reg, 0))
}

pub fn store(s: &Save) -> Result<()> {
    let p = slot_path(s.reg_number);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(&p, sav::write(s)).with_context(|| format!("writing {}", p.display()))?;
    tracing::info!("saved {}", p.display());
    Ok(())
}

/// The hunter's record (`trophy0N.rec`, beside the save; see
/// `c2_core::record`).
pub fn load_record(reg: i32) -> c2_core::record::Record {
    std::fs::read_to_string(slot_path(reg).with_extension("rec"))
        .map(|t| c2_core::record::Record::parse(&t))
        .unwrap_or_default()
}

pub fn store_record(reg: i32, r: &c2_core::record::Record) -> Result<()> {
    let p = slot_path(reg).with_extension("rec");
    std::fs::write(&p, r.write()).with_context(|| format!("writing {}", p.display()))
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
    std::fs::remove_file(&p).with_context(|| format!("deleting {}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::instance_key;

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
