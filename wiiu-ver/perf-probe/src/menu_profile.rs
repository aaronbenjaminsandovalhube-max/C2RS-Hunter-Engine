//! The hunter's save (`trophy00.sav`) and record (`trophy00.rec`) on the SD
//! card, through `c2_core::save_file`: written beside the file and renamed
//! into place, and a file that is there but couldn't be read is left as it
//! is.
//!
//! The menu holds both files for the whole run. What the original screens
//! can't write stays there: it is tried again, the notice says so, and the
//! title does not call it saved.
use super::{Menu, PROFILE_RECORD, PROFILE_SAVE};
use crate::ui::{rect, Canvas, Rect, Rgba, WIDTH};
use alloc::{format, string::String, vec::Vec};
use c2_core::game::{Hunt, HuntEnd};
use c2_core::save_file::{self, Disk};
use c2_core::save_queue::{RetryClock, NOTICE};

/// The files in the app's folder, by `PROFILE_*`.
pub const FILES: [&str; 2] = ["trophy00.sav", "trophy00.rec"];

/// The notice's place in the menus: the top right corner, clear of the page
/// headings and the buttons under them.
const NOTICE_BOX: Rect = rect(WIDTH - 308.0, 4.0, 300.0, 28.0);
const NOTICE_INK: Rgba = [255, 184, 102, 255];

/// How the hunter's files stand against the card.
#[derive(Default)]
pub struct Standing {
    /// There but couldn't be read at start: not written over.
    unreadable: [bool; 2],
    /// The menu holds changes the card doesn't.
    waiting: [bool; 2],
    /// A write the original screens made failed, and is waiting.
    failing: bool,
    clock: RetryClock,
    /// The failure last logged of each file.
    reported: [Option<String>; 2],
    log: Vec<String>,
    /// The title's line after a hunt, and what it says while unsaved.
    said: Option<(String, String)>,
}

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
                Err(_) => self.standing.unreadable[i] = true,
            }
        }
        self.standing.unreadable
    }

    /// Writes the save or the record as the menu holds it. The error is the
    /// line the screen shows.
    pub fn write_profile(&mut self, disk: &mut dyn Disk, which: u32) -> Result<(), String> {
        let i = usize::from(which != PROFILE_SAVE);
        if self.standing.unreadable[i] {
            return Err(format!("Could not write {}: it could not be read at start", FILES[i]));
        }
        if which == PROFILE_SAVE {
            save_file::store_save(disk, FILES[i], &self.room)?;
        } else {
            save_file::store_record(disk, FILES[i], &self.record)?;
        }
        self.standing.waiting[i] = false;
        if self.standing.failing && self.standing.waiting == [false; 2] {
            self.standing.failing = false;
            self.full = true;
            if core::mem::take(&mut self.standing.reported) != [None, None] {
                self.standing.log.push(String::from("the unsaved hunt has been saved"));
            }
        }
        Ok(())
    }

    /// A hunt is over (`left`: the hunter left; otherwise died or
    /// restarted) with the original screens: it goes into the record as on
    /// the PC (`Hunt::take_record`: kills, the deploy, rounds and binocular
    /// scans), and on leaving its trophies and score into the save. A
    /// survival keeps no trophies; the trophy room keeps its moves and
    /// removals. `weapons`: `_RES.TXT` numbers of the carried ones.
    /// [`save_profiles`](Self::save_profiles) writes the files.
    pub fn keep_hunt(&mut self, hunt: &mut Hunt, weapons: &[usize], left: bool) {
        let kills = hunt.kills.len();
        let wave = hunt.wave();
        let area = String::from(self.area_numbered(hunt.area_no));
        let map = format!("AREA{}", hunt.area_no);
        let names: Vec<String> = weapons.iter().map(|&w| String::from(self.weapon_name(w))).collect();
        let weapon = |k: usize| names.get(k).cloned().unwrap_or_default();
        let end = HuntEnd { completed: left, map: &map, area: &area, weapon: &weapon };
        if let Some(lines) = hunt.take_record(&end) {
            lines.apply(&mut self.record);
            self.standing.waiting[PROFILE_RECORD as usize] = true;
        }
        self.set_wave(wave);
        if left && hunt.survival.is_none() {
            self.room = hunt.room.clone();
            self.standing.waiting[PROFILE_SAVE as usize] = true;
            let said = |saved: &str| {
                if hunt.opts.trophy {
                    format!("Trophy room {saved}")
                } else {
                    format!("Hunt {saved}: {kills} kill{}, score {}", if kills == 1 { "" } else { "s" }, hunt.room.score)
                }
            };
            let (done, not) = (said("saved"), said("not saved yet"));
            self.notice = Some(done.clone());
            self.standing.said = Some((done, not));
        } else if left {
            self.notice = Some(format!("Survival ended at wave {wave}, {kills} kill{}", if kills == 1 { "" } else { "s" }));
        }
    }

    /// Writes both files, as a hunt's end does with the original screens.
    /// Returns a bit per file that couldn't be written (`PROFILE_*`); what
    /// it holds waits.
    pub fn save_profiles(&mut self, disk: &mut dyn Disk) -> u32 {
        let mut failed = 0;
        for which in [PROFILE_SAVE, PROFILE_RECORD] {
            if let Err(why) = self.write_profile(disk, which) {
                failed |= 1 << which;
                if self.standing.waiting[which as usize] {
                    self.save_failed(which, why);
                }
            }
        }
        failed
    }

    fn save_failed(&mut self, which: u32, why: String) {
        self.full |= !self.standing.failing;
        self.standing.failing = true;
        let reported = &mut self.standing.reported[which as usize];
        if reported.as_ref() != Some(&why) {
            self.standing.log.push(format!("error: could not save the hunt: {why}; it is kept and will be tried again"));
            *reported = Some(why);
        }
    }

    /// `ms` pass: now and then what failed is tried again. Whether the
    /// notice changed, so the screen is to be drawn again.
    pub fn retry_profiles(&mut self, disk: &mut dyn Disk, ms: u32) -> bool {
        if !self.standing.failing || !self.standing.clock.due(ms) {
            return false;
        }
        for which in [PROFILE_SAVE, PROFILE_RECORD] {
            if self.standing.waiting[which as usize] {
                if let Err(why) = self.write_profile(disk, which) {
                    self.save_failed(which, why);
                }
            }
        }
        !self.standing.failing
    }

    /// Whether the notice shows: a write has failed and is waiting.
    pub fn save_failing(&self) -> bool {
        self.standing.failing
    }

    /// The title's line.
    pub fn title_notice(&self) -> Option<&str> {
        let notice = self.notice.as_deref()?;
        match &self.standing.said {
            Some((done, not)) if self.save_failing() && done == notice => Some(not),
            _ => Some(notice),
        }
    }

    /// The lines to log since the last call.
    pub fn take_save_log(&mut self) -> Vec<String> {
        core::mem::take(&mut self.standing.log)
    }

    /// The notice over a menu page, while a write waits.
    pub(super) fn draw_save_notice(&self, c: &mut Canvas) {
        if !self.save_failing() {
            return;
        }
        c.fill(NOTICE_BOX, [0, 0, 0, 190]);
        c.text_centered(self.font(), NOTICE_BOX, 18.0, NOTICE_INK, NOTICE);
    }
}
