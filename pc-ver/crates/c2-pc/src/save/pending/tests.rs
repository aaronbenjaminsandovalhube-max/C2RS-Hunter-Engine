use std::path::PathBuf;

use c2_core::game::HuntRecord;
use c2_core::record::Record;
use c2_formats::sav;

use super::Pending;
use crate::save::new_player;

/// An empty folder of this test's own.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("c2-pending-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        Dir(dir)
    }

    fn files(&self) -> (PathBuf, PathBuf) {
        (self.0.join("trophy00.sav"), self.0.join("trophy00.rec"))
    }

    /// Takes the save's place with a folder, so it can't be written.
    fn block(&self) {
        std::fs::create_dir(self.files().0).expect("in the way");
    }

    fn unblock(&self) {
        std::fs::remove_dir(self.files().0).expect("cleared");
    }

    fn score(&self) -> Option<i32> {
        let bytes = std::fs::read(self.files().0).ok()?;
        Some(sav::parse(&bytes).expect("a save").score)
    }

    fn record(&self) -> Record {
        std::fs::read_to_string(self.files().1)
            .map(|t| Record::parse(&t))
            .unwrap_or_default()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn room(score: i32) -> sav::Save {
    new_player("t", 0, score)
}

/// One completed hunt's record lines, on `map`.
fn lines(map: &str) -> HuntRecord {
    HuntRecord {
        hunt: Some(c2_core::record::HuntDone {
            map: map.into(),
            date: 1,
        }),
        ..Default::default()
    }
}

fn push(q: &mut Pending, dir: &Dir, score: i32, map: &str, held: bool) -> u64 {
    let (s, r) = dir.files();
    q.push((&s, &r), Some(room(score)), Some(lines(map)), held)
}

#[test]
fn a_failed_write_waits_reads_as_written_and_is_written_once() {
    let dir = Dir::new("waits");
    dir.block();
    let mut q = Pending::default();
    push(&mut q, &dir, 10, "AREA1", false);
    assert!(!q.failing(), "not tried yet");
    let failed = q.flush(false).expect_err("blocked");
    assert!(failed.shown.starts_with("Could not write trophy00.sav: "));
    assert!(format!("{:#}", failed.error).contains(&*dir.0.to_string_lossy()));
    assert!(q.failing());
    // The record waits with its save, and both read as if written.
    assert_eq!(dir.record(), Record::default());
    assert_eq!(q.rooms_in(&dir.0)[0].score, 10);
    let mut r = Record::default();
    q.apply_records(&dir.files().1, &mut r);
    assert_eq!(r.hunts_on("AREA1"), 1);
    // A later hunt of the same hunter waits behind it, in order.
    push(&mut q, &dir, 30, "AREA2", false);
    assert!(q.flush(false).is_err());
    assert_eq!(q.rooms_in(&dir.0).len(), 1);
    assert_eq!(q.rooms_in(&dir.0)[0].score, 30, "the newest");
    dir.unblock();
    q.flush(false).expect("written");
    q.flush(false).expect("nothing left");
    assert!(!q.failing() && q.rooms_in(&dir.0).is_empty());
    assert_eq!(dir.score(), Some(30));
    let r = dir.record();
    assert_eq!((r.hunts_on("AREA1"), r.hunts_on("AREA2")), (1, 1));
}

#[test]
fn a_screens_hunt_is_its_own_until_released() {
    let dir = Dir::new("held");
    dir.block();
    let mut q = Pending::default();
    let id = push(&mut q, &dir, 10, "AREA1", true);
    assert!(q.flush(true).is_err());
    assert!(!q.failing(), "the screen shows it");
    q.flush(false).expect("not tried behind the screen");
    q.release(&[id]);
    assert!(q.flush(false).is_err() && q.failing());
    dir.unblock();
    q.flush(false).expect("written");
    assert_eq!(dir.score(), Some(10));
}

#[test]
fn only_the_hunt_given_up_is_discarded() {
    let dir = Dir::new("discard");
    dir.block();
    let mut q = Pending::default();
    push(&mut q, &dir, 10, "AREA1", false);
    let given_up = push(&mut q, &dir, 30, "AREA2", true);
    q.discard(&[given_up]);
    assert_eq!(q.rooms_in(&dir.0)[0].score, 10);
    dir.unblock();
    q.last_try();
    assert_eq!(dir.score(), Some(10));
    assert_eq!(dir.record().hunts_on("AREA2"), 0);
}

#[test]
fn a_menus_save_replaces_a_waiting_one_and_never_loses_the_record() {
    for written in [true, false] {
        let dir = Dir::new(if written { "menu" } else { "menu-failed" });
        let (s, _) = dir.files();
        dir.block();
        let mut q = Pending::default();
        push(&mut q, &dir, 10, "AREA1", false);
        push(&mut q, &dir, 30, "AREA2", false);
        assert!(q.flush(false).is_err());
        dir.unblock();
        if written {
            crate::save::store_at(&s, &room(55)).expect("the menu's");
        }
        q.newer_save(&s, &room(55), written);
        q.flush(false).expect("written");
        assert_eq!(dir.score(), Some(55), "no older save over it");
        let r = dir.record();
        assert_eq!((r.hunts_on("AREA1"), r.hunts_on("AREA2")), (1, 1));
    }
}

#[test]
fn a_deleted_hunters_writes_are_forgotten() {
    let dir = Dir::new("forget");
    dir.block();
    let mut q = Pending::default();
    push(&mut q, &dir, 10, "AREA1", false);
    assert!(q.flush(false).is_err());
    q.forget(&dir.files().0);
    dir.unblock();
    q.flush(false).expect("nothing");
    assert!(dir.score().is_none() && !q.failing());
}
