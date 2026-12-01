//! Recovery copies: where a hunt that could not be saved goes before it would
//! be dropped (as the game closes, or the console gives up its card).
//!
//! A folder holds numbered copies: `0007-trophy00.sav`, `0007-trophy00.rec`
//! and `0007.txt`, which names the hunter and where each file belongs, with
//! `index.txt` listing them oldest first. A copy only takes names nothing
//! has, each file is written beside itself and renamed into place
//! (`save_file::replace`), and the oldest go once there are more than
//! [`KEEP`]. Nothing here restores one: an old copy must never take the place
//! of newer progress, so that is left to the player (`docs/PLAYING.md`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use c2_formats::sav::{self, Save};

use crate::record::Record;
use crate::save_file::{self, Disk};

/// Complete copies a folder keeps.
pub const KEEP: usize = 10;
const INDEX: &str = "index.txt";
/// The last number a copy can have.
const LAST: u32 = 9999;

/// The record a copy holds.
#[derive(Debug, Clone, Copy)]
pub enum RecordCopy<'a> {
    /// The record as it would have been.
    Whole(&'a Record),
    /// Only the lines that waited: the record they belong to can't be read.
    LinesOnly(&'a Record),
}

/// A hunter's unsaved writes, as a copy keeps them.
#[derive(Debug)]
pub struct Unsaved<'a> {
    /// The save and the record as the game names them: the copy's files are
    /// named for them, and its text says that is where they belong.
    pub sav: &'a str,
    pub rec: &'a str,
    /// The save that waited (none: only the record's lines did).
    pub room: Option<&'a Save>,
    pub record: Option<RecordCopy<'a>>,
    /// The hunter's save as far as known, to say whose the copy is.
    pub hunter: Option<&'a Save>,
    /// What else the player should know before using it.
    pub note: Option<&'a str>,
}

/// A console's places, in the order tried: the card's `c2rs-recovery/APP/`,
/// which is outside the app's folder (so what is wrong with that folder, or
/// rebuilding it, doesn't reach it), then `recovery/` in the app's folder, if
/// the card's root can't be written. `root`: the card's own prefix; `own`:
/// the app folder's.
pub fn card_places(root: &str, own: &str, app: &str) -> [String; 2] {
    [
        format!("{root}c2rs-recovery/{app}/"),
        format!("{own}recovery/"),
    ]
}

/// Writes a copy into the first of `dirs` (each ending in its separator) that
/// takes all of it. Returns the copy's text file, or why none did.
pub fn keep(disk: &mut dyn Disk, dirs: &[String], unsaved: &Unsaved) -> Result<String, String> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut belongs: Vec<(String, String)> = Vec::new();
    let mut add = |name: String, bytes: Vec<u8>, said: String| {
        belongs.push((name.clone(), said));
        files.push((name, bytes));
    };
    if let Some(room) = unsaved.room {
        let name = file_name(unsaved.sav).to_string();
        add(name, sav::write(room), format!(" -> {}", unsaved.sav));
    }
    let name = file_name(unsaved.rec).to_string();
    match unsaved.record {
        Some(RecordCopy::Whole(r)) => {
            add(name, r.write().into_bytes(), format!(" -> {}", unsaved.rec));
        }
        Some(RecordCopy::LinesOnly(r)) => {
            let text = r.write();
            // Without an empty best wave, the lines can be added by hand.
            let text = text.strip_prefix("best_wave\t0\n").unwrap_or(&text);
            add(
                format!("{name}.lines-only"),
                text.as_bytes().to_vec(),
                format!(
                    ": only the lines that were not saved; don't copy it over {}",
                    unsaved.rec
                ),
            );
        }
        None => {}
    }
    if files.is_empty() {
        return Err("there is nothing to copy".to_string());
    }
    let about = |n: u32| about(n, unsaved, &belongs);
    let mut why = Vec::new();
    for dir in dirs {
        match put(disk, dir, &files, &about) {
            Ok(at) => return Ok(at),
            Err(e) => why.push(format!("{dir}: {e}")),
        }
    }
    if why.is_empty() {
        why.push("there is nowhere to put one".to_string());
    }
    Err(why.join("; "))
}

/// Moves the copies in `from` into `to` (Android: out of the app's own
/// storage, where a player can't reach them). A copy leaves `from` only once
/// all of it is in `to`. A line to log for each moved.
pub fn adopt(disk: &mut dyn Disk, from: &str, to: &str) -> Vec<String> {
    let index_path = format!("{from}{INDEX}");
    let Ok(Some(bytes)) = save_file::read(disk, &index_path) else {
        return Vec::new();
    };
    let mut moved = Vec::new();
    let mut left = Vec::new();
    for (n, names) in parse_index(&bytes) {
        match adopt_one(disk, (from, to), n, &names) {
            Ok(at) => {
                moved.push(format!("a recovery copy was moved to {at}"));
                for name in &names {
                    let _ = disk.remove(&format!("{from}{name}"));
                }
            }
            Err(_) => left.push((n, names)),
        }
    }
    if !moved.is_empty() {
        let _ = save_file::replace(disk, &index_path, write_index(&left).as_bytes());
    }
    moved
}

fn adopt_one(
    disk: &mut dyn Disk,
    (from, to): (&str, &str),
    n: u32,
    names: &[String],
) -> Result<String, String> {
    let prefix = format!("{n:04}-");
    let about_name = format!("{n:04}.txt");
    let mut files = Vec::new();
    let mut text = String::new();
    for name in names {
        let bytes = save_file::read(disk, &format!("{from}{name}"))?
            .ok_or_else(|| format!("{name} is gone"))?;
        if *name == about_name {
            text = String::from_utf8_lossy(&bytes).into_owned();
        } else if let Some(rest) = name.strip_prefix(&prefix) {
            files.push((rest.to_string(), bytes));
        }
    }
    if files.is_empty() {
        return Err("no files".to_string());
    }
    put(disk, to, &files, &|m| {
        text.replace(&prefix, &format!("{m:04}-"))
    })
}

/// The last part of a path, whatever its separators.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\', ':']).next().unwrap_or(path)
}

/// A copy's text.
fn about(n: u32, unsaved: &Unsaved, belongs: &[(String, String)]) -> String {
    let mut s = String::from("c2rs recovery copy: progress that could not be saved.\n");
    match unsaved.hunter {
        Some(h) => {
            s.push_str(&format!(
                "Hunter: {}\nScore: {}\n",
                h.player_name(),
                h.score
            ));
        }
        None => s.push_str("Hunter: unknown (the save could not be read)\n"),
    }
    if let Some(RecordCopy::Whole(r)) = unsaved.record {
        s.push_str(&format!(
            "Record: {} hunts deployed, {} kills\n",
            r.deploys.len(),
            r.kills.len()
        ));
    }
    if unsaved.room.is_none() {
        s.push_str("The save itself had nothing new to write.\n");
    }
    if let Some(note) = unsaved.note {
        s.push_str(&format!("{note}\n"));
    }
    s.push_str("Files, and where each belongs:\n");
    for (name, said) in belongs {
        s.push_str(&format!("  {n:04}-{name}{said}\n"));
    }
    s.push_str(
        "Nothing is restored automatically: read \"Recovery copies\" in docs/PLAYING.md\n\
         first, so an old copy does not replace newer progress.\n",
    );
    s
}

/// `index.txt`: a copy a line, its number and file names, tab separated.
fn parse_index(bytes: &[u8]) -> Vec<(u32, Vec<String>)> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let n = fields.next()?.parse().ok()?;
            let names: Vec<String> = fields
                // Names in the folder only: pruning removes what this lists.
                .filter(|f| f.starts_with(&format!("{n:04}")) && !f.contains(['/', '\\']))
                .map(ToString::to_string)
                .collect();
            Some((n, names))
        })
        .collect()
}

fn write_index(copies: &[(u32, Vec<String>)]) -> String {
    copies
        .iter()
        .map(|(n, names)| format!("{n}\t{}\n", names.join("\t")))
        .collect()
}

/// Whether nothing has any name copy `n` would take.
fn free(
    disk: &mut dyn Disk,
    dir: &str,
    n: u32,
    files: &[(String, Vec<u8>)],
) -> Result<bool, String> {
    let names = files
        .iter()
        .map(|(name, _)| format!("{dir}{n:04}-{name}"))
        .chain([format!("{dir}{n:04}.txt")]);
    for path in names {
        // An earlier write cut short between its renames takes the name too.
        save_file::recover(disk, &path)?;
        if disk.exists(&path)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Writes one copy's `files` (named without their number) and text into
/// `dir`.
fn put(
    disk: &mut dyn Disk,
    dir: &str,
    files: &[(String, Vec<u8>)],
    about: &dyn Fn(u32) -> String,
) -> Result<String, String> {
    disk.make_dir(dir)?;
    let index_path = format!("{dir}{INDEX}");
    // An index that can't be read is left as it is, and nothing is removed.
    let mut index = save_file::read(disk, &index_path)
        .ok()
        .map(|b| parse_index(&b.unwrap_or_default()));
    let mut n = index
        .iter()
        .flatten()
        .map(|(n, _)| *n)
        .max()
        .map_or(1, |n| n.saturating_add(1));
    while n <= LAST && !free(disk, dir, n, files)? {
        n += 1;
    }
    if n > LAST {
        return Err("no free number".to_string());
    }
    let about_name = format!("{n:04}.txt");
    let all = files
        .iter()
        .map(|(name, bytes)| (format!("{n:04}-{name}"), bytes.clone()))
        .chain(vec![(about_name.clone(), about(n).into_bytes())]);
    let mut written = Vec::new();
    let mut failed = None;
    for (name, bytes) in all {
        match save_file::replace(disk, &format!("{dir}{name}"), &bytes) {
            Ok(()) => written.push(name),
            Err(e) => {
                failed.get_or_insert(format!("could not write {name}: {e}"));
            }
        }
    }
    if let Some(index) = index.as_mut().filter(|_| !written.is_empty()) {
        index.push((n, written.clone()));
        // Only a complete copy makes room for itself.
        while failed.is_none() && index.len() > KEEP {
            let gone = index[0].1.iter().all(|name| {
                let path = format!("{dir}{name}");
                disk.remove(&path).is_ok() || matches!(disk.exists(&path), Ok(false))
            });
            if !gone {
                break;
            }
            index.remove(0);
        }
        let _ = save_file::replace(disk, &index_path, write_index(index).as_bytes());
    }
    match failed {
        None => Ok(format!("{dir}{about_name}")),
        Some(why) if written.is_empty() => Err(why),
        Some(why) => Err(format!("{why} (written: {})", written.join(", "))),
    }
}

#[cfg(test)]
mod tests;
