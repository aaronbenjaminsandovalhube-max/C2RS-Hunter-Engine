use alloc::string::ToString;
use alloc::vec;

use c2_formats::mission::Mission;
use c2_formats::world::World;

use crate::dhc::missions::{Lock, Missions, State};
use crate::dhc::{Catalog, Item};

fn mission(id: &str, hard: bool, requires: &[&str]) -> Mission {
    Mission {
        id: id.into(),
        hard,
        requires: requires.iter().map(|s| s.to_string()).collect(),
        weapons: vec!["Shotgun".into()],
        equipment: vec!["Radar".into()],
        ..Mission::default()
    }
}

fn world() -> World {
    let mut w = World::default();
    let a = w.area_mut("area1");
    a.missions.push(mission("e1", false, &[]));
    a.missions.push(mission("e2", false, &["e1"]));
    a.missions.push(mission("h1", true, &[]));
    w
}

fn cat() -> Catalog {
    Catalog {
        weapons: vec![Item::new("Shotgun", 30)],
        equipment: vec![Item::new("Radar", 20)],
        ..Catalog::default()
    }
}

#[test]
fn requires_unlocks_in_order() {
    let m = Missions::from_world(&world());
    let mut s = State::default();
    assert_eq!(m.lock(0, &s), None);
    assert_eq!(m.lock(1, &s), Some(Lock::Requires("e1".into())));
    s.complete("e1", 90);
    assert_eq!(m.lock(1, &s), None);
}

#[test]
fn hard_waits_for_every_easy_mission() {
    let m = Missions::from_world(&world());
    let mut s = State::default();
    assert_eq!(m.lock(2, &s), Some(Lock::EasyFirst));
    s.complete("e1", 90);
    assert_eq!(m.lock(2, &s), Some(Lock::EasyFirst));
    s.complete("E2", 80);
    assert_eq!(m.lock(2, &s), None);
    assert_eq!((m.tier(false), m.tier(true)), (vec![0, 1], vec![2]));
}

#[test]
fn switches_open_hard_missions_and_make_them_free() {
    let mut m = Missions::from_world(&world());
    let s = State::default();
    m.rules.hard_open = true;
    assert_eq!(m.lock(2, &s), None);
    m.rules.hard_open = false;
    m.rules.hard_after_easy = false;
    assert_eq!(m.lock(2, &s), None);
    assert_eq!(m.cost(2, &cat()), 250);
    m.rules.free_hard = true;
    assert_eq!(m.cost(2, &cat()), 0);
    m.rules.free_hard = false;
    m.rules.free_all = true;
    assert_eq!(m.cost(2, &cat()), 0);
}

#[test]
fn easy_is_free_and_hard_is_flat_plus_gear() {
    let mut m = Missions::from_world(&world());
    assert_eq!(m.cost(0, &cat()), 0);
    assert_eq!(m.cost(2, &cat()), 200 + 30 + 20);
    m.rules.easy_cost = 10;
    m.rules.hard_cost = 100;
    assert_eq!((m.cost(0, &cat()), m.cost(2, &cat())), (10, 150));
    assert!(m.affordable(2, &cat(), 150));
    assert!(!m.affordable(2, &cat(), 149));
}

#[test]
fn recipe_wide_trophies_off_overrides_the_mission() {
    let mut w = world();
    w.area_mut("area1").missions[0].trophies = true;
    let mut m = Missions::from_world(&w);
    assert!(m.trophies(0) && !m.trophies(1));
    m.rules.trophies = false;
    assert!(!m.trophies(0));
}

#[test]
fn best_time_keeps_lowest_and_failure_is_remembered() {
    let mut s = State::default();
    s.fail("e1");
    s.complete("e1", 120);
    s.complete("e1", 150);
    s.complete("e1", 100);
    let r = s.record("E1").unwrap();
    assert!(r.done && r.failed);
    assert_eq!(r.best, 100);
}

#[test]
fn state_round_trips_and_damage_reads_as_less() {
    let mut s = State::default();
    s.complete("e1", 77);
    s.fail("h1");
    assert_eq!(State::parse(s.to_text().as_bytes()), s);
    let t = State::parse(b"junk\nmission\te1\t1\t0\tx\nmission\nmission\t\t1\t1\t1\n\xff\xfe");
    assert!(t.record("e1").unwrap().done);
    assert_eq!(t.record("e1").unwrap().best, 0);
}

#[test]
fn a_cycle_never_opens() {
    let mut w = World::default();
    let a = w.area_mut("area1");
    a.missions.push(mission("a", false, &["b"]));
    a.missions.push(mission("b", false, &["a"]));
    let m = Missions::from_world(&w);
    assert!(m.lock(0, &State::default()).is_some());
    assert!(m.lock(1, &State::default()).is_some());
}

#[test]
fn a_hunt_record_carries_the_mission_into_the_hunters_record() {
    use crate::game::{HuntRecord, MissionEnd};
    use crate::record::Record;
    let mut r = Record::default();
    let end = |seconds| HuntRecord {
        mission: Some(MissionEnd {
            id: "e1".into(),
            seconds,
        }),
        ..HuntRecord::default()
    };
    end(None).apply(&mut r);
    end(Some(300)).apply(&mut r);
    end(Some(200)).apply(&mut r);
    let back = Record::parse(&r.write());
    let m = back.missions.record("e1").unwrap();
    assert!(m.done && m.failed);
    assert_eq!(m.best, 200);
}

mod screen {
    use super::*;
    use crate::dhc::terminal::{Action, MainItem, Notice, Outcome, Screen, Terminal};
    use crate::dhc::Rules;

    fn term(score: i32) -> Terminal {
        Terminal::new(cat(), Rules::default(), score, false)
    }

    #[test]
    fn entry_hidden_without_missions() {
        let mut t = term(500);
        assert!(!t.main_items().contains(&MainItem::Missions));
        t.offer_missions(Missions::default(), State::default());
        assert!(!t.main_items().contains(&MainItem::Missions));
        t.offer_missions(Missions::from_world(&world()), State::default());
        assert!(t.main_items().contains(&MainItem::Missions));
    }

    fn open(t: &mut Terminal) {
        let i = t
            .main_items()
            .iter()
            .position(|&m| m == MainItem::Missions)
            .unwrap();
        t.act(Action::Pick(i));
        assert_eq!(t.screen, Screen::Missions);
    }

    #[test]
    fn locked_missions_show_requirement_and_refuse() {
        let mut t = term(500);
        t.offer_missions(Missions::from_world(&world()), State::default());
        open(&mut t);
        let rows = t.mission_rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].lock, Some(Lock::Requires("e1".into())));
        t.act(Action::Pick(1));
        assert_eq!(t.notice, Some(Notice::MissionLocked));
        assert!(!t.has_outcome());
    }

    #[test]
    fn easy_deploys_free_and_hard_needs_the_points() {
        let mut done = State::default();
        done.complete("e1", 60);
        done.complete("e2", 60);
        let mut t = term(100);
        t.offer_missions(Missions::from_world(&world()), done.clone());
        open(&mut t);
        t.act(Action::Pick(0));
        assert_eq!(
            t.take_outcome(),
            Some(Outcome::Mission { index: 0, cost: 0 })
        );
        t.act(Action::Right);
        assert!(t.mission_hard());
        t.act(Action::Confirm);
        assert_eq!(t.notice, Some(Notice::Funds));
        let mut rich = term(250);
        rich.offer_missions(Missions::from_world(&world()), done);
        open(&mut rich);
        rich.act(Action::Right);
        rich.act(Action::Confirm);
        assert_eq!(
            rich.take_outcome(),
            Some(Outcome::Mission {
                index: 2,
                cost: 250
            })
        );
    }

    #[test]
    fn rows_show_done_failed_and_best_time() {
        let mut s = State::default();
        s.fail("e1");
        s.complete("e2", 42);
        let mut t = term(0);
        t.offer_missions(Missions::from_world(&world()), s);
        open(&mut t);
        let r = t.mission_rows();
        assert!(r[0].failed && !r[0].done);
        assert!(r[1].done && !r[1].failed && r[1].best == 42);
    }
}
