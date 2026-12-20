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
        animals: vec!["Rex".into()],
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
    let mut area = Item::new("Island", 0);
    area.stem = "AREA1".into();
    Catalog {
        areas: vec![area, Item::new("Other", 3)],
        animals: vec![Item::new("Rex", 4), Item::new("Stego", 9)],
        weapons: vec![Item::new("Shotgun", 30), Item::new("Rifle", 1)],
        equipment: vec![Item::new("Radar", 20)],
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
    let s = State::default();
    assert!(m.affordable(2, &cat(), &s, 150 + 5));
    assert!(!m.affordable(2, &cat(), &s, 150 + 4));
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
fn per_mission_escape_overrides_recipe_default() {
    use c2_formats::mission::Escape;
    let mut w = world();
    w.mission_rules.escape = Escape::Normal;
    w.areas[0].missions[1].escape = Some(Escape::Fail);
    let m = Missions::from_world(&w);
    assert_eq!(m.escape(0), Escape::Normal);
    assert_eq!(m.escape(1), Escape::Fail);
    assert!(m.plan(0).unwrap().escape_normal);
    assert!(!m.plan(1).unwrap().escape_normal);
    let m = Missions::from_world(&world());
    assert!(!m.plan(0).unwrap().escape_normal);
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

    fn cleared() -> State {
        let mut done = State::default();
        done.complete("e1", 60);
        done.complete("e2", 60);
        done
    }

    fn hard_tab(t: &mut Terminal) {
        open(t);
        t.act(Action::Right);
        assert!(t.mission_hard());
    }

    #[test]
    fn easy_deploys_free_and_hard_needs_the_points() {
        let mut t = term(100);
        t.offer_missions(Missions::from_world(&world()), cleared());
        open(&mut t);
        t.act(Action::Pick(0));
        assert_eq!(t.take_outcome(), Some(Outcome::Mission { index: 0 }));
        t.act(Action::Right);
        t.act(Action::Confirm);
        assert_eq!(t.notice, Some(Notice::Funds));
        assert!(t.unlock_ask().is_none() && !t.has_outcome());
    }

    #[test]
    fn the_floor_is_the_cheapest_map_dino_and_gun() {
        assert_eq!(Missions::spending_floor(&cat()), 4 + 1);
        assert_eq!(Missions::spending_floor(&Catalog::default()), 0);
    }

    #[test]
    fn an_unlock_may_not_leave_the_account_below_the_floor() {
        // The hard mission costs 250; the floor is 5.
        let mut t = term(254);
        t.offer_missions(Missions::from_world(&world()), cleared());
        hard_tab(&mut t);
        t.act(Action::Confirm);
        assert_eq!(t.notice, Some(Notice::MissionFloor(5)));
        assert!(t.unlock_ask().is_none() && !t.has_outcome());
        let mut t = term(255);
        t.offer_missions(Missions::from_world(&world()), cleared());
        hard_tab(&mut t);
        t.act(Action::Confirm);
        assert!(t.unlock_ask().is_some());
    }

    #[test]
    fn the_warning_gates_the_payment_and_can_be_hidden_per_hunter() {
        let mut t = term(1000);
        t.offer_missions(Missions::from_world(&world()), cleared());
        hard_tab(&mut t);
        t.act(Action::Confirm);
        assert_eq!(t.unlock_ask().map(|a| (a.index, a.cost)), Some((2, 250)));
        // Cancelled: nothing is paid.
        t.act(Action::Back);
        assert!(t.unlock_ask().is_none() && !t.has_outcome());
        t.act(Action::Confirm);
        t.act(Action::HideWarning);
        t.act(Action::Confirm);
        assert_eq!(
            t.take_outcome(),
            Some(Outcome::MissionUnlock {
                index: 2,
                cost: 250,
                hide: true
            })
        );
        t.apply_unlock(2, 250, true);
        assert_eq!(t.score, 750);
        // Another unlock of the same hunter skips the dialog.
        let mut w = world();
        w.area_mut("area1").missions.push(mission("h2", true, &[]));
        let mut t2 = term(2000);
        let mut st = cleared();
        st.hide_warning = true;
        t2.offer_missions(Missions::from_world(&w), st);
        hard_tab(&mut t2);
        t2.act(Action::Confirm);
        assert!(t2.unlock_ask().is_none());
        assert!(matches!(
            t2.take_outcome(),
            Some(Outcome::MissionUnlock { hide: false, .. })
        ));
    }

    #[test]
    fn an_unlock_is_paid_once_and_play_is_free() {
        let mut t = term(1000);
        t.offer_missions(Missions::from_world(&world()), cleared());
        hard_tab(&mut t);
        t.act(Action::Confirm);
        t.act(Action::Confirm);
        assert!(matches!(
            t.take_outcome(),
            Some(Outcome::MissionUnlock { cost: 250, .. })
        ));
        t.apply_unlock(2, 250, false);
        assert_eq!(t.mission_rows()[0].cost, 0);
        // It plays now: no dialog, no cost, again and again.
        for _ in 0..2 {
            t.act(Action::Confirm);
            assert_eq!(t.take_outcome(), Some(Outcome::Mission { index: 2 }));
        }
        assert_eq!(t.score, 750);
    }

    #[test]
    fn unlock_state_round_trips_with_the_hunters_warning_choice() {
        let mut s = State::default();
        s.unlock("h1");
        s.complete("e1", 9);
        s.hide_warning = true;
        let back = State::parse(s.to_text().as_bytes());
        assert_eq!(back, s);
        assert!(back.record("H1").unwrap().unlocked);
        // The old five-field line still reads, as locked.
        let old = State::parse(b"mission\th1\t1\t0\t5\n");
        assert!(!old.record("h1").unwrap().unlocked && old.record("h1").unwrap().done);
    }

    #[test]
    fn locked_loadout_restricts_picks() {
        let m = Missions::from_world(&world());
        let l = m.loadout(0, &cat()).expect("playable");
        assert_eq!((l.area, l.weapons.clone()), (0, vec![0]));
    }

    #[test]
    fn empty_equipment_means_none() {
        let mut w = world();
        w.area_mut("area1").missions[0].equipment.clear();
        let m = Missions::from_world(&w);
        assert!(m.loadout(0, &cat()).unwrap().equipment.is_empty());
        let m = Missions::from_world(&world());
        assert_eq!(m.loadout(0, &cat()).unwrap().equipment, vec![0]);
    }

    #[test]
    fn a_mission_the_catalog_cannot_play_is_left_out() {
        let mut w = world();
        w.area_mut("area1").missions[0].weapons = vec!["Nothing".into()];
        let mut m = Missions::from_world(&w);
        m.retain_playable(&cat());
        assert_eq!(m.list.len(), 2);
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

#[test]
fn a_plan_carries_the_areas_entries_exits_and_trophy_rule() {
    use c2_formats::world::Marker;
    let mut w = world();
    let a = w.area_mut("area1");
    a.spawns.push(Marker {
        id: "s".into(),
        at: [10.0, 20.0],
    });
    a.extractions.push(Marker {
        id: "x".into(),
        at: [30.0, 40.0],
    });
    a.missions[0].trophies = true;
    a.missions[0].time_limit = 90;
    let mut m = Missions::from_world(&w);
    let p = m.plan(0).unwrap();
    assert_eq!(p.entries, vec![[10.0, 20.0]]);
    assert_eq!(p.exits, vec![[30.0, 40.0]]);
    assert!(p.trophies && p.limit_s == 90);
    m.rules.trophies = false;
    assert!(!m.plan(0).unwrap().trophies);
}
