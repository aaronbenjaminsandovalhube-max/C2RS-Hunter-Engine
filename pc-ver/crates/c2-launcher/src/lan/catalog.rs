//! The builds the endpoint offers: the 3DS packs, Wii U installs and Android
//! packages in the launcher's output folders, and each console install's app
//! for updating it. Only files that are part of a
//! build are offered, so the saves and logs a Wii U install keeps beside them
//! stay private, and a device never names a path: it asks for file number N of
//! a build.

use std::collections::HashMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use c2_formats::cooked::{parse_pack_header, parse_pack_index, PACK_HEADER_LEN};
use c2_formats::net::app::AppForm;
use c2_formats::net::lan::{
    is_safe_name, is_safe_path, Package, PackageId, PackageKind, MAX_AREAS, MAX_FOLDER, MAX_TARGET,
    MAX_TITLE,
};
use c2_formats::net::{PackIdentity, INFO_PATH};
use sha2::{Digest, Sha256};

use super::lock;

/// Limits on what a scan reads.
const MAX_INFO: u64 = 64 << 10;
const MAX_INDEX: usize = 8 << 20;
const MAX_FILE_LIST: u64 = 4 << 20;
const MAX_FILES: usize = 20_000;
const MAX_PACKAGES: usize = 500;

/// The SD cards or folders console builds are written to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Roots {
    /// Each holds `3ds/<install>/<pack>.c2pk` and `.3dsx`, and
    /// `cia/<install>.cia`.
    pub three_ds: Vec<PathBuf>,
    /// Each holds `wiiu/apps/<install>/`.
    pub wiiu: Vec<PathBuf>,
    /// Each holds `<instance>/files/game/`, as the Android build writes it.
    pub android: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct File {
    /// As the device names it, relative to the install folder.
    pub path: String,
    pub source: PathBuf,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct Build {
    pub id: PackageId,
    pub kind: PackageKind,
    pub folder: String,
    pub title: String,
    pub areas: String,
    pub target: String,
    pub identity: Option<PackIdentity>,
    /// A console app's version; empty for a game.
    pub version: String,
    pub files: Vec<File>,
}

impl Build {
    pub fn package(&self) -> Package<'_> {
        Package {
            id: self.id,
            kind: self.kind,
            files: self.files.len() as u32,
            bytes: self.files.iter().map(|f| f.size).sum(),
            identity: self.identity,
            folder: &self.folder,
            title: &self.title,
            areas: &self.areas,
            target: &self.target,
            version: &self.version,
        }
    }
}

/// A file's size and time when it was hashed, and the hash.
type Hashed = (u64, Option<SystemTime>, [u8; 32]);

#[derive(Default)]
pub struct Library {
    roots: Mutex<Roots>,
    found: Mutex<Arc<Vec<Arc<Build>>>>,
    hashes: Mutex<HashMap<PathBuf, Hashed>>,
}

impl Library {
    pub fn set_roots(&self, roots: Roots) {
        let mut now = lock(&self.roots);
        if *now != roots {
            *now = roots;
            drop(now);
            *lock(&self.found) = Default::default();
        }
    }

    /// Looks through the folders again.
    pub fn rescan(&self) -> Arc<Vec<Arc<Build>>> {
        let roots = lock(&self.roots).clone();
        let found = Arc::new(scan(&roots).into_iter().map(Arc::new).collect::<Vec<_>>());
        *lock(&self.found) = found.clone();
        found
    }

    /// The builds as last found.
    pub fn builds(&self) -> Arc<Vec<Arc<Build>>> {
        lock(&self.found).clone()
    }

    /// Build `id`, looking again if it is not among those last found.
    pub fn find(&self, id: PackageId) -> Option<Arc<Build>> {
        let pick = |all: &[Arc<Build>]| all.iter().find(|b| b.id == id).cloned();
        pick(&self.builds()).or_else(|| pick(&self.rescan()))
    }

    /// The file's size and SHA-256 now, hashed again only if its size or
    /// time changed. `go_on` is asked between pieces.
    pub fn digest(&self, file: &Path, go_on: &dyn Fn() -> bool) -> io::Result<(u64, [u8; 32])> {
        let meta = std::fs::symlink_metadata(file)?;
        if !meta.is_file() {
            return Err(io::Error::other("not a file"));
        }
        let (size, time) = (meta.len(), meta.modified().ok());
        if let Some(&(s, t, hash)) = lock(&self.hashes).get(file) {
            if s == size && t == time {
                return Ok((size, hash));
            }
        }
        let mut source = std::fs::File::open(file)?;
        let mut hash = Sha256::new();
        let mut piece = vec![0; 256 << 10];
        let mut read = 0;
        loop {
            if !go_on() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let n = source.read(&mut piece)?;
            if n == 0 {
                break;
            }
            hash.update(&piece[..n]);
            read += n as u64;
        }
        if read != size {
            return Err(io::Error::other("the file changed while it was read"));
        }
        let hash: [u8; 32] = hash.finalize().into();
        lock(&self.hashes).insert(file.to_path_buf(), (size, time, hash));
        Ok((size, hash))
    }
}

/// The entries of `dir` that are real folders or files (never links), by name.
fn entries(dir: &Path) -> Vec<(String, PathBuf, bool)> {
    let Ok(list) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<_> = list
        .flatten()
        .filter_map(|e| {
            let kind = e.file_type().ok()?;
            let name = e.file_name().into_string().ok()?;
            (kind.is_dir() || kind.is_file()).then(|| (name, e.path(), kind.is_dir()))
        })
        .collect();
    out.sort();
    out
}

fn build_id(kind: PackageKind, at: &Path) -> PackageId {
    let mut h = Sha256::new();
    h.update([kind.code()]);
    h.update(at.as_os_str().as_encoded_bytes());
    let mut id = PackageId::default();
    let n = id.len();
    id.copy_from_slice(&h.finalize()[..n]);
    id
}

fn short(text: &str, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].into()
}

/// An `INFO.TXT` line's value.
fn value<'a>(info: &'a str, key: &str) -> Option<&'a str> {
    info.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim())
    })
}

fn scan(roots: &Roots) -> Vec<Build> {
    let mut out: Vec<Build> = Vec::new();
    for root in &roots.three_ds {
        for (folder, dir, is_dir) in entries(&root.join("3ds")) {
            if !is_dir {
                continue;
            }
            for (name, path, is_dir) in entries(&dir) {
                if !is_dir && name.to_ascii_lowercase().ends_with(".c2pk") {
                    out.extend(n3ds_pack(&folder, &name, &path));
                }
            }
            let app = dir.join(format!("{folder}.3dsx"));
            out.extend(console_app(&folder, &app, AppForm::Threedsx));
        }
        for (name, path, is_dir) in entries(&root.join("cia")) {
            if let Some(install) = name.strip_suffix(".cia").filter(|_| !is_dir) {
                out.extend(console_app(install, &path, AppForm::Cia));
            }
        }
    }
    for root in &roots.wiiu {
        for (folder, dir, is_dir) in entries(&root.join("wiiu").join("apps")) {
            if is_dir {
                out.extend(wiiu_install(&folder, &dir));
                for form in [AppForm::Wuhb, AppForm::Rpx] {
                    let app = dir.join(format!("{folder}.{}", form.extension()));
                    out.extend(console_app(&folder, &app, form));
                }
            }
        }
    }
    for root in &roots.android {
        for (folder, dir, is_dir) in entries(root) {
            if is_dir {
                out.extend(android_package(&folder, &dir));
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|b| seen.insert(b.id));
    out.truncate(MAX_PACKAGES);
    out
}

fn fits(folder: &str) -> bool {
    folder.len() <= MAX_FOLDER && is_safe_name(folder)
}

/// The app of install `folder` as its last build left it, if that build
/// recorded which version it is.
fn console_app(folder: &str, path: &Path, form: AppForm) -> Option<Build> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !fits(folder) || !meta.is_file() {
        return None;
    }
    let version = crate::console_app::recorded(path)?;
    Some(Build {
        id: build_id(PackageKind::ConsoleApp, path),
        kind: PackageKind::ConsoleApp,
        folder: folder.into(),
        title: short(&format!("{folder} app"), MAX_TITLE),
        areas: String::new(),
        target: form.extension().into(),
        identity: None,
        version,
        files: vec![File {
            path: format!("{folder}.{}", form.extension()),
            source: path.into(),
            size: meta.len(),
        }],
    })
}

/// A `.c2pk`, if it reads as a pack.
fn n3ds_pack(folder: &str, name: &str, path: &Path) -> Option<Build> {
    if !fits(folder) || !is_safe_path(name) {
        return None;
    }
    let size = std::fs::metadata(path).ok()?.len();
    let info = pack_info(path, size)?;
    let stem = &name[..name.len() - ".c2pk".len()];
    Some(Build {
        id: build_id(PackageKind::N3dsPack, path),
        kind: PackageKind::N3dsPack,
        folder: folder.into(),
        title: short(&format!("{folder}: {stem}"), MAX_TITLE),
        areas: short(value(&info, "areas").unwrap_or(""), MAX_AREAS),
        target: short(value(&info, "target").unwrap_or(""), MAX_TARGET),
        identity: PackIdentity::parse(&info),
        version: String::new(),
        files: vec![File {
            path: name.into(),
            source: path.into(),
            size,
        }],
    })
}

/// A pack's `C2RS/INFO.TXT`, reading only the index and that entry. `None`
/// if it is not a whole pack.
fn pack_info(path: &Path, size: u64) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0; PACK_HEADER_LEN];
    f.read_exact(&mut head).ok()?;
    let (count, index_len) = parse_pack_header(&head).ok()?;
    if index_len > MAX_INDEX || count > index_len / 10 {
        return None;
    }
    let mut index = vec![0; index_len];
    f.read_exact(&mut index).ok()?;
    let entries = parse_pack_index(&index, count).ok()?;
    // A pack still being written is shorter than its index says.
    if entries
        .iter()
        .any(|e| u64::from(e.offset) + u64::from(e.size) > size)
    {
        return None;
    }
    let info = entries.iter().find(|e| e.name == INFO_PATH)?;
    if u64::from(info.size) > MAX_INFO {
        return None;
    }
    let mut text = vec![0; info.size as usize];
    f.seek(SeekFrom::Start(info.offset.into())).ok()?;
    f.read_exact(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

fn read_text(path: &Path, max: u64) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    (meta.is_file() && meta.len() <= max)
        .then(|| std::fs::read_to_string(path).ok())
        .flatten()
}

/// A Wii U install: the files `FILES.TXT` lists, the list, the app beside
/// them and `INFO.TXT` last, so a device that stops part way has no install
/// that looks complete. `None` if a listed file is missing or is not inside
/// the folder.
fn wiiu_install(folder: &str, dir: &Path) -> Option<Build> {
    if !fits(folder) {
        return None;
    }
    let info = read_text(&dir.join("INFO.TXT"), MAX_INFO)?;
    value(&info, "wiiu")?;
    let list = read_text(&dir.join("FILES.TXT"), MAX_FILE_LIST)?;
    let inside = std::fs::canonicalize(dir).ok()?;
    let file = |path: &str| -> Option<File> {
        if !is_safe_path(path) {
            return None;
        }
        let source = dir.join(path);
        let meta = std::fs::symlink_metadata(&source).ok()?;
        // A linked folder on the way must not lead out of the install.
        let real = std::fs::canonicalize(&source).ok()?;
        (meta.is_file() && real.starts_with(&inside)).then(|| File {
            path: path.into(),
            source,
            size: meta.len(),
        })
    };
    let mut files = Vec::new();
    for line in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let game_file = line
            .split_once('/')
            .is_some_and(|(top, _)| top.eq_ignore_ascii_case("HUNTDAT"));
        if !game_file || files.len() >= MAX_FILES {
            return None;
        }
        files.push(file(line)?);
    }
    files.push(file("FILES.TXT")?);
    files.extend(
        ["wuhb", "rpx"]
            .iter()
            .filter_map(|ext| file(&format!("{folder}.{ext}"))),
    );
    files.push(file("INFO.TXT")?);
    Some(Build {
        id: build_id(PackageKind::WiiUInstall, dir),
        kind: PackageKind::WiiUInstall,
        folder: folder.into(),
        title: short(value(&info, "name").unwrap_or(folder), MAX_TITLE),
        areas: short(value(&info, "areas").unwrap_or(""), MAX_AREAS),
        target: String::new(),
        identity: PackIdentity::parse(&info),
        version: String::new(),
        files,
    })
}

/// An Android package the launcher built: what goes in the app's files folder
/// (`game/`, `balance.toml`, `offer-survival`; not the APK), with the game's
/// `INFO.TXT` last. `None` for any other folder, or if a file of the game
/// could not be given its name on a device.
fn android_package(folder: &str, dir: &Path) -> Option<Build> {
    read_text(&dir.join(crate::android::MARKER), MAX_INFO)?;
    let top = dir.join("files");
    let real_folder = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
    if !real_folder(&top) || !real_folder(&top.join("game")) {
        return None;
    }
    const INFO: &str = "game/C2RS/INFO.TXT";
    let info = read_text(&top.join(INFO), MAX_INFO)?;
    let mut files = Vec::new();
    let mut folders = vec![("game".to_string(), top.join("game"))];
    while let Some((at, from)) = folders.pop() {
        for (name, source, is_dir) in entries(&from) {
            let path = format!("{at}/{name}");
            if is_dir {
                folders.push((path, source));
            } else if path != INFO {
                if !is_safe_path(&path) || files.len() >= MAX_FILES {
                    return None;
                }
                let size = std::fs::symlink_metadata(&source).ok()?.len();
                files.push(File { path, source, size });
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut areas: Vec<String> = files
        .iter()
        .filter_map(|f| {
            let upper = f.path.to_ascii_uppercase();
            let name = upper.strip_prefix("GAME/HUNTDAT/AREAS/")?;
            let stem = name.strip_suffix(".MAP")?;
            (!stem.contains('/')).then(|| stem.to_string())
        })
        .collect();
    areas.sort();
    for name in ["balance.toml", "offer-survival", INFO] {
        let source = top.join(name);
        match std::fs::symlink_metadata(&source) {
            Ok(m) if m.is_file() => files.push(File {
                path: name.into(),
                source,
                size: m.len(),
            }),
            _ if name == INFO => return None,
            _ => {}
        }
    }
    let title = short(folder, MAX_TITLE);
    // A phone has one game folder, so the PC's folder name is only a label.
    let folder = if fits(folder) { folder } else { "game" };
    Some(Build {
        id: build_id(PackageKind::AndroidGame, dir),
        kind: PackageKind::AndroidGame,
        folder: folder.into(),
        title,
        areas: short(&areas.join(","), MAX_AREAS),
        target: String::new(),
        identity: PackIdentity::parse(&info),
        version: String::new(),
        files,
    })
}
