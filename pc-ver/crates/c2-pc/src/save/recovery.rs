//! Where recovery copies go on PC and Android: a hunt still unsaved as the
//! game closes (`c2_core::save_queue::recovery`). In order:
//!
//! 1. A folder of the player's own that is not the saves' folder:
//!    `$XDG_STATE_HOME/c2rs-recovery` (`~/.local/state/c2rs-recovery`),
//!    `%LOCALAPPDATA%\c2rs-recovery` on Windows (saves are under the roaming
//!    `%APPDATA%`), `~/c2rs-recovery` on macOS.
//! 2. `c2rs-recovery-USER` in the system's temporary folder, which may be
//!    emptied at the next start.
//!
//! Android has [`use_places`]; a run with its own data folder keeps copies in
//! it (`recovery/`).

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use c2_core::record::Record;
use c2_core::save_file::Disk;
use c2_core::save_queue::{recovery, Rescuer};
use c2_formats::sav::{self, Save};

/// The places this run uses instead of the desktop's.
static PLACES: OnceLock<Vec<PathBuf>> = OnceLock::new();

/// The folders tried, in order.
pub fn places() -> Vec<PathBuf> {
    if let Some(places) = PLACES.get() {
        return places.clone();
    }
    // An isolated run writes nothing of the player's.
    if let Some(data) = super::DATA_DIR.get() {
        return vec![data.join("recovery")];
    }
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    default_places(std::env::consts::OS, env, std::env::temp_dir())
}

fn default_places(os: &str, env: impl Fn(&str) -> Option<PathBuf>, temp: PathBuf) -> Vec<PathBuf> {
    let own = match os {
        "windows" => env("LOCALAPPDATA"),
        "macos" => env("HOME"),
        _ => env("XDG_STATE_HOME")
            .filter(|p| p.has_root())
            .or_else(|| env("HOME").map(|h| h.join(".local/state"))),
    };
    let user: String = env("USER")
        .or_else(|| env("USERNAME"))
        .map(|u| {
            u.to_string_lossy()
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .take(32)
                .collect()
        })
        .unwrap_or_default();
    own.map(|d| d.join("c2rs-recovery"))
        .into_iter()
        .chain([temp.join(format!("c2rs-recovery-{user}"))])
        .collect()
}

/// Android: copies go to `reachable`, in the app's files folder, which the
/// player can copy from, else to `private`, the app's own storage. Copies an
/// earlier run left in `private` are moved to `reachable`.
pub fn use_places(reachable: PathBuf, private: Option<PathBuf>) {
    let places = std::iter::once(reachable.clone())
        .chain(private.clone())
        .collect();
    let _ = PLACES.set(places);
    if let Some(private) = private {
        adopt(&private, &reachable);
    }
}

fn adopt(from: &Path, to: &Path) {
    let names = folder_names(&[from.to_path_buf(), to.to_path_buf()]);
    if let [from, to] = names.as_slice() {
        for line in recovery::adopt(&mut Folders::new(), from, to) {
            tracing::info!("{line}");
        }
    }
}

/// The places as [`recovery`] takes them, each ending in its separator; one
/// whose path is not text is left out.
pub fn folder_names(places: &[PathBuf]) -> Vec<String> {
    places
        .iter()
        .filter_map(|p| p.to_str())
        .map(|p| {
            if p.ends_with(std::path::is_separator) {
                p.to_string()
            } else {
                format!("{p}{}", std::path::MAIN_SEPARATOR)
            }
        })
        .collect()
}

/// The PC's files as a recovery copy reads and writes them.
pub struct Folders {
    /// Others may make names under this one (the temporary folder).
    shared: PathBuf,
}

impl Folders {
    pub fn new() -> Self {
        Folders {
            shared: std::env::temp_dir(),
        }
    }
}

fn found<T>(r: std::io::Result<T>) -> Result<Option<T>, String> {
    match r {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

impl Disk for Folders {
    fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, String> {
        found(fs::read(path))
    }

    fn exists(&mut self, path: &str) -> Result<bool, String> {
        // A link is a name taken, wherever it leads.
        Ok(found(fs::symlink_metadata(path))?.is_some())
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        // Never through a link: what is there goes first, and the file must
        // be new.
        found(fs::remove_file(path))?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(path)
            .and_then(|mut f| {
                f.write_all(bytes)?;
                f.sync_all()
            })
            .map_err(|e| e.to_string())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        fs::rename(from, to).map_err(|e| e.to_string())
    }

    fn remove(&mut self, path: &str) -> Result<(), String> {
        fs::remove_file(path).map_err(|e| e.to_string())
    }

    fn make_dir(&mut self, dir: &str) -> Result<(), String> {
        let dir = Path::new(dir.trim_end_matches(std::path::is_separator));
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(dir).map_err(|e| e.to_string())?;
        if dir.starts_with(&self.shared) {
            let meta = fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
            if !meta.is_dir() {
                return Err("it is not a folder of its own".to_string());
            }
            // Only the folder's owner may set this.
            #[cfg(unix)]
            fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

impl Rescuer<PathBuf> for Folders {
    fn name(&self, path: &PathBuf) -> String {
        path.display().to_string()
    }

    fn save_now(&mut self, path: &PathBuf) -> Result<Option<Save>, String> {
        let Some(bytes) = found(fs::read(path))? else {
            return Ok(None);
        };
        let save = sav::parse(&bytes).map_err(|_| "it is not a readable save")?;
        Ok(Some(save))
    }

    fn record_now(&mut self, path: &PathBuf) -> Result<Record, String> {
        super::read_record(path).map_err(|e| format!("{e:#}"))
    }

    fn disk(&mut self) -> &mut dyn Disk {
        self
    }
}

#[cfg(test)]
mod tests;
