//! Finished hunts, and other changes to a hunter's save, still to be written.
//! A write that fails stays here, so nothing earned is dropped: it is tried
//! again, the hunter's save and record read as if it were written, and what
//! can't be written keeps its order. PC and Android (`c2-pc`
//! `save::pending`) and the 3DS ([`console`]) share the queue; the platform
//! writes the files ([`Writer`]).

use alloc::boxed::Box;
use alloc::vec::Vec;

use c2_formats::sav::Save;

use crate::game::HuntRecord;
use crate::record::Record;

pub mod console;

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
        }
        self.entries.retain(Entry::waits);
    }

    /// The hunter of these files is deleted.
    pub fn forget(&mut self, sav: &P) {
        self.entries.retain(|e| e.sav != *sav);
    }
}

#[cfg(test)]
mod tests;
