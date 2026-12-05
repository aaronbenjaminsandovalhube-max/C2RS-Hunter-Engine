//! A console's waiting writes: what the original screens queue when the card
//! refuses it. The queue itself is also pinned by `c2-pc` `save::pending`.

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use c2_formats::sav::{self, Save};

use super::console::Saves;
use super::{RetryClock, RETRY_MS};
use crate::game::HuntRecord;
use crate::profile::new_player;
use crate::record::{HuntDone, Record};
use crate::save_file::Disk;

/// An SD card in memory.
#[derive(Default)]
pub(super) struct Card {
    pub files: Vec<(String, Vec<u8>)>,
    /// Nothing can be written.
    pub full: bool,
    /// Nor anything whose path starts so.
    pub bad: Vec<String>,
    /// What was written, in order.
    pub writes: Vec<String>,
}

impl Card {
    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files
            .iter()
            .find(|f| f.0 == path)
            .map(|f| f.1.as_slice())
    }

    pub fn put(&mut self, path: &str, bytes: &[u8]) {
        self.files.retain(|f| f.0 != path);
        self.files.push((path.into(), bytes.to_vec()));
    }

    pub fn score(&self) -> Option<i32> {
        self.get(SAV).map(|b| sav::parse(b).expect("a save").score)
    }

    pub fn record(&self) -> Record {
        self.get(REC).map_or_else(Record::default, |b| {
            Record::parse(core::str::from_utf8(b).expect("text"))
        })
    }
}

impl Card {
    fn refused(&self, path: &str) -> bool {
        self.full || self.bad.iter().any(|b| path.starts_with(b.as_str()))
    }
}

impl Disk for Card {
    fn read(&mut self, path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.get(path).map(<[u8]>::to_vec))
    }

    fn exists(&mut self, path: &str) -> Result<bool, String> {
        Ok(self.get(path).is_some())
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        if self.refused(path) {
            return Err("card full".to_string());
        }
        self.writes.push(path.into());
        self.put(path, bytes);
        Ok(())
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        if self.get(to).is_some() {
            return Err(format!("renamed over {to}"));
        }
        let f = self
            .files
            .iter_mut()
            .find(|f| f.0 == from)
            .ok_or("no such file")?;
        f.0 = to.into();
        Ok(())
    }

    fn remove(&mut self, path: &str) -> Result<(), String> {
        self.files.retain(|f| f.0 != path);
        Ok(())
    }

    fn make_dir(&mut self, dir: &str) -> Result<(), String> {
        if self.refused(dir) {
            return Err("card full".to_string());
        }
        Ok(())
    }
}

pub(super) const SAV: &str = "sd:/c2rs/trophy00.sav";
pub(super) const REC: &str = "sd:/c2rs/trophy00.rec";

pub(super) fn room(score: i32) -> Save {
    new_player("Hunter", 0, score)
}

/// One completed hunt's record lines, on `map`.
pub(super) fn lines(map: &str) -> HuntRecord {
    HuntRecord {
        hunt: Some(HuntDone {
            map: map.into(),
            date: 1,
        }),
        ..Default::default()
    }
}

fn hunt(s: &mut Saves, card: &mut Card, score: i32, map: &str) -> bool {
    s.hunt(card, SAV, REC, Some(room(score)), Some(lines(map)))
}

#[test]
fn the_retry_clock_is_due_every_five_seconds() {
    let mut clock = RetryClock::default();
    assert!(!clock.due(RETRY_MS - 1));
    assert!(clock.due(1));
    assert!(!clock.due(RETRY_MS - 1));
    assert!(clock.due(RETRY_MS));
    assert!(!clock.due(0));
}

#[test]
fn a_hunt_that_saves_leaves_nothing_waiting() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    assert!(hunt(&mut s, &mut card, 10, "AREA1"), "saved");
    assert!(!s.failing() && s.room(SAV).is_none());
    assert_eq!(card.score(), Some(10));
    assert_eq!(card.record().hunts_on("AREA1"), 1);
    assert!(s.take_log().is_empty());
}

#[test]
fn a_hunt_that_cannot_save_is_kept_retried_and_written_once() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.put(SAV, &sav::write(&room(5)));
    card.full = true;
    assert!(!hunt(&mut s, &mut card, 10, "AREA1"), "not reported saved");
    assert!(s.failing());
    // It reads as written: the next hunt builds on it.
    assert_eq!(s.room(SAV).map(|r| r.score), Some(10));
    let mut r = card.record();
    s.apply_records(REC, &mut r);
    assert_eq!(r.hunts_on("AREA1"), 1);
    assert_eq!(card.score(), Some(5), "the old save is kept");
    let log = s.take_log();
    assert_eq!(log.len(), 1);
    assert!(log[0].contains("trophy00.sav") && log[0].contains("card full"));
    // Tried again only when due, and the same failure is logged once.
    card.writes.clear();
    s.tick(&mut card, RETRY_MS - 1);
    card.full = false;
    s.tick(&mut card, 0);
    assert!(card.writes.is_empty(), "not due yet");
    card.full = true;
    s.tick(&mut card, 1);
    assert!(s.failing() && s.take_log().is_empty());
    card.full = false;
    s.tick(&mut card, RETRY_MS);
    assert!(!s.failing() && s.room(SAV).is_none());
    assert_eq!(card.score(), Some(10));
    assert_eq!(card.record().hunts_on("AREA1"), 1);
    assert_eq!(s.take_log(), vec!["the unsaved hunt has been saved"]);
    card.writes.clear();
    s.tick(&mut card, RETRY_MS);
    assert!(card.writes.is_empty(), "nothing written twice");
}

#[test]
fn a_death_waits_with_its_record_lines_only() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.full = true;
    assert!(!s.hunt(&mut card, SAV, REC, None, Some(lines("AREA1"))));
    assert!(s.failing() && s.room(SAV).is_none() && s.touches(REC));
    card.full = false;
    s.tick(&mut card, RETRY_MS);
    assert!(card.score().is_none(), "no save for a death");
    assert_eq!(card.record().hunts_on("AREA1"), 1);
}

#[test]
fn a_menu_change_replaces_the_waiting_save_and_keeps_the_record() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.full = true;
    hunt(&mut s, &mut card, 10, "AREA1");
    hunt(&mut s, &mut card, 30, "AREA2");
    assert!(!s.save(&mut card, SAV, REC, &room(55)));
    assert_eq!(s.room(SAV).map(|r| r.score), Some(55));
    card.full = false;
    s.tick(&mut card, RETRY_MS);
    assert_eq!(card.score(), Some(55), "no older save over it");
    let r = card.record();
    assert_eq!((r.hunts_on("AREA1"), r.hunts_on("AREA2")), (1, 1));
}

#[test]
fn a_menu_change_that_cannot_save_is_not_dropped() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.full = true;
    assert!(!s.save(&mut card, SAV, REC, &room(55)));
    assert!(s.failing());
    assert_eq!(s.room(SAV).map(|r| r.score), Some(55));
    // A later change takes its place in the queue.
    assert!(!s.save(&mut card, SAV, REC, &room(60)));
    card.full = false;
    card.writes.clear();
    s.tick(&mut card, RETRY_MS);
    assert_eq!(card.score(), Some(60));
    assert_eq!(card.writes.len(), 1, "one waiting save, not one a change");
}

#[test]
fn a_later_write_waits_behind_the_earlier_ones() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.full = true;
    hunt(&mut s, &mut card, 10, "AREA1");
    // A screen that writes by itself must not go past what waits.
    let why = s.before(&mut card, SAV).expect_err("still waiting");
    assert!(why.contains("card full"), "{why}");
    assert!(s.before(&mut card, REC).is_err());
    assert!(s.before(&mut card, "sd:/c2rs/trophy01.sav").is_ok());
    card.full = false;
    s.before(&mut card, SAV).expect("written first");
    assert_eq!(card.score(), Some(10));
    assert!(!s.failing());
}

#[test]
fn a_waiting_hunter_takes_up_a_slot() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.full = true;
    hunt(&mut s, &mut card, 10, "AREA1");
    assert!(s.touches(SAV));
    assert!(!s.touches("sd:/c2rs/trophy01.sav"));
}
