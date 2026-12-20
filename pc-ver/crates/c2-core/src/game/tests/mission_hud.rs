//! The mission HUD's figures, lines and views.

use crate::game::mission_hud::{clock, HudView, MissionStatus};
use crate::game::MissionPlan;
use alloc::{string::String, vec, vec::Vec};
use c2_formats::mission::Kill;

fn status() -> MissionStatus {
    let plan = MissionPlan {
        id: "m1".into(),
        title: "First Blood".into(),
        kills: vec![
            Kill {
                name: "Rex".into(),
                count: 2,
            },
            Kill {
                name: "".into(),
                count: 3,
            },
        ],
        limit_s: 300,
        entries: vec![[1.0, 1.0], [2.0, 2.0]],
        exits: vec![[3.0, 3.0]],
        weapons: vec!["Rifle".into()],
        equipment: vec!["Camo".into()],
        ..MissionPlan::default()
    };
    MissionStatus {
        title: plan.title.clone(),
        kills: plan
            .kills
            .iter()
            .zip([2, 1])
            .map(|(k, done)| crate::game::mission_hud::KillLine {
                name: k.name.clone(),
                done,
                need: k.count,
            })
            .collect(),
        time_left: Some(125),
        limit_s: plan.limit_s,
        entries: plan.entries.len(),
        exits: plan.exits.len(),
        weapons: plan.weapons.clone(),
        equipment: plan.equipment.clone(),
        exit_open: false,
    }
}

#[test]
fn lines_show_kills_time_gear_and_exit() {
    let l: Vec<String> = status().lines().into_iter().map(|l| l.text).collect();
    assert_eq!(l[0], "First Blood");
    assert_eq!(l[1], "Kill Rex: 2/2");
    assert_eq!(l[2], "Kill any of its animals: 1/3");
    assert_eq!(l[3], "Time: 2:05 of 5:00");
    assert_eq!(l[4], "Entries 2  Exits 1");
    assert_eq!(l[5], "Guns: Rifle");
    assert_eq!(l[6], "Gear: Camo");
    assert_eq!(l[7], "Exit: shut until the kills are met");
}

#[test]
fn kill_lines_are_met_only_when_done() {
    let m: Vec<_> = status().lines().into_iter().map(|l| l.met).collect();
    assert_eq!(m[1], Some(true));
    assert_eq!(m[2], Some(false));
    assert_eq!(m[7], Some(false));
}

#[test]
fn no_limit_no_kills_and_open_exit() {
    let mut s = status();
    s.time_left = None;
    s.limit_s = 0;
    s.kills.clear();
    s.weapons.clear();
    s.exit_open = true;
    let l: Vec<String> = s.lines().into_iter().map(|l| l.text).collect();
    assert_eq!(l[1], "Kills: none needed");
    assert_eq!(l[2], "Time: no limit");
    assert_eq!(l[4], "Guns: any");
    assert_eq!(l[6], "Exit: open");
}

#[test]
fn the_clock_pads_seconds() {
    assert_eq!(clock(0), "0:00");
    assert_eq!(clock(61), "1:01");
}

#[test]
fn views_switch_and_never_stay_without_a_mission() {
    let v = HudView::Normal;
    assert_eq!(v.pressed(true), HudView::Status);
    assert_eq!(v.pressed(false), HudView::Normal);
    assert_eq!(HudView::Status.back(), HudView::Normal);
    assert_eq!(HudView::Status.now(true), HudView::Status);
    assert_eq!(HudView::Status.now(false), HudView::Normal);
}
