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
    // The folder's own (unique) name: Windows may show the path in its `\\?\` or
    // 8.3 short form, so the whole path is not compared.
    let leaf = dir.0.file_name().expect("a folder name").to_string_lossy();
    assert!(format!("{:#}", failed.error).contains(&*leaf));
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
    q.last_try(&[dir.0.join("recovery")]);
    assert!(!dir.0.join("recovery").exists(), "saved: no copy");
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

/// A folder's copy `n`: its save and record, if it has them.
fn copy(folder: &std::path::Path, n: u32) -> (Option<i32>, Option<Record>) {
    let file = |name: &str| std::fs::read(folder.join(format!("{n:04}-{name}")));
    (
        file("trophy00.sav")
            .ok()
            .map(|b| sav::parse(&b).expect("a save").score),
        file("trophy00.rec")
            .ok()
            .map(|b| Record::parse(&String::from_utf8_lossy(&b))),
    )
}

#[test]
fn a_hunt_unsaved_at_the_close_is_copied_elsewhere() {
    let dir = Dir::new("rescue");
    let mut q = Pending::default();
    crate::save::store_at(&dir.files().0, &room(5)).expect("the old save");
    // The save can't be replaced: something is where it is written first.
    std::fs::create_dir(dir.0.join("trophy00.sav.tmp")).expect("in the way");
    push(&mut q, &dir, 10, "AREA1", false);
    push(&mut q, &dir, 30, "AREA2", true);
    // The first place can't be a folder; the second takes the copy.
    let blocked = dir.0.join("blocked");
    std::fs::write(&blocked, b"a file").expect("in the way");
    let second = dir.0.join("second");
    let places = [blocked.join("recovery"), second.clone()];
    let said = q.last_try(&places);
    assert!(said.iter().any(|l| l.contains("not saved")), "{said:?}");
    let at = second.join("0001.txt");
    assert!(
        said.iter().any(|l| l.contains(&*at.to_string_lossy())),
        "{said:?}"
    );
    let (score, record) = copy(&second, 1);
    assert_eq!(score, Some(30), "the newest");
    let record = record.expect("the record as it would be");
    assert_eq!((record.hunts_on("AREA1"), record.hunts_on("AREA2")), (1, 1));
    let about = std::fs::read_to_string(&at).expect("its text");
    assert!(about.contains(&*dir.files().0.to_string_lossy()), "{about}");
    assert_eq!(dir.score(), Some(5), "the real save is left alone");
    // Again at the same close: said, not copied again.
    q.last_try(&places);
    assert!(!second.join("0002.txt").exists());
    // Nowhere to put one: said so, and nothing claimed.
    push(&mut q, &dir, 40, "AREA3", false);
    let said = q.last_try(&places[..1]);
    assert!(
        said.iter().any(|l| l.contains("no recovery copy")),
        "{said:?}"
    );
    assert!(!said.iter().any(|l| l.contains(" is at ")), "{said:?}");
}

#[test]
fn a_suspended_app_keeps_one_copy_of_what_it_cannot_save() {
    let dir = Dir::new("suspend");
    dir.block();
    let places = [dir.0.join("recovery")];
    let mut q = Pending::default();
    push(&mut q, &dir, 10, "AREA1", false);
    q.suspended(&places);
    q.suspended(&places);
    assert_eq!(copy(&places[0], 1).0, Some(10));
    assert!(!places[0].join("0002.txt").exists());
    // The save is still waiting, and written when it can be.
    dir.unblock();
    q.suspended(&places);
    assert_eq!(dir.score(), Some(10));
    assert!(!places[0].join("0002.txt").exists());
}

#[test]
fn a_hunt_given_up_is_not_copied() {
    let dir = Dir::new("given-up");
    dir.block();
    let places = [dir.0.join("recovery")];
    let mut q = Pending::default();
    let id = push(&mut q, &dir, 10, "AREA1", true);
    assert!(q.flush(true).is_err());
    q.discard(&[id]);
    assert!(q.last_try(&places).is_empty());
    assert!(!places[0].exists());
}

#[test]
fn settings_that_fail_to_write_are_tried_again() {
    let dir = Dir::new("settings");
    let path = dir.0.join("settings.txt");
    // A folder in the file's place can't be written.
    std::fs::create_dir(&path).expect("in the way");
    let mut pending = Pending::default();
    pending.keep_settings(path.clone(), "fog = 1\n".into());
    assert!(pending.failing());
    assert!(pending.flush(false).is_err());
    assert!(pending.failing(), "kept after a failed try");
    std::fs::remove_dir(&path).expect("cleared");
    assert!(pending.flush(false).is_ok());
    assert!(!pending.failing());
    assert_eq!(
        std::fs::read_to_string(&path).expect("written"),
        "fog = 1\n"
    );
}
