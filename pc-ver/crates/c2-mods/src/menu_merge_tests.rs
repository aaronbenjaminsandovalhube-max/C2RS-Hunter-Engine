use super::*;

fn res(t: &str) -> ResTxt {
    ResTxt::parse(t).expect("parse")
}

const BASE: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n{\n name = 'Rifle'\n power = 2\n}\n}\n\
characters {\n{\n name = 'Hunter'\n ai = 0\n}\n{\n name = 'Moth'\n ai = 1\n}\n\
{\n name = 'Raptor'\n ai = 15\n smell = 0.20\n file = 'velo.car'\n}\n\
{\n name = 'Rex'\n ai = 18\n smell = 0.5\n file = 'rex.car'\n}\n}\n\
prices {\n start = 100\n area = 10\n area = 20\n dino = 20\n dino = 30\n weapon = 5\n weapon = 6\n acces = 0\n}\n";

/// The base as a menu file lists it: fewer keys, other number spellings.
const COPY: &str = "weapons {\n{\n name = 'Pistol'\n power = 1.0\n}\n{\n name = 'Rifle'\n power = 2\n}\n}\n\
characters {\n{\n name = 'Raptor'\n ai = 10\n smell = 0.2\n}\n{\n name = 'Rex'\n ai = 11\n smell = 0.5\n}\n}\n\
prices {\n start = 100\n area = 10\n area = 20\n dino = 20\n dino = 30\n weapon = 5\n weapon = 6\n acces = 0\n}\n";

/// `weapons_at`: the add-on's weapon additions, `(its index, where the
/// merge appends it)`.
fn plan_of(combined: &ResTxt, addon: &str, weapons_at: &[(usize, usize)]) -> (Plan, Vec<String>) {
    let base = res(BASE);
    let mut notes = Vec::new();
    let at = |_: &str, own: usize| weapons_at.iter().find(|w| w.0 == own).map(|w| w.1);
    let p = plan(
        combined,
        &base,
        &[("addon".into(), res(addon))],
        &at,
        &mut notes,
    );
    (p, notes)
}

fn nothing(p: &Plan) -> bool {
    p.edits.iter().all(|e| {
        *e == Edits {
            id: e.id.clone(),
            ..Default::default()
        }
    })
}

#[test]
fn an_unchanged_copy_is_no_change() {
    // Keys only the `_RES.TXT` block has, `0.2` against `0.20`, `1.0`
    // against `1`, and the ambients a `_RES.TXT` menu lists are no change.
    let (p, _) = plan_of(&res(BASE), COPY, &[]);
    assert!(nothing(&p), "{p:?}");
    assert_eq!((p.base_huntables, p.huntables, p.weapons), (2, 2, 2));
}

#[test]
fn a_changed_base_entry_and_price_are_planned_at_their_positions() {
    let addon = COPY
        .replace(
            "name = 'Rex'\n ai = 11\n smell = 0.5",
            "name = 'Rex'\n ai = 11\n smell = 0.9",
        )
        .replace("dino = 30", "dino = 99")
        .replace("area = 20", "area = 25");
    let (p, _) = plan_of(&res(BASE), &addon, &[]);
    let e = &p.edits[0];
    assert_eq!(e.huntables.len(), 1);
    assert_eq!(e.huntables[0].0, 1);
    assert_eq!(
        e.prices,
        vec![
            ("area".into(), 1, "25".into()),
            ("dino".into(), 1, "99".into())
        ]
    );
    let mut menu = res(BASE);
    apply(&p, &mut menu);
    let m = c2_formats::menu_txt::MenuData::from_res(&menu);
    assert_eq!(m.huntables[1].price, 99);
    assert_eq!(m.areas[1].price, 25);
    // The `_RES.TXT`-shaped entry keeps its own keys, and its AI (the
    // copy's `ai = 11` is a slot label).
    let rex = &menu.section("characters").expect("characters").blocks[3];
    assert_eq!(rex.get(&["smell"]), Some("0.9"));
    assert_eq!(rex.get(&["file"]), Some("'rex.car'"));
    assert_eq!(rex.get(&["ai"]), Some("18"));
}

/// The base, then a standalone's licence, weapon and map (as the combine
/// appends them).
fn combined() -> ResTxt {
    res(&BASE
        .replace(
            "file = 'rex.car'\n}\n}",
            "file = 'rex.car'\n}\n{\n name = 'Small Herbivores'\n ai = 10\n}\n}",
        )
        .replace(
            "power = 2\n}\n}",
            "power = 2\n}\n{\n name = 'Camo Pistol'\n}\n}",
        )
        .replace(
            " acces = 0\n",
            " acces = 0\n dino = 0\n weapon = 0\n area = 7\n",
        ))
}

#[test]
fn additions_land_on_their_own_number_or_are_reported() {
    let addon = COPY
        .replace(
            "smell = 0.5\n}\n}",
            "smell = 0.5\n}\n{\n name = 'Dilo'\n ai = 12\n}\n}",
        )
        .replace(
            "power = 2\n}\n}",
            "power = 2\n}\n{\n name = 'Speargun'\n}\n}",
        )
        .replace(
            " acces = 0\n",
            " acces = 0\n dino = 70\n weapon = 80\n area = 30\n",
        );
    // Over the base alone: every number is free.
    let (p, notes) = plan_of(&res(BASE), &addon, &[(2, 2)]);
    let e = &p.edits[0];
    assert_eq!(e.add_huntables.len(), 1);
    assert_eq!(e.add_huntables[0].0, 2);
    assert_eq!(e.add_huntables[0].2.as_deref(), Some("70"));
    assert_eq!(e.add_weapons[0].0, 2);
    assert_eq!(e.add_areas, vec![(2, "30".into())]);
    assert_eq!((p.huntables, p.weapons), (3, 3));
    assert!(p.keeps_slot("addon", 2) && !p.keeps_slot("other", 2));
    assert!(notes.iter().all(|n| !n.contains("not added")), "{notes:?}");
    // Its weapon has no `_RES.TXT` block added: no menu entry.
    let (p, notes) = plan_of(&res(BASE), &addon, &[]);
    assert!(p.edits[0].add_weapons.is_empty());
    assert!(notes
        .iter()
        .any(|n| n.contains("'Speargun'") && n.contains("not added")));
    // Over a combined game: slot 3 and map 3 are the standalone's, so those
    // are reported. The weapon's `_RES.TXT` block is appended after the
    // standalone's weapon (C2): its entry and price go there too.
    let (p, notes) = plan_of(&combined(), &addon, &[(2, 3)]);
    let e = &p.edits[0];
    assert!(e.add_huntables.is_empty() && e.add_areas.is_empty());
    assert_eq!(e.add_weapons.len(), 1);
    assert_eq!(e.add_weapons[0].0, 3);
    assert_eq!(e.add_weapons[0].2.as_deref(), Some("80"));
    assert_eq!((p.huntables, p.weapons), (3, 4));
    assert!(!p.keeps_slot("addon", 2));
    for what in ["'Dilo'", "map 3"] {
        assert!(
            notes
                .iter()
                .any(|n| n.contains(what) && n.contains("not added")),
            "{what}: {notes:?}"
        );
    }
    assert!(notes
        .iter()
        .any(|n| n.contains("'Speargun' (its weapon 3) added as weapon 4")));
    let mut menu = combined();
    apply(&p, &mut menu);
    let offer = c2_formats::menu_txt::MenuData::from_res(&menu);
    let weapons: Vec<(String, i32)> = offer
        .weapons
        .into_iter()
        .map(|w| (w.name, w.price))
        .collect();
    assert_eq!(
        weapons,
        vec![
            ("Pistol".into(), 5),
            ("Rifle".into(), 6),
            ("Camo Pistol".into(), 0),
            ("Speargun".into(), 80)
        ]
    );
    // A block the merge puts past the menu's next weapon (another add-on's
    // comes first): reported, not listed under another weapon's number.
    let (p, notes) = plan_of(&combined(), &addon, &[(2, 4)]);
    assert!(p.edits[0].add_weapons.is_empty());
    assert_eq!(p.weapons, 3);
    assert!(notes
        .iter()
        .any(|n| n.contains("is weapon 5 here, and the menu's next is 4")));
}

#[test]
fn two_addons_adding_one_weapon_share_its_entry() {
    let addon = COPY
        .replace(
            "power = 2\n}\n}",
            "power = 2\n}\n{\n name = 'Speargun'\n}\n}",
        )
        .replace(" acces = 0\n", " acces = 0\n weapon = 80\n");
    let later = addon.replace("weapon = 80", "weapon = 95");
    let base = res(BASE);
    let mut notes = Vec::new();
    let at = |_: &str, own: usize| (own == 2).then_some(2);
    let p = plan(
        &base,
        &base,
        &[("a".into(), res(&addon)), ("b".into(), res(&later))],
        &at,
        &mut notes,
    );
    assert_eq!(p.weapons, 3);
    assert_eq!(p.edits[0].add_weapons.len(), 1);
    assert!(p.edits[1].add_weapons.is_empty());
    assert_eq!(p.edits[1].weapons.len(), 1);
    let mut menu = res(BASE);
    apply(&p, &mut menu);
    let offer = c2_formats::menu_txt::MenuData::from_res(&menu);
    assert_eq!(offer.weapons.len(), 3);
    assert_eq!(offer.weapons[2].price, 95, "the later add-on's price");
}

#[test]
fn removals_are_kept_and_moves_are_not_applied() {
    let short = COPY.replace("{\n name = 'Rex'\n ai = 11\n smell = 0.5\n}\n", "");
    let (p, notes) = plan_of(&res(BASE), &short, &[]);
    assert!(nothing(&p));
    assert!(notes
        .iter()
        .any(|n| n.contains("1 base huntable(s) missing")));
    let swapped = COPY
        .replace("'Raptor'", "'X'")
        .replace("'Rex'", "'Raptor'")
        .replace("'X'", "'Rex'");
    let (p, notes) = plan_of(&res(BASE), &swapped, &[]);
    assert!(p.edits[0].huntables.is_empty());
    assert!(notes.iter().any(|n| n.contains("reordered")));
    // A renamed entry in place is a change of that slot, not a move.
    let renamed = COPY.replace("'Rex'", "'Tyrannosaurus'");
    let (p, _) = plan_of(&res(BASE), &renamed, &[]);
    assert_eq!(p.edits[0].huntables[0].0, 1);
}

#[test]
fn a_base_entry_another_layer_changed_is_left_alone() {
    let mut c = res(BASE);
    c.sections[1].blocks[3].entries[0].value = "'Other'".into();
    let addon = COPY.replace("smell = 0.5", "smell = 0.9");
    let (p, notes) = plan_of(&c, &addon, &[]);
    assert!(p.edits[0].huntables.is_empty());
    assert!(notes
        .iter()
        .any(|n| n.contains("slot 2 is no longer the base's")));
}
