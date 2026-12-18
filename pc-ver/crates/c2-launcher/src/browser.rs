//! The file browser's model behind the phone's chooser (`chooser.rs`): what
//! is listed, where "up" goes, and what is picked. No window code, so it is
//! tested on the host. The browser never leaves its roots (the app's files
//! folder and the folders under it, and the phone's Download folder), so a
//! phone without all-files access is not offered paths it cannot read.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// What the browser is asked to pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    File,
    Folder,
    Folders,
}

/// A folder the browser starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub label: String,
    pub path: PathBuf,
    /// A folder the player fills over USB (shown a hint while it is empty).
    pub fixed: bool,
    /// Listed only: nothing is written there.
    pub read_only: bool,
    /// Why the folder can't be listed, when it can't.
    pub unreadable: Option<String>,
}

/// One row of a listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// The roots: the app's files folder, the folders the player fills under
/// it that exist, and `download` (read-only; kept in the list with a reason
/// when it can't be read).
pub fn roots(files: &Path, download: &Path) -> Vec<Root> {
    let fixed = |label: &str, rel: &str| Root {
        label: label.into(),
        path: files.join(rel),
        fixed: true,
        read_only: false,
        unreadable: None,
    };
    let mut v = vec![Root {
        label: "App files".into(),
        path: files.to_path_buf(),
        fixed: false,
        read_only: false,
        unreadable: None,
    }];
    for (label, rel) in [
        ("Import", "c2rs/import"),
        ("Game", "game"),
        ("Add-ons", "addons"),
        ("Scripts", "scripts"),
    ] {
        let r = fixed(label, rel);
        if r.path.is_dir() {
            v.push(r);
        }
    }
    let unreadable = std::fs::read_dir(download).err().map(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "There is no Download folder here.".to_string()
        } else {
            "Android doesn't let this app list Download without all-files access.".to_string()
        }
    });
    v.push(Root {
        label: "Download".into(),
        path: download.to_path_buf(),
        fixed: false,
        read_only: true,
        unreadable,
    });
    v
}

/// The folder's rows, folders first, then files, each by name (case
/// ignored). `exts` keeps only files with one of those extensions (none
/// listed: all files); hidden names (a leading dot) are left out unless
/// `hidden`. Folders are always listed.
pub fn list_dir(
    dir: &Path,
    exts: &[String],
    hidden: bool,
    folders_only: bool,
) -> std::io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let Ok(e) = e else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        if !hidden && name.starts_with('.') {
            continue;
        }
        let path = e.path();
        // A link to a folder is a folder.
        let is_dir = path.is_dir();
        if !is_dir {
            if folders_only {
                continue;
            }
            let ext = path
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !exts.is_empty() && !exts.iter().any(|x| x.eq_ignore_ascii_case(&ext)) {
                continue;
            }
        }
        out.push(Entry { name, path, is_dir });
    }
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

/// The browser: the folder shown (none: the root list), its rows, and what
/// is ticked.
pub struct Browser {
    pub roots: Vec<Root>,
    pub want: Want,
    pub exts: Vec<String>,
    pub hidden: bool,
    cwd: Option<PathBuf>,
    pub entries: Vec<Entry>,
    /// Why `cwd` can't be listed.
    pub error: Option<String>,
    pub selected: BTreeSet<PathBuf>,
}

impl Browser {
    /// Opens in `start` when it is inside a root, else at the root list.
    pub fn new(roots: Vec<Root>, want: Want, exts: &[&str], start: Option<&Path>) -> Self {
        let mut b = Self {
            roots,
            want,
            exts: exts.iter().map(|e| e.to_lowercase()).collect(),
            hidden: false,
            cwd: None,
            entries: Vec::new(),
            error: None,
            selected: BTreeSet::new(),
        };
        if let Some(s) = start.filter(|s| b.root_of(s).is_some() && s.is_dir()) {
            b.open(s);
        }
        b
    }

    pub fn cwd(&self) -> Option<&Path> {
        self.cwd.as_deref()
    }

    /// The deepest root holding `path`.
    pub fn root_of(&self, path: &Path) -> Option<&Root> {
        self.roots
            .iter()
            .filter(|r| path.starts_with(&r.path))
            .max_by_key(|r| r.path.components().count())
    }

    /// Shows `dir`; ignored when it is outside every root.
    pub fn open(&mut self, dir: &Path) {
        if self.root_of(dir).is_none() {
            return;
        }
        self.cwd = Some(dir.to_path_buf());
        self.refresh();
    }

    /// One folder up; from a root, the root list.
    pub fn up(&mut self) {
        let Some(cwd) = self.cwd.clone() else { return };
        let at_root = self.roots.iter().any(|r| r.path == cwd);
        match cwd.parent() {
            Some(p) if !at_root && self.root_of(p).is_some() => self.open(p),
            _ => {
                self.cwd = None;
                self.entries.clear();
                self.error = None;
            }
        }
    }

    /// The listing read again (files copied over USB meanwhile).
    pub fn refresh(&mut self) {
        let Some(cwd) = &self.cwd else {
            return;
        };
        let reason = self
            .root_of(cwd)
            .and_then(|r| r.unreadable.clone().filter(|_| r.path == *cwd));
        match list_dir(cwd, &self.exts, self.hidden, self.want != Want::File) {
            Ok(v) => {
                self.entries = v;
                self.error = None;
            }
            Err(e) => {
                self.entries.clear();
                self.error = Some(reason.unwrap_or_else(|| format!("Can't read this folder: {e}")));
            }
        }
        let keep: BTreeSet<PathBuf> = self
            .selected
            .iter()
            .filter(|p| p.exists())
            .cloned()
            .collect();
        self.selected = keep;
    }

    /// The hint for a fixed, empty folder.
    pub fn empty_hint(&self) -> Option<&'static str> {
        let cwd = self.cwd.as_ref()?;
        let fixed = self.roots.iter().any(|r| r.fixed && r.path == *cwd);
        (fixed && self.error.is_none() && self.entries.is_empty())
            .then_some("Copy files here over USB, then tap Refresh.")
    }

    /// Ticks or unticks `path` (multi-select); in the single modes a tick
    /// replaces the one before.
    pub fn toggle(&mut self, path: &Path) {
        if !self.selected.remove(path) {
            if self.want != Want::Folders {
                self.selected.clear();
            }
            self.selected.insert(path.to_path_buf());
        }
    }

    /// What "Use this folder" picks: the ticked folders, else the shown
    /// one (not the root list, and not an unreadable one).
    pub fn use_folder(&self) -> Vec<PathBuf> {
        if !self.selected.is_empty() {
            return self.selected.iter().cloned().collect();
        }
        match (&self.cwd, &self.error) {
            (Some(c), None) if self.want != Want::File => vec![c.clone()],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("c2-browser-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("files/c2rs/import")).unwrap();
        std::fs::create_dir_all(d.join("files/game/sub")).unwrap();
        std::fs::create_dir_all(d.join("dl")).unwrap();
        d
    }

    fn names(b: &Browser) -> Vec<&str> {
        b.entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn roots_list_what_exists_and_flag_unreadable_download() {
        let t = tree("roots");
        let r = roots(&t.join("files"), &t.join("dl"));
        let labels: Vec<_> = r.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["App files", "Import", "Game", "Download"]);
        assert!(r[3].read_only && r[3].unreadable.is_none());
        let r = roots(&t.join("files"), &t.join("nope"));
        assert!(r.last().unwrap().unreadable.is_some());
    }

    #[test]
    fn sorts_folders_first_then_by_name_and_filters() {
        let t = tree("sort");
        let d = t.join("dl");
        for f in ["b.toml", "A.TOML", "c.apk", ".hid.toml", "z.txt"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        std::fs::create_dir(d.join("zdir")).unwrap();
        std::fs::create_dir(d.join("Adir")).unwrap();
        let rs = roots(&t.join("files"), &d);
        let mut b = Browser::new(rs, Want::File, &["toml"], None);
        b.open(&d);
        assert_eq!(names(&b), ["Adir", "zdir", "A.TOML", "b.toml"]);
        b.hidden = true;
        b.refresh();
        assert_eq!(names(&b), ["Adir", "zdir", ".hid.toml", "A.TOML", "b.toml"]);
        b.exts.clear();
        b.refresh();
        assert_eq!(b.entries.len(), 7);
    }

    #[test]
    fn up_stops_at_the_roots() {
        let t = tree("up");
        let rs = roots(&t.join("files"), &t.join("dl"));
        let mut b = Browser::new(rs, Want::Folder, &[], Some(&t.join("files/game/sub")));
        assert_eq!(b.cwd(), Some(t.join("files/game/sub").as_path()));
        b.up();
        assert_eq!(b.cwd(), Some(t.join("files/game").as_path()));
        // A root itself goes to the root list, never to its parent.
        b.up();
        assert_eq!(b.cwd(), None);
        b.up();
        assert_eq!(b.cwd(), None);
        // Outside every root: refused.
        b.open(&t);
        assert_eq!(b.cwd(), None);
        // The files root is a root: "up" from it is the list, not the sdcard.
        b.open(&t.join("files"));
        b.up();
        assert_eq!(b.cwd(), None);
    }

    #[test]
    fn unreadable_folder_explains_and_picks_nothing() {
        let t = tree("unread");
        let rs = roots(&t.join("files"), &t.join("nope"));
        let mut b = Browser::new(rs, Want::Folder, &[], None);
        b.open(&t.join("nope"));
        assert!(b.error.as_deref().unwrap().contains("Download"));
        assert!(b.entries.is_empty() && b.use_folder().is_empty());
    }

    #[test]
    fn selection_and_use_folder() {
        let t = tree("pick");
        let g = t.join("files/game");
        std::fs::create_dir(g.join("two")).unwrap();
        let rs = roots(&t.join("files"), &t.join("dl"));
        let mut b = Browser::new(rs.clone(), Want::Folders, &[], None);
        b.open(&g);
        assert_eq!(b.use_folder(), std::slice::from_ref(&g));
        b.toggle(&g.join("sub"));
        b.toggle(&g.join("two"));
        assert_eq!(b.use_folder(), [g.join("sub"), g.join("two")]);
        b.toggle(&g.join("sub"));
        assert_eq!(b.use_folder(), [g.join("two")]);
        let mut one = Browser::new(rs, Want::Folder, &[], None);
        one.open(&g);
        one.toggle(&g.join("sub"));
        one.toggle(&g.join("two"));
        assert_eq!(one.use_folder(), [g.join("two")]);
        // File mode never offers "Use this folder".
        let mut f = Browser::new(
            roots(&t.join("files"), &t.join("dl")),
            Want::File,
            &[],
            None,
        );
        f.open(&g);
        assert!(f.use_folder().is_empty());
    }

    #[test]
    fn empty_fixed_root_shows_the_usb_hint() {
        let t = tree("hint");
        let rs = roots(&t.join("files"), &t.join("dl"));
        let mut b = Browser::new(rs, Want::File, &["toml"], None);
        b.open(&t.join("files/c2rs/import"));
        assert_eq!(
            b.empty_hint(),
            Some("Copy files here over USB, then tap Refresh.")
        );
        std::fs::write(t.join("files/c2rs/import/a.toml"), "x").unwrap();
        b.refresh();
        assert_eq!(b.empty_hint(), None);
        b.open(&t.join("dl"));
        assert_eq!(b.empty_hint(), None);
    }
}
