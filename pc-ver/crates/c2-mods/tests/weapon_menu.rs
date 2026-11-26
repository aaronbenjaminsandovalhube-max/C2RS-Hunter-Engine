//! D4: weapon menu fidelity through the real combine (`standalone::build`)
//! and add-on merge, with synthetic games. A game's menu lists the weapons
//! it offers as it wrote them (name, price, order); a weapon its `_RES.TXT`
//! defines past the menu's list is kept with its files and not offered. The
//! menu's k-th weapon stays `_RES.TXT`'s k-th, so the unlisted ones come
//! after everything listed, including an add-on's additions.
#![allow(clippy::expect_used)]

mod weapon_fixtures;

use c2_mods::weapon_rules::{push, WeaponRule};
use weapon_fixtures::*;

#[test]
fn a_menu_weapon_keeps_the_name_its_menu_gave_it() {
    let w = World::new("names");
    let built = w.build(&[&w.redux, &w.kings]);
    let g = over(&w, &built, 2, &[]);
    let names: Vec<String> = g.offer().into_iter().map(|o| o.0).collect();
    assert!(names.contains(&"OU Shotgun".to_string()), "{names:?}");
    assert!(names.contains(&"Tactical Rifle".to_string()), "{names:?}");
    assert!(!names.contains(&"Shotgun".to_string()));
    assert!(!names.contains(&"Tac Rifle".to_string()));
    // The definitions keep their own names.
    let defined: Vec<String> = g.defined().into_iter().map(|d| d.0).collect();
    assert!(defined.contains(&"Shotgun".to_string()));
    assert!(defined.contains(&"Tac Rifle".to_string()));
}

#[test]
fn an_unlisted_weapon_is_defined_with_its_files_and_not_offered() {
    let w = World::new("hidden");
    let built = w.build(&[&w.kings]);
    assert!(built
        .report
        .contains("'DP12 Pitbull' is defined but not on its menu"));
    let g = over(&w, &built, 1, &[]);
    // Offered: the base's two and the game's two, at their authored prices.
    assert_eq!(
        g.offer(),
        [
            ("Pistol".to_string(), 5),
            ("Rifle".to_string(), 6),
            ("Camo Pistol".to_string(), 45),
            ("Tactical Rifle".to_string(), 450),
        ]
    );
    // Defined: those four, then the unlisted one, whole.
    let defined = g.defined();
    assert_eq!(defined.len(), 5);
    assert_eq!(defined[4].0, "DP12 Pitbull");
    assert_eq!(
        g.read(&format!("HUNTDAT/WEAPONS/{}", defined[4].1))
            .as_deref(),
        Some(&b"kings dp12"[..])
    );
    let dp = &g.weapons()[4];
    assert_eq!(
        g.read(&format!("HUNTDAT/WEAPONS/{}", get(dp, "pic1")))
            .as_deref(),
        Some(&b"kings bullet 8"[..])
    );
    assert_eq!(get(dp, "shots"), "6");
    // Its menu picture is not shown over any listed weapon.
    for k in 1..=4 {
        let pic = g.read(&format!("HUNTDAT/MENU/PICS/WEAPON{k}.TGA"));
        assert_ne!(pic.as_deref(), Some(&b"kings dp12 pic"[..]), "weapon {k}");
    }
}

#[test]
fn both_standalone_orders_keep_each_menu_weapon_with_its_own_definition() {
    for order in [0, 1] {
        let w = World::new(&format!("order{order}"));
        let games = if order == 0 {
            vec![&w.kings, &w.redux]
        } else {
            vec![&w.redux, &w.kings]
        };
        let built = w.build(&games);
        let g = over(&w, &built, 2, &[]);
        let defined = g.defined();
        // Every offered weapon k is `_RES.TXT`'s weapon k, with its own
        // price, picture and text; the unlisted one is last.
        let kings_picks = [
            pick_of(
                "camo.car",
                "Camo Pistol",
                45,
                "kings camo pic",
                "kings camo text",
            ),
            pick_of(
                "tac.car",
                "Tactical Rifle",
                450,
                "kings tac pic",
                "kings tac text",
            ),
        ];
        let redux_picks = [
            pick_of(
                "c2allo.car",
                "Rifle",
                60,
                "redux rifle pic",
                "redux rifle text",
            ),
            pick_of(
                "shotgun.car",
                "OU Shotgun",
                300,
                "redux shotgun pic",
                "redux shotgun text",
            ),
        ];
        assert_eq!(g.offer().len(), 6, "order {order}");
        assert_eq!(defined.len(), 7, "order {order}");
        assert_eq!(defined[6].0, "DP12 Pitbull");
        // Models are under the standalone's own prefix in the combined game.
        let own = |p: (String, (String, i32, String, String)),
                   pick: (String, (String, i32, String, String))| {
            assert!(p.0.ends_with(&pick.0), "{} for {}", p.0, pick.0);
            assert_eq!(p.1, pick.1);
        };
        let (first, second) = if order == 0 {
            (&kings_picks, &redux_picks)
        } else {
            (&redux_picks, &kings_picks)
        };
        own(g.pick(2), first[0].clone());
        own(g.pick(3), first[1].clone());
        own(g.pick(4), second[0].clone());
        own(g.pick(5), second[1].clone());
        // The base's two and the same-named Rifles stay apart.
        assert_eq!(g.pick(0).1 .0, "Pistol");
        assert_eq!(g.pick(1).1 .0, "Rifle");
        assert_eq!(
            g.read("HUNTDAT/WEAPONS/rifle.car").as_deref(),
            Some(&b"base rifle"[..])
        );
        assert_eq!(g.pick(1).1 .1, 6);
    }
}

#[test]
fn an_add_on_weapon_goes_before_the_unlisted_ones_at_its_menu_position() {
    let w = World::new("spear");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    let sp = spear(&w);
    let g = over(&w, &built, 1, &[&sp]);
    // Offered: everything before, then the Speargun at its price.
    let mut offer = without.offer();
    offer.push(("Speargun".into(), 80));
    assert_eq!(g.offer(), offer);
    // Defined: the same, the Speargun at the menu's next number, the
    // unlisted weapon still last and untouched.
    let before = without.weapons();
    let now = g.weapons();
    assert_eq!(now.len(), before.len() + 1);
    assert_eq!(&now[..4], &before[..4]);
    assert_eq!(get(&now[4], "name"), "Speargun");
    assert_eq!(now[5], before[4]);
    assert_eq!(get(&now[5], "name"), "DP12 Pitbull");
    // Its menu files at its number; Camo Pistol keeps its own.
    assert_eq!(g.pick(4).1 .2, "spear pic");
    assert_eq!(g.pick(4).1 .3, "spear text");
    assert_eq!(g.pick(2).1 .2, "kings camo pic");
    assert_eq!(g.pick(2).1 .0, "Camo Pistol");
    assert_ne!(get(&now[2], "file"), get(&now[4], "file"));
    assert_eq!(
        g.read(&format!("HUNTDAT/WEAPONS/{}", get(&now[4], "pic1")))
            .as_deref(),
        Some(&b"spear bullet"[..])
    );
    assert_eq!(
        g.read(&format!("HUNTDAT/WEAPONS/{}", get(&now[2], "pic1")))
            .as_deref(),
        Some(&b"kings bullet 6"[..])
    );
}

#[test]
fn a_game_without_menu_pictures_or_texts_still_lists_its_weapons() {
    let w = World::new("nopics");
    for p in ["PICS", "TXT"] {
        let _ = std::fs::remove_dir_all(w.kings.join(format!("HUNTDAT/MENU/{p}")));
    }
    let built = w.build(&[&w.kings]);
    let g = over(&w, &built, 1, &[]);
    assert_eq!(g.offer().len(), 4);
    assert_eq!(g.offer()[3], ("Tactical Rifle".to_string(), 450));
    // The base's own are as they were.
    assert_eq!(g.pick(0).1 .2, "base pistol pic");
}

#[test]
fn an_unlisted_weapon_with_no_model_is_still_defined() {
    let w = World::new("nomodel");
    std::fs::remove_file(w.kings.join("HUNTDAT/WEAPONS/dp12.car")).expect("rm");
    let built = w.build(&[&w.kings]);
    let g = over(&w, &built, 1, &[]);
    let dp = g.weapons().last().expect("weapon");
    assert_eq!(get(dp, "name"), "DP12 Pitbull");
    assert_eq!(g.offer().len(), 4);
    // The missing model is a finding, not a silent loss.
    let file = get(dp, "file");
    assert!(g.read(&format!("HUNTDAT/WEAPONS/{file}")).is_none());
}

#[test]
fn a_recipe_weapon_restriction_still_reaches_an_unlisted_weapon_by_name() {
    let w = World::new("rules");
    let built = w.build(&[&w.kings]);
    let mut g = over(&w, &built, 1, &[]);
    push(
        &mut g.pk.vfs,
        &[WeaponRule {
            name: "DP12 Pitbull".into(),
            allow_tranq: Some(false),
            allow_trophy: None,
        }],
    )
    .expect("rules");
    let res = parse(&g.pk.vfs.read("HUNTDAT/_RES.TXT").expect("res"));
    let ws = &res.section("weapons").expect("weapons").blocks;
    assert_eq!(get(ws.last().expect("w"), "c2rs_allow_tranq"), "0");
    assert_eq!(get(&ws[2], "c2rs_allow_tranq"), "");
}
