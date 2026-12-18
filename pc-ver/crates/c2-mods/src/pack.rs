//! Combining vanilla and mods into one game ("pack"): layering, the merged
//! `_RES.TXT`, the merge report, and writing the result out as a folder the
//! engine can run from.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use c2_formats::res_txt::{Block, ResTxt};
use c2_vfs::{key, Backend, DirBackend, MemBackend, Vfs, VfsError, ZipBackend};

use crate::detect::{detect, is_data, read_res, RES_TXT};
use crate::manifest::{slug, Manifest};
use crate::res_merge::{block_id, merge, Change, Merged};
use crate::resolve::order;
use crate::{io, ModError};

/// Marks a folder written by [`materialize`] (and so safe to replace).
pub const PACK_MARKER: &str = ".c2rs-pack";
pub const REPORT_FILE: &str = "MERGE_REPORT.md";

/// The folder holding `HUNTDAT` (`dir` itself, or a single subfolder).
pub fn find_root(dir: &Path) -> Option<PathBuf> {
    let has = |d: &Path| {
        std::fs::read_dir(d).ok().is_some_and(|rd| {
            rd.flatten().any(|e| {
                e.file_name().eq_ignore_ascii_case("huntdat")
                    && e.file_type().is_ok_and(|t| t.is_dir())
            })
        })
    };
    if has(dir) {
        return Some(dir.to_path_buf());
    }
    let subs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && has(p))
        .collect();
    match subs.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// `rel` (either slash, any case) under `base`, if it exists.
pub fn find_path(base: &Path, rel: &str) -> Option<PathBuf> {
    rel.split(['/', '\\'])
        .filter(|c| !c.is_empty() && *c != ".")
        .try_fold(base.to_path_buf(), |d, c| {
            std::fs::read_dir(&d)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .find(|p| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(c))
                })
        })
}

fn is_zip(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// The add-ons a folder given as one stands for: a collection (no files
/// of its own but notes such as a list of links, and three or more add-on folders in it, or two not named
/// like versions of one add-on: "MEE", "Legacy"...) is its add-ons, each
/// on its own; anything else is itself. Read as one, a collection's add-ons
/// would trample each other's menu files.
pub fn expand_addons(dir: &Path) -> Vec<PathBuf> {
    let itself = || vec![dir.to_path_buf()];
    if !dir.is_dir() || find_root(dir).as_deref() == Some(dir) {
        return itself();
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return itself();
    };
    let entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    let hidden = |p: &PathBuf| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
    };
    if entries
        .iter()
        .any(|p| p.is_file() && !hidden(p) && !crate::loose::is_note(p))
    {
        return itself();
    }
    let mut subs: Vec<PathBuf> = entries
        .into_iter()
        .filter(|p| p.is_dir() && !hidden(p))
        .filter(|p| mod_root(p).is_some() || crate::loose::is_loose(p))
        .collect();
    subs.sort();
    // One add-on's copies for different games (`C+`, `C2`, `ME_Res`): the
    // loose reader picks the base's, so they are not separate add-ons.
    let names: Vec<String> = subs
        .iter()
        .filter_map(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .collect();
    if crate::loose::per_game_copies(&names) {
        return itself();
    }
    let versions = subs.iter().any(|p| {
        let n = p
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        [
            "mee",
            "modder",
            "legacy",
            "classic",
            "vanilla",
            "speed patch",
            "version",
        ]
        .iter()
        .any(|w| n.contains(w))
    });
    if subs.len() >= 3 || (subs.len() == 2 && !versions) {
        subs
    } else {
        itself()
    }
}

/// A whole game's folder (a standalone, an overlay release) inside `dir`:
/// the shallowest folder, up to five down, holding a `HUNTDAT` with a
/// `_RES.TXT` (downloads often wrap the game in a few folders).
pub fn find_game_root(dir: &Path) -> Option<PathBuf> {
    // A UI-only overlay (`c2-pc mobile-ui`) has no rules file: its marker
    // makes it a game folder to pin and check.
    let is_game = |d: &Path| {
        find_path(d, "HUNTDAT/_RES.TXT").is_some_and(|p| p.is_file())
            || crate::mobile_base::is_ui_overlay(d)
    };
    let mut level = vec![dir.to_path_buf()];
    for _ in 0..6 {
        let mut found: Vec<PathBuf> = level.iter().filter(|d| is_game(d)).cloned().collect();
        found.sort();
        if let Some(d) = found.into_iter().next() {
            return Some(d);
        }
        let mut next = Vec::new();
        for d in &level {
            if let Ok(rd) = std::fs::read_dir(d) {
                let mut subs: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_dir()
                            && !p
                                .file_name()
                                .is_some_and(|n| n.eq_ignore_ascii_case("huntdat"))
                    })
                    .collect();
                subs.sort();
                next.extend(subs);
            }
        }
        level = next;
    }
    None
}

/// Where a mod's game data is: a `.zip` (its `HUNTDAT` found inside when
/// opened), else the folder holding `HUNTDAT` (see [`find_root`]).
pub fn mod_root(path: &Path) -> Option<PathBuf> {
    if is_zip(path) {
        return Some(path.to_path_buf());
    }
    find_root(path)
}

/// The files of a [`mod_root`].
pub fn open_root(root: &Path) -> Result<Box<dyn Backend>, ModError> {
    open_root_noted(root).map(|(b, _)| b)
}

/// [`open_root`], with a note for each link in the folder that leads outside
/// it (a mod must not pull in files from elsewhere on the machine).
pub(crate) fn open_root_noted(root: &Path) -> Result<(Box<dyn Backend>, Vec<String>), ModError> {
    if is_zip(root) {
        return match ZipBackend::find(root, "huntdat")? {
            Some(z) => Ok((Box::new(z), Vec::new())),
            None => Err(ModError::NoHuntdat(root.to_path_buf())),
        };
    }
    let dir = DirBackend::new_confined(root)?;
    let notes = dir
        .skipped()
        .iter()
        .map(|f| format!("skipped `{f}`: a link to something outside the mod folder"))
        .collect();
    Ok((Box::new(dir), notes))
}

/// Only some files of a layer.
struct Subset {
    dir: Box<dyn Backend>,
    keep: Vec<String>,
    /// `(path in the game, its own path)`: files served under another name
    /// ([`ModSource::moved`]).
    moved: Vec<(String, String)>,
}

impl Subset {
    fn own<'a>(&'a self, path: &'a str) -> &'a str {
        let k = key(path);
        self.moved
            .iter()
            .find(|(to, _)| key(to) == k)
            .map_or(path, |(_, from)| from.as_str())
    }
}

impl Backend for Subset {
    fn files(&self) -> Vec<String> {
        self.keep.clone()
    }
    fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        self.dir.read(self.own(path))
    }
    fn disk_path(&self, path: &str) -> Option<PathBuf> {
        self.dir.disk_path(self.own(path))
    }
}

/// A mod ready to layer.
#[derive(Default)]
pub struct ModSource {
    /// Recipe source and stable collection child identity (not load order).
    pub variant_origin: Option<(String, Option<String>)>,
    pub manifest: Manifest,
    pub root: PathBuf,
    /// Data files it adds or replaces (its spelling, relative to `root`).
    pub files: Vec<String>,
    pub res_changes: Vec<Change>,
    /// Files identical to vanilla that were skipped.
    pub identical: usize,
    /// The manifest was inferred (no `mod.toml`).
    pub inferred: bool,
    /// A loose add-on (`crate::loose`): its files' game paths -> disk
    /// (`files` holds the game paths then).
    pub map: Vec<(String, PathBuf)>,
    /// A loose add-on's hunter model, merged at build time.
    pub hunter: Option<PathBuf>,
    /// How a loose add-on was read, for the report.
    pub notes: Vec<String>,
    /// Loose add-on entries that get a menu slot of their own.
    pub slots: Vec<crate::loose::SlotAdd>,
    /// A loose add-on's text files its entries came from.
    pub texts: Vec<PathBuf>,
    /// Characters renamed to stay distinct when added: `(new id, source
    /// name)`, so the source's own name stays recoverable.
    pub renamed: Vec<(String, String)>,
    /// Its weapon additions with their index in its own `_RES.TXT` (C2,
    /// `crate::weapon_merge::bound`); empty when that is not known.
    pub weapon_own: Vec<(Block, usize)>,
    /// Files it provides under another path than its own (C2: menu files
    /// renumbered to where its weapon went): `(path in the game, its own
    /// path)`. `files` holds the game path.
    pub moved: Vec<(String, String)>,
}

impl ModSource {
    /// Read as a loose add-on (not from a `HUNTDAT` layout).
    pub fn is_loose(&self) -> bool {
        !self.map.is_empty() || self.hunter.is_some() || !self.texts.is_empty()
    }

    /// The files on disk a loose add-on was built from.
    pub fn loose_inputs(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = self.map.iter().map(|(_, p)| p.clone()).collect();
        v.extend(self.hunter.iter().cloned());
        v.extend(self.texts.iter().cloned());
        v.sort();
        v.dedup();
        v
    }
}

/// Reads a loose add-on (`crate::loose`) as a mod, from the files `keep`
/// allows.
pub(crate) fn load_loose(
    vanilla: &Vfs,
    dir: &Path,
    keep: &dyn Fn(&Path) -> bool,
) -> Result<ModSource, ModError> {
    let l = crate::loose::read_only(dir, vanilla, keep)?;
    let name = dir
        .file_name()
        .map_or_else(|| "mod".into(), |n| n.to_string_lossy().into_owned());
    let mut manifest = Manifest::default();
    manifest.info.id = slug(&name);
    manifest.info.name = name;
    for (p, _) in &l.files {
        if vanilla.resolve(&key(p)).is_some() {
            manifest.files.replaces.push(p.clone());
        } else {
            manifest.files.adds.push(p.clone());
        }
    }
    for c in &l.res_changes {
        let (section, b, added) = match c {
            Change::Add { section, block } => (section, block, true),
            Change::Modify { section, block, .. } => (section, block, false),
            Change::Entry { .. } => continue,
        };
        let id = block_id(b).unwrap_or_else(|| "?".into());
        let r = &mut manifest.res;
        match (section.as_str(), added) {
            ("characters", true) => r.adds_dinos.push(id),
            ("characters", false) => r.modifies_dinos.push(id),
            ("weapons", true) => r.adds_weapons.push(id),
            _ => r.modifies_weapons.push(id),
        }
    }
    Ok(ModSource {
        variant_origin: None,
        manifest,
        root: dir.to_path_buf(),
        files: l.files.iter().map(|(p, _)| p.clone()).collect(),
        res_changes: l.res_changes,
        identical: 0,
        inferred: true,
        map: l.files,
        hunter: l.hunter,
        notes: l.notes,
        slots: l.slots,
        texts: l.texts,
        renamed: Vec::new(),
        weapon_own: Vec::new(),
        moved: Vec::new(),
    })
}

/// The base game data: the game folder, then any overlays over it (a
/// release shipped as changed files only, such as the Modder's Edition,
/// copied over the original game). A later layer's file wins, `_RES.TXT`
/// included.
pub fn vanilla_files(bases: &[PathBuf]) -> Result<Vfs, ModError> {
    let mut v = Vfs::new();
    for (i, base) in bases.iter().enumerate() {
        let root = find_root(base).ok_or_else(|| ModError::NoHuntdat(base.to_path_buf()))?;
        // Only the game data: not the executables, DLLs or wrapper files next to it.
        let dir: Box<dyn Backend> = Box::new(DirBackend::new(root)?);
        let keep = dir
            .files()
            .into_iter()
            .filter(|f| is_data(&key(f)))
            .collect();
        let name = if i == 0 {
            "vanilla".to_string()
        } else {
            format!("base overlay {}", base.display())
        };
        v.push(
            name,
            Box::new(Subset {
                dir,
                keep,
                moved: Vec::new(),
            }),
        );
    }
    Ok(v)
}

/// Base files with the engine's compatibility rules applied. Hash checks
/// use [`vanilla_files`] so generated rules do not change game identity.
pub fn vanilla(bases: &[PathBuf]) -> Result<Vfs, ModError> {
    let mut v = vanilla_files(bases)?;
    // Carnivores: Ice Age plays as a dialect game (its rules rewritten).
    if let Some(l) = crate::ice_age::layer(&v)? {
        v.push(crate::ice_age::LAYER, Box::new(l));
    }
    if let Some(l) = crate::triassic::layer(&v)? {
        v.push("Triassic compatibility rules", Box::new(l));
    }
    // A game for an older Modder's Edition: its animals and spawn groups
    // in today's keys, before the default tables below are fitted to them.
    if let Some(l) = crate::legacy::layer(&v)? {
        v.push(crate::legacy::LAYER, Box::new(l));
    }
    // A dialect game without spawn tables (an engine placing by its own
    // rules): the Modder's Edition's default ones, so its animals come.
    if let Some(l) = crate::standalone::spawn_layer(&v)? {
        v.push(crate::standalone::SPAWN_LAYER, Box::new(l));
    }
    Ok(v)
}

/// Whether the add-on folder `dir` (game data under `root`) has no
/// `_RES.TXT` or `mod.toml` of its own but a text file with an entry.
fn pasted_entries(dir: &Path, root: &Path) -> bool {
    if is_zip(root) || find_path(root, "HUNTDAT/_RES.TXT").is_some() {
        return false;
    }
    let texts = |d: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(d)
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    };
    let mut files = texts(dir);
    if root != dir {
        files.extend(texts(root));
    }
    let name = |p: &Path, n: &str| {
        p.file_name()
            .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(n))
    };
    !files.iter().any(|p| name(p, "mod.toml"))
        && files.iter().any(|p| {
            p.is_file()
                && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))
                && !crate::loose::is_note(p)
        })
}

/// Reads a mod folder or `.zip`: its `mod.toml` if any (an empty `[files]`
/// is filled in by detection), and its `_RES.TXT` changes.
pub fn load_mod(vanilla: &Vfs, dir: &Path) -> Result<ModSource, ModError> {
    let Some(root) = mod_root(dir) else {
        if crate::loose::is_loose(dir) {
            return load_loose(vanilla, dir, &|_| true);
        }
        return Err(ModError::NoHuntdat(dir.to_path_buf()));
    };
    // Files laid out under `HUNTDAT` with the entry to paste in a readme
    // beside them: without rules of its own, only the readme says what the
    // models are, so it is read as a loose add-on.
    if pasted_entries(dir, &root) {
        return load_loose(vanilla, dir, &|_| true);
    }
    let (backend, link_notes) = open_root_noted(&root)?;
    let name = if is_zip(dir) {
        dir.file_stem()
    } else {
        dir.file_name()
    }
    .map_or_else(|| "mod".into(), |n| n.to_string_lossy().into_owned());
    let d = detect(vanilla, backend.as_ref(), &name)?;
    // mod.toml beside HUNTDAT inside a zip, or in the given folder.
    let toml_text = if is_zip(&root) {
        backend
            .files()
            .into_iter()
            .find(|f| key(f) == "mod.toml")
            .map(|f| {
                let data = backend.read(&f)?;
                Ok::<_, ModError>((root.join(&f), String::from_utf8_lossy(&data).into_owned()))
            })
            .transpose()?
    } else {
        ["mod.toml", "MOD.TOML"]
            .iter()
            .map(|n| dir.join(n))
            .find(|p| p.is_file())
            .map(|p| {
                std::fs::read_to_string(&p)
                    .map(|t| (p.clone(), t))
                    .map_err(|source| ModError::Io { path: p, source })
            })
            .transpose()?
    };
    let (mut manifest, inferred) = match toml_text {
        Some((p, text)) => {
            let m = Manifest::parse(&text).map_err(|e| ModError::Manifest {
                path: p,
                message: e.to_string(),
            })?;
            (m, false)
        }
        None => (d.manifest.clone(), true),
    };
    if manifest.info.id.is_empty() {
        manifest.info.id = slug(&name);
    }
    if manifest.files.is_empty() {
        manifest.files = d.manifest.files.clone();
    }
    // Resolve the manifest's paths to the mod's own spelling.
    let all = backend.files();
    let mut files = Vec::new();
    for f in manifest.files.adds.iter().chain(&manifest.files.replaces) {
        let k = key(f);
        match all.iter().find(|a| key(a) == k) {
            Some(a) if is_data(&k) && k != RES_TXT => files.push(a.clone()),
            Some(_) => {}
            None => return Err(ModError::MissingFile(root.join(f))),
        }
    }
    Ok(ModSource {
        manifest,
        root,
        files,
        res_changes: d.res_changes,
        identical: d.identical,
        inferred,
        notes: link_notes,
        ..Default::default()
    })
}

/// `res` without the weapons its `_MENU.TXT` does not list (those past the
/// menu's last weapon), and those weapons.
fn split_unlisted_weapons(res: &ResTxt, vfs: &Vfs) -> (ResTxt, Vec<Block>) {
    let listed = vfs
        .resolve(MENU_TXT)
        .and_then(|r| vfs.read(&r.path.clone()).ok())
        .and_then(|b| read_res(&b).ok())
        .and_then(|m| m.section("weapons").map(|s| s.blocks.len()));
    let mut out = res.clone();
    let Some(s) = listed.and_then(|n| {
        out.sections
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case("weapons"))
            .filter(|s| s.blocks.len() > n)
            .map(|s| (s, n))
    }) else {
        return (out, Vec::new());
    };
    let tail = s.0.blocks.split_off(s.1);
    (out, tail)
}

/// Vanilla plus mods, merged.
pub struct Pack {
    pub vfs: Vfs,
    pub vanilla_res: ResTxt,
    pub merged: Merged,
    /// Base layers (the game folder and its overlays): VFS layers
    /// `0..bases`.
    pub bases: usize,
    /// Mods in load order (VFS layers `bases..bases + mods.len()`; later
    /// layers are generated files).
    pub mods: Vec<ModSource>,
    /// Recipe resolutions and patches, for the report.
    pub notes: Vec<String>,
    /// Where every spawn, pack and trophy group link of the merged game
    /// points, against where its source meant it to (C5-A).
    pub tables: crate::table_merge::Report,
}

/// Recipe decisions applied while building.
#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    pub variants: Vec<crate::variants::Group>,
    /// Variant sources already in the base being built over: a recipe's
    /// combined standalones and the base itself (`standalone::Built::residents`).
    pub residents: Vec<crate::variants::Resident>,
    /// `(path, mod id)`: this mod's copy of the file wins.
    pub file_winners: Vec<(String, String)>,
    /// `(section, entry name, mod id)`: only this mod's change to the entry applies.
    pub res_winners: Vec<(String, String, String)>,
    /// `(target path, patch name, unified diff)`, applied in order after merging.
    pub patches: Vec<(String, String, String)>,
    /// The base game's own menu (`_MENU.TXT`, else `_RES.TXT`) when the
    /// bases are a combined game whose menu starts with it: add-ons'
    /// `_MENU.TXT` changes are read against it (`crate::menu_merge`).
    /// `None`: the bases' own menu.
    pub menu_baseline: Option<ResTxt>,
    /// Weapons of the base game the add-ons were made for: the first of the
    /// bases' when they are a combined game (C2, `crate::weapon_merge`).
    /// `None`: all of the bases'.
    pub base_weapons: Option<usize>,
    /// Areas of the base game the add-ons were made for, when the bases are
    /// a combined game with standalones' areas after them: add-ons' area
    /// table blocks past these are other games' (C5-C, `crate::area_merge`).
    /// `None`: every block is the add-ons' own.
    pub base_areas: Option<usize>,
    /// Where the groups of the bases' spawn, pack and trophy tables come
    /// from when they are a combined game (C5-A, `crate::table_merge`).
    /// `None`: all of the bases'.
    pub tables: Option<crate::table_merge::Layout>,
}

const MENU_TXT: &str = "huntdat/_menu.txt";

/// `CALL7_A.WAV` with prefix `call`, from 7 to 11 -> `CALL11_A.WAV`.
pub(crate) fn renumber(name: &str, prefixes: &[&str], from: usize, to: usize) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let p = prefixes.iter().find(|p| lower.starts_with(*p))?;
    let rest = &name[p.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.parse::<usize>().ok()? != from {
        return None;
    }
    Some(format!("{}{to}{}", &name[..p.len()], &rest[digits.len()..]))
}

/// `overwrite char6 area2` -> `overwrite char10 area2` (menu-slot
/// conditions follow an entry to its new slot).
fn retarget_conditions(b: &mut Block, from: usize, to: usize) {
    let (old, new) = (format!("char{from}"), format!("char{to}"));
    for s in &mut b.subs {
        s.name = s
            .name
            .split_whitespace()
            .map(|w| {
                if w.eq_ignore_ascii_case(&old) {
                    new.as_str()
                } else {
                    w
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        retarget_conditions(&mut s.block, from, to);
    }
}

fn retarget_character_art(b: &mut Block, from: usize, to: usize) {
    for e in &mut b.entries {
        if e.key.eq_ignore_ascii_case("pic") {
            let path = e.value.trim().trim_matches('\'').replace('\\', "/");
            let (dir, name) = path
                .rsplit_once('/')
                .map_or(("", path.as_str()), |(d, n)| (d, n));
            if let Some(name) = renumber(name, &["dino"], from, to) {
                e.value = if dir.is_empty() {
                    format!("'{name}'")
                } else {
                    format!("'{dir}/{name}'")
                };
            }
        } else if e.key.eq_ignore_ascii_case("callNo")
            && c2_formats::res_txt::c_atoi(&e.value) == from as i32 - 1
        {
            e.value = (to - 1).to_string();
        }
    }
    for s in &mut b.subs {
        retarget_character_art(&mut s.block, from, to);
    }
}

/// Each mod's own `_MENU.TXT` (id, parsed), taken out of its layered
/// files: an add-on's menu is merged by its changes (`crate::menu_merge`),
/// so its copy never covers the bases' menu.
fn take_menus(mods: &mut [ModSource]) -> Result<Vec<(String, ResTxt)>, ModError> {
    let mut out = Vec::new();
    for m in mods.iter_mut() {
        let Some(path) = m.files.iter().find(|f| key(f) == MENU_TXT).cloned() else {
            continue;
        };
        let data = match m.map.iter().find(|(p, _)| key(p) == MENU_TXT) {
            Some((_, disk)) => std::fs::read(disk).map_err(|source| ModError::Io {
                path: disk.clone(),
                source,
            })?,
            None => open_root(&m.root)?.read(&path)?,
        };
        m.files.retain(|f| key(f) != MENU_TXT);
        m.map.retain(|(p, _)| key(p) != MENU_TXT);
        out.push((m.manifest.info.id.clone(), read_res(&data)?));
    }
    Ok(out)
}

/// Gives loose add-on entries made for a menu slot (`loose::SlotAdd`) a
/// slot of their own, the next free one in load order: their menu files
/// (`DINO7.TGA`, `CALL7_A.WAV`, `WEAPON1.TXT`, `BULLET1.TGA`) are renumbered,
/// their slot conditions (`overwrite char6`) and `callNo` / `pic` follow,
/// and the menu gets the entry at the price of the slot it was made for
/// (`_MENU.TXT` when the base has one, else `_RES.TXT`'s `prices`).
/// `taken`: huntables and weapons the menu has before them (the bases'
/// and the add-ons' `_MENU.TXT` additions). Returns each mod's
/// `_MENU.TXT` changes.
fn assign_slots(
    vfs: &Vfs,
    res: &ResTxt,
    mods: &mut [ModSource],
    taken: (usize, usize),
    notes: &mut Vec<String>,
) -> Result<Vec<(String, Vec<Change>)>, ModError> {
    let menu_res = match vfs.resolve(MENU_TXT) {
        Some(r) => Some(read_res(&vfs.read(&r.path.clone())?)?),
        None => None,
    };
    let menu = c2_formats::menu_txt::MenuData::from_res(menu_res.as_ref().unwrap_or(res));
    let (mut dinos, mut weapons) = taken;
    // An entry another add-on added before (two add-ons of the same
    // animal): the merge keeps one, the later, in the earlier's place, so it
    // takes the earlier's number, or every slot after would show the next
    // one's picture and text.
    let mut given: Vec<((String, String), usize)> = Vec::new();
    let mut out = Vec::new();
    for m in mods.iter_mut() {
        let mut mc = Vec::new();
        let mut file_moves = std::collections::HashMap::new();
        for s in m.slots.clone() {
            let chars = s.section == "characters";
            // No entry to add: no slot (its number would go to nothing).
            let entry_ai = m.res_changes.iter().find_map(|c| match c {
                Change::Add { section, block }
                    if *section == s.section && block_id(block).as_deref() == Some(&s.id) =>
                {
                    Some(block.get(&["ai"]).map_or(0, c2_formats::res_txt::c_atoi))
                }
                _ => None,
            });
            let Some(entry_ai) = entry_ai else {
                continue;
            };
            // An animal the menu does not list (an ambient AI, under 10):
            // no slot, and its menu files are left out rather than put over
            // the slot it was made for.
            if chars && entry_ai < 10 {
                // Another of its entries made for that slot takes the files.
                let shared = m.slots.iter().any(|o| {
                    o.id != s.id
                        && o.section == s.section
                        && o.from == s.from
                        && m.res_changes.iter().any(|c| {
                            matches!(c, Change::Add { section, block }
                                if *section == o.section
                                    && block_id(block).as_deref() == Some(&o.id)
                                    && block.get(&["ai"]).map_or(0, c2_formats::res_txt::c_atoi) >= 10)
                        })
                });
                m.map.retain(|(p, _)| {
                    if shared {
                        return true;
                    }
                    let name = p.rsplit_once('/').map_or(p.as_str(), |(_, n)| n);
                    !crate::loose::numbered(name).is_some_and(|(pre, k)| {
                        k == s.from && ["dino", "call"].contains(&pre.to_ascii_lowercase().as_str())
                    })
                });
                m.files = m.map.iter().map(|(p, _)| p.clone()).collect();
                notes.push(format!(
                    "`{}`: '{}' is not huntable (AI {entry_ai}): no menu slot; its slot {} menu files left out",
                    m.manifest.info.id, s.id, s.from
                ));
                continue;
            }
            let key = (s.section.to_ascii_lowercase(), s.id.to_ascii_lowercase());
            let again = given.iter().find(|(k, _)| *k == key).map(|&(_, n)| n);
            let n = match again {
                Some(n) => n,
                None if chars => {
                    dinos += 1;
                    dinos
                }
                None => {
                    weapons += 1;
                    weapons
                }
            };
            if again.is_none() {
                given.push((key, n));
            }
            let prefixes: &[&str] = if chars {
                &["dino", "call"]
            } else {
                &["weapon", "bullet"]
            };
            for (p, _) in &m.map {
                let (dir, name) = p.rsplit_once('/').unwrap_or(("", p.as_str()));
                if let Some(new) = renumber(name, prefixes, s.from, n) {
                    file_moves.insert(p.clone(), format!("{dir}/{new}"));
                }
            }
            // `from` is filtered to >= 1 where it is derived
            // (`loose::menu_slot_number`); checked anyway so a future
            // derivation path cannot reach an unchecked subtraction
            // (audit F2).
            let slot_price = if chars {
                s.from
                    .checked_sub(1)
                    .and_then(|i| menu.huntables.get(i))
                    .map(|i| i.price)
            } else {
                s.from
                    .checked_sub(1)
                    .and_then(|i| menu.weapons.get(i))
                    .map(|i| i.price)
            }
            .unwrap_or(0);
            let Some(block) = m.res_changes.iter_mut().find_map(|c| match c {
                Change::Add { section, block }
                    if *section == s.section && block_id(block).as_deref() == Some(&s.id) =>
                {
                    Some(block)
                }
                _ => None,
            }) else {
                continue;
            };
            if chars {
                if let Some(from0) = s.from.checked_sub(1) {
                    retarget_conditions(block, from0, n - 1);
                }
                retarget_character_art(block, s.from, n);
                // It answers its own slot's call (`callNo`; an entry for the
                // original game has none, and would answer slot 0's).
                if block.get(&["callNo"]).is_none() {
                    block.entries.push(c2_formats::res_txt::Entry {
                        key: "callNo".into(),
                        value: (n - 1).to_string(),
                    });
                }
            }
            for e in &mut block.entries {
                let k = e.key.to_ascii_lowercase();
                if chars && k == "callno" {
                    e.value = (n - 1).to_string();
                }
                if !chars && k == "pic" {
                    let v = e.value.trim().trim_matches('\'');
                    if let Some(new) = renumber(v, &["bullet"], s.from, n) {
                        e.value = format!("'{new}'");
                    }
                }
            }
            // Its own `price` if the entry has one (imported mobile animals),
            // else the price of the slot it was made for.
            let price = block
                .get(&["price"])
                .map(c2_formats::res_txt::c_atoi)
                .unwrap_or(slot_price);
            let price = Change::Entry {
                section: "prices".into(),
                key: if chars { "dino" } else { "weapon" }.into(),
                n: n - 1,
                value: price.to_string(),
            };
            {
                // The menu's own list: the entry's name and menu stats.
                let keep: &[&str] = if chars {
                    &[
                        "name", "ai", "smell", "hear", "look", "pic", "mass", "length",
                    ]
                } else {
                    &["name", "power", "prec", "loud", "rate"]
                };
                let entry = Block {
                    entries: block
                        .entries
                        .iter()
                        .filter(|e| keep.iter().any(|k| e.key.eq_ignore_ascii_case(k)))
                        .cloned()
                        .collect(),
                    ..Default::default()
                };
                mc.push(Change::Add {
                    section: s.section.clone(),
                    block: entry,
                });
                mc.push(price.clone());
            }
            if menu_res.is_none() {
                m.res_changes.push(price);
            }
            notes.push(format!(
                "`{}`: '{}' added as {} {n}, alongside '{}' (made for slot {}; its menu files renumbered)",
                m.manifest.info.id,
                s.id,
                if chars { "huntable" } else { "weapon" },
                s.alongside,
                s.from
            ));
        }
        // Apply once: a destination number can itself be another entry's
        // source number in the same add-on.
        for (p, _) in &mut m.map {
            if let Some(new) = file_moves.get(p) {
                *p = new.clone();
            }
        }
        if !m.map.is_empty() {
            m.files = m.map.iter().map(|(p, _)| p.clone()).collect();
        }
        out.push((m.manifest.info.id.clone(), mc));
    }
    Ok(out)
}

/// Merges the hunter models loose add-ons ship (`crate::hunter`) into the
/// base one, moving each add-on's kill animations to their new numbers.
/// The merged model's path and bytes, if any add-on had one.
fn merge_hunters(
    vfs: &mut Vfs,
    res: &ResTxt,
    mods: &mut [ModSource],
    notes: &mut Vec<String>,
) -> Result<Option<(String, Vec<u8>)>, ModError> {
    if mods.iter().all(|m| m.hunter.is_none()) {
        return Ok(None);
    }
    let Some(file) = res
        .section("characters")
        .and_then(|s| s.blocks.first())
        .and_then(|b| b.get(&["file"]))
        .map(|f| f.trim().trim_matches('\'').replace('\\', "/"))
    else {
        notes.push("no hunter entry in the base `_RES.TXT`: add-on hunters left out".into());
        return Ok(None);
    };
    let path = vfs
        .resolve(&format!("huntdat/{file}"))
        .map_or_else(|| format!("HUNTDAT/{file}"), |r| r.path.clone());
    let mut base = c2_formats::car::parse(&vfs.read(&path)?)?;
    for m in mods.iter_mut() {
        let Some(h) = &m.hunter else { continue };
        let data = std::fs::read(h).map_err(|source| ModError::Io {
            path: h.clone(),
            source,
        })?;
        let extra = c2_formats::car::parse(&data)?;
        let id = &m.manifest.info.id;
        // Its hunter entry names its own model, which is merged into the
        // base one (or left out), never copied: the entry keeps the base's,
        // or the hunter has no model and its body is not drawn.
        if keep_hunter_file(&mut m.res_changes, &file) {
            notes.push(format!(
                "`{id}`: its hunter entry keeps the model `{file}` (its own is merged into it)"
            ));
        }
        match crate::hunter::merge(&mut base, std::slice::from_ref(&extra)).remove(0) {
            crate::hunter::Outcome::Merged { map } => {
                crate::hunter::remap(&mut m.res_changes, &map);
                notes.push(format!(
                    "`{id}`: its hunter model's animations merged into `{path}` (now {})",
                    base.animations.len()
                ));
            }
            crate::hunter::Outcome::Incompatible(why) => {
                // A different mesh needs its own body, just like standalone
                // games. Keep its animation indices local to that model.
                let own = format!("MODS/{id}/hunter.car");
                let entry = |key: &str, value: String| c2_formats::res_txt::Entry {
                    key: key.into(),
                    value,
                };
                for change in &mut m.res_changes {
                    let (section, block) = match change {
                        Change::Add { section, block } | Change::Modify { section, block, .. } => {
                            (section, block)
                        }
                        Change::Entry { .. } => continue,
                    };
                    if section.eq_ignore_ascii_case("characters")
                        && block
                            .subs
                            .iter()
                            .any(|s| s.name.to_ascii_lowercase().contains("killtype"))
                    {
                        block.entries.push(entry("hunterFile", format!("'{own}'")));
                    }
                }
                m.res_changes.push(Change::Add {
                    section: "characters".into(),
                    block: Block {
                        entries: vec![
                            entry("name", format!("'Hunter ({id})'")),
                            entry("ai", "0".into()),
                            entry("file", format!("'{own}'")),
                        ],
                        ..Default::default()
                    },
                });
                let mut mem = MemBackend::new();
                mem.insert(&format!("HUNTDAT/{own}"), data);
                vfs.push(format!("({id} hunter)"), Box::new(mem));
                notes.push(format!("`{id}`: its hunter has another body ({why}); kept as `{own}` for its animals' kills"));
            }
        }
    }
    Ok(Some((path, c2_formats::car::write(&base))))
}

/// Sets `file` of the hunter entry (characters #0) in `changes` back to
/// `file`; whether one named another.
fn keep_hunter_file(changes: &mut [Change], file: &str) -> bool {
    let mut changed = false;
    for c in changes {
        let Change::Modify {
            section,
            index: 0,
            block,
            ..
        } = c
        else {
            continue;
        };
        if !section.eq_ignore_ascii_case("characters") {
            continue;
        }
        for e in &mut block.entries {
            let same = e
                .value
                .trim()
                .trim_matches('\'')
                .replace('\\', "/")
                .eq_ignore_ascii_case(file);
            if e.key.eq_ignore_ascii_case("file") && !same {
                e.value = format!("'{file}'");
                changed = true;
            }
        }
    }
    changed
}

/// Layers the mods (in dependency order) over vanilla and merges `_RES.TXT`.
pub fn build(bases: &[PathBuf], mods: Vec<ModSource>) -> Result<Pack, ModError> {
    build_with(bases, mods, &BuildOptions::default())
}

/// Each mod's `_RES.TXT` changes, in load order, with the recipe's entry
/// winners applied (other mods' changes to that entry dropped).
fn res_changes(
    mods: &[ModSource],
    opts: &BuildOptions,
    vanilla_res: &ResTxt,
    notes: &mut Vec<String>,
) -> Result<Vec<(String, Vec<Change>)>, ModError> {
    let mut changes: Vec<(String, Vec<Change>)> = mods
        .iter()
        .map(|m| (m.manifest.info.id.clone(), m.res_changes.clone()))
        .collect();
    for (section, name, winner) in &opts.res_winners {
        let sec = section.to_ascii_lowercase();
        let id = name.trim().to_ascii_lowercase();
        let mut targets = vec![(sec.clone(), format!("+{id}"))];
        if let Some(i) = vanilla_res.section(section).and_then(|s| {
            s.blocks
                .iter()
                .position(|b| block_id(b).as_deref() == Some(&id))
        }) {
            targets.push((sec.clone(), format!("#{i}")));
        }
        if !changes.iter().any(|(m, _)| m == winner) {
            return Err(ModError::Recipe(format!(
                "resolve {section}:{name}: no mod '{winner}'"
            )));
        }
        for (m, cs) in changes.iter_mut().filter(|(m, _)| m != winner) {
            let before = cs.len();
            cs.retain(|c| !targets.contains(&c.target()));
            if cs.len() != before {
                notes.push(format!(
                    "`_RES.TXT` {section} '{name}': `{winner}` chosen by the recipe over `{m}`"
                ));
            }
        }
    }
    crate::area_merge::bound(&mut changes, vanilla_res, opts.base_areas, notes);
    Ok(changes)
}

/// [`build`] with a recipe's resolutions and patches.
pub fn build_with(
    bases: &[PathBuf],
    mods: Vec<ModSource>,
    opts: &BuildOptions,
) -> Result<Pack, ModError> {
    // `base_weapons` is part of the combine's record (`add_on_sources`);
    // without it a game with others merged in takes no add-ons (C6-F5).
    if !mods.is_empty() && opts.base_weapons.is_none() {
        if let Some(base) = crate::combined_base::find(bases)? {
            return Err(crate::combined_base::refusal(base, &mods));
        }
    }
    let mut vfs = vanilla(bases)?;
    let n_bases = bases.len();
    let mut notes = Vec::new();
    let full_res = read_res(&vfs.read(RES_TXT)?)?;
    // Weapons defined past the menu's list are not offered (the engine pairs
    // the k-th of each): they leave the merge, so an add-on's weapon lands
    // at its menu position, and are written after everything it adds (D4).
    let (vanilla_res, unlisted_weapons) = split_unlisted_weapons(&full_res, &vfs);
    // Two add-ons whose ids are the same (ids made up from folder names: a
    // Dilophosaurus add-on and the mobile import's): the later one is told
    // apart, not refused.
    let mut mods = mods;
    let mut seen = std::collections::HashSet::new();
    for m in &mut mods {
        let id = m.manifest.info.id.clone();
        if !opts.variants.is_empty() && m.variant_origin.is_none() {
            m.variant_origin = Some((id.clone(), None));
        }
        if !seen.insert(id.clone()) {
            let new = (2..)
                .map(|n| format!("{id}-{n}"))
                .find(|n| !seen.contains(n))
                .unwrap_or_default();
            notes.push(format!(
                "two add-ons are both `{id}`: the later one is `{new}`"
            ));
            seen.insert(new.clone());
            m.manifest.info.id = new;
        }
    }
    // Animals imported from the mobile games load first: where a PC add-on
    // brings the same animal, the PC one wins (PC is the default where both
    // exist, owner's rule).
    mods.sort_by_key(|m| !crate::mobile::is_import(&m.root));
    let manifests: Vec<Manifest> = mods.iter().map(|m| m.manifest.clone()).collect();
    let ord = order(&manifests)?;
    let mut slots: Vec<Option<ModSource>> = mods.into_iter().map(Some).collect();
    let mut mods: Vec<ModSource> = ord.into_iter().filter_map(|i| slots[i].take()).collect();
    // Snapshot variant assets before shared-path winner decisions discard a
    // source's copy. Those decisions still govern the ordinary shared files.
    let (variant_members, variant_assets) = crate::variants::preserve(
        &opts.variants,
        &opts.residents,
        &vfs,
        &vanilla_res,
        &mut mods,
    )?;
    // File winners: drop the file from every other mod.
    for (path, winner) in &opts.file_winners {
        let k = key(path);
        let has = |m: &ModSource| m.files.iter().any(|f| key(f) == k);
        let Some(w) = mods.iter().find(|m| &m.manifest.info.id == winner) else {
            return Err(ModError::Recipe(format!(
                "resolve {path}: no mod '{winner}'"
            )));
        };
        if !has(w) {
            return Err(ModError::Recipe(format!(
                "resolve {path}: '{winner}' does not provide it"
            )));
        }
        let mut losers = Vec::new();
        for m in mods.iter_mut().filter(|m| &m.manifest.info.id != winner) {
            if has(m) {
                m.files.retain(|f| key(f) != k);
                losers.push(m.manifest.info.id.clone());
            }
        }
        notes.push(format!(
            "file `{path}`: `{winner}` chosen by the recipe over {}",
            if losers.is_empty() {
                "nobody".into()
            } else {
                losers.join(", ")
            }
        ));
    }
    // Add-ons' spawn, pack and trophy groups against the base game's, and
    // their characters' links translated to where each group went (C5-A).
    let layout = opts
        .tables
        .clone()
        .unwrap_or_else(|| crate::table_merge::Layout::of(&vanilla_res));
    let table_plan = crate::table_merge::Plan::new(&mut mods, &vanilla_res, &layout);
    notes.extend(table_plan.notes.iter().cloned());
    // Add-ons' `_MENU.TXT`: merged by their changes, never laid over the
    // bases' menu (C1, `crate::menu_merge`).
    let addon_menus = take_menus(&mut mods)?;
    let bases_menu = match vfs.resolve(MENU_TXT) {
        Some(r) => Some(read_res(&vfs.read(&r.path.clone())?)?),
        None => None,
    };
    // Add-on weapons against the base game's own (C2,
    // `crate::weapon_merge`), and where the merge will append each.
    let base_weapons = opts
        .base_weapons
        .unwrap_or_else(|| vanilla_res.section("weapons").map_or(0, |s| s.blocks.len()));
    for m in &mut mods {
        crate::weapon_merge::bound(m, &vanilla_res, base_weapons, opts.base_areas, &mut notes);
    }
    let weapon_places = {
        let changes = res_changes(&mods, opts, &vanilla_res, &mut Vec::new())?;
        crate::weapon_merge::placements(&merge(&vanilla_res, &changes), &mods)
    };
    crate::weapon_merge::place_files(&mut mods, &weapon_places, base_weapons, &mut notes);
    let menu_plan = {
        let combined = bases_menu.as_ref().unwrap_or(&vanilla_res);
        let baseline = opts.menu_baseline.as_ref().unwrap_or(combined);
        let weapon_at =
            |id: &str, own: usize| crate::weapon_merge::placed_at(&weapon_places, id, own);
        crate::menu_merge::plan(combined, baseline, &addon_menus, &weapon_at, &mut notes)
    };
    let menu_changes = assign_slots(
        &vfs,
        &vanilla_res,
        &mut mods,
        (menu_plan.huntables, menu_plan.weapons),
        &mut notes,
    )?;
    for m in &mods {
        if !m.notes.is_empty() {
            for n in &m.notes {
                notes.push(format!("`{}`: {n}", m.manifest.info.id));
            }
        }
        let layer: Box<dyn Backend> = if m.map.is_empty() {
            Box::new(Subset {
                dir: open_root(&m.root)?,
                keep: m.files.clone(),
                moved: m.moved.clone(),
            })
        } else {
            Box::new(crate::loose::MapBackend {
                map: m
                    .map
                    .iter()
                    .filter(|(p, _)| m.files.contains(p))
                    .cloned()
                    .collect(),
            })
        };
        vfs.push(m.manifest.info.id.clone(), layer);
    }
    if !opts.variants.is_empty() {
        vfs.push("(private variant assets)", Box::new(variant_assets));
    }
    let hunter = merge_hunters(&mut vfs, &vanilla_res, &mut mods, &mut notes)?;
    let changes = res_changes(&mods, opts, &vanilla_res, &mut notes)?;
    let mut merged = merge(&vanilla_res, &changes);
    table_plan.apply(&mut merged.res);
    merged
        .conflicts
        .extend(table_plan.conflicts.iter().cloned());
    let tables = table_plan.check(&merged.res, &vanilla_res, &merged, &mods, &layout);
    notes.extend(tables.notes());
    // The merged menu, when the game has one (for `weapon_merge::check`).
    let mut merged_menu = None;
    // Freeze the menu independently of the simulation roster. Roaming
    // add-ons belong after its slots, even when the base has no _MENU.TXT.
    // Rebuilding a menu from the merged character order shifts pictures,
    // prices and hunt bits as soon as a roamer precedes a slotted add-on.
    if !opts.variants.is_empty()
        || c2_formats::mee::is_dialect(&merged.res)
        || vfs.resolve(MENU_TXT).is_some()
        || !addon_menus.is_empty()
    {
        // The bases' menu (no mod layers one: `take_menus`), with the
        // add-ons' `_MENU.TXT` changes.
        let path = vfs
            .resolve(MENU_TXT)
            .map_or_else(|| "HUNTDAT/_MENU.TXT".to_string(), |r| r.path.clone());
        let mut menu = bases_menu.unwrap_or_else(|| vanilla_res.clone());
        crate::menu_merge::apply(&menu_plan, &mut menu);
        // A replacement keeps its original menu slot, but its name
        // and stats must follow the replacement too.
        for section in ["characters", "weapons"] {
            let Some(original) = vanilla_res.section(section) else {
                continue;
            };
            let Some(final_res) = merged.res.section(section) else {
                continue;
            };
            let Some(items) = menu
                .sections
                .iter_mut()
                .find(|s| s.name.eq_ignore_ascii_case(section))
            else {
                continue;
            };
            for (i, (old, new)) in original.blocks.iter().zip(&final_res.blocks).enumerate() {
                if old == new {
                    continue;
                }
                let Some(id) = block_id(old) else { continue };
                // One menu entry follows, never every entry of that name
                // (two sources may share one, C1): a weapon is the menu's
                // weapon at its own position, a huntable the first entry
                // of its name (the base's slot comes first).
                let named = |b: &Block| block_id(b).as_deref() == Some(id.as_str());
                let at = if section == "weapons" && items.blocks.get(i).is_some_and(named) {
                    Some(i)
                } else {
                    items.blocks.iter().position(named)
                };
                let Some(item) = at.and_then(|k| items.blocks.get_mut(k)) else {
                    continue;
                };
                // Retain explicit menu art if the replacement did not
                // provide a different one.
                let pic = item.get(&["pic"]).map(str::to_string);
                // A menu read from `_RES.TXT` lists ambients too: an entry
                // that becomes huntable (or stops being so) would shift
                // every later slot, so it keeps its own `ai` then.
                let huntable =
                    |b: &Block| b.get(&["ai"]).map_or(0, c2_formats::res_txt::c_atoi) >= 10;
                let keep_ai = (section == "characters" && huntable(item) != huntable(new))
                    .then(|| item.get(&["ai"]).map(str::to_string))
                    .flatten();
                *item = new.clone();
                if let Some(ai) = keep_ai {
                    for e in item
                        .entries
                        .iter_mut()
                        .filter(|e| e.key.eq_ignore_ascii_case("ai"))
                    {
                        e.value.clone_from(&ai);
                    }
                }
                if item.get(&["pic"]).is_none() {
                    if let Some(value) = &pic {
                        item.entries.push(c2_formats::res_txt::Entry {
                            key: "pic".into(),
                            value: value.clone(),
                        });
                    }
                }
            }
        }
        let m = merge(&menu, &menu_changes);
        let roster = c2_formats::menu_txt::MenuData::from_res(&m.res);
        let mut menu_slots = std::collections::HashMap::new();
        for (slot, h) in roster.huntables.iter().enumerate() {
            // Match the first duplicate, as the visible menu does. Normalize
            // once rather than allocating a name for every character lookup.
            menu_slots
                .entry(h.name.trim().to_ascii_lowercase())
                .or_insert(slot);
        }
        let loose_additions: std::collections::HashSet<_> = mods
            .iter()
            .filter(|m| m.is_loose())
            .flat_map(|m| m.res_changes.iter())
            .filter_map(|c| match c {
                Change::Add { section, block } if section == "characters" => block_id(block),
                _ => None,
            })
            .collect();
        // Characters an add-on (not a loose one: `assign_slots` numbers
        // those) placed, by merged index: their `callNo` and radar marks
        // count in their own game's slots.
        let owner: std::collections::HashMap<usize, String> = merged
            .applied
            .iter()
            .zip(&merged.placed)
            .filter_map(|((m, c), at)| match c {
                Change::Add { section, .. } | Change::Modify { section, .. }
                    if section.eq_ignore_ascii_case("characters") =>
                {
                    Some(((*at)?, m.clone()))
                }
                _ => None,
            })
            .filter(|(_, m)| {
                mods.iter()
                    .any(|s| &s.manifest.info.id == m && !s.is_loose())
            })
            .collect();
        let native_base = !c2_formats::mee::is_dialect(&vanilla_res);
        let dialect = c2_formats::mee::is_dialect(&merged.res);
        let base_chars = vanilla_res
            .section("characters")
            .map_or(&[][..], |s| &s.blocks[..]);
        if let Some(s) = merged
            .res
            .sections
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case("characters"))
        {
            for (i, b) in s.blocks.iter_mut().enumerate() {
                let id = block_id(b);
                let by_name = id.as_ref().and_then(|id| menu_slots.get(id)).copied();
                // A combined standalone's character no add-on changed keeps
                // the identity its own game gave it (its `callNo`, or none:
                // a roamer). Another game's menu entry with the same name
                // never picks it (Anachronous's area-9 Carnotaurus and
                // Genesis's Carnotaurus, docs/SPECIES-VARIANTS.md §8.11).
                let untouched = base_chars.get(i) == Some(&*b) && crate::standalone::is_combined(b);
                let slot = if untouched {
                    by_name.filter(|&k| c2_formats::mee::menu_slot(Some(b), b) == Some(k))
                } else {
                    by_name
                };
                // The menu owns selection identity; callNo in a loose
                // add-on may still name a slot in its source game.
                // An add-on character answering a slot of its own game
                // that is another source's licence here (its menu entry
                // was not added at that number, `menu_merge`): no slot,
                // never another game's licence (C1).
                let foreign = slot.is_none()
                    && owner.get(&i).is_some_and(|m| {
                        c2_formats::mee::menu_slot(Some(b), b).is_some_and(|k| {
                            let out = k < roster.huntables.len() && !menu_plan.keeps_slot(m, k);
                            if out {
                                notes.push(format!(
                                    "`{m}`: '{}' answers its game's huntable slot {}, another source's licence here: no menu slot (roaming)",
                                    id.as_deref().unwrap_or("?"),
                                    k + 1
                                ));
                            }
                            out
                        })
                    });
                if slot.is_some()
                    || foreign
                    || id.as_ref().is_some_and(|id| loose_additions.contains(id))
                {
                    b.entries
                        .retain(|e| !e.key.eq_ignore_ascii_case("menuSlot"));
                    b.entries.push(c2_formats::res_txt::Entry {
                        key: "menuSlot".into(),
                        value: slot.map_or_else(|| "-1".into(), |n| n.to_string()),
                    });
                }
                // Original-engine characters in a mixed pack retain
                // their original AI and fixed animation layout, whichever
                // layer they came from (a standalone's stock replacements
                // over a Modder's Edition base too).
                let original_ai = b
                    .get(&["ai"])
                    .and_then(|v| v.trim().parse::<i32>().ok())
                    .is_some_and(|ai| (1..=18).contains(&ai))
                    // An APK base's extra animal: an AI number past the PC's
                    // (19..), the kind it plays as in `runsAs`. The dialect
                    // reads that number as one of its own, with no gait.
                    || b.get(&["runsAs"]).is_some() && !crate::loose::has_anims(b);
                let marked = b
                    .entries
                    .iter()
                    .any(|e| e.key.eq_ignore_ascii_case("nativeAI"));
                if (native_base || dialect && original_ai) && !marked && !crate::loose::has_anims(b)
                {
                    b.entries.push(c2_formats::res_txt::Entry {
                        key: "nativeAI".into(),
                        value: "TRUE".into(),
                    });
                }
            }
        }
        let mut mem = MemBackend::new();
        mem.insert(&path, m.res.write().into_bytes());
        vfs.push("(merged _MENU.TXT)", Box::new(mem));
        merged_menu = Some(m.res);
    }
    if let Some((path, data)) = hunter {
        let mut mem = MemBackend::new();
        mem.insert(&path, data);
        vfs.push("(merged hunter)", Box::new(mem));
    }
    crate::weapon_merge::check(&merged, merged_menu.as_ref(), &vfs, &mut notes);
    if !opts.variants.is_empty() {
        crate::variants::finish(
            &opts.variants,
            &opts.residents,
            &variant_members,
            &mut merged.res,
            &mut vfs,
        )?;
        notes.push(format!(
            "{} explicit variant group(s); private assets and VARIANTS.TOML generated",
            opts.variants.len()
        ));
    }
    if !unlisted_weapons.is_empty() {
        if let Some(s) = merged
            .res
            .sections
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case("weapons"))
        {
            s.blocks.extend(unlisted_weapons);
        }
    }
    if merged.res != full_res {
        let mut mem = MemBackend::new();
        mem.insert("HUNTDAT/_RES.TXT", merged.res.write().into_bytes());
        vfs.push("(merged _RES.TXT)", Box::new(mem));
    }
    if let Some(l) = crate::standalone::spawn_layer(&vfs)? {
        vfs.push(crate::standalone::SPAWN_LAYER, Box::new(l));
    }
    for (target, name, diff) in &opts.patches {
        let path = if key(target).starts_with("huntdat/") {
            target.clone()
        } else {
            format!("HUNTDAT/{target}")
        };
        let text = String::from_utf8_lossy(&vfs.read(&path)?).into_owned();
        let patched = crate::patch::apply(&text, diff)
            .map_err(|e| ModError::Recipe(format!("patch {name} on {path}: {e}")))?;
        let spelled = vfs.resolve(&path).map_or(path.clone(), |r| r.path.clone());
        let mut mem = MemBackend::new();
        mem.insert(&spelled, patched.into_bytes());
        vfs.push(format!("(patch {name})"), Box::new(mem));
        notes.push(format!("patch `{name}` applied to `{spelled}`"));
    }
    Ok(Pack {
        vfs,
        vanilla_res: full_res,
        merged,
        bases: n_bases,
        mods,
        notes,
        tables,
    })
}

impl Pack {
    fn is_mod_layer(&self, l: usize) -> bool {
        l >= self.bases && l < self.bases + self.mods.len()
    }

    /// Files more than one mod provides: (path, mods in load order).
    pub fn file_conflicts(&self) -> Vec<(String, Vec<String>)> {
        let layers = self.vfs.layers();
        self.vfs
            .files()
            .filter_map(|(_, r)| {
                let mods: Vec<String> = r
                    .providers
                    .iter()
                    .filter(|&&l| self.is_mod_layer(l))
                    .map(|&l| layers[l].name.clone())
                    .collect();
                (mods.len() > 1).then(|| (r.path.clone(), mods))
            })
            .collect()
    }

    /// The human-readable merge report (Markdown).
    pub fn report(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "# Merge report\n");
        let _ = writeln!(s, "## Load order\n");
        let layers = self.vfs.layers();
        for (i, l) in layers.iter().take(self.bases).enumerate() {
            let _ = writeln!(s, "{i}. {}", l.name);
        }
        for (i, m) in self.mods.iter().enumerate() {
            let info = &m.manifest.info;
            let _ = writeln!(
                s,
                "{}. `{}` — {}{}{} ({} file{}, {} identical to vanilla skipped{})",
                i + self.bases,
                info.id,
                info.name,
                if info.version.is_empty() {
                    String::new()
                } else {
                    format!(" {}", info.version)
                },
                if info.source_url.is_empty() {
                    String::new()
                } else {
                    format!(" <{}>", info.source_url)
                },
                m.files.len(),
                if m.files.len() == 1 { "" } else { "s" },
                m.identical,
                if m.inferred {
                    ", manifest inferred"
                } else {
                    ""
                },
            );
        }
        let conflicts = self.file_conflicts();
        let _ = writeln!(s, "\n## Conflicts\n");
        if conflicts.is_empty() && self.merged.conflicts.is_empty() {
            let _ = writeln!(s, "None.");
        }
        for (p, mods) in &conflicts {
            let _ = writeln!(
                s,
                "- file `{p}`: {} — `{}` wins (last loaded)",
                mods.join(", "),
                mods.last().map_or("", String::as_str)
            );
        }
        for c in &self.merged.conflicts {
            let _ = writeln!(
                s,
                "- `_RES.TXT` {} {}: {} — `{}` wins (last loaded)",
                c.section,
                c.what,
                c.mods.join(", "),
                c.mods.last().map_or("", String::as_str)
            );
        }
        if !self.notes.is_empty() {
            let _ = writeln!(s, "\n## Decisions\n");
            for n in &self.notes {
                let _ = writeln!(s, "- {n}");
            }
        }
        let _ = writeln!(s, "\n## `_RES.TXT` changes\n");
        if self.merged.applied.is_empty() {
            let _ = writeln!(s, "None (vanilla `_RES.TXT`).");
        }
        for (m, c) in &self.merged.applied {
            let _ = writeln!(s, "- `{m}`: {}", c.describe(&self.vanilla_res));
        }
        let _ = writeln!(s, "\n## Files from mods\n");
        let layers = self.vfs.layers();
        let mut any = false;
        for (_, r) in self.vfs.files() {
            if !self.is_mod_layer(r.layer) {
                continue;
            }
            any = true;
            let how = if r.providers.first().is_some_and(|&l| l < self.bases) {
                "replaces vanilla"
            } else {
                "new"
            };
            let _ = writeln!(s, "- `{}` ← `{}` ({how})", r.path, layers[r.layer].name);
        }
        if !any {
            let _ = writeln!(s, "None.");
        }
        s
    }
}

/// Links (or copies) a file into the pack.
fn place(src: &Path, dst: &Path) -> Result<(), ModError> {
    #[cfg(unix)]
    if std::os::unix::fs::symlink(src, dst).is_ok() {
        return Ok(());
    }
    if std::fs::hard_link(src, dst).is_ok() {
        return Ok(());
    }
    std::fs::copy(src, dst).map(|_| ()).map_err(io(dst))
}

/// Default cap on the uncompressed bytes a pack may read from archives (and
/// generate): 8 GiB, the same cap the launcher puts on unpacking add-ons.
/// A small zip can expand to far more than it weighs; each entry is capped
/// on its own (`c2_vfs` zip layer), this caps their sum. Change it per call
/// with [`materialize_with_budget`].
pub const DEFAULT_PACK_BUDGET: u64 = 8 * 1024 * 1024 * 1024;

/// Running total of bytes read for one pass over a pack's files that have no
/// path on disk (archive entries, generated files).
struct Spent {
    limit: u64,
    used: u64,
}

impl Spent {
    fn new(limit: u64) -> Self {
        Self { limit, used: 0 }
    }

    /// Reads `path`, failing as soon as the total passes the limit.
    fn read(&mut self, pack: &Pack, path: &str) -> Result<Vec<u8>, ModError> {
        let data = pack.vfs.read(path)?;
        self.used = self.used.saturating_add(data.len() as u64);
        if self.used > self.limit {
            return Err(ModError::PackTooLarge { limit: self.limit });
        }
        Ok(data)
    }
}

/// Records the inputs a written pack was built from (see [`pack_key`]).
pub const KEY_FILE: &str = ".c2rs-pack-key";

/// What a pack is built from: every file's path with its size and time
/// (generated files: their bytes), and the merge report (which holds the
/// balance and the add-on decisions). A folder whose key matches is current.
fn pack_key(pack: &Pack, budget: u64) -> Result<String, ModError> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut spent = Spent::new(budget);
    for (path, _) in pack.vfs.files() {
        h.update(path.as_bytes());
        h.update([0]);
        match pack.vfs.disk_path(path) {
            Some(src) => {
                let m = std::fs::metadata(&src).map_err(io(&src))?;
                h.update(m.len().to_le_bytes());
                let t = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                h.update(t.to_le_bytes());
            }
            None => h.update(Sha256::digest(spent.read(pack, path)?)),
        }
    }
    h.update(pack.report().as_bytes());
    Ok(crate::recipe::hex_lower(&h.finalize()))
}

/// Where a pack is written before it replaces `out`: beside it.
pub(crate) fn staging_dir(out: &Path) -> PathBuf {
    let mut s = out.as_os_str().to_owned();
    s.push(".partial");
    PathBuf::from(s)
}

/// Writes the pack to `out`: every visible file linked (or copied) from its
/// layer, generated files written, plus the merge report. `out` must be
/// empty, missing, or an earlier pack (which is replaced).
///
/// An earlier pack built from the same inputs is kept as it is (copying a
/// large game again on every launch is slow, on a phone very slow). The pack
/// is written beside `out` and swapped in only when complete, so an
/// interrupted copy never leaves a folder that a later run refuses.
pub fn materialize(pack: &Pack, out: &Path) -> Result<(), ModError> {
    materialize_with_budget(pack, out, DEFAULT_PACK_BUDGET)
}

/// [`materialize`] with a cap on the total uncompressed bytes read from
/// archives (and generated), instead of [`DEFAULT_PACK_BUDGET`]. Over it,
/// this fails before anything is written and an earlier pack at `out` stays.
pub fn materialize_with_budget(pack: &Pack, out: &Path, budget: u64) -> Result<(), ModError> {
    // Check every backend's original path before touching an existing pack.
    for (_, file) in pack.vfs.files() {
        if !c2_vfs::is_safe_relative_path(&file.path) {
            return Err(ModError::Vfs(c2_vfs::VfsError::InvalidPack {
                path: file.path.clone(),
                reason: "unsafe output path".into(),
            }));
        }
    }
    let key = pack_key(pack, budget)?;
    let current = out.join(PACK_MARKER).is_file()
        && std::fs::read_to_string(out.join(KEY_FILE)).is_ok_and(|k| k.trim() == key);
    if current {
        return Ok(());
    }
    if out.exists() {
        let empty = std::fs::read_dir(out).map_err(io(out))?.next().is_none();
        if !empty && !out.join(PACK_MARKER).exists() {
            return Err(ModError::NotAPack(out.to_path_buf()));
        }
    }
    let stage = staging_dir(out);
    if stage.exists() {
        std::fs::remove_dir_all(&stage).map_err(io(&stage))?;
    }
    std::fs::create_dir_all(&stage).map_err(io(&stage))?;
    let mut spent = Spent::new(budget);
    for (_, r) in pack.vfs.files() {
        let dst = stage.join(&r.path);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(io(parent))?;
        }
        match pack.vfs.disk_path(&r.path) {
            Some(src) => {
                let src = std::fs::canonicalize(&src).map_err(io(&src))?;
                place(&src, &dst)?;
            }
            None => match spent.read(pack, &r.path) {
                Ok(data) => std::fs::write(&dst, data).map_err(io(&dst))?,
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&stage);
                    return Err(e);
                }
            },
        }
    }
    std::fs::write(stage.join(REPORT_FILE), pack.report()).map_err(io(&stage))?;
    std::fs::write(stage.join(KEY_FILE), &key).map_err(io(&stage))?;
    std::fs::write(stage.join(PACK_MARKER), "built by c2rs\n").map_err(io(&stage))?;
    if out.exists() {
        std::fs::remove_dir_all(out).map_err(io(out))?;
    }
    std::fs::rename(&stage, out).map_err(io(out))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pack of one zip layer holding `n` entries of `size` dummy bytes.
    fn zip_pack(dir: &Path, n: usize, size: usize) -> Pack {
        use std::io::Write;
        let zp = dir.join("m.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zp).unwrap());
        for i in 0..n {
            w.start_file(
                format!("HUNTDAT/f{i}.bin"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            w.write_all(&vec![7u8; size]).unwrap();
        }
        w.finish().unwrap();
        let mut vfs = Vfs::new();
        vfs.push("zip", Box::new(ZipBackend::new(&zp, "").unwrap()));
        Pack {
            vfs,
            vanilla_res: ResTxt::default(),
            merged: merge(&ResTxt::default(), &[]),
            bases: 1,
            mods: Vec::new(),
            notes: Vec::new(),
            tables: Default::default(),
        }
    }

    #[test]
    fn a_zip_over_the_budget_fails_and_leaves_the_old_pack() {
        let dir = std::env::temp_dir().join(format!("c2rs-budget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join(PACK_MARKER), "old\n").unwrap();
        std::fs::write(out.join("keep.txt"), "old").unwrap();
        let pack = zip_pack(&dir, 4, 1000);
        let r = materialize_with_budget(&pack, &out, 3000);
        assert!(
            matches!(r, Err(ModError::PackTooLarge { limit: 3000 })),
            "{r:?}"
        );
        assert_eq!(
            std::fs::read_to_string(out.join("keep.txt")).unwrap(),
            "old"
        );
        assert!(!staging_dir(&out).exists());
        // No output folder when there was none.
        let fresh = dir.join("fresh");
        assert!(materialize_with_budget(&pack, &fresh, 3000).is_err());
        assert!(!fresh.exists() && !staging_dir(&fresh).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_zip_within_the_budget_still_builds() {
        let dir = std::env::temp_dir().join(format!("c2rs-budget-ok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pack = zip_pack(&dir, 4, 1000);
        let out = dir.join("out");
        materialize_with_budget(&pack, &out, 4000).unwrap();
        assert!(out.join("HUNTDAT/f0.bin").is_file());
        materialize(&pack, &dir.join("out2")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_of_add_ons_is_its_add_ons_but_versions_are_one() {
        let root = std::env::temp_dir().join(format!("c2rs-expand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let addon = |p: &Path| {
            std::fs::create_dir_all(p).unwrap();
            std::fs::write(p.join("x.car"), b"").unwrap();
        };
        // A collection: three add-ons, no files of its own.
        let all = root.join("all");
        for n in ["A", "B", "C"] {
            addon(&all.join(n).join("inner"));
        }
        let got = expand_addons(&all);
        assert_eq!(got.len(), 3);
        // A list of links beside them is a note, not an add-on's own file;
        // a text with an entry is.
        std::fs::write(
            all.join("links.txt"),
            b"link: https://example.com\nname: A\n",
        )
        .unwrap();
        // An APK import's settings file beside its add-ons, too.
        std::fs::write(all.join("mobile-values.toml"), b"[[animals]]\n").unwrap();
        assert_eq!(expand_addons(&all).len(), 3);
        std::fs::write(all.join("entry.txt"), b"{\n name = 'X'\n ai = 12\n}\n").unwrap();
        assert_eq!(expand_addons(&all), std::slice::from_ref(&all));
        // One add-on with two versions: itself.
        let one = root.join("one");
        addon(&one.join("Thing MEE"));
        addon(&one.join("Thing Legacy"));
        assert_eq!(expand_addons(&one), std::slice::from_ref(&one));
        // A plain add-on: itself.
        let plain = root.join("plain");
        addon(&plain);
        assert_eq!(expand_addons(&plain), std::slice::from_ref(&plain));
        let _ = std::fs::remove_dir_all(&root);
    }
}
