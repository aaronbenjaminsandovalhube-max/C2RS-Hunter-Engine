//! Putting a build on the card without risking what is there.
//!
//! 1. [`plan`]: check the file list, and find which files differ from what is
//!    installed and whether they fit on the card.
//! 2. The download gathers them in `c2rs-download/` beside their places, each
//!    renamed to `<name>.ok` only once its hash matches. A stopped download
//!    leaves its parts there and continues from them.
//! 3. [`commit`]: check the whole replacement, write a list of the moves to
//!    make (`COMMIT`), then make them. Until that list is written, the
//!    installed game is untouched; after it, [`recover`] finishes the moves if
//!    the power goes. Saves are not among a build's files, so none is touched.

use alloc::{
    collections::BTreeSet,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::Write as _;

use c2_net::lan::{is_safe_path, FileCheck};
use c2_net::PackIdentity;

use super::pairing::{hex, read_small};
use super::remote::{file_len, Build, Fail, RemoteFile, MAX_FILES};
use super::target::{info_value, join, pack_info, Target, STAGE};
use super::{Card, Kind};

/// Card space to leave free beyond the files themselves.
const MARGIN: u64 = 4 << 20;
/// FAT32's largest file.
const MAX_FILE: u64 = u32::MAX as u64;
const MAX_LIST: usize = 4 << 20;
const JOURNAL: &str = "COMMIT";
const DELETED: &str = "DELETED";
const HEADER: &str = "c2rs-install 1";

/// Long work on the card, shown to the player as it goes.
pub(crate) trait Work {
    fn card(&mut self) -> &mut dyn Card;
    /// `done` of `total` bytes of `what`; `false` to stop.
    fn step(&mut self, what: &str, done: u64, total: u64) -> bool;
}

/// A file to download.
#[derive(Debug)]
pub(crate) struct Fetch {
    /// Its number in the launcher's list.
    pub number: u32,
    pub size: u64,
    pub sha256: [u8; 32],
    /// Its name in the download folder, from its hash and path, so a part is
    /// only continued with the same file.
    name: String,
}

impl Fetch {
    pub fn part(&self, stage: &str) -> String {
        join(stage, &format!("{}.part", self.name))
    }

    pub fn ready(&self, stage: &str) -> String {
        join(stage, &format!("{}.ok", self.name))
    }
}

#[derive(Debug)]
struct Move {
    name: String,
    size: u64,
    /// Relative to the build's folder.
    path: String,
}

#[derive(Debug)]
pub(crate) struct Plan {
    base: String,
    pub stage: String,
    pub fetch: Vec<Fetch>,
    /// What the files to fetch come to, and how much of it is already here.
    pub bytes: u64,
    pub have: u64,
    /// What an earlier try downloaded whole, which is not fetched again.
    pub ready: u64,
    /// The build's file paths, as listed.
    paths: Vec<String>,
    moves: Vec<Move>,
    deletes: Vec<String>,
}

fn staged_name(file: &RemoteFile) -> String {
    // FNV-1a: two files with the same content still get their own names.
    let path = file.path.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    let mut name = String::new();
    hex(&mut name, &file.sha256[..8]);
    let _ = write!(name, "{path:08x}");
    name
}

/// Refuses a list that could not be written to a card as it stands, or that
/// holds a file this kind of build has no business writing.
fn check_list(target: &Target, build: &Build, files: &[RemoteFile]) -> Result<(), Fail> {
    let bad = |what: String| Err(Fail::Unusable(what));
    if files.is_empty() || files.len() > MAX_FILES {
        return bad("an impossible file list".into());
    }
    // The card does not tell upper case from lower.
    let mut seen = BTreeSet::new();
    for f in files {
        if !is_safe_path(&f.path) || !target.accepts(build, &f.path) {
            return bad(format!("it names a file it may not write: {}", f.path));
        }
        if f.size > MAX_FILE {
            return bad(format!("{} is too large for the card", f.path));
        }
        if !seen.insert(f.path.to_ascii_lowercase()) {
            return bad(format!("{} is listed twice", f.path));
        }
    }
    for path in &seen {
        if path
            .match_indices('/')
            .any(|(i, _)| seen.contains(&path[..i]))
        {
            return bad(format!("{path} is both a file and a folder"));
        }
    }
    let has = |name: &str| seen.contains(&name.to_ascii_lowercase());
    let whole = match target {
        Target::N3ds { .. } | Target::App(_) => files.len() == 1,
        Target::WiiU { .. } => has("INFO.TXT") && has("FILES.TXT"),
        Target::Android => {
            files.iter().any(|f| f.path == "game/C2RS/INFO.TXT")
                && files.iter().any(|f| f.path.starts_with("game/HUNTDAT/"))
        }
    };
    if !whole {
        return bad("the build is incomplete".into());
    }
    Ok(())
}

/// Every file under `top`, relative to `base`.
fn walk(card: &mut dyn Card, base: &str, top: &str) -> Result<BTreeSet<String>, Fail> {
    let mut found = BTreeSet::new();
    let mut folders = alloc::vec![top.to_string()];
    while let Some(folder) = folders.pop() {
        for (name, is_folder) in card.list(&join(base, &folder)).map_err(Fail::card)? {
            let path = join(&folder, &name);
            if is_folder {
                folders.push(path);
            } else {
                found.insert(path);
            }
            if found.len() + folders.len() > 4 * MAX_FILES {
                return Err(Fail::Card(format!("too many files in {top}")));
            }
        }
    }
    Ok(found)
}

fn matches(
    w: &mut dyn Work,
    path: &str,
    file: &RemoteFile,
    buf: &mut [u8],
    (done, total): (u64, u64),
) -> Result<bool, Fail> {
    let mut check = FileCheck::new();
    while check.len() < file.size {
        let n = w
            .card()
            .read_at(path, check.len(), buf)
            .map_err(Fail::card)?;
        if n == 0 {
            break;
        }
        check.update(&buf[..n.min(buf.len())]);
        if !w.step(
            "Comparing with what is installed",
            done + check.len(),
            total,
        ) {
            return Err(Fail::Cancelled);
        }
    }
    Ok(check.matches(file.size, &file.sha256))
}

/// What has to happen to install `build`, whose files are `files`.
pub(crate) fn plan(
    w: &mut dyn Work,
    target: &Target,
    build: &Build,
    files: &[RemoteFile],
    buf: &mut [u8],
) -> Result<Plan, Fail> {
    check_list(target, build, files)?;
    // An install that stopped half way through its moves is finished first.
    recover(w.card(), target).map_err(Fail::card)?;
    target.check_place(w.card(), build).map_err(Fail::card)?;
    let base = target.base(build);
    let stage = join(&base, STAGE);
    // On Android the whole `game/` folder is the build's: files it no longer
    // has are removed.
    let old = match target {
        Target::Android => walk(w.card(), &base, "game")?,
        _ => BTreeSet::new(),
    };
    let new: BTreeSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    let mut deletes: Vec<String> = old
        .iter()
        .filter(|p| !new.contains(p.as_str()) && !p.contains(['\n', '\r']))
        .cloned()
        .collect();
    if *target == Target::Android {
        for extra in ["balance.toml", "offer-survival", "offer-multiplayer"] {
            if !new.contains(extra) && file_exists(w.card(), &join(&base, extra))? {
                deletes.push(extra.into());
            }
        }
    }
    let mut plan = Plan {
        base,
        stage,
        fetch: Vec::new(),
        bytes: 0,
        have: 0,
        ready: 0,
        paths: files.iter().map(|f| f.path.clone()).collect(),
        moves: Vec::new(),
        deletes,
    };
    let info = target.info_file();
    let is_info = |p: &str| info.is_some_and(|i| p.eq_ignore_ascii_case(i));
    let total: u64 = files.iter().map(|f| f.size).sum();
    let mut done = 0;
    let mut names = BTreeSet::new();
    let mut last = None;
    for (number, file) in files.iter().enumerate() {
        done += file.size;
        if !w.step("Comparing with what is installed", done - file.size, total) {
            return Err(Fail::Cancelled);
        }
        if target.keeps_app_file(w.card(), build, &file.path) {
            continue;
        }
        let dest = join(&plan.base, &file.path);
        check_folders(w.card(), &plan, &file.path)?;
        let kind = w.card().kind(&dest).map_err(Fail::card)?;
        if kind == Kind::Folder {
            return Err(Fail::Card(format!("{dest} is a folder")));
        }
        // What says the build is installed is always written again, last.
        let same_name = *target != Target::Android
            || old.contains(&file.path)
            || !file.path.starts_with("game/");
        if !is_info(&file.path)
            && same_name
            && kind == Kind::File(file.size)
            && matches(w, &dest, file, buf, (done - file.size, total))?
        {
            continue;
        }
        let name = staged_name(file);
        names.insert(name.clone());
        let step = Move {
            name: name.clone(),
            size: file.size,
            path: file.path.clone(),
        };
        if is_info(&file.path) {
            last = Some(step);
        } else {
            plan.moves.push(step);
        }
        let fetch = Fetch {
            number: number as u32,
            size: file.size,
            sha256: file.sha256,
            name,
        };
        // Already downloaded and checked by an earlier try.
        if w.card()
            .kind(&fetch.ready(&plan.stage))
            .map_err(Fail::card)?
            == Kind::File(file.size)
        {
            plan.ready += file.size;
            continue;
        }
        let part = fetch.part(&plan.stage);
        let mut have = file_len(w.card().kind(&part).map_err(Fail::card)?);
        if have > file.size {
            w.card().remove(&part).map_err(Fail::card)?;
            have = 0;
        }
        plan.bytes += file.size;
        plan.have += have;
        plan.fetch.push(fetch);
    }
    plan.moves.extend(last);
    discard_others(w.card(), &plan.stage, &names)?;
    let need = (plan.bytes - plan.have).saturating_add(MARGIN);
    if let Some(free) = w.card().free() {
        if !plan.fetch.is_empty() && free < need {
            return Err(Fail::Space { need, free });
        }
    }
    w.card().make_dir(&plan.stage).map_err(Fail::card)?;
    Ok(plan)
}

fn file_exists(card: &mut dyn Card, path: &str) -> Result<bool, Fail> {
    Ok(matches!(
        card.kind(path).map_err(Fail::card)?,
        Kind::File(_)
    ))
}

/// A file where `path` needs a folder would stop the moves half way.
fn check_folders(card: &mut dyn Card, plan: &Plan, path: &str) -> Result<(), Fail> {
    for (i, _) in path.match_indices('/') {
        let folder = &path[..i];
        let full = join(&plan.base, folder);
        if file_exists(card, &full)? && !plan.deletes.iter().any(|d| d == folder) {
            return Err(Fail::Card(format!("{full} is a file")));
        }
    }
    Ok(())
}

/// Parts of other builds left in the download folder.
fn discard_others(card: &mut dyn Card, stage: &str, keep: &BTreeSet<String>) -> Result<(), Fail> {
    for (name, folder) in card.list(stage).map_err(Fail::card)? {
        let stem = name.split('.').next().unwrap_or("");
        if !folder && !keep.contains(stem) {
            card.remove(&join(stage, &name)).map_err(Fail::card)?;
        }
    }
    Ok(())
}

impl Plan {
    /// Where the new version of `path` is now: downloaded, or already in
    /// place because it did not change.
    fn new_version(&self, path: &str) -> Option<String> {
        if let Some(m) = self
            .moves
            .iter()
            .find(|m| m.path.eq_ignore_ascii_case(path))
        {
            return Some(join(&self.stage, &format!("{}.ok", m.name)));
        }
        self.paths
            .iter()
            .find(|p| p.eq_ignore_ascii_case(path))
            .map(|p| join(&self.base, p))
    }

    /// Whether the whole replacement is there and is the build it claims.
    fn verify(&self, card: &mut dyn Card, target: &Target, build: &Build) -> Result<(), String> {
        for m in &self.moves {
            let ready = join(&self.stage, &format!("{}.ok", m.name));
            if card.kind(&ready)? != Kind::File(m.size) {
                return Err(format!("{} did not arrive", m.path));
            }
        }
        let same = |info: &str| {
            if build
                .identity
                .is_some_and(|wanted| PackIdentity::parse(info) != Some(wanted))
                || info_value(info, "areas").is_some_and(|a| a != build.areas)
            {
                Err(String::from("it is not the build that was listed"))
            } else {
                Ok(())
            }
        };
        let read = |card: &mut dyn Card, path: &str| {
            self.new_version(path)
                .and_then(|at| read_small(card, &at, MAX_LIST))
                .ok_or_else(|| format!("{path} cannot be read"))
        };
        match target {
            Target::N3ds {
                new_model,
                oldest,
                newest,
                ..
            } => {
                // An unchanged pack has no move and was compared whole.
                let Some(path) = self.paths.first().and_then(|p| self.new_version(p)) else {
                    return Err("no pack".into());
                };
                let info = pack_info(card, &path)?;
                let version = info_value(&info, "pack").and_then(|v| v.parse::<u32>().ok());
                if !version.is_some_and(|v| (*oldest..=*newest).contains(&v)) {
                    return Err(format!("this app reads pack versions {oldest} to {newest}"));
                }
                if !new_model && info_value(&info, "target") == Some("n3ds") {
                    return Err("the pack is for the New 3DS only".into());
                }
                same(&info)
            }
            Target::WiiU { .. } => {
                let info = read(card, "INFO.TXT")?;
                if info_value(&info, "wiiu").is_none() {
                    return Err("it is not a Wii U install".into());
                }
                let listed: BTreeSet<String> =
                    self.paths.iter().map(|p| p.to_ascii_lowercase()).collect();
                let files = read(card, "FILES.TXT")?;
                let missing = files
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty() && !listed.contains(&l.to_ascii_lowercase()));
                if let Some(missing) = missing {
                    return Err(format!("{missing} is missing"));
                }
                same(&info)
            }
            Target::Android => same(&read(card, "game/C2RS/INFO.TXT")?),
            Target::App(app) => {
                let path = self.new_version(&app.staged_name()).ok_or("no app")?;
                app.check(card, &path)
            }
        }
    }

    fn journal(&self) -> String {
        let mut out = format!("{HEADER}\n");
        for d in &self.deletes {
            let _ = writeln!(out, "D {d}");
        }
        for m in &self.moves {
            let _ = writeln!(out, "M {} {} {}", m.name, m.size, m.path);
        }
        out
    }
}

/// Checks the downloaded build and puts it in place.
pub(crate) fn commit(
    card: &mut dyn Card,
    target: &Target,
    build: &Build,
    plan: &Plan,
) -> Result<(), Fail> {
    if let Err(e) = plan.verify(card, target, build) {
        // What arrived is not usable, so the next try starts again.
        let _ = discard_others(card, &plan.stage, &BTreeSet::new());
        return Err(Fail::Unusable(e));
    }
    if plan.moves.is_empty() && plan.deletes.is_empty() {
        let _ = card.remove(&plan.stage);
        return Ok(());
    }
    let temp = join(&plan.stage, "COMMIT.new");
    card.create(&temp, false).map_err(Fail::card)?;
    let written = card.write(plan.journal().as_bytes());
    card.close().and(written).map_err(Fail::card)?;
    let _ = card.remove(&join(&plan.stage, DELETED));
    card.rename(&temp, &join(&plan.stage, JOURNAL))
        .map_err(Fail::card)?;
    apply(card, &plan.base).map_err(Fail::card)
}

/// A path from the journal stays inside the build's folder.
fn inside(path: &str) -> bool {
    path.split('/')
        .all(|part| !matches!(part, "" | "." | "..") && !part.contains('\\'))
}

/// Makes the moves a `COMMIT` list names. It can be run again after stopping
/// anywhere.
fn apply(card: &mut dyn Card, base: &str) -> Result<(), String> {
    let stage = join(base, STAGE);
    let journal = join(&stage, JOURNAL);
    let list = read_small(card, &journal, MAX_LIST)
        .filter(|l| l.lines().next() == Some(HEADER))
        .ok_or_else(|| format!("{journal} cannot be read"))?;
    let damaged = || format!("{journal} is damaged");
    // Removals are all made first, and once: a build may have the same file
    // under a name that differs only in case.
    let marker = join(&stage, DELETED);
    if card.kind(&marker)? == Kind::Nothing {
        for path in list.lines().filter_map(|l| l.strip_prefix("D ")) {
            if !inside(path) {
                return Err(damaged());
            }
            card.remove(&join(base, path))?;
            // Folders left empty go too.
            let mut folder = path;
            while let Some((parent, _)) = folder.rsplit_once('/') {
                let full = join(base, parent);
                if !card.list(&full)?.is_empty() || card.remove(&full).is_err() {
                    break;
                }
                folder = parent;
            }
        }
        card.create(&marker, false)?;
        card.close()?;
    }
    let moves: Vec<(String, u64, &str)> = list
        .lines()
        .filter_map(|l| l.strip_prefix("M "))
        .map(|l| {
            let mut parts = l.splitn(3, ' ');
            let name = parts
                .next()
                .filter(|n| n.bytes().all(|b| b.is_ascii_hexdigit()));
            let size = parts.next().and_then(|s| s.parse().ok());
            let path = parts.next().filter(|p| inside(p));
            match (name, size, path) {
                (Some(n), Some(s), Some(p)) => Ok((join(&stage, &format!("{n}.ok")), s, p)),
                _ => Err(damaged()),
            }
        })
        .collect::<Result<_, _>>()?;
    // The last move is the file that says what is installed: take the old one
    // away first, so that nothing looks complete while the others move.
    if let Some((ready, _, path)) = moves.last() {
        if card.kind(ready)? != Kind::Nothing {
            card.remove(&join(base, path))?;
        }
    }
    for (ready, size, path) in &moves {
        let dest = join(base, path);
        if card.kind(ready)? == Kind::Nothing {
            if card.kind(&dest)? != Kind::File(*size) {
                return Err(format!("{dest} was lost; download the build again"));
            }
            continue;
        }
        if let Some((folder, _)) = dest.rsplit_once('/') {
            card.make_dir(folder)?;
        }
        card.remove(&dest)?;
        card.rename(ready, &dest)?;
    }
    card.remove(&journal)?;
    for (name, folder) in card.list(&stage)? {
        if !folder {
            card.remove(&join(&stage, &name))?;
        }
    }
    let _ = card.remove(&stage);
    Ok(())
}

/// Finishes an install that stopped while moving files into place. An app
/// calls this before it looks for its game.
pub fn recover(card: &mut dyn Card, target: &Target) -> Result<(), String> {
    let bases: Vec<String> = match target {
        Target::N3ds { dir, .. } => alloc::vec![dir.clone()],
        Target::Android => alloc::vec![String::new()],
        Target::App(app) => alloc::vec![app.work()],
        Target::WiiU { .. } => card
            .list("wiiu/apps")?
            .into_iter()
            .filter(|(_, folder)| *folder)
            .map(|(name, _)| format!("wiiu/apps/{name}"))
            .collect(),
    };
    for base in bases {
        let journal = join(&join(&base, STAGE), JOURNAL);
        if matches!(card.kind(&journal)?, Kind::File(_)) {
            apply(card, &base)?;
        }
    }
    Ok(())
}
