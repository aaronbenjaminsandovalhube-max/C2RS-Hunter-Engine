//! The hunter's save (`trophy00.sav`) and record (`trophy00.rec`) on the SD
//! card, through `c2_core::save_file`: written beside the file and renamed
//! into place, and a file that is there but couldn't be read is left as it
//! is.
use super::{Menu, PROFILE_RECORD, PROFILE_SAVE};
use alloc::{format, string::String};
use c2_core::save_file::{self, Disk};

/// The files in the app's folder, by `PROFILE_*`.
pub const FILES: [&str; 2] = ["trophy00.sav", "trophy00.rec"];

impl Menu {
    /// Reads both files as the app starts (a missing one leaves a new
    /// hunter). One that is there but can't be read is not written over
    /// while the app runs: returns which, by `PROFILE_*`.
    pub fn read_profiles(&mut self, disk: &mut dyn Disk) -> [bool; 2] {
        for which in [PROFILE_SAVE, PROFILE_RECORD] {
            let i = which as usize;
            match save_file::read(disk, FILES[i]) {
                Ok(Some(bytes)) => self.load_profile(which, &bytes),
                Ok(None) => {}
                Err(_) => self.unreadable[i] = true,
            }
        }
        self.unreadable
    }

    /// Writes the save or the record as the menu holds it. The error is the
    /// line the screen shows.
    pub fn write_profile(&self, disk: &mut dyn Disk, which: u32) -> Result<(), String> {
        match which {
            PROFILE_SAVE => {
                self.readable(PROFILE_SAVE)?;
                save_file::store_save(disk, FILES[0], &self.room)
            }
            _ => {
                self.readable(PROFILE_RECORD)?;
                save_file::store_record(disk, FILES[1], &self.record)
            }
        }
    }

    fn readable(&self, which: u32) -> Result<(), String> {
        let i = which as usize;
        if self.unreadable[i] {
            return Err(format!("Could not write {}: it could not be read at start", FILES[i]));
        }
        Ok(())
    }
}
