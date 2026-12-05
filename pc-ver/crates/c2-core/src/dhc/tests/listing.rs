//! Hide, don't strike: what a map hides (another map group's exclusives)
//! is left out of the setup lists, their rows and the price. What a map's
//! island lists do not issue stays listed, as restricted.

use alloc::vec;
use alloc::vec::Vec;

use super::super::specimen::RETRIEVE_S;
use super::super::terminal::*;
use super::super::*;
use super::area;

/// Fern Valley hides the second animal and the first gun; Ravan hides
/// everything; Lost Isle only restricts (its island lists one animal).
fn rules() -> Rules {
    Rules {
        dhc: Some(Dhc::parse(
            b"island AREA1\nhide animal Raptor\nhide weapon Pistol\n\
              island AREA2\nhide animal Dodo\nhide animal Raptor\nhide animal Rex\n\
              hide weapon Pistol\nhide weapon Shotgun\n\
              island AREA3\nanimal Dodo\n",
        )),
        limits: Limits::default(),
    }
}

fn catalog() -> Catalog {
    Catalog {
        areas: vec![
            area("Fern Valley", "AREA1", 100),
            area("Ravan", "AREA2", 0),
            area("Lost Isle", "AREA3", 0),
            area("Open Plain", "AREA4", 0),
        ],
        animals: vec![
            Item::new("Dodo", 10),
            Item::new("Raptor", 50),
            Item::new("Rex", 90),
        ],
        weapons: vec![Item::new("Pistol", 40), Item::new("Shotgun", 20)],
        equipment: vec![Item::new("Radar", 30)],
    }
}

/// The setup on area `area` (picked as the player would).
fn setup_on(score: i32, area: usize) -> Terminal {
    let mut t = Terminal::new(catalog(), rules(), score, false);
    t.specimen_db = true;
    t.act(Action::Confirm); // HUNT SETUP
    t.act(Action::Tab(Tab::Area));
    t.act(Action::Pick(area));
    assert_eq!(t.area, area);
    t
}

#[test]
fn lists_leave_out_only_what_a_map_hides() {
    let (cat, r) = (catalog(), rules());
    let on = |a: usize, tab: Tab| r.listed(&cat, a, tab);
    assert_eq!(on(0, Tab::Targets), [0, 2]);
    assert_eq!(on(0, Tab::Arms), [1]);
    assert!(on(1, Tab::Targets).is_empty() && on(1, Tab::Arms).is_empty());
    // Restricted by an island list: still listed (and shown as restricted).
    assert_eq!(on(2, Tab::Targets), [0, 1, 2]);
    assert!(!r.allows(&cat, 2, Tab::Targets, 1));
    assert_eq!(on(3, Tab::Targets), [0, 1, 2]);
    // Maps and gear are never hidden.
    for a in 0..4 {
        assert_eq!(on(a, Tab::Area), [0, 1, 2, 3]);
        assert_eq!(on(a, Tab::Gear), [0]);
    }
    // No map groups, no rules: everything.
    assert_eq!(Rules::default().listed(&cat, 0, Tab::Targets), [0, 1, 2]);
}

/// A front end's own order (cheapest first, say) is kept, and every entry
/// is named by its index in the menu's names, whatever shares its name.
#[test]
fn a_filtered_list_keeps_its_order_and_the_menus_indices() {
    let dhc = c2_formats::dhc::Dhc::parse(b"island AREA1\nhide weapon Rifle #2\n");
    let guns = ["Rifle", "Pistol", "Rifle", "Shotgun"];
    let isl = dhc.island("AREA1");
    assert_eq!(
        island_listed(isl, Tab::Arms, &guns, [3, 2, 1, 0]),
        [3, 1, 0]
    );
    assert_eq!(island_listed(None, Tab::Arms, &guns, [2, 0]), [2, 0]);
    assert_eq!(island_listed(isl, Tab::Gear, &guns, [2, 0]), [2, 0]);
}

#[test]
fn the_rows_step_over_hidden_items_and_never_reach_one() {
    let mut t = setup_on(1000, 0);
    t.act(Action::Tab(Tab::Targets));
    assert_eq!(t.listed(Tab::Targets), [0, 2]);
    assert_eq!(t.focused(Tab::Targets), Some(0));
    t.act(Action::Down);
    assert_eq!(
        t.focused(Tab::Targets),
        Some(2),
        "the raptor is passed over"
    );
    t.act(Action::Down);
    assert_eq!(t.focused(Tab::Targets), Some(2), "stays on the last");
    t.act(Action::Up);
    assert_eq!(t.focused(Tab::Targets), Some(0));
    // A hover or a click naming a hidden item does nothing at all.
    let refusals = t.refusals();
    t.act(Action::Focus(1));
    t.act(Action::Pick(1));
    assert_eq!(t.focused(Tab::Targets), Some(0));
    assert!(!t.picked(Tab::Targets, 1));
    assert_eq!(t.refusals(), refusals);
    t.act(Action::Down);
    t.act(Action::Confirm);
    assert_eq!(t.loadout().animals, [2]);
}

#[test]
fn arriving_on_a_map_that_hides_the_focused_row_never_picks_it() {
    let mut t = setup_on(1000, 3);
    t.act(Action::Tab(Tab::Targets));
    t.act(Action::Focus(1));
    t.act(Action::Tab(Tab::Area));
    t.act(Action::Pick(0));
    t.act(Action::Tab(Tab::Targets));
    assert_eq!(t.focused(Tab::Targets), Some(0), "onto the list's first");
    t.act(Action::Confirm);
    assert_eq!(t.loadout().animals, [0]);
    // A first row that is hidden: the guns' focus starts on the shotgun.
    t.act(Action::Tab(Tab::Arms));
    assert_eq!(t.focused(Tab::Arms), Some(1));
    t.act(Action::Inspect);
    assert_eq!((t.file_kind(), t.file()), (Tab::Arms, 1));
}

#[test]
fn a_map_that_hides_everything_leaves_empty_lists() {
    let mut t = setup_on(1000, 1);
    for tab in [Tab::Targets, Tab::Arms] {
        t.act(Action::Tab(tab));
        assert_eq!((t.listed(tab), t.focused(tab)), (Vec::new(), None));
        for a in [
            Action::Down,
            Action::Up,
            Action::Confirm,
            Action::Pick(0),
            Action::Focus(0),
            Action::Inspect,
        ] {
            t.act(a);
        }
        assert_eq!(t.screen, Screen::Setup);
    }
    assert!(t.loadout().animals.is_empty() && t.loadout().weapons.is_empty());
    assert_eq!(t.deploy_problem(), Some(Notice::NoTargets));
}

/// Picks the new map hides are dropped on arrival, so they are not
/// counted in what that map costs either.
#[test]
fn hidden_picks_are_not_counted_against_the_next_map() {
    // The raptor (50) and the pistol (40) leave 20 of 110: not the 100
    // Fern Valley costs, unless the two, hidden there, are given back.
    let mut t = setup_on(110, 3);
    t.act(Action::Tab(Tab::Targets));
    t.act(Action::Pick(1));
    t.act(Action::Tab(Tab::Arms));
    t.act(Action::Pick(0));
    assert_eq!(t.remaining(), 20);
    assert!(t.affordable(Tab::Area, 0));
    t.act(Action::Tab(Tab::Area));
    t.act(Action::Pick(0));
    assert_eq!((t.area, t.spent(), t.remaining()), (0, 100, 10));
    assert!(t.loadout().animals.is_empty() && t.loadout().weapons.is_empty());
}

/// A pick the next map's island lists merely do not issue still counts
/// until the map is chosen, as it did before map groups.
#[test]
fn restricted_picks_are_still_counted_against_the_next_map() {
    let mut cat = catalog();
    cat.areas[2].price = 100;
    let mut t = Terminal::new(cat, rules(), 110, false);
    t.act(Action::Confirm);
    t.act(Action::Tab(Tab::Area));
    t.act(Action::Pick(3));
    t.act(Action::Tab(Tab::Targets));
    t.act(Action::Pick(1));
    assert!(!t.affordable(Tab::Area, 2));
    t.act(Action::Tab(Tab::Area));
    t.act(Action::Pick(2));
    assert_eq!((t.area, t.notice), (3, Some(Notice::Funds)));
}

#[test]
fn a_saved_loadout_never_brings_back_a_hidden_pick() {
    let mut t = Terminal::new(catalog(), rules(), 200, false);
    t.restore(&Loadout {
        area: 0,
        animals: vec![0, 1],
        weapons: vec![0, 1],
        time: 1,
        ..Loadout::default()
    });
    let l = t.loadout();
    assert_eq!((l.animals, l.weapons), (vec![0], vec![1]));
    assert_eq!(t.spent(), 100 + 10 + 20);
    assert_eq!(t.notice, None);
}

#[test]
fn a_file_opened_from_the_setup_browses_only_the_listed_items() {
    let mut t = setup_on(1000, 0);
    t.act(Action::Tab(Tab::Targets));
    t.act(Action::Inspect);
    t.step(RETRIEVE_S);
    let mut seen = vec![t.file()];
    for _ in 0..3 {
        t.act(Action::Right);
        seen.push(t.file());
    }
    assert_eq!(seen, [0, 2, 0, 2]);
    t.act(Action::Back);
    assert_eq!(
        (t.screen, t.focused(Tab::Targets)),
        (Screen::Setup, Some(2))
    );
}
