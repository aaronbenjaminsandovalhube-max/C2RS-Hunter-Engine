//! A finished hunt's summary (`Hunt::finish`), what became of each trophy,
//! and the evacuation countdown.

use super::support::setup;
use crate::game::{
    Ending, GameEvent, Hunt, HuntEnd, HuntInput, HuntKind, SurvivalOptions, TrophyFate,
};
#[cfg(not(feature = "std"))]
use alloc::{string::String, vec, vec::Vec};
use c2_formats::sav::TrophyItem;

fn weapon(_: usize) -> String {
    "Rifle".into()
}

fn end(completed: bool) -> HuntEnd<'static> {
    HuntEnd {
        completed,
        map: "AREA1",
        area: "Delta",
        weapon: &weapon,
        best_score: 0,
    }
}

/// A hunt with one kill of the target animal, worth `score` points.
fn bagged(score: f32) -> (crate::area::Area, Hunt) {
    let (area, mut hunt, _) = setup(false);
    hunt.herd.species[1].info.base_score = score;
    hunt.herd.species[1].info.name = "Stego".into();
    hunt.room.score = 100;
    hunt.opts.targets = c2_formats::bits::Bits::bit(hunt.herd.chars[0].ai as usize);
    hunt.debug_bag(&area, 0, &mut Vec::new());
    (area, hunt)
}

fn another(hunt: &mut Hunt, area: &crate::area::Area) {
    let mut c = hunt.herd.chars[0].clone();
    c.health = 1;
    hunt.herd.chars.push(c);
    let i = hunt.herd.chars.len() - 1;
    hunt.debug_bag(area, i, &mut Vec::new());
}

#[test]
fn a_hunt_left_alive_summarises_what_it_banked_once() {
    let (_, mut hunt) = bagged(40.0);
    hunt.shots_made = 3;
    hunt.time_s = 372.4;
    let gained = hunt.room.score - 100;
    let done = hunt.finish(&end(true)).expect("finished");
    let s = &done.summary;
    assert_eq!((s.ending, s.kind), (Ending::Escaped, HuntKind::Hunt));
    assert_eq!(
        (s.points(), s.account, s.account_after()),
        (gained, 100, 100 + gained)
    );
    assert_eq!((s.shots, s.seconds, s.area.as_str()), (3, 372, "Delta"));
    let k = &s.kills[0];
    assert_eq!((k.animal.as_str(), k.weapon.as_str()), ("Stego", "Rifle"));
    assert_eq!(
        (k.trophy, k.tranq, k.off_target),
        (TrophyFate::Stand(0), false, false)
    );
    assert_eq!(done.record.expect("a record").kills.len(), 1);
    assert!(s.death.is_none());
    // Finishing again gives nothing, so nothing can be written twice.
    assert_eq!(hunt.finish(&end(true)), None);
    assert_eq!(hunt.take_record(&end(true)), None);
}

#[test]
fn a_death_banks_nothing_and_names_the_killer() {
    let (area, mut hunt) = bagged(40.0);
    let gained = hunt.room.score - 100;
    hunt.kill_hunter(&area, Some(0), 0, false, &mut Vec::new());
    let s = hunt.finish(&end(false)).expect("finished").summary;
    assert_eq!(s.ending, Ending::Died);
    assert_eq!((s.points(), s.account_after()), (gained, 100));
    let d = s.death.expect("dead");
    assert_eq!((d.kind, d.killer.as_str()), (0, "Stego"));
}

#[test]
fn a_forfeit_and_a_restart_bank_nothing() {
    let (_, mut hunt) = bagged(40.0);
    hunt.outcome = Some(crate::game::Outcome::Died);
    let s = hunt.finish(&end(false)).expect("finished").summary;
    assert_eq!((s.ending, s.account_after()), (Ending::Forfeited, 100));
    let (_, mut hunt) = bagged(40.0);
    let done = hunt.finish(&end(false)).expect("finished");
    assert_eq!(done.summary.ending, Ending::Abandoned);
    // The restart is recorded: deployed, not a death, not a completed hunt.
    let record = done.record.expect("recorded");
    assert!(record.hunt.is_none());
    assert!(!record.deploy.expect("deployed").died);
    assert_eq!(record.kills.len(), 1);
}

#[test]
fn survival_observer_and_trophy_room_are_told_apart() {
    let (area, mut hunt, _) = setup(false);
    hunt.start_survival(
        &area,
        SurvivalOptions {
            roster: vec![(1, 0)],
            ..Default::default()
        },
    );
    let s = hunt.finish(&end(true)).expect("finished").summary;
    assert_eq!(s.kind, HuntKind::Survival);
    for observer in [true, false] {
        let (_, mut hunt, _) = setup(false);
        hunt.opts.observer = observer;
        hunt.opts.trophy = !observer;
        let done = hunt.finish(&end(true)).expect("finished");
        let kind = if observer {
            HuntKind::Observer
        } else {
            HuntKind::TrophyRoom
        };
        assert_eq!(done.summary.kind, kind);
        assert!(done.record.is_none());
    }
}

#[test]
fn a_kills_trophy_says_what_became_of_it() {
    // Not a target: scored half, and said so.
    let (area, mut hunt, _) = setup(false);
    hunt.herd.species[1].info.base_score = 40.0;
    hunt.debug_bag(&area, 0, &mut Vec::new());
    assert!(hunt.kills[0].off_target);
    // Tranquilized: no trophy.
    let (area, mut hunt, _) = setup(false);
    hunt.opts.tranq = true;
    hunt.debug_bag(&area, 0, &mut Vec::new());
    assert_eq!(hunt.kills[0].trophy, TrophyFate::Unkept);
    // A full room: the 24th stand is replaced, and a later kill that takes it
    // again leaves the earlier one without.
    let (area, mut hunt, _) = setup(false);
    for b in &mut hunt.room.bodies {
        b.ctype = 1;
    }
    hunt.debug_bag(&area, 0, &mut Vec::new());
    another(&mut hunt, &area);
    assert_eq!(hunt.kills[0].trophy, TrophyFate::Replaced(23));
    let s = hunt.summary(&end(true));
    assert_eq!(s.kills[0].trophy, TrophyFate::Overwritten);
    assert_eq!(s.kills[1].trophy, TrophyFate::Replaced(23));
    // Every stand locked: none.
    let (area, mut hunt, _) = setup(false);
    for b in &mut hunt.room.bodies {
        *b = TrophyItem {
            ctype: 1,
            ..Default::default()
        };
        b.set_locked(true);
    }
    let mut out = Vec::new();
    hunt.debug_bag(&area, 0, &mut out);
    assert_eq!(hunt.kills[0].trophy, TrophyFate::NoStand);
    assert!(!out.iter().any(|e| matches!(e, GameEvent::Trophy { .. })));
    // A spot table with every stand taken: none either.
    let (area, mut hunt, _) = setup(false);
    hunt.herd.trophy_spots = vec![c2_formats::mee::TrophySpot::default()];
    for b in &mut hunt.room.bodies {
        b.ctype = 1;
    }
    hunt.debug_bag(&area, 0, &mut Vec::new());
    assert_eq!(hunt.kills[0].trophy, TrophyFate::NoStand);
}

#[test]
fn huge_kills_are_held_in_range_and_their_sums_saturate() {
    // Two kills worth far more than any game's: each is held at the most a
    // kill is worth, so the summary's sums stay exact.
    let (area, mut hunt) = bagged(1.0e12);
    another(&mut hunt, &area);
    assert_eq!(
        (hunt.kills[0].score, hunt.kills[1].score),
        (1_000_000, 1_000_000)
    );
    let s = hunt.summary(&end(true));
    assert_eq!(
        (s.points(), s.account, s.account_after()),
        (2_000_000, 100, 2_000_100)
    );
    // Kills past that (a record kept by other means) saturate the sums.
    for k in &mut hunt.kills {
        k.score = i32::MAX;
    }
    hunt.room.score = -100;
    let s = hunt.summary(&end(true));
    assert_eq!(
        (s.points(), s.account, s.account_after()),
        (i32::MAX, i32::MIN, -1)
    );
}

#[test]
fn a_registry_id_is_never_shown_as_a_skin() {
    let (area, mut hunt) = bagged(1.0);
    hunt.herd.species[1].record_as = Some(crate::dino::variants::RecordAs {
        animal: "Stegosaurus".into(),
        skin: "genesis:models/main_hunt/stego.car".into(),
    });
    another(&mut hunt, &area);
    let s = hunt.summary(&end(true));
    assert_eq!(s.kills[1].animal, "Stegosaurus");
    assert_eq!(s.kills[1].skin, "");
    hunt.herd.species[1].record_as = Some(crate::dino::variants::RecordAs {
        animal: "Stegosaurus".into(),
        skin: "striped".into(),
    });
    assert_eq!(hunt.summary(&end(true)).kills[0].skin, "striped");
}

#[test]
fn the_countdown_counts_the_originals_seconds() {
    let (area, mut h, car) = setup(false);
    let cars = [None, Some(&car)];
    let mut out = Vec::new();
    assert_eq!(h.evacuation_seconds(), None);
    h.leave_now();
    assert_eq!(h.evacuation_seconds(), Some(5), "1 + ExitTime / 1000");
    for (ticks, left) in [(1, 4), (100, 3), (298, 1)] {
        for _ in 0..ticks {
            h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
        }
        assert_eq!(h.evacuation_seconds(), Some(left));
    }
    // Pause holds it.
    h.toggle_pause();
    h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    assert_eq!(h.evacuation_seconds(), Some(1));
    h.resume();
    h.tick(&area, &cars, &HuntInput::default(), 10, &mut out);
    assert_eq!(h.evacuation_seconds(), None);
    assert_eq!(h.outcome(), Some(crate::game::Outcome::Exited));
}
