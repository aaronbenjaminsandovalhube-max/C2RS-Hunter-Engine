#![cfg_attr(not(feature = "std"), no_std)]

//! Layered virtual filesystem.
//!
//! Layers stack `base game → mod 1 → … → user overrides`; a later layer's
//! file hides an earlier one with the same path. Lookups are
//! case-insensitive (the original game ran on Windows) and every resolved
//! file reports which layer it came from (provenance, for merge reports).
//!
//! Paths are relative, `/`-separated (`HUNTDAT/AREAS/AREA1.MAP`); `\` is
//! accepted and normalised.

extern crate alloc;

mod range_pack;
pub use range_pack::{PackSource, RangePackBackend};
#[cfg(all(test, not(feature = "std")))]
extern crate std;

#[cfg(feature = "std")]
mod cooked;
#[cfg(feature = "std")]
pub use cooked::PackBackend;

#[cfg(feature = "zip")]
mod zip;
#[cfg(feature = "zip")]
pub use zip::ZipBackend;

use alloc::{boxed::Box, collections::BTreeMap, string::String, vec, vec::Vec};
#[cfg(feature = "std")]
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum VfsError {
    #[error("{path}: entry exceeds the {limit}-byte limit")]
    EntryTooLarge { path: String, limit: u64 },
    #[error("{path}: not found")]
    NotFound { path: String },
    #[cfg(feature = "std")]
    #[error("{path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{path}: invalid pack: {reason}")]
    InvalidPack { path: String, reason: String },
    #[error("{path}: platform I/O error {code}")]
    PlatformIo { path: String, code: i32 },
}

/// Whether a VFS path can safely be joined to an output directory on either
/// Windows or Unix. Validate the original spelling before key normalization.
pub fn is_safe_relative_path(path: &str) -> bool {
    let path = path.replace('\\', "/");
    !path.is_empty()
        && !path.starts_with('/')
        && path.split('/').all(|part| {
            if part.is_empty() || part == "." {
                return true;
            }
            if part == ".."
                || part.ends_with([' ', '.'])
                || part
                    .chars()
                    .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
            {
                return false;
            }
            !matches!(
                part.split('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_uppercase()
                    .as_str(),
                "CON"
                    | "PRN"
                    | "AUX"
                    | "NUL"
                    | "COM1"
                    | "COM2"
                    | "COM3"
                    | "COM4"
                    | "COM5"
                    | "COM6"
                    | "COM7"
                    | "COM8"
                    | "COM9"
                    | "LPT1"
                    | "LPT2"
                    | "LPT3"
                    | "LPT4"
                    | "LPT5"
                    | "LPT6"
                    | "LPT7"
                    | "LPT8"
                    | "LPT9"
            )
        })
}

/// Normalised lookup key: `/` separators, lower case, no leading `./` or `/`.
pub fn key(path: &str) -> String {
    // Empty and `.` parts dropped: Windows (the games' home) reads
    // `ANIMALS//X.car` as `ANIMALS/X.car`, and some games write it so.
    path.replace('\\', "/")
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect::<Vec<_>>()
        .join("/")
        .to_ascii_lowercase()
}

/// Where a layer's files come from.
pub trait Backend: Send + Sync {
    /// Every file, as the backend spells it (`/`-separated, relative).
    fn files(&self) -> Vec<String>;
    fn read(&self, path: &str) -> Result<Vec<u8>, VfsError>;
    /// The file on disk, if the backend has one (lets callers link instead of copy).
    #[cfg(feature = "std")]
    fn disk_path(&self, _path: &str) -> Option<PathBuf> {
        None
    }
}

/// `p` with `/` separators.
#[cfg(feature = "std")]
fn slash(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// A directory on disk, indexed once.
#[cfg(feature = "std")]
pub struct DirBackend {
    root: PathBuf,
    files: Vec<String>,
    skipped: Vec<String>,
}

#[cfg(feature = "std")]
impl DirBackend {
    /// Indexes `root` recursively. Unreadable entries are skipped.
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, VfsError> {
        Self::index(root.into(), false)
    }

    /// [`DirBackend::new`] for an unpacked mod: a link whose target is
    /// outside `root` (or missing) is not indexed, and a link to a folder is
    /// not followed; each is listed in [`DirBackend::skipped`]. Links to files
    /// inside `root` work as plain files.
    pub fn new_confined(root: impl Into<PathBuf>) -> Result<Self, VfsError> {
        Self::index(root.into(), true)
    }

    /// Paths (relative, `/`-separated) left out by [`DirBackend::new_confined`].
    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }

    fn index(root: PathBuf, confined: bool) -> Result<Self, VfsError> {
        let inside = confined.then(|| root.canonicalize().unwrap_or_else(|_| root.clone()));
        let mut skipped = Vec::new();
        let mut files = Vec::new();
        let mut stack = vec![PathBuf::new()];
        while let Some(rel) = stack.pop() {
            let dir = root.join(&rel);
            let rd = std::fs::read_dir(&dir).map_err(|source| VfsError::Io {
                path: dir.display().to_string(),
                source,
            })?;
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let r = rel.join(&name);
                if let Some(inside) = &inside {
                    if e.file_type().is_ok_and(|t| t.is_symlink()) {
                        let ok = e
                            .path()
                            .canonicalize()
                            .ok()
                            .filter(|t| t.starts_with(inside));
                        if ok.as_ref().is_none_or(|t| t.is_dir()) {
                            if ok.is_none() {
                                skipped.push(slash(&r));
                            }
                            continue;
                        }
                    }
                }
                match e.file_type() {
                    Ok(t) if t.is_dir() => stack.push(r),
                    Ok(_) => files.push(slash(&r)),
                    Err(_) => {}
                }
            }
        }
        files.sort();
        Ok(Self {
            root,
            files,
            skipped,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(feature = "std")]
impl Backend for DirBackend {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        if !is_safe_relative_path(path) {
            return Err(VfsError::InvalidPack {
                path: path.into(),
                reason: "unsafe directory path".into(),
            });
        }
        let p = self.root.join(path);
        std::fs::read(&p).map_err(|source| VfsError::Io {
            path: p.display().to_string(),
            source,
        })
    }

    fn disk_path(&self, path: &str) -> Option<PathBuf> {
        is_safe_relative_path(path).then(|| self.root.join(path))
    }
}

/// Files held in memory (generated files such as a merged `_RES.TXT`, tests).
#[derive(Default)]
pub struct MemBackend {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: &str, data: Vec<u8>) {
        self.files.insert(path.replace('\\', "/"), data);
    }
}

impl Backend for MemBackend {
    fn files(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| VfsError::NotFound { path: path.into() })
    }
}

pub struct Layer {
    pub name: String,
    pub backend: Box<dyn Backend>,
}

/// A file as resolved through the layers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// Index of the winning layer.
    pub layer: usize,
    /// The path as the winning layer spells it.
    pub path: String,
    /// Every layer that has this file, bottom to top (the last one wins).
    pub providers: Vec<usize>,
}

#[derive(Default)]
pub struct Vfs {
    layers: Vec<Layer>,
    index: BTreeMap<String, Resolved>,
}

impl Vfs {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a layer on top.
    pub fn push(&mut self, name: impl Into<String>, backend: Box<dyn Backend>) {
        let li = self.layers.len();
        for f in backend.files() {
            let k = key(&f);
            match self.index.get_mut(&k) {
                Some(r) => {
                    r.layer = li;
                    r.path = f;
                    if r.providers.last() != Some(&li) {
                        r.providers.push(li);
                    }
                }
                None => {
                    self.index.insert(
                        k,
                        Resolved {
                            layer: li,
                            path: f,
                            providers: vec![li],
                        },
                    );
                }
            }
        }
        self.layers.push(Layer {
            name: name.into(),
            backend,
        });
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn resolve(&self, path: &str) -> Option<&Resolved> {
        self.index.get(&key(path))
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        let r = self
            .resolve(path)
            .ok_or_else(|| VfsError::NotFound { path: path.into() })?;
        self.layers[r.layer].backend.read(&r.path)
    }

    /// The winning file on disk, if its layer is a directory.
    #[cfg(feature = "std")]
    pub fn disk_path(&self, path: &str) -> Option<PathBuf> {
        let r = self.resolve(path)?;
        self.layers[r.layer].backend.disk_path(&r.path)
    }

    /// Every visible file (by normalised key), with provenance.
    pub fn files(&self) -> impl Iterator<Item = (&str, &Resolved)> {
        self.index.iter().map(|(k, r)| (k.as_str(), r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_ignore_doubled_and_dot_parts() {
        assert_eq!(key("ANIMALS//A/./x.CAR"), "animals/a/x.car");
        assert_eq!(key("./HUNTDAT\\Menu\\m.tga"), "huntdat/menu/m.tga");
    }

    fn mem(files: &[(&str, &str)]) -> Box<dyn Backend> {
        let mut m = MemBackend::new();
        for (p, d) in files {
            m.insert(p, d.as_bytes().to_vec());
        }
        Box::new(m)
    }

    #[test]
    fn later_layers_win_case_insensitively() {
        let mut v = Vfs::new();
        v.push(
            "base",
            mem(&[("HUNTDAT/_RES.TXT", "base"), ("HUNTDAT/A.CAR", "a")]),
        );
        v.push(
            "mod",
            mem(&[("huntdat/_res.txt", "mod"), ("HUNTDAT/B.CAR", "b")]),
        );
        assert_eq!(v.read("HuntDat\\_Res.Txt").ok(), Some(b"mod".to_vec()));
        let r = v.resolve("HUNTDAT/_RES.TXT").cloned();
        assert_eq!(
            r,
            Some(Resolved {
                layer: 1,
                path: "huntdat/_res.txt".into(),
                providers: vec![0, 1],
            })
        );
        assert_eq!(v.read("huntdat/a.car").ok(), Some(b"a".to_vec()));
        assert_eq!(v.files().count(), 3);
        assert!(v.read("nope").is_err());
    }

    #[cfg(feature = "std")]
    #[test]
    fn dir_backend_indexes_recursively() {
        let dir = std::env::temp_dir().join(format!("c2-vfs-test-{}", std::process::id()));
        let sub = dir.join("HUNTDAT").join("AREAS");
        std::fs::create_dir_all(&sub).ok();
        std::fs::write(sub.join("AREA1.MAP"), b"m").ok();
        let b = DirBackend::new(&dir);
        let files = b.as_ref().map(|b| b.files()).unwrap_or_default();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(files, vec!["HUNTDAT/AREAS/AREA1.MAP".to_string()]);
    }
}
