//! `Name #2` on the Wii U menu: the second entry of that name in the game's
//! menu order (roaming add-ons after it), although the animals are listed
//! cheapest first with the instance's hidden ones last.

use super::*;

/// A game of `files` (path under `HUNTDAT/`, text), over two areas; each of
/// `roam`'s characters roams on the first.
fn install_of(files: &[(&str, String)], roam: &[usize]) -> install::Install {
    let mut mem = c2_vfs::MemBackend::new();
    for (name, text) in files {
        mem.insert(&format!("HUNTDAT/{name}"), text.clone().into_bytes());
    }
    let mut vfs = c2_vfs::Vfs::new();
    vfs.push("game", Box::new(mem));
    let info = install::Info {
        areas: vec!["AREA1".into(), "AREA2".into()],
        roam: roam.iter().map(|&c| (c, vec!["AREA1".into()])).collect(),
        ..Default::default()
    };
    install::Install::open(vfs, info).expect("rules")
}

fn blocks(animals: &[(&str, i32)], extra: &str) -> String {
    animals
        .iter()
        .enumerate()
        .map(|(i, (n, p))| {
            format!(
                "{{\n name = '{n}'\n ai = {}\n price = {p}\n{extra}}}\n",
                10 + i
            )
        })
        .collect()
}

/// A game with the island rules `dhc` and the instance rules `rules`.
fn with_rules(animals: &[(&str, i32)], dhc: &str, rules: &str) -> install::Install {
    let res = format!(
        "weapons {{\n{{\n name = 'Pistol'\n}}\n}}\ncharacters {{\n{}}}\n",
        blocks(animals, "")
    );
    install_of(
        &[
            ("_RES.TXT", res),
            ("_DHC.TXT", dhc.into()),
            ("_RULES.TXT", rules.into()),
        ],
        &[],
    )
}

/// The listed animals' prices, which tell same-named ones apart.
fn prices(m: &Menu, inst: &[i32]) -> Vec<i32> {
    animals(m).into_iter().map(|i| inst[i]).collect()
}

fn listed_prices(inst: &install::Install) -> Vec<i32> {
    inst.animals.iter().map(|a| a.price).collect()
}

#[test]
fn the_second_of_a_name_is_the_menus_second_not_the_second_cheapest() {
    // Menu order: the dear Raptor first. Listed: Dodo, 50, 90.
    let animals_of = [("Raptor", 90), ("Dodo", 10), ("Raptor", 50)];
    let dhc = "island AREA1\nhide animal Raptor #2\n\
               island AREA2\nanimal Dodo\nanimal Raptor #2\n";
    for terminal in [true, false] {
        let inst = with_rules(&animals_of, dhc, "");
        let by_item = listed_prices(&inst);
        assert_eq!(by_item, [10, 50, 90]);
        let mut m = open(inst, terminal);
        on(&mut m, 0, Page::Animals);
        assert_eq!(prices(&m, &by_item), [10, 90], "terminal {terminal}");
        // Issued: the second Raptor, so the first is dimmed.
        on(&mut m, 1, Page::Animals);
        m.choice.animals = crate::pick_mask::PickMask::from_u64(0);
        tap(&mut m, Id::Animal(2));
        assert_eq!(
            m.choice.animals,
            crate::pick_mask::PickMask::from_u64(0),
            "the first Raptor is not issued"
        );
        tap(&mut m, Id::Animal(1));
        assert_eq!(
            m.choice.animals,
            crate::pick_mask::PickMask::from_u64(0b010)
        );
    }
}

#[test]
fn a_hidden_first_of_a_name_leaves_the_second_its_number() {
    // The instance keeps the first Raptor off the menu (listed last).
    let animals_of = [("Raptor", 50), ("Raptor", 90), ("Dodo", 10)];
    let dhc = "island AREA1\nhide animal Raptor #2\n\
               island AREA2\nanimal Dodo\nanimal Raptor #2\n";
    for terminal in [true, false] {
        let inst = with_rules(&animals_of, dhc, "hide Raptor\n");
        let by_item = listed_prices(&inst);
        assert_eq!(
            (by_item.as_slice(), inst.hidden),
            ([10, 90, 50].as_slice(), 1)
        );
        let mut m = open(inst, terminal);
        on(&mut m, 0, Page::Animals);
        assert_eq!(prices(&m, &by_item), [10], "terminal {terminal}");
        on(&mut m, 1, Page::Animals);
        m.choice.animals = crate::pick_mask::PickMask::from_u64(0);
        tap(&mut m, Id::Animal(1));
        assert_eq!(
            m.choice.animals,
            crate::pick_mask::PickMask::from_u64(0b010),
            "issued as Raptor #2"
        );
    }
}

#[test]
fn a_roaming_add_on_is_numbered_after_the_menus_own() {
    // A dialect game: one menu Raptor, and a roamer of the same name in
    // other letters (an exact repeat is not listed twice).
    let menu = format!("characters {{\n{}}}\n", blocks(&[("Raptor", 20)], ""));
    let res = "spawntable {\n}\nweapons {\n{\n name = 'Pistol'\n}\n}\ncharacters {\n\
               {\n name = 'Raptor'\n ai = 10\n price = 20\n callNo = 0\n}\n\
               {\n name = 'raptor'\n ai = 10\n}\n}\n";
    let game = |rules: &str| {
        install_of(
            &[
                ("_RES.TXT", res.into()),
                ("_MENU.TXT", menu.clone()),
                ("_RULES.TXT", rules.into()),
            ],
            &[1],
        )
    };
    let names = |i: &install::Install| -> Vec<String> {
        i.animals[..i.animals.len() - i.hidden]
            .iter()
            .map(|a| a.name.clone())
            .collect()
    };
    assert_eq!(names(&game("")), ["Raptor", "raptor"]);
    assert_eq!(names(&game("hide Raptor #2\n")), ["Raptor"]);
    assert_eq!(names(&game("hide Raptor\n")), ["raptor"]);
}
