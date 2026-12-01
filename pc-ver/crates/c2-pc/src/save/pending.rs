//! Finished hunts still to be written. The queue lasts the whole run, so a
//! hunt that has closed with a write failing loses nothing: it is tried again
//! (at the next save, every few seconds, when the app is suspended and when
//! it closes), the hunter's save and record read as if it were written, and
//! each new failure is printed and logged.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use c2_core::game::HuntRecord;
use c2_core::record::Record;
use c2_formats::sav::Save;

/// A write that failed: the error in full, and the line a screen shows (the
/// file's name and the system's reason, not its folder).
#[derive(Debug)]
pub struct Failed {
    pub error: anyhow::Error,
    pub shown: String,
}

impl Failed {
    fn new(path: &Path, error: anyhow::Error) -> Self {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let shown = format!("Could not write {name}: {}", error.root_cause());
        Failed { error, shown }
    }
}

/// What one finished hunt has still to write.
#[derive(Debug)]
struct Entry {
    id: u64,
    /// A screen is showing its failure and decides what happens to it.
    held: bool,
    sav: PathBuf,
    rec: PathBuf,
    /// The save of a hunt left alive; written before the record's lines.
    room: Option<Box<Save>>,
    lines: Option<HuntRecord>,
}

#[derive(Debug, Default)]
pub struct Pending {
    /// Oldest first.
    entries: Vec<Entry>,
    next: u64,
    /// A write no screen is showing failed at the last try.
    failing: bool,
    /// The failure last printed and logged.
    reported: Option<String>,
}

pub type Queue = Arc<Mutex<Pending>>;

/// The run's queue.
pub fn queue() -> &'static Queue {
    static QUEUE: OnceLock<Queue> = OnceLock::new();
    QUEUE.get_or_init(Queue::default)
}

pub fn lock(queue: &Queue) -> MutexGuard<'_, Pending> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

/// To the terminal (stderr; the launcher keeps lines that say "error") and
/// to the log.
fn report(message: &str) {
    let _ = writeln!(std::io::stderr(), "error: {message}");
    tracing::error!("{message}");
}

impl Pending {
    /// Queues a finished hunt's writes; `held`: a screen shows what becomes
    /// of them. Returns its number.
    pub fn push(
        &mut self,
        (sav, rec): (&Path, &Path),
        room: Option<Save>,
        lines: Option<HuntRecord>,
        held: bool,
    ) -> u64 {
        self.next += 1;
        if room.is_some() || lines.is_some() {
            self.entries.push(Entry {
                id: self.next,
                held,
                sav: sav.to_path_buf(),
                rec: rec.to_path_buf(),
                room: room.map(Box::new),
                lines,
            });
        }
        self.next
    }

    /// Writes what is queued, oldest first; the held entries too with `held`.
    /// What fails stays, with everything later for the same file, and nothing
    /// written is written again. The first failure.
    pub fn flush(&mut self, held: bool) -> Result<(), Failed> {
        let mut blocked = HashSet::new();
        let mut first = None;
        let mut loose = false;
        for i in 0..self.entries.len() {
            let e = &mut self.entries[i];
            if e.held && !held {
                continue;
            }
            let mut failure = None;
            if let Some(room) = &e.room {
                if !blocked.contains(&e.sav) {
                    match super::store_at(&e.sav, room) {
                        Ok(()) => {
                            e.room = None;
                            // An older save of this hunter's is out of date.
                            let sav = e.sav.clone();
                            for older in &mut self.entries[..i] {
                                if older.sav == sav {
                                    older.room = None;
                                }
                            }
                        }
                        Err(error) => {
                            failure = Some((e.sav.clone(), Failed::new(&e.sav, error)));
                        }
                    }
                }
            }
            let e = &mut self.entries[i];
            if let (None, Some(lines)) = (&e.room, &e.lines) {
                if !blocked.contains(&e.rec) {
                    match super::add_to_record(&e.rec, lines) {
                        Ok(()) => e.lines = None,
                        Err(error) => {
                            failure = Some((e.rec.clone(), Failed::new(&e.rec, error)));
                        }
                    }
                }
            }
            let waiting = e.room.is_some() || e.lines.is_some();
            loose |= waiting && !e.held;
            if let Some((path, failure)) = failure {
                blocked.insert(path);
                first.get_or_insert(failure);
            }
        }
        self.entries
            .retain(|e| e.room.is_some() || e.lines.is_some());
        self.failing = loose;
        match first {
            Some(failure) => {
                let detail = format!("could not save the hunt: {:#}", failure.error);
                if self.reported.as_ref() != Some(&detail) {
                    report(&format!("{detail}; it is kept and will be tried again"));
                    self.reported = Some(detail);
                }
                Err(failure)
            }
            None => {
                if self.entries.is_empty() && self.reported.take().is_some() {
                    let _ = writeln!(std::io::stderr(), "the unsaved hunt has been saved");
                    tracing::info!("the unsaved hunt has been saved");
                }
                Ok(())
            }
        }
    }

    /// The last try, as the game closes: what still can't be written is
    /// lost, and said to be.
    pub fn last_try(&mut self) {
        if let Err(failure) = self.flush(true) {
            report(&format!(
                "the game is closing with a hunt not saved: {:#}",
                failure.error
            ));
        }
    }

    /// A write that has failed is waiting, and no screen is showing it.
    pub fn failing(&self) -> bool {
        self.failing && self.entries.iter().any(|e| !e.held)
    }

    /// Whether any of these hunts has still something to write.
    pub fn waiting(&self, ids: &[u64]) -> bool {
        self.entries.iter().any(|e| ids.contains(&e.id))
    }

    /// No screen shows these hunts any more: they are tried again as any
    /// other.
    pub fn release(&mut self, ids: &[u64]) {
        for e in &mut self.entries {
            e.held &= !ids.contains(&e.id);
        }
    }

    /// The player gave these hunts up.
    pub fn discard(&mut self, ids: &[u64]) {
        self.entries.retain(|e| !ids.contains(&e.id));
        if self.entries.is_empty() {
            self.reported = None;
        }
    }

    /// The saves still waiting for files in `dir`, the newest of each.
    pub fn rooms_in(&self, dir: &Path) -> Vec<Save> {
        let mut rooms: Vec<(&Path, &Save)> = Vec::new();
        for e in self.entries.iter().rev() {
            if let Some(room) = &e.room {
                let new = !rooms.iter().any(|(p, _)| *p == e.sav);
                if new && e.sav.parent() == Some(dir) {
                    rooms.push((&e.sav, room));
                }
            }
        }
        rooms.into_iter().map(|(_, room)| room.clone()).collect()
    }

    /// Adds the lines still waiting for the record file `rec` to `r`.
    pub fn apply_records(&self, rec: &Path, r: &mut Record) {
        for e in self.entries.iter().filter(|e| e.rec == rec) {
            if let Some(lines) = &e.lines {
                lines.clone().apply(r);
            }
        }
    }

    /// `save` was written to `sav` by other means (a menu's change, made to
    /// the save as it reads here): the waiting ones are out of date. With
    /// `written` false it could not be, and replaces them.
    pub fn newer_save(&mut self, sav: &Path, save: &Save, written: bool) {
        let mut waiting = self
            .entries
            .iter_mut()
            .filter(|e| e.sav == sav && e.room.is_some())
            .peekable();
        while let Some(e) = waiting.next() {
            e.room = (!written && waiting.peek().is_none()).then(|| Box::new(save.clone()));
        }
        self.entries
            .retain(|e| e.room.is_some() || e.lines.is_some());
    }

    /// The hunter of these files is deleted.
    pub fn forget(&mut self, sav: &Path) {
        self.entries.retain(|e| e.sav != sav);
    }
}

#[cfg(test)]
mod tests;
