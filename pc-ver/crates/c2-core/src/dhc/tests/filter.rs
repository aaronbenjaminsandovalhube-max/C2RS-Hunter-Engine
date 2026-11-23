//! The Field Guide index's search and filters (FG-SEARCH).

use alloc::string::ToString;
use alloc::vec::Vec;

use super::super::filter::{Kind, Status};
use super::super::terminal::*;
use super::super::*;
use super::guide::guided;
use super::specimens::open_manual;

fn names(t: &Terminal, tab: Tab) -> Vec<String> {
    t.index_view(tab)
        .into_iter()
        .filter_map(|i| t.guide_item(tab, i).map(|it| it.name))
        .collect()
}

fn type_text(t: &mut Terminal, s: &str) {
    t.act(Action::Search);
    for c in s.chars() {
        t.act(Action::Type(c));
    }
}

fn searchable() -> Terminal {
    let mut t = guided();
    t.index_search = true;
    open_manual(&mut t);
    t
}

#[test]
fn no_filter_lists_everything() {
    let t = searchable();
    assert_eq!(t.index_view(Tab::Targets).len(), t.guide_len(Tab::Targets));
    assert!(!t.index_filter().active());
}

#[test]
fn search_matches_revealed_names_only() {
    let mut t = searchable();
    type_text(&mut t, "raptor");
    assert_eq!(names(&t, Tab::Targets), ["Velociraptor", "Ghost Raptor"]);
    // The unidentified species is "???"; its real name finds nothing.
    t.act(Action::Back);
    for _ in 0.."raptor".len() {
        t.act(Action::Search);
        t.act(Action::Erase);
    }
    type_text(&mut t, "shadow");
    assert!(
        names(&t, Tab::Targets).is_empty(),
        "{:?}",
        names(&t, Tab::Targets)
    );
    t.act(Action::Back);
    // "?" cannot find it either: only revealed names are searched.
    t.act(Action::ClearFilters);
    type_text(&mut t, "?");
    assert!(names(&t, Tab::Targets).is_empty());
}

#[test]
fn typing_takes_keys_until_something_else_leaves_it() {
    let mut t = searchable();
    t.act(Action::Search);
    assert!(t.index_searching());
    t.act(Action::Type('r'));
    t.act(Action::Down);
    assert!(!t.index_searching(), "a move leaves the text");
    assert_eq!(t.index_filter().query, "r");
    // A platform without the keyboard never starts it.
    let mut c = guided();
    open_manual(&mut c);
    c.act(Action::Search);
    assert!(!c.index_searching());
}

#[test]
fn status_and_kind_filters_split_the_list() {
    let mut t = searchable();
    let n = t.cat.animals.len();
    t.act(Action::CycleStatus);
    assert_eq!(t.index_filter().status, Status::Found);
    assert_eq!(
        names(&t, Tab::Targets),
        ["Tyrannosaurus", "Ghost Raptor", "Mire Croc"]
    );
    t.act(Action::CycleStatus);
    assert_eq!(names(&t, Tab::Targets).len(), n - 1 + 1);
    assert!(names(&t, Tab::Targets).contains(&"???".to_string()));
    t.act(Action::CycleKind);
    assert_eq!(t.index_filter().kind, Kind::Dinosaurs);
    // The unidentified species never gives away what kind it is.
    t.act(Action::CycleKind);
    assert!(names(&t, Tab::Targets).is_empty());
    t.act(Action::ClearFilters);
    assert_eq!(t.index_view(Tab::Targets).len(), n + 3);
}

#[test]
fn a_map_filter_follows_where_a_species_can_be_found() {
    let mut t = searchable();
    t.act(Action::CycleMap);
    assert_eq!(t.index_filter().map, Some(0));
    let on0 = names(&t, Tab::Targets);
    assert!(on0.contains(&"Mire Croc".to_string()), "{on0:?}");
    assert!(on0.contains(&"???".to_string()), "reported on Fern Valley");
    t.act(Action::CycleMap);
    let on1 = names(&t, Tab::Targets);
    assert!(on1.contains(&"Ghost Raptor".to_string()));
    assert!(!on1.contains(&"Mire Croc".to_string()));
    assert!(!on1.contains(&"???".to_string()));
}

#[test]
fn rows_are_positions_in_the_filtered_view() {
    let mut t = searchable();
    t.act(Action::CycleStatus);
    // Found: Tyrannosaurus (guide item 2), Ghost Raptor, Mire Croc.
    t.act(Action::Pick(1));
    t.act(Action::Skip);
    assert_eq!(t.file(), t.cat.animals.len(), "the Ghost Raptor");
    t.act(Action::Right);
    assert_eq!(
        t.file(),
        t.cat.animals.len() + 1,
        "browsing stays in the view"
    );
    t.act(Action::Right);
    assert_eq!(t.file(), 2, "and wraps inside it");
    t.act(Action::Back);
    assert_eq!(t.index_row(), 0);
    assert_eq!(t.index_focus(), Some(2));
}

#[test]
fn a_changed_filter_returns_the_focus_to_the_top() {
    let mut t = searchable();
    t.act(Action::Down);
    t.act(Action::Down);
    assert_eq!(t.index_row(), 2);
    t.act(Action::CycleKind);
    assert_eq!(t.index_row(), 0);
}

#[test]
fn search_applies_to_areas_and_weapons_too() {
    let mut t = searchable();
    t.act(Action::Tab(Tab::Arms));
    type_text(&mut t, "shot");
    assert_eq!(names(&t, Tab::Arms), ["Shotgun"]);
    t.act(Action::Back);
    // Kind, status and map are for animals only.
    t.act(Action::ClearFilters);
    t.act(Action::CycleKind);
    assert_eq!(names(&t, Tab::Arms).len(), t.cat.weapons.len());
}
