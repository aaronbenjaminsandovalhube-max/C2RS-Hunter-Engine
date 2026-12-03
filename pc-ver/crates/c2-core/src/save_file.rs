//! Writing a hunter's save and record where a file may not be renamed over
//! another (the consoles' SD cards): the new bytes go beside the file, and
//! the old file is kept until the new one has its name. A file that is there
//! but can't be read is never replaced. The platform supplies the file
//! operations ([`Disk`]).

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

use c2_formats::sav::{self, Save};

use crate::game::HuntRecord;
use crate::record::Record;

/// A console's file operations. Errors are the system's reason, for the
/// screen.
pub trait Disk {
    /// The file's bytes; `Ok(None)`: there is no such file.
    fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, String>;
    /// Whether something has this name (`Ok(false)`: surely not).
    fn exists(&mut self, path: &str) -> Result<bool, String>;
    /// Creates (or empties) `path` and writes `bytes`: all of them, flushed
    /// and closed, when `Ok`.
    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), String>;
    /// Renames `from` to `to`, a name nothing has.
    fn rename(&mut self, from: &str, to: &str) -> Result<(), String>;
    fn remove(&mut self, path: &str) -> Result<(), String>;
    /// Makes the folder `dir` (ending in its separator) and its parents;
    /// `Ok` if it is there.
    fn make_dir(&mut self, dir: &str) -> Result<(), String>;
}

/// The name the new bytes are written under.
fn fresh(path: &str) -> String {
    format!("{path}.new")
}

/// The name the old file keeps while the new one takes its place.
fn kept(path: &str) -> String {
    format!("{path}.old")
}

/// "Could not write trophy00.sav: ...": the file's name, not its folder.
fn failed(path: &str, why: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    format!("Could not write {name}: {why}")
}

/// Finishes a replacement that was cut short between its two renames: the
/// old file gets its name back. Call before reading or looking for a file
/// that [`replace`] writes.
pub fn recover(disk: &mut dyn Disk, path: &str) -> Result<(), String> {
    let old = kept(path);
    if !disk.exists(path)? && disk.exists(&old)? {
        disk.rename(&old, path)?;
    }
    Ok(())
}

/// The file's bytes after [`recover`]; `Ok(None)`: there is none.
pub fn read(disk: &mut dyn Disk, path: &str) -> Result<Option<Vec<u8>>, String> {
    recover(disk, path)?;
    disk.read(path)
}

/// Writes `bytes` to `path` whole or not at all. At every step a complete
/// file, old or new, is under `path` or its kept name.
pub fn replace(disk: &mut dyn Disk, path: &str, bytes: &[u8]) -> Result<(), String> {
    recover(disk, path)?;
    let (new, old) = (fresh(path), kept(path));
    if let Err(e) = disk.write(&new, bytes) {
        let _ = disk.remove(&new);
        return Err(e);
    }
    let was = disk.exists(path)?;
    if was {
        if disk.exists(&old)? {
            disk.remove(&old)?;
        }
        disk.rename(path, &old)?;
    }
    if let Err(e) = disk.rename(&new, path) {
        if was {
            // Should this fail too, `recover` does it next time.
            let _ = disk.rename(&old, path);
        }
        return Err(e);
    }
    let _ = disk.remove(&old);
    Ok(())
}

/// Writes the hunter's save. Something under its name that is not a save
/// (damaged, or unreadable) is left as it is.
pub fn store_save(disk: &mut dyn Disk, path: &str, save: &Save) -> Result<(), String> {
    let write = |disk: &mut dyn Disk| {
        if let Some(old) = read(disk, path)? {
            if sav::parse(&old).is_err() {
                return Err("it is there but is not a readable save".to_string());
            }
        }
        replace(disk, path, &sav::write(save))
    };
    write(disk).map_err(|e| failed(path, &e))
}

/// The record as the file has it (none: an empty one). A record that is
/// there but can't be read is an error.
pub fn current(disk: &mut dyn Disk, path: &str) -> Result<Record, String> {
    let Some(bytes) = read(disk, path)? else {
        return Ok(Record::default());
    };
    let text = core::str::from_utf8(&bytes).map_err(|_| "it is there but is not text")?;
    Ok(Record::parse(text))
}

/// Writes the whole record, unless one is there that can't be read.
pub fn store_record(disk: &mut dyn Disk, path: &str, record: &Record) -> Result<(), String> {
    let write = |disk: &mut dyn Disk| {
        current(disk, path)?;
        replace(disk, path, record.write().as_bytes())
    };
    write(disk).map_err(|e| failed(path, &e))
}

/// Adds a finished hunt's lines to the record file; the record as written.
pub fn add_record(disk: &mut dyn Disk, path: &str, lines: &HuntRecord) -> Result<Record, String> {
    let write = |disk: &mut dyn Disk| {
        let mut record = current(disk, path)?;
        lines.clone().apply(&mut record);
        replace(disk, path, record.write().as_bytes())?;
        Ok(record)
    };
    write(disk).map_err(|e: String| failed(path, &e))
}

/// The [`Disk`] of a platform with the standard library's files (the 3DS).
#[cfg(feature = "std")]
pub struct StdDisk;

#[cfg(feature = "std")]
impl Disk for StdDisk {
    fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn exists(&mut self, path: &str) -> Result<bool, String> {
        match std::fs::metadata(path) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.to_string()),
        }
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        use std::io::Write;
        let write = || {
            let mut f = std::fs::File::create(path)?;
            f.write_all(bytes)?;
            f.flush()?;
            match f.sync_all() {
                // A file system with nothing to flush on request.
                Err(e) if e.kind() == std::io::ErrorKind::Unsupported => Ok(()),
                done => done,
            }
        };
        write().map_err(|e| e.to_string())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        std::fs::rename(from, to).map_err(|e| e.to_string())
    }

    fn remove(&mut self, path: &str) -> Result<(), String> {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }

    fn make_dir(&mut self, dir: &str) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())
    }
}

pub mod damaged;

#[cfg(test)]
mod tests;
