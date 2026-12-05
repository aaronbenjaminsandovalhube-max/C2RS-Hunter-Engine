//! The hunters' saves on the SD card: `sdmc:/3ds/c2rs/trophy0N.sav` (hunter
//! N, 0..=5, as the PC numbers them), in the original's format (score,
//! rank, records, trophies, options), so it can be copied to and from the
//! PC version. Packs other than `c2rs.c2pk` keep their own
//! (`trophy0N-modded.sav`): their trophies are other animals. Beside each,
//! the hunter's record (`.rec`, `c2_core::record`).
//!
//! Both are written through `c2_core::save_file`: beside the file, then
//! renamed into its place, with the old file kept until the new one is
//! there. A file that is there but can't be read is left as it is.
//!
//! What the original screens and the menu cannot write waits
//! (`c2_core::save_queue`): it reads as written, is tried again, and shows
//! the notice (`save_notice`). What still waits as the app closes goes into a
//! recovery copy (`c2_core::save_queue::recovery`).

use std::io::Write;
use std::sync::{Mutex, PoisonError};

use c2_core::dhc::hunt_end::console::{Store, Unsaved};
use c2_core::game::HuntRecord;
use c2_core::save_file::{self, StdDisk};
use c2_core::save_queue::console::Saves;
use c2_core::save_queue::recovery;
use c2_formats::sav::{self, Save};

use crate::dir;

static PACK: std::sync::OnceLock<String> = std::sync::OnceLock::new();
/// The hunter playing (save slot).
static HUNTER: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// What waits to be written.
static SAVES: Mutex<Saves> = Mutex::new(Saves::new());

/// Asks or changes what waits, and logs what that says.
fn waiting<T>(f: impl FnOnce(&mut Saves) -> T) -> T {
    let mut saves = SAVES.lock().unwrap_or_else(PoisonError::into_inner);
    let out = f(&mut saves);
    for line in saves.take_log() {
        log(&line);
    }
    out
}

/// The console's log output: the debugger's (an emulator shows it in its
/// log) and, if it can be written, `save.log` beside the packs.
fn log(line: &str) {
    // The system reads `len` bytes of the string.
    unsafe {
        let _ = ctru_sys::svcOutputDebugString(line.as_ptr(), line.len() as i32);
    }
    let path = format!("{}/save.log", dir());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

/// `ms` pass: now and then what waits is tried again.
pub fn tick(ms: u32) {
    waiting(|w| w.tick(&mut StdDisk, ms));
}

/// Whether a write has failed and is waiting.
pub fn failing() -> bool {
    waiting(|w| w.failing())
}

/// How many hunters a pack can keep.
pub const HUNTERS: i32 = 6;

/// Hunter `n` plays from now on.
pub fn use_hunter(n: i32) {
    HUNTER.store(
        n.clamp(0, HUNTERS - 1),
        std::sync::atomic::Ordering::Relaxed,
    );
}

pub fn hunter() -> i32 {
    HUNTER.load(std::sync::atomic::Ordering::Relaxed)
}

/// Saves go with this pack from now on.
pub fn use_pack(pack: &std::path::Path) {
    let stem = pack
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let _ = PACK.set(stem);
    // A write the last session was cut short in. Once, here: the profile
    // pages list the hunters every frame.
    for n in 0..HUNTERS {
        recover(&path_of(n));
        recover(&path_of(n).replace(".sav", ".rec"));
    }
}

fn path_of(n: i32) -> String {
    match PACK.get().map(String::as_str) {
        None | Some("c2rs") => format!("{}/trophy0{n}.sav", dir()),
        Some(p) => format!("{}/trophy0{n}-{p}.sav", dir()),
    }
}

fn path() -> String {
    path_of(hunter())
}

fn record_path() -> String {
    path().replace(".sav", ".rec")
}

/// Finishes a write of `path` that was cut short, before it is looked for.
fn recover(path: &str) {
    // A failure shows when the file is read or written.
    let _ = save_file::recover(&mut StdDisk, path);
}

/// The file `path` as it will be: the save that waits for it, else what is
/// there.
fn read(path: &str) -> Option<Save> {
    waiting(|w| w.room(path).cloned()).or_else(|| sav::parse(&std::fs::read(path).ok()?).ok())
}

/// The path of hunter `n`'s save if it is there but cannot be read as a save.
pub fn damaged(n: i32) -> Option<String> {
    let path = path_of(n.clamp(0, HUNTERS - 1));
    recover(&path);
    let is = save_file::damaged::is_damaged(&mut StdDisk, &path);
    is.unwrap_or(false).then_some(path)
}

/// The hunters this pack has saves for: slot and name.
pub fn hunters() -> Vec<(i32, String)> {
    (0..HUNTERS)
        .filter_map(|n| Some((n, read(&path_of(n))?.player_name())))
        .collect()
}

/// Whether slot `n` has a save, or something waiting to be written.
fn taken(n: i32) -> bool {
    let sav = path_of(n);
    let rec = sav.replace(".sav", ".rec");
    std::fs::metadata(&sav).is_ok() || waiting(|w| w.touches(&sav) || w.touches(&rec))
}

/// A free slot for a new hunter.
pub fn free_slot() -> Option<i32> {
    (0..HUNTERS).find(|&n| !taken(n))
}

/// A new hunter in slot `n`, saved.
pub fn create(n: i32, name: &str, start_score: i32) -> std::io::Result<Save> {
    let s = c2_core::profile::new_player(name, n, start_score);
    recover(&path_of(n));
    if taken(n) {
        return Err(std::io::Error::other("the slot has a save"));
    }
    save_file::replace(&mut StdDisk, &path_of(n), &sav::write(&s))
        .map_err(std::io::Error::other)?;
    Ok(s)
}

/// The hunter's record.
pub fn load_record() -> c2_core::record::Record {
    recover(&record_path());
    let mut record = std::fs::read_to_string(record_path())
        .map(|t| c2_core::record::Record::parse(&t))
        .unwrap_or_default();
    waiting(|w| w.apply_records(&record_path(), &mut record));
    record
}

/// The save, or a new hunter with `start_score` points (`_RES.TXT`
/// `prices.start`) if there is none or it can't be read.
pub fn load(start_score: i32) -> Save {
    recover(&path());
    read(&path()).unwrap_or_else(|| c2_core::profile::new_player("Hunter", hunter(), start_score))
}

/// A menu's change to the save: written, or kept until it can be. Whether it
/// is written.
pub fn store(s: &Save) -> bool {
    waiting(|w| w.save(&mut StdDisk, &path(), &record_path(), s))
}

/// A hunt's end with the original screens: the save of a hunter left alive
/// and the record's lines, written or kept. Whether they are written.
pub fn hunt_end(room: Option<Save>, lines: Option<HuntRecord>) -> bool {
    waiting(|w| w.hunt(&mut StdDisk, &path(), &record_path(), room, lines))
}

/// Takes over what a DHC OS screen could not write, as it closes.
pub fn keep(unsaved: Unsaved) {
    let room = unsaved.room.map(|(room, _)| *room);
    waiting(|w| w.keep(&path(), &record_path(), room, unsaved.record));
}

/// The app is closing: what waits is tried once more, and what still can't be
/// written goes into a recovery copy in `sdmc:/c2rs-recovery/`, else in the
/// app folder's `recovery/`. The lines to show (none: everything is saved).
pub fn close() -> Vec<String> {
    let app = dir().rsplit('/').find(|p| !p.is_empty()).unwrap_or("c2rs");
    let places = recovery::card_places("sdmc:/", &format!("{}/", dir()), app);
    waiting(|w| w.close(&mut StdDisk, &places))
}

/// The hunter's files on the SD card, as the DHC OS screens write them: after
/// anything that still waits for the same file.
pub struct Card;

impl Store for Card {
    fn save_room(&mut self, room: &Save, _survival: bool) -> Result<(), String> {
        waiting(|w| w.before(&mut StdDisk, &path()))?;
        save_file::store_save(&mut StdDisk, &path(), room)
    }

    fn add_record(&mut self, lines: &HuntRecord) -> Result<(), String> {
        waiting(|w| w.before(&mut StdDisk, &record_path()))?;
        save_file::add_record(&mut StdDisk, &record_path(), lines).map(|_| ())
    }
}
