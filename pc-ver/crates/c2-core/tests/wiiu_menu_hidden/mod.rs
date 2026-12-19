//! Hide, don't strike, on the Wii U menu: what the picked area hides
//! (another map group's exclusives) is left out of the animals' and weapons'
//! lists and rows, in both looks. Made-up game data, so these always run.

mod same_name;

use super::{font, hunt_setup, install, menu, shot};
use menu::{button::*, Action, Id, Menu, Page};

/// A game of the animals `animals` (name, price; menu order) and `weapons`
/// over two areas, with the rules `dhc`.
fn game(animals: &[(&str, i32)], weapons: &[&str], dhc: &str) -> install::Install {
    let characters: String = animals
        .iter()
        .enumerate()
        .map(|(i, (n, p))| format!("{{\n name = '{n}'\n ai = {}\n price = {p}\n}}\n", 10 + i))
        .collect();
    let weapons: String = weapons
        .iter()
        .map(|n| format!("{{\n name = '{n}'\n}}\n"))
        .collect();
    let res = format!("weapons {{\n{weapons}}}\ncharacters {{\n{characters}}}\n");
    let mut mem = c2_vfs::MemBackend::new();
    mem.insert("HUNTDAT/_RES.TXT", res.into_bytes());
    mem.insert("HUNTDAT/_DHC.TXT", dhc.as_bytes().to_vec());
    let mut vfs = c2_vfs::Vfs::new();
    vfs.push("game", Box::new(mem));
    let info = install::Info {
        areas: vec!["AREA1".into(), "AREA2".into()],
        ..Default::default()
    };
    install::Install::open(vfs, info).expect("rules")
}

/// Listed cheapest first: Dodo (0), Raptor (1), Rex (2). AREA1 hides the
/// raptor and the shotgun; AREA2 hides nothing and only issues the pistol.
fn small() -> install::Install {
    game(
        &[("Rex", 90), ("Dodo", 10), ("Raptor", 50)],
        &["Pistol", "Shotgun", "Rifle"],
        "island AREA1\nhide animal Raptor\nhide weapon Shotgun\n\
         island AREA2\nweapon Pistol\n",
    )
}

fn open(inst: install::Install, terminal: bool) -> Menu {
    let mut m = Menu::new(font());
    if !terminal {
        m.load_settings("dhc_terminal=0\n");
    }
    m.set_install(inst);
    m
}

fn animals(m: &Menu) -> Vec<usize> {
    m.items()
        .iter()
        .filter_map(|(id, _)| match id {
            Id::Animal(i) => Some(*i),
            _ => None,
        })
        .collect()
}

fn weapons(m: &Menu) -> Vec<usize> {
    m.items()
        .iter()
        .filter_map(|(id, _)| match id {
            Id::Weapon(i) => Some(*i),
            _ => None,
        })
        .collect()
}

/// The title page, its Play button focused.
fn title(m: &mut Menu) {
    m.open_title();
    // Whichever test opens a title first meets the terminal's boot log:
    // a button skips it, and B does nothing on the title itself.
    m.input(B);
    m.focus = Id::Play;
}

/// Picks area `i` and goes to `page`.
fn on(m: &mut Menu, i: usize, page: Page) {
    title(m);
    m.input(A);
    assert_eq!(m.page, Page::Area);
    m.focus = Id::Area(i);
    m.input(A);
    m.input(R);
    if page == Page::Gear {
        m.input(R);
    }
    assert_eq!(m.page, page);
}

fn tap(m: &mut Menu, id: Id) {
    let r = m
        .items()
        .into_iter()
        .find(|(i, _)| *i == id)
        .expect("listed")
        .1;
    let (x, y) = r.center();
    assert!(m.touch(x, y));
}

#[test]
fn hidden_animals_and_weapons_are_not_drawn() {
    for terminal in [true, false] {
        let mut m = open(small(), terminal);
        on(&mut m, 0, Page::Animals);
        assert_eq!(animals(&m), [0, 2], "terminal {terminal}");
        shot(&m, &format!("hidden-animals-{terminal}"));
        m.input(R);
        assert_eq!(weapons(&m), [0, 2]);
        // AREA2 restricts the guns: they stay listed.
        on(&mut m, 1, Page::Gear);
        assert_eq!(weapons(&m), [0, 1, 2]);
        m.input(L);
        assert_eq!(animals(&m), [0, 1, 2]);
    }
}

#[test]
fn the_remaining_rows_close_up_and_pick_their_own_item() {
    // The rows (or hexagons) take the places of a list of two.
    for terminal in [true, false] {
        let mut m = open(small(), terminal);
        on(&mut m, 0, Page::Animals);
        let places: Vec<_> = m
            .items()
            .into_iter()
            .filter(|(id, _)| matches!(id, Id::Animal(_)))
            .map(|(_, r)| (r.x, r.y))
            .collect();
        let two = game(&[("Dodo", 10), ("Rex", 90)], &["Pistol"], "");
        let mut plain = open(two, terminal);
        on(&mut plain, 0, Page::Animals);
        let want: Vec<_> = plain
            .items()
            .into_iter()
            .filter(|(id, _)| matches!(id, Id::Animal(_)))
            .map(|(_, r)| (r.x, r.y))
            .collect();
        assert_eq!(places, want, "terminal {terminal}");
        m.choice.animals = crate::pick_mask::PickMask::from_u64(0);
        tap(&mut m, Id::Animal(2));
        assert_eq!(
            m.choice.animals,
            crate::pick_mask::PickMask::from_u64(0b100),
            "the rex, not the raptor"
        );
    }
}

#[test]
fn the_buttons_step_over_hidden_rows() {
    let mut m = open(small(), true);
    on(&mut m, 0, Page::Animals);
    assert_eq!(m.focus, Id::Animal(0));
    m.input(DOWN);
    assert_eq!(m.focus, Id::Animal(2));
    m.input(UP);
    assert_eq!(m.focus, Id::Animal(0));
    m.choice.animals = crate::pick_mask::PickMask::from_u64(0);
    m.input(R);
    assert_eq!(m.page, Page::Gear);
    assert_eq!(m.focus, Id::Weapon(0));
    m.input(DOWN);
    assert_eq!(m.focus, Id::Weapon(2));
}

#[test]
fn picks_the_new_area_hides_do_not_reach_the_hunt() {
    let mut m = open(small(), true);
    on(&mut m, 1, Page::Animals);
    m.choice.animals = crate::pick_mask::PickMask::from_u64(0b011);
    m.choice.weapons = crate::pick_mask::PickMask::from_u64(0b011);
    on(&mut m, 0, Page::Gear);
    // The raptor and the shotgun are gone; the dodo and the pistol stay.
    assert_eq!(
        (m.choice.animals, m.choice.weapons),
        (
            crate::pick_mask::PickMask::from_u64(0b001),
            crate::pick_mask::PickMask::from_u64(0b001)
        )
    );
    m.input(PLUS);
    assert_eq!(m.action, Action::Hunt);
}

#[test]
fn saved_picks_the_area_hides_are_dropped_and_the_default_gun_is_listed() {
    let mut m = open(small(), true);
    m.load_settings("area=0\nanimals=7\nweapons=7\n");
    assert_eq!(
        (m.choice.animals, m.choice.weapons),
        (
            crate::pick_mask::PickMask::from_u64(0b101),
            crate::pick_mask::PickMask::from_u64(0b101)
        )
    );
    // No weapon saved: the first the area lists, not a hidden first one.
    let inst = game(
        &[("Dodo", 10)],
        &["Pistol", "Shotgun"],
        "island AREA1\nhide weapon Pistol\n",
    );
    let mut m = open(inst, true);
    assert_eq!(m.choice.weapons, crate::pick_mask::PickMask::from_u64(0b10));
    m.load_settings("weapons=0\n");
    assert_eq!(m.choice.weapons, crate::pick_mask::PickMask::from_u64(0b10));
}

/// A survival brings its own weapon, hidden or not; the hunt set up
/// afterwards does not keep one the area hides.
#[test]
fn a_survivals_hidden_weapon_does_not_stay_in_the_hunt_setup() {
    let inst = game(
        &[("Dodo", 10)],
        &["Pistol", "Sniper", "Shotgun"],
        "island AREA2\nhide weapon Shotgun\n",
    );
    let mut m = open(inst, true);
    // As a survival leaves the choice: its area and shotgun.
    m.choice.mode = hunt_setup::MODE_SURVIVAL;
    m.choice.area = 1;
    m.choice.weapons = crate::pick_mask::PickMask::from_u64(0b100);
    title(&mut m);
    m.input(A);
    assert_eq!(
        (m.page, m.choice.weapons),
        (Page::Area, crate::pick_mask::PickMask::from_u64(0))
    );
}

#[test]
fn an_area_hiding_every_animal_lists_none() {
    for terminal in [true, false] {
        let inst = game(
            &[("Dodo", 10), ("Rex", 90)],
            &["Pistol"],
            "island AREA1\nhide animal Dodo\nhide animal Rex\nhide weapon Pistol\n",
        );
        let mut m = open(inst, terminal);
        on(&mut m, 0, Page::Animals);
        assert!(animals(&m).is_empty());
        assert_eq!(m.choice.animals, crate::pick_mask::PickMask::from_u64(0));
        for b in [DOWN, UP, LEFT, RIGHT] {
            m.input(b);
            shot(&m, "hidden-empty-animals");
        }
        assert_eq!(m.choice.animals, crate::pick_mask::PickMask::from_u64(0));
        m.input(R);
        assert!(weapons(&m).is_empty());
        m.input(DOWN);
        shot(&m, "hidden-empty-gear");
        m.input(PLUS);
        assert_eq!(m.action, Action::None);
    }
}

/// A long list scrolls over the listed rows only: every other animal is
/// hidden, and both the buttons and the scroll strip reach the last.
#[test]
fn a_long_list_scrolls_over_the_listed_rows() {
    let names: Vec<String> = (0..24).map(|i| format!("Dino {i:02}")).collect();
    let animals_of: Vec<(&str, i32)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i as i32))
        .collect();
    let mut dhc = String::from("island AREA1\n");
    for n in names.iter().step_by(3) {
        dhc.push_str(&format!("hide animal {n}\n"));
    }
    let shown: Vec<usize> = (0..24).filter(|i| i % 3 != 0).collect();
    let mut m = open(game(&animals_of, &["Pistol"], &dhc), true);
    // Scrolled to the end of the whole list on the area that hides none.
    on(&mut m, 1, Page::Animals);
    for _ in 0..30 {
        m.input(DOWN);
        if m.focus == Id::Next {
            break;
        }
    }
    on(&mut m, 0, Page::Animals);
    m.choice.animals = crate::pick_mask::PickMask::from_u64(0);
    m.focus = Id::Animal(shown[0]);
    for want in &shown {
        assert_eq!(m.focus, Id::Animal(*want));
        assert!(animals(&m).contains(want), "scrolled into view");
        m.input(DOWN);
    }
    assert_eq!(*animals(&m).last().unwrap(), 23);
    // The strip pages back to the first listed row and on to the last.
    let strip = |m: &mut Menu, y: f32| assert!(m.touch(770.0, y));
    for _ in 0..4 {
        strip(&mut m, 120.0);
    }
    assert_eq!(animals(&m)[0], shown[0]);
    for _ in 0..4 {
        strip(&mut m, 590.0);
    }
    assert_eq!(*animals(&m).last().unwrap(), 23);
    assert!(animals(&m).iter().all(|i| shown.contains(i)));
}
