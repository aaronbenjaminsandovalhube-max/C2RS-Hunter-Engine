//! Finished hunts still to be written (`c2_core::save_queue`, which the
//! consoles share). The queue lasts the whole run, so a hunt that has closed
//! with a write failing loses nothing: it is tried again (at the next save,
//! every few seconds, when the app is suspended and when it closes), the
//! hunter's save and record read as if it were written, and each new failure
//! is printed and logged. What still can't be written as the game closes goes
//! into a recovery copy (`save::recovery`).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use c2_core::game::HuntRecord;
use c2_core::record::Record;
use c2_core::save_queue::{self, Rescued, Writer};
use c2_formats::sav::Save;

use super::recovery;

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

/// The hunter's files as the queue writes them.
struct Files;

impl Writer<PathBuf> for Files {
    type Error = Failed;

    fn save(&mut self, path: &PathBuf, save: &Save) -> Result<(), Failed> {
        super::store_at(path, save).map_err(|e| Failed::new(path, e))
    }

    fn add_record(&mut self, path: &PathBuf, lines: &HuntRecord) -> Result<(), Failed> {
        super::add_to_record(path, lines).map_err(|e| Failed::new(path, e))
    }
}

#[derive(Debug, Default)]
pub struct Pending {
    queue: save_queue::Queue<PathBuf>,
    /// The failure last printed and logged.
    reported: Option<String>,
    /// The settings files that could not be written: path and text. Only
    /// each one's newest change waits; it is written with everything else.
    settings: BTreeMap<PathBuf, String>,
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
        let files = (sav.to_path_buf(), rec.to_path_buf());
        self.queue.push(files, room, lines, held)
    }

    /// Writes what is queued, oldest first; the held entries too with `held`.
    /// What fails stays, with everything later for the same file, and nothing
    /// written is written again. The first failure.
    pub fn flush(&mut self, held: bool) -> Result<(), Failed> {
        let settings = self.flush_settings();
        let done = self.queue.flush(held, &mut Files);
        let done = done.and(settings);
        match &done {
            Err(failure) => {
                let detail = format!("could not save the hunt: {:#}", failure.error);
                if self.reported.as_ref() != Some(&detail) {
                    report(&format!("{detail}; it is kept and will be tried again"));
                    self.reported = Some(detail);
                }
            }
            Ok(()) => {
                if self.queue.is_empty() && self.reported.take().is_some() {
                    let _ = writeln!(std::io::stderr(), "the unsaved hunt has been saved");
                    tracing::info!("the unsaved hunt has been saved");
                }
            }
        }
        done
    }

    /// A settings file that failed to write waits here to be tried again.
    pub fn keep_settings(&mut self, path: PathBuf, text: String) {
        self.settings.insert(path, text);
    }

    /// The settings file at `path` written: nothing waits for it any more.
    pub fn settings_written(&mut self, path: &Path) {
        self.settings.remove(path);
    }

    fn flush_settings(&mut self) -> Result<(), Failed> {
        let mut first = Ok(());
        self.settings
            .retain(|path, text| match std::fs::write(path, text) {
                Ok(()) => false,
                Err(e) => {
                    if first.is_ok() {
                        first = Err(Failed::new(path, e.into()));
                    }
                    true
                }
            });
        first
    }

    /// The last try, as the game closes: what still can't be written goes
    /// into a recovery copy in the first of `places` that takes it. The lines
    /// said (none: all is written).
    pub fn last_try(&mut self, places: &[PathBuf]) -> Vec<String> {
        self.keep_unsaved("the game is closing with a hunt not saved", places)
    }

    /// Android may end a suspended app without a further word: as the last
    /// try, though the game may well come back and save.
    pub fn suspended(&mut self, places: &[PathBuf]) -> Vec<String> {
        self.keep_unsaved("the game is suspended with a hunt not saved", places)
    }

    fn keep_unsaved(&mut self, when: &str, places: &[PathBuf]) -> Vec<String> {
        let Err(failure) = self.flush(true) else {
            return Vec::new();
        };
        let mut said = vec![format!("{when}: {:#}", failure.error)];
        let dirs = recovery::folder_names(places);
        let rescued = self.queue.rescue(&mut recovery::Folders::new(), &dirs);
        said.extend(rescued.iter().map(Rescued::line));
        for line in &said {
            report(line);
        }
        said
    }

    /// A write that has failed is waiting, and no screen is showing it.
    pub fn failing(&self) -> bool {
        self.queue.failing() || !self.settings.is_empty()
    }

    /// Whether any of these hunts has still something to write.
    pub fn waiting(&self, ids: &[u64]) -> bool {
        self.queue.waiting(ids)
    }

    /// No screen shows these hunts any more: they are tried again as any
    /// other.
    pub fn release(&mut self, ids: &[u64]) {
        self.queue.release(ids);
    }

    /// The player gave these hunts up.
    pub fn discard(&mut self, ids: &[u64]) {
        self.queue.discard(ids);
        if self.queue.is_empty() {
            self.reported = None;
        }
    }

    /// The saves still waiting for files in `dir`, the newest of each.
    pub fn rooms_in(&self, dir: &Path) -> Vec<Save> {
        self.queue
            .rooms()
            .into_iter()
            .filter(|(sav, _)| sav.parent() == Some(dir))
            .map(|(_, room)| room.clone())
            .collect()
    }

    /// Adds the lines still waiting for the record file `rec` to `r`.
    pub fn apply_records(&self, rec: &Path, r: &mut Record) {
        self.queue.apply_records(&rec.to_path_buf(), r);
    }

    /// `save` was written to `sav` by other means (a menu's change, made to
    /// the save as it reads here): the waiting ones are out of date. With
    /// `written` false it could not be, and replaces them.
    pub fn newer_save(&mut self, sav: &Path, save: &Save, written: bool) {
        self.queue.newer_save(&sav.to_path_buf(), save, written);
    }

    /// The hunter of these files is deleted.
    pub fn forget(&mut self, sav: &Path) {
        self.queue.forget(&sav.to_path_buf());
    }
}

#[cfg(test)]
mod tests;
