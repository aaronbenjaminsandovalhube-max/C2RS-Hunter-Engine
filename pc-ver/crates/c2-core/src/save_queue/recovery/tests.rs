//! Recovery copies: a hunt that couldn't be saved, kept elsewhere before it
//! would be dropped.

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

use c2_formats::sav;

use super::super::console::Saves;
use super::super::tests::{lines, room, Card, REC, SAV};
use super::{adopt, card_places, keep, RecordCopy, Unsaved, KEEP};
use crate::record::Record;

fn dirs() -> [String; 2] {
    card_places("sd:/", "sd:/c2rs/", "c2rs")
}

/// A hunt with `score` as a copy of it takes it.
fn copy(disk: &mut Card, dirs: &[String], score: i32) -> Result<String, String> {
    let save = room(score);
    let record = Record {
        best_wave: 2,
        ..Record::default()
    };
    keep(
        disk,
        dirs,
        &Unsaved {
            sav: SAV,
            rec: REC,
            room: Some(&save),
            record: Some(RecordCopy::Whole(&record)),
            hunter: Some(&save),
            note: None,
        },
    )
}

fn score_of(card: &Card, path: &str) -> i32 {
    sav::parse(card.get(path).expect(path))
        .expect("a save")
        .score
}

fn text(card: &Card, path: &str) -> String {
    String::from_utf8(card.get(path).expect(path).to_vec()).expect("text")
}

#[test]
fn a_consoles_places_are_outside_the_apps_folder_first() {
    assert_eq!(
        dirs(),
        ["sd:/c2rs-recovery/c2rs/", "sd:/c2rs/recovery/"].map(String::from)
    );
    assert_eq!(
        card_places("card:", "", "carnivores-probe"),
        ["card:c2rs-recovery/carnivores-probe/", "recovery/"].map(String::from)
    );
}

#[test]
fn a_copy_names_its_hunter_and_where_its_files_belong() {
    let mut card = Card::default();
    card.put(SAV, &sav::write(&room(5)));
    let at = copy(&mut card, &dirs(), 40).expect("written");
    assert_eq!(at, "sd:/c2rs-recovery/c2rs/0001.txt");
    let about = text(&card, &at);
    for said in [
        "Hunter: Hunter",
        "Score: 40",
        "0001-trophy00.sav -> sd:/c2rs/trophy00.sav",
        "0001-trophy00.rec -> sd:/c2rs/trophy00.rec",
        "Nothing is restored automatically",
    ] {
        assert!(about.contains(said), "{said}\n{about}");
    }
    let dir = "sd:/c2rs-recovery/c2rs/";
    assert_eq!(score_of(&card, &format!("{dir}0001-trophy00.sav")), 40);
    let record = Record::parse(&text(&card, &format!("{dir}0001-trophy00.rec")));
    assert_eq!(record.best_wave, 2);
    assert_eq!(score_of(&card, SAV), 5, "the real save is left alone");
}

#[test]
fn no_copy_or_save_is_ever_written_over() {
    let mut card = Card::default();
    let dir = "sd:/c2rs-recovery/c2rs/";
    // Something already under the first two numbers, one of them a file no
    // index knows of.
    card.put(&format!("{dir}0001.txt"), b"old");
    card.put(&format!("{dir}0002-trophy00.sav"), b"older");
    copy(&mut card, &dirs(), 1).expect("written");
    copy(&mut card, &dirs(), 2).expect("written");
    assert_eq!(text(&card, &format!("{dir}0001.txt")), "old");
    assert_eq!(text(&card, &format!("{dir}0002-trophy00.sav")), "older");
    assert_eq!(score_of(&card, &format!("{dir}0003-trophy00.sav")), 1);
    assert_eq!(score_of(&card, &format!("{dir}0004-trophy00.sav")), 2);
    // A lost index costs only the bound's memory, never a file.
    card.files.retain(|f| !f.0.ends_with("index.txt"));
    let at = copy(&mut card, &dirs(), 3).expect("written");
    assert_eq!(at, format!("{dir}0005.txt"));
    assert_eq!(score_of(&card, &format!("{dir}0003-trophy00.sav")), 1);
}

#[test]
fn only_so_many_are_kept_and_never_less_than_the_newest() {
    let mut card = Card::default();
    let dir = "sd:/c2rs-recovery/c2rs/";
    for score in 1..=KEEP as i32 + 3 {
        copy(&mut card, &dirs(), score).expect("written");
    }
    let saves: Vec<i32> = card
        .files
        .iter()
        .filter(|f| f.0.ends_with(".sav"))
        .map(|f| sav::parse(&f.1).expect("a save").score)
        .collect();
    assert_eq!(saves.len(), KEEP);
    assert!(saves.contains(&(KEEP as i32 + 3)), "the newest");
    assert!(!saves.contains(&3) && saves.contains(&4), "the oldest went");
    assert!(card.get(&format!("{dir}0003.txt")).is_none());
    assert_eq!(card.files.len(), 3 * KEEP + 1, "and its other files");
}

#[test]
fn the_next_place_takes_what_the_first_cannot() {
    let mut card = Card::default();
    card.bad.push("sd:/c2rs-recovery/".into());
    let at = copy(&mut card, &dirs(), 9).expect("written");
    assert_eq!(at, "sd:/c2rs/recovery/0001.txt");
    // Nowhere: said so, with every reason.
    card.full = true;
    let why = copy(&mut card, &dirs(), 9).expect_err("nowhere");
    assert!(why.contains("sd:/c2rs-recovery/c2rs/"), "{why}");
    assert!(why.contains("sd:/c2rs/recovery/"), "{why}");
}

#[test]
fn a_copy_written_in_part_is_not_called_a_copy() {
    let mut card = Card::default();
    let dir = "sd:/c2rs-recovery/c2rs/";
    for score in 0..KEEP as i32 {
        copy(&mut card, &dirs()[..1], score).expect("written");
    }
    card.bad.push(format!("{dir}0011-trophy00.rec"));
    let why = copy(&mut card, &dirs()[..1], 99).expect_err("part");
    assert!(why.contains("0011-trophy00.sav"), "what was written: {why}");
    assert_eq!(score_of(&card, &format!("{dir}0011-trophy00.sav")), 99);
    // No complete copy made room for it.
    assert!(card.get(&format!("{dir}0001-trophy00.sav")).is_some());
}

#[test]
fn nothing_to_keep_writes_nothing() {
    let mut card = Card::default();
    let none = Unsaved {
        sav: SAV,
        rec: REC,
        room: None,
        record: None,
        hunter: None,
        note: None,
    };
    assert!(keep(&mut card, &dirs(), &none).is_err());
    assert!(card.files.is_empty());
}

#[test]
fn copies_move_to_a_place_the_player_reaches() {
    let mut card = Card::default();
    let inside = ["app:/recovery/".to_string()];
    let outside = "sd:/recovery/";
    copy(&mut card, &inside, 7).expect("written");
    // The player's place has one already.
    copy(&mut card, &[outside.to_string()], 3).expect("written");
    card.bad.push(outside.into());
    assert!(adopt(&mut card, &inside[0], outside).is_empty());
    assert_eq!(score_of(&card, "app:/recovery/0001-trophy00.sav"), 7);
    card.bad.clear();
    let moved = adopt(&mut card, &inside[0], outside);
    assert_eq!(moved.len(), 1);
    assert!(moved[0].contains("sd:/recovery/0002.txt"), "{moved:?}");
    assert_eq!(score_of(&card, "sd:/recovery/0002-trophy00.sav"), 7);
    assert_eq!(score_of(&card, "sd:/recovery/0001-trophy00.sav"), 3);
    assert!(text(&card, "sd:/recovery/0002.txt").contains("0002-trophy00.sav -> "));
    assert!(!card
        .files
        .iter()
        .any(|f| f.0.contains("trophy00") && f.0.starts_with("app:")));
    assert!(adopt(&mut card, &inside[0], outside).is_empty());
}

// ---- What waits in the queue ---------------------------------------------

#[test]
fn closing_with_a_save_waiting_keeps_a_copy_of_the_files_as_they_would_be() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.put(SAV, &sav::write(&room(5)));
    let mut old = Record::default();
    lines("AREA3").apply(&mut old);
    card.put(REC, old.write().as_bytes());
    card.bad.push("sd:/c2rs/".into());
    s.hunt(&mut card, SAV, REC, Some(room(10)), Some(lines("AREA1")));
    s.hunt(&mut card, SAV, REC, Some(room(30)), Some(lines("AREA2")));
    let said = s.close(&mut card, &dirs());
    assert!(said.iter().any(|l| l.contains("not saved")), "{said:?}");
    let at = "sd:/c2rs-recovery/c2rs/0001.txt";
    assert!(said.iter().any(|l| l.contains(at)), "{said:?}");
    assert!(s.take_log().iter().any(|l| l.contains(at)), "logged");
    let dir = "sd:/c2rs-recovery/c2rs/";
    assert_eq!(score_of(&card, &format!("{dir}0001-trophy00.sav")), 30);
    let r = Record::parse(&text(&card, &format!("{dir}0001-trophy00.rec")));
    assert_eq!(
        ["AREA1", "AREA2", "AREA3"].map(|a| r.hunts_on(a)),
        [1, 1, 1]
    );
    // Nothing was restored or overwritten.
    assert_eq!(score_of(&card, SAV), 5);
    // Said again, not written again, until something new waits.
    let said = s.close(&mut card, &dirs());
    assert!(said.iter().any(|l| l.contains(at)), "{said:?}");
    assert!(card.get(&format!("{dir}0002.txt")).is_none());
    s.save(&mut card, SAV, REC, &room(31));
    s.close(&mut card, &dirs());
    assert_eq!(score_of(&card, &format!("{dir}0002-trophy00.sav")), 31);
}

#[test]
fn closing_writes_what_it_can_and_then_keeps_no_copy() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.full = true;
    s.hunt(&mut card, SAV, REC, Some(room(10)), Some(lines("AREA1")));
    card.full = false;
    assert!(s.close(&mut card, &dirs()).is_empty());
    assert!(!card.files.iter().any(|f| f.0.contains("recovery")));
}

#[test]
fn a_death_keeps_the_record_and_an_unreadable_one_only_the_new_lines() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.put(SAV, &sav::write(&room(5)));
    card.put(REC, &[0xff, 0xfe]);
    s.hunt(&mut card, SAV, REC, None, Some(lines("AREA1")));
    s.close(&mut card, &dirs());
    let dir = "sd:/c2rs-recovery/c2rs/";
    assert!(card.get(&format!("{dir}0001-trophy00.sav")).is_none());
    assert!(card.get(&format!("{dir}0001-trophy00.rec")).is_none());
    let part = text(&card, &format!("{dir}0001-trophy00.rec.lines-only"));
    assert!(!part.contains("best_wave"), "safe to add by hand: {part}");
    assert_eq!(Record::parse(&part).hunts_on("AREA1"), 1);
    let about = text(&card, &format!("{dir}0001.txt"));
    assert!(about.contains("Score: 5"), "whose it is: {about}");
    assert!(about.contains("don't copy it over"), "{about}");
    assert_eq!(card.get(REC), Some(&[0xff, 0xfe][..]), "kept");
}

#[test]
fn a_copy_that_cannot_be_written_is_said_so() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.full = true;
    s.hunt(&mut card, SAV, REC, Some(room(10)), None);
    let said = s.close(&mut card, &dirs());
    assert!(
        said.iter().any(|l| l.contains("no recovery copy")),
        "{said:?}"
    );
    assert!(!said.iter().any(|l| l.contains("is at")), "{said:?}");
    assert_eq!(s.room(SAV).map(|r| r.score), Some(10), "still kept");
    // The next close tries again.
    card.full = false;
    card.bad.push("sd:/c2rs/t".into());
    let said = s.close(&mut card, &dirs());
    assert!(said.iter().any(|l| l.contains("0001.txt")), "{said:?}");
}

#[test]
fn what_a_screen_held_goes_to_the_queue_and_from_there_to_a_copy() {
    let (mut s, mut card) = (Saves::default(), Card::default());
    card.full = true;
    s.keep(SAV, REC, Some(room(12)), Some(lines("AREA1")));
    card.full = false;
    card.bad.push("sd:/c2rs/t".into());
    let said = s.close(&mut card, &dirs());
    assert!(said.iter().any(|l| l.contains("0001.txt")), "{said:?}");
    let dir = "sd:/c2rs-recovery/c2rs/";
    assert_eq!(score_of(&card, &format!("{dir}0001-trophy00.sav")), 12);
}
