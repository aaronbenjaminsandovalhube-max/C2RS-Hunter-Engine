//! Mission hunts: the locked loadout, the kill counter, the limit, the exit
//! and how the hunt ends.

use super::support::{rifle, setup};
use crate::area::Area;
use crate::game::{
    Fail, GameEvent, Hunt, HuntInput, HuntKill, MissionPlan, MissionResult, Outcome, TrophyFate,
    WeaponAnims, Weapons,
};
use crate::CELL;
#[cfg(not(feature = "std"))]
use alloc::{string::String, vec, vec::Vec};
use c2_formats::bits::Bits;
use c2_formats::mission::Kill;

fn ticks(h: &mut Hunt, area: &Area, ms: i32) {
    let mut ev: Vec<GameEvent> = Vec::new();
    for _ in 0..ms / 10 {
        h.tick(area, &[], &HuntInput::default(), 10, &mut ev);
    }
}

fn kill(ctype: usize) -> HuntKill {
    HuntKill {
        ctype,
        score: 10,
        range: 20.0,
        weapon: 0,
        scale: 1.0,
        tranq: false,
        off_target: false,
        trophy: TrophyFate::Unkept,
    }
}

fn req(name: &str, count: u32) -> Kill {
    Kill {
        name: name.into(),
        count,
    }
}

/// A hunt with animal 0 "Rex" and 1 "Stego", far from the hunter.
fn hunt_with(plan: MissionPlan) -> (Area, Hunt) {
    let (area, mut h, _) = setup(false);
    h.herd.species[0].info.name = "Rex".into();
    h.herd.species[1].info.name = "Stego".into();
    h.herd.chars[0].pos = [900.0 * CELL, 0.0, 900.0 * CELL];
    h.start_mission(plan);
    (area, h)
}

fn plan(kills: Vec<Kill>) -> MissionPlan {
    MissionPlan {
        id: "m".into(),
        kills,
        ..MissionPlan::default()
    }
}

#[test]
fn kills_count_only_listed_species() {
    let (_, mut h) = hunt_with(plan(vec![req("Rex", 2)]));
    h.kills = vec![kill(1), kill(1), kill(0)];
    assert!(!h.mission_kills_met());
    h.kills.push(kill(0));
    assert!(h.mission_kills_met());
    assert_eq!(h.mission_progress(), vec![(2, 2)]);
}

#[test]
fn an_unnamed_kill_counts_the_missions_animals() {
    let mut p = plan(vec![req("", 2)]);
    p.animals = vec!["rex".into()];
    let (_, mut h) = hunt_with(p);
    h.kills = vec![kill(1), kill(0)];
    assert!(!h.mission_kills_met());
    h.kills.push(kill(0));
    assert!(h.mission_kills_met());
}

#[test]
fn a_tranquilized_animal_does_not_count() {
    let (_, mut h) = hunt_with(plan(vec![req("Rex", 1)]));
    let mut k = kill(0);
    k.tranq = true;
    h.kills = vec![k];
    assert!(!h.mission_kills_met());
}

#[test]
fn exit_ignored_until_kills_met() {
    let mut p = plan(vec![req("Rex", 1)]);
    let (x, z) = (500.0, 500.0);
    p.exits = vec![[x, z]];
    let (area, mut h) = hunt_with(p);
    ticks(&mut h, &area, 100);
    assert!(h.mission().unwrap().result.is_none());
    assert_eq!(h.outcome(), None);
    h.kills.push(kill(0));
    ticks(&mut h, &area, 100);
    assert!(matches!(
        h.mission().unwrap().result,
        Some(MissionResult::Complete(_))
    ));
    assert_eq!(h.outcome(), Some(Outcome::Exited));
}

#[test]
fn a_mission_without_kills_completes_at_the_exit() {
    let mut p = plan(vec![]);
    p.exits = vec![[500.0, 500.0]];
    let (area, mut h) = hunt_with(p);
    ticks(&mut h, &area, 50);
    assert_eq!(h.outcome(), Some(Outcome::Exited));
    assert_eq!(h.mission_end().unwrap().seconds, Some(1));
}

#[test]
fn an_exit_away_from_the_hunter_does_not_complete() {
    let mut p = plan(vec![]);
    p.exits = vec![[600.0, 500.0]];
    let (area, mut h) = hunt_with(p);
    ticks(&mut h, &area, 200);
    assert_eq!(h.outcome(), None);
}

#[test]
fn time_limit_pauses_with_game() {
    let mut p = plan(vec![req("Rex", 1)]);
    p.limit_s = 1;
    let (area, mut h) = hunt_with(p);
    h.paused = true;
    ticks(&mut h, &area, 5_000);
    assert!(h.mission().unwrap().result.is_none());
    h.paused = false;
    ticks(&mut h, &area, 500);
    assert_eq!(h.mission().unwrap().seconds_left(), Some(1));
    ticks(&mut h, &area, 600);
    assert_eq!(
        h.mission().unwrap().result,
        Some(MissionResult::Failed(Fail::TimeUp))
    );
    assert_eq!(h.outcome(), Some(Outcome::Died));
    assert_eq!(h.mission_end().unwrap().seconds, None);
}

#[test]
fn death_fails_mission() {
    let (area, mut h) = hunt_with(plan(vec![req("Rex", 1)]));
    h.death = Some(crate::game::DeathCam {
        body: 0,
        killer: None,
        time: 1,
        pos: [0.0; 3],
        alpha: 0.0,
        beta: 0.0,
        base: 824.0,
        lift: 256.0,
        kind: 0,
    });
    h.health = 0;
    ticks(&mut h, &area, 20);
    assert_eq!(
        h.mission().unwrap().result,
        Some(MissionResult::Failed(Fail::Died))
    );
}

#[test]
fn leaving_early_fails_mission() {
    let (area, mut h) = hunt_with(plan(vec![req("Rex", 1)]));
    assert!(h.exit_forfeits());
    h.exit_prompt = true;
    h.confirm_exit();
    ticks(&mut h, &area, 5_000);
    assert_eq!(h.outcome(), Some(Outcome::Died));
    assert_eq!(h.mission_end().unwrap().seconds, None);
}

#[test]
fn completion_saves_trophy_only_when_enabled() {
    let mut p = plan(vec![]);
    p.exits = vec![[500.0, 500.0]];
    p.trophies = false;
    let (_, h) = hunt_with(p.clone());
    assert!(!h.saves_room());
    p.trophies = true;
    let (_, h) = hunt_with(p);
    assert!(h.saves_room());
    let (_, h, _) = setup(false);
    assert!(h.saves_room());
}

#[test]
fn locked_loadout_restricts_picks() {
    let (_, mut h, _) = setup(false);
    let mut other = rifle();
    other.name = "Shotgun".into();
    h.weapons = Weapons::new(
        vec![rifle(), other],
        vec![WeaponAnims::uniform(100), WeaponAnims::uniform(100)],
        Bits::bit(0) | Bits::bit(1),
        false,
    );
    let mut p = plan(vec![]);
    p.weapons = vec!["shotgun".into()];
    h.start_mission(p);
    assert!(!h.weapons.present.has(0));
    assert!(h.weapons.present.has(1));
    assert_eq!(h.weapons.current, 1);
}

#[test]
fn a_lock_naming_no_carried_weapon_leaves_the_hunter_armed() {
    let (_, mut h, _) = setup(false);
    let mut p = plan(vec![]);
    p.weapons = vec!["Cannon".into()];
    h.start_mission(p);
    assert!(h.weapons.present.has(0));
}

#[test]
fn entry_choice_respects_listed_entries() {
    let mut p = plan(vec![]);
    assert_eq!(p.entry(3), None);
    p.entries = vec![[10.0, 20.0], [30.0, 40.0]];
    assert_eq!(p.entry(0), Some([10.0, 20.0]));
    assert_eq!(p.entry(3), Some([30.0, 40.0]));
}

#[test]
fn start_cell_lands_on_dry_ground() {
    let (area, _, _) = setup(false);
    let mut p = plan(vec![]);
    p.entries = vec![[300.0, 300.0]];
    let c = p.start_cell(&area, 0).expect("dry cell");
    assert!((c.0 as i32 - 300).abs() <= 16 && (c.1 as i32 - 300).abs() <= 16);
}

#[test]
fn a_regular_hunt_has_no_mission_end() {
    let (_, h, _) = setup(false);
    assert!(h.mission_end().is_none() && !h.exit_forfeits());
}

fn weapon_name(_: usize) -> String {
    "Rifle".into()
}

/// The recap lines of a mission left alive after one kill.
fn mission_recap(trophies: bool) -> Vec<String> {
    let mut p = plan(vec![]);
    p.trophies = trophies;
    let (area, mut h) = hunt_with(p);
    h.herd.species[1].info.base_score = 40.0;
    h.opts.targets = Bits::bit(h.herd.chars[0].ai as usize);
    h.debug_bag(&area, 0, &mut Vec::new());
    let end = crate::game::HuntEnd {
        completed: true,
        map: "AREA1",
        area: "Delta",
        weapon: &weapon_name,
        best_score: 0,
    };
    let done = h.finish(&end).expect("finished");
    let r = done.summary.recap();
    let mut lines = r.totals;
    lines.extend(r.heading.map(String::from));
    lines
}

#[test]
fn mission_with_trophies_off_does_not_say_banked() {
    let lines = mission_recap(false).join("\n").to_lowercase();
    assert!(lines.contains("no points banked (trophies off for this mission)"));
    assert!(
        !lines.contains("saved") && !lines.contains("account"),
        "{lines}"
    );
    assert!(
        !lines.replace("no points banked", "").contains("banked"),
        "{lines}"
    );
}

#[test]
fn mission_with_trophies_on_says_banked() {
    let lines = mission_recap(true).join("\n");
    assert!(
        lines.contains("PTS") && lines.contains("ACCOUNT"),
        "{lines}"
    );
    assert!(lines.contains("SAVED"), "{lines}");
}

/// Leaves a mission hunt early by the exit prompt and finishes it: the
/// outcome, the record's mission line and whether the room is saved.
fn leave_early(escape_normal: bool) -> (Option<Outcome>, Option<crate::game::MissionEnd>, bool) {
    let mut p = plan(vec![req("Rex", 1)]);
    p.escape_normal = escape_normal;
    p.trophies = true;
    let (area, mut h) = hunt_with(p);
    h.exit_prompt = true;
    h.confirm_exit();
    ticks(&mut h, &area, 5_000);
    let outcome = h.outcome();
    let end = crate::game::HuntEnd {
        completed: outcome == Some(Outcome::Exited),
        map: "AREA1",
        area: "Delta",
        weapon: &weapon_name,
        best_score: 0,
    };
    let saved = outcome == Some(Outcome::Exited) && h.saves_room();
    let done = h.finish(&end).expect("finished");
    (outcome, done.record.and_then(|r| r.mission), saved)
}

#[test]
fn escape_fail_marks_a_failed_try() {
    let (outcome, end, saved) = leave_early(false);
    assert_eq!(outcome, Some(Outcome::Died));
    assert_eq!(end.expect("a mission line").seconds, None);
    assert!(!saved);
}

#[test]
fn escape_normal_leaves_without_failed_mark() {
    let (outcome, end, saved) = leave_early(true);
    assert_eq!(outcome, Some(Outcome::Exited));
    assert!(end.is_none(), "{end:?}");
    // Nothing reaches the trophy room.
    assert!(!saved);
}

#[test]
fn escape_normal_keeps_best_time() {
    use crate::record::Record;
    let mut r = Record::default();
    r.missions.complete("m", 120);
    r.missions.unlock("m");
    let mut p = plan(vec![req("Rex", 1)]);
    p.escape_normal = true;
    let (area, mut h) = hunt_with(p);
    h.exit_prompt = true;
    h.confirm_exit();
    ticks(&mut h, &area, 5_000);
    let end = crate::game::HuntEnd {
        completed: true,
        map: "AREA1",
        area: "Delta",
        weapon: &weapon_name,
        best_score: 0,
    };
    h.finish(&end)
        .expect("finished")
        .record
        .unwrap_or_default()
        .apply(&mut r);
    let m = r.missions.record("m").unwrap();
    assert!(m.done && !m.failed && m.unlocked);
    assert_eq!(m.best, 120);
}

#[test]
fn a_mission_left_early_says_no_points_banked() {
    let mut p = plan(vec![req("Rex", 1)]);
    p.escape_normal = true;
    p.trophies = true;
    let (area, mut h) = hunt_with(p);
    h.exit_prompt = true;
    h.confirm_exit();
    ticks(&mut h, &area, 100);
    let end = crate::game::HuntEnd {
        completed: true,
        map: "AREA1",
        area: "Delta",
        weapon: &weapon_name,
        best_score: 0,
    };
    let r = h.finish(&end).expect("finished").summary.recap();
    assert!(
        r.totals.join(" ").contains("LEFT THE MISSION EARLY"),
        "{:?}",
        r.totals
    );
}
