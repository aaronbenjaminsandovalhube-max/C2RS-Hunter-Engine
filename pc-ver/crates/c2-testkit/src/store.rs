//! Where runs are kept (docs/REGRESSION.md, "Running tests"): one folder per
//! session under `sessions/`, each with its `session.json` and its tests'
//! files. Everything else (`index.json`) can be rebuilt from those folders.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher as _, Hasher as _};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::record::Session;
use crate::{read, Error};

pub mod gc;
pub mod import;
pub mod index;

pub const SESSION_FILE: &str = "session.json";
const PINNED: &str = "pinned";
const CANCEL: &str = "cancel";

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

/// `YYYYMMDDTHHMMSSZ-` and eight hex digits: the only folder names this
/// reads as sessions, so a name can never lead elsewhere. The first three
/// digits count the sessions of that second, so names sort as they were made;
/// the others are random.
pub fn valid_id(id: &str) -> bool {
    id.split_once('-').is_some_and(|(stamp, tail)| {
        crate::time::seconds(stamp).is_some()
            && tail.len() == 8
            && tail.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
    })
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Writes a file so that a reader, also after a crash, finds either the old
/// content or the new.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    let write = || {
        let mut f = std::fs::File::create(&temporary)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&temporary, path)
    };
    write().map_err(|source| {
        let _ = std::fs::remove_file(&temporary);
        Error::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

impl Store {
    /// The store at `root`, which need not exist until something is saved.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn sessions(&self) -> PathBuf {
        self.root.join("sessions")
    }

    /// Creates the store's folders. Its content is never for git.
    fn create(&self) -> Result<(), Error> {
        let sessions = self.sessions();
        std::fs::create_dir_all(&sessions).map_err(io(&sessions))?;
        let ignore = self.root.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n").map_err(io(&ignore))?;
        }
        Ok(())
    }

    /// The next count among the sessions stamped `stamp`.
    fn following(&self, stamp: &str) -> Result<u32, Error> {
        let prefix = format!("{stamp}-");
        Ok(self
            .ids()?
            .iter()
            .filter_map(|id| u32::from_str_radix(id.strip_prefix(&prefix)?.get(..3)?, 16).ok())
            .max()
            .map_or(0, |n| n + 1))
    }

    /// A new, empty session folder and its id.
    pub fn create_session(&self, stamp: &str) -> Result<(String, PathBuf), Error> {
        self.create()?;
        let mut tries = 0;
        loop {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u32(std::process::id());
            let random = hasher.finish() as u32 & 0x000f_ffff;
            let count = self.following(stamp)?.min(0xfff);
            let id = format!("{stamp}-{count:03x}{random:05x}");
            if !valid_id(&id) {
                return Err(Error::invalid(id, "not a session id"));
            }
            let dir = self.sessions().join(&id);
            // Never an existing folder: nothing is overwritten.
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok((id, dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 8 => tries += 1,
                Err(e) => return Err(io(&dir)(e)),
            }
        }
    }

    /// The folder of a session.
    pub fn dir(&self, id: &str) -> Result<PathBuf, Error> {
        if !valid_id(id) {
            return Err(Error::invalid(id, "not a session id"));
        }
        Ok(self.sessions().join(id))
    }

    pub fn save(&self, session: &Session) -> Result<(), Error> {
        session
            .validate()
            .map_err(|why| Error::invalid(&session.id, why))?;
        let path = self.dir(&session.id)?.join(SESSION_FILE);
        let text = serde_json::to_string_pretty(session).map_err(|e| Error::Parse {
            file: path.display().to_string(),
            message: e.to_string(),
        })?;
        write_atomic(&path, text.as_bytes())
    }

    pub fn load(&self, id: &str) -> Result<Session, Error> {
        let path = self.dir(id)?.join(SESSION_FILE);
        let file = path.display().to_string();
        let session = Session::parse(&file, &read(&path)?)?;
        if session.id != id {
            return Err(Error::invalid(
                file,
                format!("it is the record of session {:?}", session.id),
            ));
        }
        Ok(session)
    }

    /// Every session folder, oldest first, readable or not.
    pub fn ids(&self) -> Result<Vec<String>, Error> {
        let dir = self.sessions();
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io(&dir)(e)),
        };
        let mut ids: Vec<String> = entries
            .flatten()
            // A link is not one of this store's folders.
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| valid_id(n))
            .collect();
        ids.sort();
        Ok(ids)
    }

    /// The session `name` means: `latest`, an id, or the start of one id.
    pub fn resolve(&self, name: &str) -> Result<String, Error> {
        let ids = self.ids()?;
        let none = |why: String| Error::invalid(self.root.display().to_string(), why);
        if name == "latest" {
            return ids
                .last()
                .cloned()
                .ok_or_else(|| none("there is no session yet".into()));
        }
        let matching: Vec<&String> = ids.iter().filter(|i| i.starts_with(name)).collect();
        match matching.as_slice() {
            [one] if !name.is_empty() => Ok((*one).clone()),
            [] => Err(none(format!("no session {name:?}"))),
            _ => Err(none(format!(
                "{name:?} could be any of {} sessions",
                matching.len()
            ))),
        }
    }

    pub fn pinned(&self, id: &str) -> bool {
        self.dir(id).is_ok_and(|d| d.join(PINNED).exists())
    }

    /// A pinned session is never removed by `gc`.
    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<(), Error> {
        let path = self.dir(id)?.join(PINNED);
        let result = if pinned {
            std::fs::write(&path, "")
        } else {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            }
        };
        result.map_err(io(&path))
    }

    /// Asks the process running a session to stop.
    pub fn request_cancel(&self, id: &str) -> Result<(), Error> {
        let path = self.dir(id)?.join(CANCEL);
        std::fs::write(&path, "").map_err(io(&path))
    }

    pub fn cancel_requested(&self, id: &str) -> bool {
        self.dir(id).is_ok_and(|d| d.join(CANCEL).exists())
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
