//! `Name #2` means the second entry of that name in the game's menu order,
//! whatever order a front end lists the entries in and whichever it leaves
//! out. Made-up lists, ordered as the menus order theirs.

use alloc::vec;
use alloc::vec::Vec;

use super::super::specimen::{issued_on, native_areas};
use super::super::terminal::*;
use super::super::*;
use super::area;

/// Menu order. The second Rifle is cheaper than the first.
const GUNS: [(&str, i32); 3] = [("Rifle", 300), ("Pistol", 10), ("Rifle", 50)];
/// Menu order. The first Raptor is left off the lists below, so every later
/// one sits a place earlier than its number says.
const ANIMALS: [(&str, i32); 4] = [("Raptor", 90), ("Raptor", 50), ("Dodo", 10), ("Raptor", 5)];

/// The entries `order` of `menu`, as a front end lists them.
fn listed(menu: &[(&str, i32)], order: &[usize]) -> Vec<Item> {
    let names: Vec<&str> = menu.iter().map(|m| m.0).collect();
    order
        .iter()
        .map(|&i| Item::of_menu(&names, i, menu[i].1))
        .collect()
}

/// Cheapest first. Guns: Pistol, Rifle #2, Rifle. Animals, without the
/// first Raptor: Raptor #3, Dodo, Raptor #2.
fn catalog() -> Catalog {
    Catalog {
        areas: vec![
            area("Fern Valley", "AREA1", 0),
            area("Ravan", "AREA2", 0),
            area("Open Plain", "AREA3", 0),
        ],
        animals: listed(&ANIMALS, &[3, 2, 1]),
        weapons: listed(&GUNS, &[1, 2, 0]),
        equipment: vec![Item::new("Radar", 30)],
    }
}

/// Fern Valley hides the second Raptor and the second Rifle; Ravan issues
/// only those two; the plain hides the first Rifle.
fn rules() -> Rules {
    Rules {
        dhc: Some(Dhc::parse(
            b"island AREA1\nhide animal Raptor #2\nhide weapon Rifle #2\n\
              island AREA2\nanimal Raptor #2\nweapon Rifle #2\n\
              island AREA3\nhide weapon Rifle\n",
        )),
        limits: Limits::default(),
    }
}

#[test]
fn an_item_carries_its_menu_order_key_wherever_it_is_listed() {
    let cat = catalog();
    let keys = |tab: Tab| -> Vec<_> {
        (0..cat.list(tab).len())
            .map(|i| cat.key(tab, i).into_owned())
            .collect()
    };
    assert_eq!(keys(Tab::Targets), ["Raptor #3", "Dodo", "Raptor #2"]);
    assert_eq!(keys(Tab::Arms), ["Pistol", "Rifle #2", "Rifle"]);
    assert_eq!(cat.key(Tab::Arms, 3), "");
    // The names, prices and so the display are the entries' own.
    assert_eq!(cat.weapons[1].name, "Rifle");
    assert_eq!(cat.weapons[1].price, 50);
    // A list in menu order needs no keys: the places give them.
    let plain = Catalog {
        weapons: GUNS.iter().map(|g| Item::new(g.0, g.1)).collect(),
        ..Catalog::default()
    };
    assert_eq!(plain.key(Tab::Arms, 2), "Rifle #2");
}

#[test]
fn a_map_hides_the_entry_its_key_names() {
    let (cat, r) = (catalog(), rules());
    assert_eq!(r.listed(&cat, 0, Tab::Targets), [0, 1]);
    assert_eq!(r.listed(&cat, 0, Tab::Arms), [0, 2]);
    assert_eq!(r.listed(&cat, 2, Tab::Arms), [0, 1]);
    for (tab, i) in [(Tab::Targets, 2), (Tab::Arms, 1)] {
        assert!(r.hides(&cat, 0, tab, i), "{tab:?}");
        assert!(!r.allows(&cat, 0, tab, i) && !r.offers(&cat, 0, tab, i));
    }
    assert!(r.offers(&cat, 0, Tab::Arms, 2), "the first Rifle stays");
}

#[test]
fn a_map_issues_the_entry_its_key_names() {
    let (cat, r) = (catalog(), rules());
    let allowed = |tab: Tab| -> Vec<usize> {
        (0..cat.list(tab).len())
            .filter(|&i| r.allows(&cat, 1, tab, i))
            .collect()
    };
    assert_eq!(allowed(Tab::Targets), [2]);
    assert_eq!(allowed(Tab::Arms), [1]);
    assert!(r.offers(&cat, 1, Tab::Arms, 1) && !r.offers(&cat, 1, Tab::Arms, 2));
    assert_eq!(issued_on(&cat, &r, 1, Tab::Arms), Some(vec![1]));
    // The field manual's areas: the armoury's, the specimens' and the
    // survey's links.
    assert_eq!(native_areas(&cat, &r, 2, None), Some(vec![1, 2]));
    assert_eq!(native_areas(&cat, &r, 0, None), Some(vec![0, 2]));
    assert_eq!(
        super::super::armoury::links(&cat, &r, 1),
        [(Tab::Area, 1), (Tab::Area, 2)]
    );
    assert_eq!(super::super::armoury::links(&cat, &r, 2), [(Tab::Area, 0)]);
    assert_eq!(
        super::super::survey::links(&cat, &r, 1),
        [(Tab::Targets, 2), (Tab::Arms, 1)]
    );
}

#[test]
fn a_worlds_exclusives_are_the_entries_the_keys_name() {
    let (cat, r) = (catalog(), rules());
    let group = Group {
        name: "Lost".into(),
        areas: vec![1, 2],
        color: WORLD_GREEN,
        other: false,
    };
    assert_eq!(r.exclusives(&cat, &group, Tab::Targets), [2]);
    assert_eq!(r.exclusives(&cat, &group, Tab::Arms), [1]);
}

#[test]
fn the_setup_picks_and_drops_the_entry_its_key_names() {
    let mut t = Terminal::new(catalog(), rules(), 1000, false);
    t.act(Action::Confirm); // HUNT SETUP
    let on = |t: &mut Terminal, a: usize| {
        t.act(Action::Tab(Tab::Area));
        t.act(Action::Pick(a));
        assert_eq!(t.area, a);
    };
    on(&mut t, 1);
    t.act(Action::Tab(Tab::Arms));
    t.act(Action::Pick(2)); // the first Rifle is not issued
    t.act(Action::Pick(1));
    assert_eq!(t.loadout().weapons, [1]);
    // Kept where it is issued, dropped where it is hidden.
    on(&mut t, 2);
    assert_eq!(t.loadout().weapons, [1]);
    on(&mut t, 0);
    assert!(t.loadout().weapons.is_empty());
}
