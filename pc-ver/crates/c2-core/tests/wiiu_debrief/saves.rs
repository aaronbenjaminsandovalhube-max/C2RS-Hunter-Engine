//! A save the Wii U could not write: kept in the menu, tried again, shown by
//! a notice and never called saved.

use super::*;
use c2_core::game::SurvivalOptions;
use c2_core::save_queue::{NOTICE, RETRY_MS};

/// A hunt left alive with `score`, as `c2_hunt_finish` keeps it.
fn left(menu: &mut Menu, score: i32) -> Hunt {
    let (_, mut hunt) = hunt();
    hunt.room.score = score;
    menu.keep_hunt(&mut hunt, &[], true);
    hunt
}

fn survival() -> SurvivalOptions {
    SurvivalOptions {
        roster: vec![(1, 0)],
        ..Default::default()
    }
}

fn score(card: &Card) -> Option<i32> {
    let bytes = card.get("trophy00.sav")?;
    Some(sav::parse(bytes).expect("a save").score)
}

fn record(card: &Card) -> Record {
    card.get("trophy00.rec").map_or_else(Record::default, |b| {
        Record::parse(&String::from_utf8_lossy(b))
    })
}

#[test]
fn a_hunt_that_saves_is_called_saved() {
    let (mut menu, mut card) = (Menu::new(font()), Card::default());
    left(&mut menu, 40);
    assert_eq!(menu.save_profiles(&mut card), 0);
    assert!(!menu.save_failing());
    assert_eq!(menu.title_notice(), Some("Hunt saved: 0 kills, score 40"));
    assert_eq!(score(&card), Some(40));
    assert_eq!(record(&card).hunts_on("AREA1"), 1);
    assert!(menu.take_save_log().is_empty());
}

#[test]
fn a_failed_save_is_kept_tried_again_and_not_called_saved() {
    let (mut menu, mut card) = (Menu::new(font()), Card::default());
    card.full = true;
    left(&mut menu, 40);
    assert_eq!(menu.save_profiles(&mut card), 0b11);
    assert!(menu.save_failing());
    assert_eq!(
        menu.title_notice(),
        Some("Hunt not saved yet: 0 kills, score 40")
    );
    let log = menu.take_save_log();
    assert!(!log.is_empty() && log[0].contains("trophy00.sav") && log[0].contains("card full"));
    // The menu keeps what was earned.
    assert_eq!(menu.room.score, 40);
    // Nothing until a try is due, and a failure is logged once.
    card.full = false;
    assert!(!menu.retry_profiles(&mut card, RETRY_MS - 1));
    assert_eq!(score(&card), None);
    card.full = true;
    assert!(!menu.retry_profiles(&mut card, 1), "no change to show");
    let again = menu.take_save_log();
    assert!(menu.save_failing() && again.len() <= 1, "{again:?}");
    assert!(!menu.retry_profiles(&mut card, RETRY_MS));
    assert!(menu.take_save_log().is_empty());
    card.full = false;
    assert!(menu.retry_profiles(&mut card, RETRY_MS), "redraw");
    assert!(!menu.save_failing());
    assert_eq!(menu.title_notice(), Some("Hunt saved: 0 kills, score 40"));
    assert_eq!(score(&card), Some(40));
    assert_eq!(record(&card).hunts_on("AREA1"), 1);
    assert_eq!(menu.take_save_log(), ["the unsaved hunt has been saved"]);
    assert!(!menu.retry_profiles(&mut card, RETRY_MS));
}

#[test]
fn a_death_waits_with_its_record_and_no_points() {
    let (mut menu, mut card) = (Menu::new(font()), Card::default());
    menu.room.score = 7;
    card.full = true;
    let (_, mut hunt) = hunt();
    hunt.room.score = 90;
    die(&mut hunt);
    menu.keep_hunt(&mut hunt, &[], false);
    // Once, however often the hunt is closed.
    menu.keep_hunt(&mut hunt, &[], false);
    menu.save_profiles(&mut card);
    assert!(menu.save_failing());
    assert_eq!(menu.room.score, 7);
    card.full = false;
    menu.retry_profiles(&mut card, RETRY_MS);
    assert_eq!(record(&card).deaths_on("AREA1"), 1);
    assert_eq!(record(&card).deploys_on("AREA1"), 1);
    assert_eq!(score(&card), None, "the save has nothing to write");
}

#[test]
fn a_survival_keeps_no_save() {
    let (mut menu, mut card) = (Menu::new(font()), Card::default());
    let (area, mut hunt) = hunt();
    hunt.start_survival(&area, survival());
    hunt.room.score = 90;
    menu.keep_hunt(&mut hunt, &[], true);
    assert_eq!(menu.room.score, 0);
    assert_eq!(
        menu.title_notice(),
        Some("Survival ended at wave 0, 0 kills")
    );
    menu.save_profiles(&mut card);
    assert!(!menu.save_failing());
}

/// A later DHC OS hunt writes the whole files, so what waited goes with it.
#[test]
fn a_screens_save_takes_what_waited_with_it() {
    let mut s = Sim::new();
    s.card.full = true;
    left(&mut s.menu, 40);
    s.menu.save_profiles(&mut s.card);
    assert!(s.menu.save_failing());
    s.card.full = false;
    s.hunt.room.score = 55;
    s.hunt.leave_now();
    s.run(5_000);
    assert_eq!(s.title(), "Hunt Successful!");
    assert!(!s.menu.save_failing());
    assert_eq!(score(&s.card), Some(55));
    assert_eq!(record(&s.card).hunts_on("AREA1"), 2);
}

/// The notice: a quad of its own over the hunt, the top right corner of the
/// menus.
#[test]
fn the_notice_shows_over_the_hunt_and_the_menus_while_it_waits() {
    let (mut menu, mut card) = (Menu::new(font()), Card::default());
    menu.load_settings("dhc_terminal=0\nhints=1\n");
    let (area, mut live) = hunt();
    let before = notices(&menu, &area, &live, false).len();
    let draw = |menu: &Menu| {
        let mut px = vec![0u8; 1280 * 720 * 4];
        menu.draw(
            &mut ui::Canvas::new(&mut px, 1280, 1280, 720),
            menu::Surface::Tv,
        );
        px
    };
    menu.open_title();
    let clean = draw(&menu);
    card.full = true;
    left(&mut menu, 40);
    menu.save_profiles(&mut card);
    assert_eq!(
        notices(&menu, &area, &live, false).len(),
        before + overlay::QUAD_FLOATS
    );
    // Over a dead hunter too.
    die(&mut live);
    assert!(!notices(&menu, &area, &live, false).is_empty());
    menu.open_title();
    menu.notice = None;
    let shown = draw(&menu);
    let corner = |px: &[u8]| -> Vec<u8> {
        (0..28)
            .flat_map(|y| px[(y * 1280 + 980) * 4..(y + 1) * 1280 * 4].to_vec())
            .collect()
    };
    assert_ne!(corner(&clean), corner(&shown), "{NOTICE}");
    for page in ["death", "title"] {
        if page == "death" {
            menu.open_death(0, 0);
        } else {
            menu.open_title();
        }
        assert_ne!(corner(&clean), corner(&draw(&menu)), "{page}");
    }
    card.full = false;
    menu.retry_profiles(&mut card, RETRY_MS);
    menu.open_title();
    menu.notice = None;
    assert_eq!(corner(&clean), corner(&draw(&menu)));
}

/// main.c's quad buffers hold `OVERLAY_QUADS` quads; the overlay never asks
/// for more.
#[test]
fn the_overlay_fits_the_quads_main_c_holds() {
    let header = include_str!("../../../../../wiiu-ver/perf-probe/menu.h");
    assert!(header.contains(&format!("OVERLAY_QUADS = {},", overlay::MAX_QUADS)));
}

/// The recap said SAVED after a survival, of which only the record is
/// written here.
#[test]
fn a_survivals_recap_does_not_say_it_was_saved() {
    let mut s = Sim::new();
    s.hunt.start_survival(&s.area, survival());
    s.hunt.leave_now();
    assert_eq!(s.run(5_000), STILL);
    assert_eq!(s.title(), "Survival Ended");
    let view = s.screens.view(&s.hunt).expect("the recap");
    let totals = &view.recap.expect("words").totals;
    assert_eq!(
        totals.last().map(String::as_str),
        Some("RECORD ONLY: NO SAVE")
    );
    assert!(totals.iter().all(|l| l != "SAVED"), "{totals:?}");
    assert!(s.card.get("trophy00.sav").is_none());
}

/// A hunt left alive is saved, and still says so.
#[test]
fn a_hunts_recap_still_says_saved() {
    let mut s = Sim::new();
    s.hunt.leave_now();
    s.run(5_000);
    let view = s.screens.view(&s.hunt).expect("the recap");
    let totals = &view.recap.expect("words").totals;
    assert!(totals.iter().any(|l| l.ends_with("SAVED")), "{totals:?}");
    assert!(s.card.get("trophy00.sav").is_some());
}
