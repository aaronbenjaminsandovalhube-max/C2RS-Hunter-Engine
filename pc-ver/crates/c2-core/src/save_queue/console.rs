//! A console's waiting writes (the 3DS): the shared queue over the SD card
//! ([`Disk`]), its retry clock and what to log. The Wii U's menu holds the
//! hunter's whole files itself and keeps them there instead.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use c2_formats::sav::{self, Save};

use super::{Queue, Rescuer, RetryClock, Writer};
use crate::game::HuntRecord;
use crate::record::Record;
use crate::save_file::{self, Disk};

/// The SD card as the queue writes it: beside each file and renamed into
/// place (`save_file`).
struct Card<'a>(&'a mut dyn Disk);

impl Writer<String> for Card<'_> {
    type Error = String;

    fn save(&mut self, path: &String, save: &Save) -> Result<(), String> {
        save_file::store_save(self.0, path, save)
    }

    fn add_record(&mut self, path: &String, lines: &HuntRecord) -> Result<(), String> {
        save_file::add_record(self.0, path, lines).map(drop)
    }
}

impl Rescuer<String> for Card<'_> {
    fn name(&self, path: &String) -> String {
        path.clone()
    }

    fn save_now(&mut self, path: &String) -> Result<Option<Save>, String> {
        let Some(bytes) = save_file::read(self.0, path)? else {
            return Ok(None);
        };
        let save = sav::parse(&bytes).map_err(|_| "it is not a readable save")?;
        Ok(Some(save))
    }

    fn record_now(&mut self, path: &String) -> Result<Record, String> {
        save_file::current(self.0, path)
    }

    fn disk(&mut self) -> &mut dyn Disk {
        self.0
    }
}

/// What waits to be written, for the whole run of the app.
#[derive(Debug, Default)]
pub struct Saves {
    queue: Queue<String>,
    clock: RetryClock,
    /// The failure last logged.
    reported: Option<String>,
    log: Vec<String>,
}

impl Saves {
    pub const fn new() -> Self {
        Saves {
            queue: Queue::new(),
            clock: RetryClock(0),
            reported: None,
            log: Vec::new(),
        }
    }

    /// Queues a finished hunt's save (of one left alive) and record lines
    /// and tries to write them. Whether they are written.
    pub fn hunt(
        &mut self,
        disk: &mut dyn Disk,
        sav: &str,
        rec: &str,
        room: Option<Save>,
        lines: Option<HuntRecord>,
    ) -> bool {
        let id = self
            .queue
            .push((sav.to_string(), rec.to_string()), room, lines, false);
        // A failure is logged, and shown by the notice.
        let _ = self.flush(disk);
        !self.queue.waiting(&[id])
    }

    /// A menu's change to the save of `sav` (as it reads here): written, or
    /// kept in place of the save that waits. Whether it is written.
    pub fn save(&mut self, disk: &mut dyn Disk, sav: &str, rec: &str, save: &Save) -> bool {
        let path = sav.to_string();
        if self.queue.room(&path).is_some() {
            self.queue.newer_save(&path, save, false);
        } else {
            let files = (path.clone(), rec.to_string());
            self.queue.push(files, Some(save.clone()), None, false);
        }
        let _ = self.flush(disk);
        self.queue.room(&path).is_none()
    }

    /// Takes over a finished hunt's writes that nothing else will try again
    /// (a DHC OS screen's, as the app closes).
    pub fn keep(&mut self, sav: &str, rec: &str, room: Option<Save>, lines: Option<HuntRecord>) {
        self.queue
            .push((sav.to_string(), rec.to_string()), room, lines, false);
    }

    /// The app is closing: one more try, and for what still can't be written
    /// a recovery copy in the first of `dirs` that takes it. The lines to
    /// show and log (none: everything is written).
    pub fn close(&mut self, disk: &mut dyn Disk, dirs: &[String]) -> Vec<String> {
        let _ = self.flush(disk);
        if self.queue.is_empty() {
            return Vec::new();
        }
        let mut said = vec!["closing with something not saved".to_string()];
        let rescued = self.queue.rescue(&mut Card(disk), dirs);
        said.extend(rescued.iter().map(super::Rescued::line));
        self.log.extend(said.iter().cloned());
        said
    }

    /// Before anything writes `path` by other means: what waits for it goes
    /// first. An error, for the screen, while it can't.
    pub fn before(&mut self, disk: &mut dyn Disk, path: &str) -> Result<(), String> {
        let path = path.to_string();
        if !self.queue.touches(&path) {
            return Ok(());
        }
        let done = self.flush(disk);
        if !self.queue.touches(&path) {
            return Ok(());
        }
        Err(done
            .err()
            .unwrap_or_else(|| "an earlier write is still waiting".to_string()))
    }

    /// `ms` pass: now and then what waits is tried again.
    pub fn tick(&mut self, disk: &mut dyn Disk, ms: u32) {
        if self.clock.due(ms) && !self.queue.is_empty() {
            let _ = self.flush(disk);
        }
    }

    /// Whether the notice shows: a write has failed and is waiting.
    pub fn failing(&self) -> bool {
        self.queue.failing()
    }

    /// Whether anything still waits for `path`.
    pub fn touches(&self, path: &str) -> bool {
        self.queue.touches(&path.to_string())
    }

    /// The save waiting for `sav`: it reads as written.
    pub fn room(&self, sav: &str) -> Option<&Save> {
        self.queue.room(&sav.to_string())
    }

    /// Adds the lines waiting for the record `rec` to `r`.
    pub fn apply_records(&self, rec: &str, r: &mut Record) {
        self.queue.apply_records(&rec.to_string(), r);
    }

    /// The lines to log since the last call: each new failure once, with the
    /// file and the system's reason, and a later success.
    pub fn take_log(&mut self) -> Vec<String> {
        core::mem::take(&mut self.log)
    }

    fn flush(&mut self, disk: &mut dyn Disk) -> Result<(), String> {
        let done = self.queue.flush(false, &mut Card(disk));
        match &done {
            Err(why) => {
                if self.reported.as_ref() != Some(why) {
                    self.log.push(format!(
                        "error: could not save the hunt: {why}; it is kept and will be tried again"
                    ));
                    self.reported = Some(why.clone());
                }
            }
            Ok(()) => {
                if self.queue.is_empty() && self.reported.take().is_some() {
                    self.log.push("the unsaved hunt has been saved".to_string());
                }
            }
        }
        done
    }
}
