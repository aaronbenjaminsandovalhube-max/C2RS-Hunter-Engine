//! The Advanced DHC OS UI's preparation over the terminal's setup.

use super::*;
use crate::dhc::beep::Beep;
use crate::dhc::island_allows_at;
use crate::dhc::prep::{points_left, ring_delta, Prep, PrepAction as P, Stage};

fn prep(score: i32, rules: Rules) -> (Prep, Terminal) {
    let mut t = setup(score, rules);
    let mut p = Prep::default();
    p.enter(&mut t);
    (p, t)
}

#[test]
fn rings_go_the_short_way_round() {
    assert_eq!(ring_delta(0.0, 1.0, 5), 1.0);
    assert_eq!(ring_delta(0.0, 4.0, 5), -1.0);
    assert_eq!(ring_delta(4.0, 0.0, 5), 1.0);
    assert_eq!(ring_delta(0.0, 2.0, 4), 2.0, "a tie goes forwards");
    assert_eq!(ring_delta(3.0, 3.0, 0), 0.0);
}

#[test]
fn browsing_maps_highlights_without_committing() {
    let (mut p, mut t) = prep(1000, Rules::default());
    assert_eq!(
        (p.stage, t.area, p.highlight(&t, Stage::Map)),
        (Stage::Map, 0, 0)
    );
    assert_eq!(p.act(&mut t, P::Next), Some(Beep::Tick));
    assert_eq!(
        (p.highlight(&t, Stage::Map), t.area),
        (1, 0),
        "not committed"
    );
    // The carousel wraps round both ways.
    p.act(&mut t, P::Next);
    assert_eq!(p.highlight(&t, Stage::Map), 0);
    p.act(&mut t, P::Prev);
    assert_eq!(p.highlight(&t, Stage::Map), 1);
    assert_eq!(t.spent(), 0, "browsing costs nothing");
    // Using the map commits it and moves on to the dinosaurs.
    assert_eq!(p.act(&mut t, P::Commit), Some(Beep::Select));
    assert_eq!((t.area, p.stage, t.tab), (1, Stage::Dinos, Tab::Targets));
    assert_eq!(t.spent(), 50);
}

#[test]
fn a_map_the_account_cannot_pay_is_refused_and_stays() {
    let (mut p, mut t) = prep(10, Rules::default());
    p.act(&mut t, P::Highlight(1));
    assert_eq!(p.act(&mut t, P::Commit), Some(Beep::Refuse));
    assert_eq!((t.area, p.stage), (0, Stage::Map));
    assert_eq!(t.notice, Some(Notice::Funds));
}

#[test]
fn back_restores_each_stages_highlight_and_scroll() {
    let (mut p, mut t) = prep(1000, Rules::default());
    p.act(&mut t, P::Next);
    p.step(&t, 5.0);
    assert!(p.settled(&t, Stage::Map));
    p.act(&mut t, P::Commit);
    p.act(&mut t, P::Next);
    p.act(&mut t, P::Next);
    p.step(&t, 5.0);
    p.act(&mut t, P::Commit);
    assert_eq!(p.stage, Stage::Guns);
    assert_eq!(p.act(&mut t, P::Back), Some(Beep::Back));
    assert_eq!(p.stage, Stage::Dinos);
    assert_eq!(p.highlight(&t, Stage::Dinos), 2);
    assert_eq!(p.scroll(Stage::Dinos), 2.0);
    p.act(&mut t, P::Back);
    assert_eq!(
        (p.stage, p.highlight(&t, Stage::Map), p.scroll(Stage::Map)),
        (Stage::Map, 1, 1.0)
    );
    // Back from the first stage is the terminal's main menu.
    assert_eq!(p.act(&mut t, P::Back), Some(Beep::Back));
    assert_eq!(t.screen, Screen::Main);
}

#[test]
fn a_carousel_eases_onto_its_highlight_the_short_way() {
    let (mut p, mut t) = prep(1000, Rules::default());
    p.act(&mut t, P::Commit);
    p.act(&mut t, P::Prev); // 0 -> 2 of 3: one step back, not two on
    p.step(&t, 0.02);
    let s = p.scroll(Stage::Dinos);
    assert!(s > 2.0 && s < 3.0, "went backwards round the ring: {s}");
    assert!(!p.settled(&t, Stage::Dinos));
    p.step(&t, 2.0);
    assert!(p.settled(&t, Stage::Dinos));
    assert_eq!(p.offset(&t, Stage::Dinos, 0), Some(1.0));
    assert_eq!(p.offset(&t, Stage::Dinos, 1), Some(-1.0));
}

#[test]
fn the_stages_slide_into_one_another() {
    let (mut p, mut t) = prep(1000, Rules::default());
    assert!(!p.sliding());
    p.act(&mut t, P::Commit);
    // The map has not left yet; the dinosaurs are still to come in.
    assert!(p.sliding());
    assert_eq!(p.stage_offset(Stage::Map), 0.0);
    assert_eq!(p.stage_offset(Stage::Dinos), 1.0);
    p.step(&t, 0.1);
    let (map, dinos) = (p.stage_offset(Stage::Map), p.stage_offset(Stage::Dinos));
    assert!(map < 0.0 && dinos > 0.0 && dinos < 1.0, "{map} {dinos}");
    assert!((dinos - map - 1.0).abs() < 1e-5, "one screen apart");
    p.step(&t, 2.0);
    assert!(!p.sliding());
    assert_eq!(p.stage_offset(Stage::Dinos), 0.0);
    // Back slides the other way.
    p.act(&mut t, P::Back);
    p.step(&t, 0.1);
    assert!(p.stage_offset(Stage::Dinos) > 0.0 && p.stage_offset(Stage::Map) < 0.0);
}

#[test]
fn adding_and_removing_go_through_the_terminal() {
    let (mut p, mut t) = prep(1000, rules());
    p.act(&mut t, P::Highlight(1));
    p.act(&mut t, P::Commit); // Ravan: only the Velociraptor, the Shotgun
                              // What the island does not issue is not on the carousel at all.
    assert_eq!(p.act(&mut t, P::Highlight(0)), None, "not on this island");
    p.act(&mut t, P::Highlight(1));
    assert_eq!(p.act(&mut t, P::Add), Some(Beep::Select));
    assert!(t.picked(Tab::Targets, 1));
    assert_eq!(p.highlight(&t, Stage::Dinos), 1, "the highlight stays");
    p.act(&mut t, P::Commit);
    p.act(&mut t, P::Highlight(1));
    p.act(&mut t, P::Add);
    assert_eq!(t.loadout().weapons, [1]);
    // The record's removal, from another stage, leaves this one alone.
    assert_eq!(p.act(&mut t, P::Remove(Tab::Targets, 1)), Some(Beep::Back));
    assert!(!t.picked(Tab::Targets, 1));
    assert_eq!((p.stage, t.tab), (Stage::Guns, Tab::Arms));
    assert_eq!(
        p.act(&mut t, P::Remove(Tab::Targets, 1)),
        None,
        "not picked"
    );
    assert_eq!(
        p.act(&mut t, P::Remove(Tab::Area, 1)),
        None,
        "the map stays"
    );
}

#[test]
fn the_preparation_starts_what_the_terminal_starts() {
    let (mut p, mut t) = prep(1000, Rules::default());
    for a in [
        P::Next,
        P::Commit,
        P::Add,
        P::Commit,
        P::Next,
        P::Add,
        P::Commit,
    ] {
        p.act(&mut t, a);
    }
    assert_eq!(p.stage, Stage::Gear);
    let mut plain = setup(1000, Rules::default());
    for a in [
        Action::Pick(1),
        Action::Tab(Tab::Targets),
        Action::Pick(0),
        Action::Tab(Tab::Arms),
        Action::Pick(1),
    ] {
        plain.act(a);
    }
    assert_eq!(t.loadout(), plain.loadout());
    p.act(&mut t, P::Commit); // the equipment stage: picks the first row
    p.act(&mut t, P::Commit); // and drops it again
    assert_eq!(t.loadout(), plain.loadout());
    t.act(Action::Deploy);
    t.step(10.0);
    assert_eq!(t.take_outcome(), Some(Outcome::Deploy(plain.loadout())));
}

#[test]
fn entering_highlights_the_committed_map_and_follows_the_terminal() {
    let mut t = setup(1000, Rules::default());
    t.act(Action::Pick(1));
    t.act(Action::Tab(Tab::Gear));
    let mut p = Prep::default();
    p.enter(&mut t);
    assert_eq!(
        (p.stage, t.tab, p.highlight(&t, Stage::Map)),
        (Stage::Map, Tab::Area, 1)
    );
    assert_eq!(p.scroll(Stage::Map), 1.0);
    t.act(Action::Tab(Tab::Arms));
    p.follow(&t);
    assert_eq!(p.stage, Stage::Guns);
    // Off the setup, nothing happens.
    t.act(Action::Back);
    assert_eq!(p.act(&mut t, P::Next), None);
}

#[test]
fn points_left_is_the_share_of_the_starting_balance() {
    assert_eq!(points_left(1000, 1000), 1.0);
    assert_eq!(points_left(1000, 250), 0.25);
    assert_eq!(points_left(1000, -10), 0.0);
    assert_eq!((points_left(0, 0), points_left(0, -1)), (1.0, 0.0));
    // 20,000 down to 2,000 warns harder than 100 down to 80 (spec §8).
    assert!(points_left(20_000, 2_000) < points_left(100, 80));
}

#[test]
fn on_the_equipment_stage_enter_picks_the_row() {
    let (mut p, mut t) = prep(1000, Rules::default());
    for _ in 0..3 {
        p.act(&mut t, P::Commit);
    }
    assert_eq!(p.stage, Stage::Gear);
    assert!(!t.picked(Tab::Gear, 0));
    assert_eq!(p.act(&mut t, P::Commit), Some(Beep::Select));
    assert!(t.picked(Tab::Gear, 0));
    assert_eq!(p.stage, Stage::Gear, "no stage after it");
    p.act(&mut t, P::Add);
    assert!(!t.picked(Tab::Gear, 0), "Space takes it out again");
}

#[test]
fn the_launch_buttons_deploy_a_hunt_or_an_observer() {
    use crate::dhc::prep::launch;
    let (_, mut t) = prep(1000, Rules::default());
    // A hunt needs animals and guns; a refusal keeps the setting.
    assert_eq!(launch(&mut t, false), Some(Beep::Refuse));
    assert_eq!(t.screen, Screen::Setup);
    assert!(!t.observer);
    // The probe needs neither, and is an observer's hunt.
    launch(&mut t, true);
    assert_eq!(t.screen, Screen::Deploy);
    assert!(t.observer);
    t.step(10.0);
    match t.take_outcome() {
        Some(Outcome::Deploy(l)) => assert!(l.observer),
        o => panic!("{o:?}"),
    }
    // A hunt after an observer's switches it off again.
    let (_, mut t) = prep(1000, Rules::default());
    t.act(Action::ToggleObserver);
    assert_eq!(launch(&mut t, false), Some(Beep::Refuse));
    assert!(t.observer, "a refusal leaves it as it was");
}

/// ADV-G (spec §10): browsing every stage, back and forth, with the
/// carousels easing frame by frame, moves only the highlights: the map,
/// the picks, the account, the time and the notice stay as they were, and
/// the hunt deployed afterwards is the one deployed without browsing.
#[test]
fn previewing_changes_nothing_but_the_highlights() {
    let (mut p, mut t) = prep(1000, rules());
    for a in [P::Commit, P::Add, P::Commit, P::Add, P::Commit, P::Add] {
        p.act(&mut t, a);
    }
    assert_eq!(p.stage, Stage::Gear);
    let before = (t.loadout(), t.spent(), t.area, t.notice, t.observer);
    for _ in 0..3 {
        p.act(&mut t, P::Back);
    }
    for stage in Stage::ALL.into_iter().filter(|s| *s != Stage::World) {
        let n = t.cat.list(stage.tab()).len();
        for a in [P::Next, P::Prev, P::Next, P::Next, P::Prev] {
            for _ in 0..n {
                p.act(&mut t, a);
                p.step(&t, 1.0 / 60.0);
            }
        }
        for i in (0..n).rev() {
            p.act(&mut t, P::Highlight(i));
            p.step(&t, 1.0 / 60.0);
        }
        let back = if stage == Stage::Map { t.area } else { 0 };
        p.act(&mut t, P::Highlight(back));
        p.step(&t, 5.0);
        if stage != Stage::Gear {
            p.act(&mut t, P::Commit);
        }
    }
    assert_eq!(p.stage, Stage::Gear);
    assert_eq!(
        (t.loadout(), t.spent(), t.area, t.notice, t.observer),
        before,
        "browsing picks, pays and refuses nothing"
    );
    t.act(Action::Deploy);
    t.step(10.0);
    assert_eq!(t.take_outcome(), Some(Outcome::Deploy(before.0)));
}

/// ADV-G (spec §3, §10): a secret species (one that may turn up on a map
/// with no TARGETS entry) never comes round the dinosaur carousel, and the
/// map's survey counts it without naming it.
#[test]
fn secret_species_stay_off_the_carousel_and_unnamed() {
    use crate::dhc::{specimen::Line, survey};
    use alloc::string::String;
    use alloc::vec::Vec;
    let (mut p, mut t) = prep(1000, Rules::default());
    let appear: Vec<String> = ["Velociraptor", "Spinosaurus"]
        .iter()
        .map(|s| String::from(*s))
        .collect();
    p.act(&mut t, P::Commit);
    assert_eq!(p.stage, Stage::Dinos);
    let n = t.cat.list(Tab::Targets).len();
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..2 * n {
        p.act(&mut t, P::Next);
        let h = p.highlight(&t, Stage::Dinos);
        seen.push(t.cat.list(Tab::Targets)[h].name.clone());
    }
    assert!(seen.iter().all(|s| s != "Spinosaurus"), "{seen:?}");
    for a in &t.cat.animals {
        assert!(seen.contains(&a.name), "every listed animal comes round");
    }
    let unknown = survey::unknown(&t.cat, &appear);
    let lines = survey::lines(&t.cat, &t.rules, t.area, unknown, (0, 0), &[], None);
    let said: Vec<String> = lines
        .iter()
        .filter_map(|l| match l {
            Line::Fact(_, s) | Line::Item(s) | Line::Link(_, s) => Some(s.clone()),
            _ => None,
        })
        .collect();
    assert!(
        said.iter().any(|s| s == "TOTAL DINOSAURS UNKNOWN: 1"),
        "{said:?}"
    );
    assert!(
        said.iter()
            .all(|s| !s.to_uppercase().contains("SPINOSAURUS")),
        "{said:?}"
    );
}

/// Spec §14: with Worlds, the preparation opens on them; choosing one
/// limits the map carousel to its maps, and Back returns to the Worlds.
#[test]
fn the_world_stage_comes_first_and_narrows_the_maps() {
    let (cat, rules) = grouped();
    let mut t = Terminal::new(cat, rules, 1000, false);
    t.act(Action::Confirm);
    let mut p = Prep::default();
    p.enter(&mut t);
    // Fern Valley (area 0) is committed: its World, Other maps, is lit.
    assert_eq!(p.stage, Stage::World);
    assert_eq!(p.ring(&t, Stage::World), [0, 1]);
    assert_eq!(p.highlight(&t, Stage::World), 1);
    assert_eq!(p.stage_offset(Stage::World), 0.0);
    assert_eq!(p.act(&mut t, P::Next), Some(Beep::Tick));
    assert_eq!(p.highlight(&t, Stage::World), 0, "wraps round");
    assert_eq!((t.area, t.spent()), (0, 0), "browsing commits nothing");
    assert_eq!(p.act(&mut t, P::Commit), Some(Beep::Select));
    assert_eq!((p.stage, p.world), (Stage::Map, Some(0)));
    assert_eq!(p.ring(&t, Stage::Map), [1, 2]);
    assert_eq!(
        p.highlight(&t, Stage::Map),
        1,
        "moved onto the World's maps"
    );
    p.act(&mut t, P::Next);
    p.act(&mut t, P::Next);
    assert_eq!(
        p.highlight(&t, Stage::Map),
        1,
        "the carousel keeps to the World"
    );
    assert_eq!(p.act(&mut t, P::Highlight(0)), None, "another World's map");
    assert_eq!(p.act(&mut t, P::Back), Some(Beep::Back));
    assert_eq!(p.stage, Stage::World);
    assert_eq!(p.act(&mut t, P::Back), Some(Beep::Back));
    assert_eq!(t.screen, Screen::Main);
}

/// Hide, don't strike: on a map outside a World, its exclusives never come
/// round the dinosaur and gun carousels; on its own maps they do.
#[test]
fn another_worlds_exclusives_stay_off_the_carousels() {
    let (cat, rules) = grouped();
    let mut t = Terminal::new(cat, rules, 1000, false);
    t.act(Action::Confirm);
    let mut p = Prep::default();
    p.enter(&mut t);
    // Other maps: Fern Valley, where the raptor and the shotgun are hidden.
    p.act(&mut t, P::Commit);
    assert_eq!(p.ring(&t, Stage::Map), [0]);
    p.act(&mut t, P::Commit);
    assert_eq!((p.stage, t.area), (Stage::Dinos, 0));
    assert_eq!(p.ring(&t, Stage::Dinos), [0, 2]);
    assert_eq!(p.ring(&t, Stage::Guns), [0]);
    for _ in 0..4 {
        p.act(&mut t, P::Next);
        assert_ne!(p.highlight(&t, Stage::Dinos), 1);
    }
    assert_eq!(p.act(&mut t, P::Highlight(1)), None);
    // Back to the Worlds, Lost World, its map: the raptor is offered.
    p.act(&mut t, P::Back);
    p.act(&mut t, P::Back);
    p.act(&mut t, P::Prev);
    p.act(&mut t, P::Commit);
    p.act(&mut t, P::Commit);
    assert_eq!((p.stage, t.area), (Stage::Dinos, 1));
    assert_eq!(p.ring(&t, Stage::Dinos), [0, 1, 2]);
    p.act(&mut t, P::Highlight(1));
    assert_eq!(p.act(&mut t, P::Add), Some(Beep::Select));
    assert!(t.picked(Tab::Targets, 1));
}

/// A highlight left on an item the new map hides moves onto the ring.
#[test]
fn a_highlight_on_a_hidden_item_moves_onto_the_ring() {
    let (cat, rules) = grouped();
    let mut t = Terminal::new(cat, rules, 1000, false);
    t.act(Action::Confirm);
    t.rows[Tab::Targets.index()] = 1;
    let mut p = Prep::default();
    p.enter(&mut t);
    assert_eq!(
        p.highlight(&t, Stage::Dinos),
        0,
        "the raptor is hidden on Fern Valley"
    );
    assert!(p.settled(&t, Stage::Dinos));
}

/// An island's animal and weapon lists leave the rest off the carousels
/// instead of listing it as restricted; a map with no lists offers all.
#[test]
fn an_islands_lists_leave_the_rest_off_the_carousels() {
    let (mut p, mut t) = prep(1000, rules());
    t.area = 0;
    assert_eq!(p.ring(&t, Stage::Dinos), [0, 1, 2]);
    assert_eq!(p.ring(&t, Stage::Guns), [0, 1]);
    t.area = 1;
    assert_eq!(
        p.ring(&t, Stage::Dinos),
        [1],
        "AREA2 issues only the raptor"
    );
    assert_eq!(p.ring(&t, Stage::Guns), [1]);
    assert_eq!(
        p.ring(&t, Stage::Gear),
        [0, 1, 2, 3],
        "gear is still listed"
    );
    assert_eq!(p.act(&mut t, P::Highlight(0)), None, "not on the ring");
}

/// Items sharing a name are told apart the way the recipe keys them: the
/// second "Rifle" is `Rifle #2`, and a plain `Rifle` is only the first.
#[test]
fn same_named_items_are_told_apart_by_their_keys() {
    let dhc = c2_formats::dhc::Dhc::parse(
        b"island area1\nweapon Rifle\nweapon Sniper rifle\n\
          island area2\nweapon Rifle #2\nweapon Sniper Rifle #2\n",
    );
    let guns = ["Rifle", "Sniper rifle", "Rifle", "Sniper Rifle"];
    let on = |area: &str| -> Vec<usize> {
        let isl = dhc.island(area);
        (0..guns.len())
            .filter(|&i| island_allows_at(isl, Tab::Arms, &guns, i))
            .collect()
    };
    assert_eq!(on("area1"), [0, 1]);
    assert_eq!(on("area2"), [2, 3]);
}

#[test]
fn the_trail_at_the_top_skips_to_a_stage_or_home() {
    let (mut p, mut t) = prep(1000, Rules::default());
    assert_eq!(p.stage, Stage::Map);
    // Any stage, ahead or behind; the one already shown does nothing.
    assert_eq!(p.act(&mut t, P::GoTo(Stage::Gear)), Some(Beep::Select));
    assert_eq!((p.stage, t.tab), (Stage::Gear, Tab::Gear));
    assert_eq!(p.act(&mut t, P::GoTo(Stage::Gear)), None);
    assert_eq!(p.act(&mut t, P::GoTo(Stage::Dinos)), Some(Beep::Select));
    assert_eq!((p.stage, t.tab), (Stage::Dinos, Tab::Targets));
    // No Worlds: no World stage to go to.
    assert_eq!(p.act(&mut t, P::GoTo(Stage::World)), None);
    assert_eq!(p.stage, Stage::Dinos);
    // The corporation's name leaves for the main menu from where it is.
    p.act(&mut t, P::Home);
    assert_eq!(t.screen, Screen::Main);
}
