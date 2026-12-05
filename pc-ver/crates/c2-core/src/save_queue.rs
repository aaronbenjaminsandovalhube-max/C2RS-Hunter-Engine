//! Finished hunts, and other changes to a hunter's save, still to be written.
//! A write that fails stays here, so nothing earned is dropped: it is tried
//! again, the hunter's save and record read as if it were written, and what
//! can't be written keeps its order. What is still waiting as the game closes
//! goes into a [`recovery`] copy. PC and Android (`c2-pc` `save::pending`)
//! and the 3DS ([`console`]) share the queue; the platform writes the files
//! ([`Writer`]).

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use c2_formats::sav::Save;

use crate::game::HuntRecord;
use crate::record::Record;
use crate::save_file::Disk;

pub mod console;
pub mod recovery;

/// The original screens' notice of a write that is waiting.
pub const NOTICE: &str = "Save failed - still trying";
/// Between tries of what waits.
pub const RETRY_MS: u32 = 5000;

/// When what waits is tried again.
#[derive(Debug, Default)]
pub struct RetryClock(u32);

impl RetryClock {
    /// `ms` pass; whether a try is due.
    pub fn due(&mut self, ms: u32) -> bool {
        self.0 = self.0.saturating_add(ms);
        let due = self.0 >= RETRY_MS;
        if due {
            self.0 = 0;
        }
        due
    }
}

/// A platform's writes of the files named by `P`.
pub trait Writer<P> {
    type Error;
    /// Writes the save to `path` whole or not at all.
    fn save(&mut self, path: &P, save: &Save) -> Result<(), Self::Error>;
    /// Adds a finished hunt's lines to the record file `path`.
    fn add_record(&mut self, path: &P, lines: &HuntRecord) -> Result<(), Self::Error>;
}

/// Where a recovery copy reads what the files hold now, and writes.
pub trait Rescuer<P> {
    /// The file as the player knows it.
    fn name(&self, path: &P) -> String;
    /// The save there now (`None`: there is none). An error: it can't be
    /// read.
    fn save_now(&mut self, path: &P) -> Result<Option<Save>, String>;
    /// The record there now (none: an empty one). An error: it can't be read.
    fn record_now(&mut self, path: &P) -> Result<Record, String>;
    /// Where copies are written.
    fn disk(&mut self) -> &mut dyn Disk;
}

/// What became of one hunter's unsaved writes.
#[derive(Debug, PartialEq, Eq)]
pub struct Rescued {
    pub sav: String,
    /// The recovery copy that holds them, or why there is none.
    pub copy: Result<String, String>,
}

impl Rescued {
    /// The line to print and log.
    pub fn line(&self) -> String {
        let sav = &self.sav;
        match &self.copy {
            Ok(at) => format!("a recovery copy of what was not saved to {sav} is at {at}"),
            Err(why) => {
                format!("no recovery copy of what was not saved to {sav} could be written: {why}")
            }
        }
    }
}

/// What one finished hunt has still to write.
#[derive(Debug)]
struct Entry<P> {
    id: u64,
    /// A screen is showing its failure and decides what happens to it.
    held: bool,
    sav: P,
    rec: P,
    /// The save of a hunt left alive; written before the record's lines.
    room: Option<Box<Save>>,
    lines: Option<HuntRecord>,
    /// The recovery copy that holds what waits here.
    copied: Option<String>,
}

impl<P> Entry<P> {
    fn waits(&self) -> bool {
        self.room.is_some() || self.lines.is_some()
    }
}

/// The writes that wait, oldest first.
#[derive(Debug)]
pub struct Queue<P> {
    entries: Vec<Entry<P>>,
    next: u64,
    /// A write no screen is showing failed at the last try.
    failing: bool,
}

impl<P> Default for Queue<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P> Queue<P> {
    pub const fn new() -> Self {
        Queue {
            entries: Vec::new(),
            next: 0,
            failing: false,
        }
    }
}

impl<P: Clone + PartialEq> Queue<P> {
    /// Queues a finished hunt's writes to the save `sav` and the record
    /// `rec`; `held`: a screen shows what becomes of them. Returns its
    /// number.
    pub fn push(
        &mut self,
        (sav, rec): (P, P),
        room: Option<Save>,
        lines: Option<HuntRecord>,
        held: bool,
    ) -> u64 {
        self.next += 1;
        if room.is_some() || lines.is_some() {
            self.entries.push(Entry {
                id: self.next,
                held,
                sav,
                rec,
                room: room.map(Box::new),
                lines,
                copied: None,
            });
        }
        self.next
    }

    /// Writes what is queued, oldest first; the held entries too with `held`.
    /// What fails stays, with everything later for the same file, and nothing
    /// written is written again. The first failure.
    pub fn flush<W: Writer<P> + ?Sized>(
        &mut self,
        held: bool,
        writer: &mut W,
    ) -> Result<(), W::Error> {
        let mut blocked: Vec<P> = Vec::new();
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
                    match writer.save(&e.sav, room) {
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
                        Err(error) => failure = Some((e.sav.clone(), error)),
                    }
                }
            }
            let e = &mut self.entries[i];
            if let (None, Some(lines)) = (&e.room, &e.lines) {
                if !blocked.contains(&e.rec) {
                    match writer.add_record(&e.rec, lines) {
                        Ok(()) => e.lines = None,
                        Err(error) => failure = Some((e.rec.clone(), error)),
                    }
                }
            }
            loose |= e.waits() && !e.held;
            if let Some((path, error)) = failure {
                blocked.push(path);
                first.get_or_insert(error);
            }
        }
        self.entries.retain(Entry::waits);
        self.failing = loose;
        first.map_or(Ok(()), Err)
    }

    /// A write that has failed is waiting, and no screen is showing it.
    pub fn failing(&self) -> bool {
        self.failing && self.entries.iter().any(|e| !e.held)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether any of these hunts has still something to write.
    pub fn waiting(&self, ids: &[u64]) -> bool {
        self.entries.iter().any(|e| ids.contains(&e.id))
    }

    /// Whether anything still waits to be written to `path`.
    pub fn touches(&self, path: &P) -> bool {
        self.entries
            .iter()
            .any(|e| e.room.is_some() && e.sav == *path || e.lines.is_some() && e.rec == *path)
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
    }

    /// The saves still waiting, the newest of each file.
    pub fn rooms(&self) -> Vec<(&P, &Save)> {
        let mut rooms: Vec<(&P, &Save)> = Vec::new();
        for e in self.entries.iter().rev() {
            if let Some(room) = &e.room {
                if !rooms.iter().any(|(p, _)| **p == e.sav) {
                    rooms.push((&e.sav, room));
                }
            }
        }
        rooms
    }

    /// The newest save still waiting for the file `sav`.
    pub fn room(&self, sav: &P) -> Option<&Save> {
        self.entries
            .iter()
            .rev()
            .filter(|e| e.sav == *sav)
            .find_map(|e| e.room.as_deref())
    }

    /// Adds the lines still waiting for the record file `rec` to `r`.
    pub fn apply_records(&self, rec: &P, r: &mut Record) {
        for e in self.entries.iter().filter(|e| e.rec == *rec) {
            if let Some(lines) = &e.lines {
                lines.clone().apply(r);
            }
        }
    }

    /// `save` was written to `sav` by other means (a menu's change, made to
    /// the save as it reads here): the waiting ones are out of date. With
    /// `written` false it could not be, and replaces them.
    pub fn newer_save(&mut self, sav: &P, save: &Save, written: bool) {
        let mut waiting = self
            .entries
            .iter_mut()
            .filter(|e| e.sav == *sav && e.room.is_some())
            .peekable();
        while let Some(e) = waiting.next() {
            e.room = (!written && waiting.peek().is_none()).then(|| Box::new(save.clone()));
            if e.room.is_some() {
                e.copied = None;
            }
        }
        self.entries.retain(Entry::waits);
    }

    /// The hunter of these files is deleted.
    pub fn forget(&mut self, sav: &P) {
        self.entries.retain(|e| e.sav != *sav);
    }

    /// Before what waits is dropped: for each hunter, a recovery copy of the
    /// save and record as they would have been, in the first of `dirs` that
    /// takes it. What a copy already holds is not copied again. The queue is
    /// left as it is.
    pub fn rescue(&mut self, from: &mut dyn Rescuer<P>, dirs: &[String]) -> Vec<Rescued> {
        let mut savs: Vec<P> = Vec::new();
        for e in &self.entries {
            if !savs.contains(&e.sav) {
                savs.push(e.sav.clone());
            }
        }
        savs.iter()
            .map(|sav| Rescued {
                sav: from.name(sav),
                copy: self.rescue_one(sav, from, dirs),
            })
            .collect()
    }

    fn rescue_one(
        &mut self,
        sav: &P,
        from: &mut dyn Rescuer<P>,
        dirs: &[String],
    ) -> Result<String, String> {
        let mine = || self.entries.iter().filter(|e| e.sav == *sav);
        if mine().all(|e| e.copied.is_some()) {
            if let Some(at) = mine().last().and_then(|e| e.copied.clone()) {
                return Ok(at);
            }
        }
        let Some(rec) = mine().next().map(|e| e.rec.clone()) else {
            return Err("nothing waits".into());
        };
        let room = self.room(sav).cloned();
        let lines: Vec<HuntRecord> = mine().filter_map(|e| e.lines.clone()).collect();
        let mut notes = Vec::new();
        let now = from.save_now(sav).unwrap_or_else(|why| {
            notes.push(format!(
                "The save there could not be read ({why}); check this copy's score before using it."
            ));
            None
        });
        let record = (!lines.is_empty()).then(|| {
            let (mut record, whole) = match from.record_now(&rec) {
                Ok(record) => (record, true),
                Err(why) => {
                    notes.push(format!("The record there could not be read ({why})."));
                    (Record::default(), false)
                }
            };
            for l in lines {
                l.apply(&mut record);
            }
            (record, whole)
        });
        let (sav_name, rec_name) = (from.name(sav), from.name(&rec));
        let note = (!notes.is_empty()).then(|| notes.join("\n"));
        let copy = recovery::Unsaved {
            sav: &sav_name,
            rec: &rec_name,
            room: room.as_ref(),
            record: record.as_ref().map(|(r, whole)| {
                if *whole {
                    recovery::RecordCopy::Whole(r)
                } else {
                    recovery::RecordCopy::LinesOnly(r)
                }
            }),
            hunter: room.as_ref().or(now.as_ref()),
            note: note.as_deref(),
        };
        let at = recovery::keep(from.disk(), dirs, &copy)?;
        for e in self.entries.iter_mut().filter(|e| e.sav == *sav) {
            e.copied = Some(at.clone());
        }
        Ok(at)
    }
}

#[cfg(test)]
mod tests;
