use super::*;
use crate::res_merge::{diff, merge};

fn res(t: &str) -> ResTxt {
    ResTxt::parse(t).expect("parse")
}

fn weapon(name: &str, file: &str, power: u32) -> String {
    format!("{{\n name = '{name}'\n file = '{file}'\n pic1 = 'bullet1.tga'\n power = {power}\n}}\n")
}

fn game(weapons: &[String]) -> String {
    format!(
        "weapons {{\n{}}}\ncharacters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n}}\n.\n",
        weapons.concat()
    )
}

/// The base: Pistol, Rifle. Combined: then a standalone's Camo Pistol.
fn base() -> Vec<String> {
    vec![
        weapon("Pistol", "pistol.car", 1),
        weapon("Rifle", "rifle.car", 4),
    ]
}

fn combined() -> ResTxt {
    let mut w = base();
    w.push(weapon("Camo Pistol", "kings_camo.car", 2));
    res(&game(&w))
}

struct Tmp(std::path::PathBuf);

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An add-on with this `_RES.TXT`, read against `against` as `load_mod`
/// reads it.
fn addon(tag: &str, text: &str, against: &ResTxt) -> (Tmp, ModSource) {
    let root = std::env::temp_dir().join(format!("c2-weapon-merge-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("HUNTDAT")).expect("mkdir");
    std::fs::write(root.join("HUNTDAT/_RES.TXT"), text).expect("write");
    let mut m = ModSource {
        root: root.clone(),
        res_changes: diff(against, &res(text)),
        ..Default::default()
    };
    m.manifest.info.id = tag.into();
    (Tmp(root), m)
}

fn weapon_changes(m: &ModSource) -> Vec<String> {
    m.res_changes
        .iter()
        .filter(|c| weapon_change(c))
        .map(|c| match c {
            Change::Add { block, .. } => format!("+{}", label(block)),
            Change::Modify { index, block, .. } => format!("#{index}={}", label(block)),
            Change::Entry { .. } => String::new(),
        })
        .collect()
}

#[test]
fn an_addition_past_the_base_is_appended_not_put_over_a_standalones_weapon() {
    let mut w = base();
    w.push(weapon("Speargun", "speargun.car", 9));
    let (_t, mut m) = addon("spear", &game(&w), &combined());
    // Read against the combined game, its weapon 3 replaced Camo Pistol.
    assert_eq!(weapon_changes(&m), vec!["#2=Speargun"]);
    let mut notes = Vec::new();
    bound(&mut m, &combined(), 2, None, &mut notes);
    assert_eq!(weapon_changes(&m), vec!["+Speargun"]);
    assert_eq!(m.weapon_own.len(), 1);
    assert_eq!(m.weapon_own[0].1, 2);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("'Speargun' (its weapon 3)") && n.contains("'Camo Pistol'")),
        "{notes:?}"
    );
    let merged = merge(
        &combined(),
        &[(m.manifest.info.id.clone(), m.res_changes.clone())],
    );
    let names: Vec<String> = merged
        .res
        .section("weapons")
        .expect("weapons")
        .blocks
        .iter()
        .map(label)
        .collect();
    assert_eq!(names, ["Pistol", "Rifle", "Camo Pistol", "Speargun"]);
    // The standalone's weapon is byte-identical.
    assert_eq!(
        merged.res.section("weapons").expect("weapons").blocks[2],
        combined().section("weapons").expect("weapons").blocks[2]
    );
    let places = placements(&merged, std::slice::from_ref(&m));
    assert_eq!(placed_at(&places, "spear", 2), Some(3));
}

#[test]
fn base_weapon_changes_stay_in_place() {
    // Rifle stronger (by name); slot 1 renamed is a replacement of that
    // base slot; an unchanged full copy is no change at all.
    let (_t, mut m) = addon(
        "edit",
        &game(&[
            weapon("Pistol", "pistol.car", 3),
            weapon("Rifle", "rifle.car", 4),
        ]),
        &combined(),
    );
    bound(&mut m, &combined(), 2, None, &mut Vec::new());
    assert_eq!(weapon_changes(&m), vec!["#0=Pistol"]);
    assert!(m.weapon_own.is_empty());
    let (_t, mut m) = addon(
        "swap",
        &game(&[
            weapon("Pistol", "pistol.car", 1),
            weapon("Harpoon", "harpoon.car", 4),
        ]),
        &combined(),
    );
    bound(&mut m, &combined(), 2, None, &mut Vec::new());
    assert_eq!(weapon_changes(&m), vec!["#1=Harpoon"]);
    let (_t, mut m) = addon("copy", &game(&base()), &combined());
    bound(&mut m, &combined(), 2, None, &mut Vec::new());
    assert!(weapon_changes(&m).is_empty());
}

#[test]
fn a_name_a_standalone_uses_is_still_an_addition() {
    // The add-on's own "Camo Pistol" is another weapon (other data): never
    // a change of the standalone's by name.
    let mut w = base();
    w.push(weapon("Camo Pistol", "addon_camo.car", 7));
    let (_t, mut m) = addon("namesake", &game(&w), &combined());
    assert_eq!(weapon_changes(&m), vec!["#2=Camo Pistol"]);
    bound(&mut m, &combined(), 2, None, &mut Vec::new());
    assert_eq!(weapon_changes(&m), vec!["+Camo Pistol"]);
    let merged = merge(&combined(), &[("namesake".into(), m.res_changes.clone())]);
    let w = &merged.res.section("weapons").expect("weapons").blocks;
    assert_eq!(w.len(), 4);
    assert_eq!(w[2].get(&["file"]), Some("'kings_camo.car'"));
    assert_eq!(w[3].get(&["file"]), Some("'addon_camo.car'"));
}

#[test]
fn without_its_own_res_a_change_past_the_base_becomes_an_addition() {
    let mut w = base();
    w.push(weapon("Speargun", "speargun.car", 9));
    let (_t, mut m) = addon("loose", &game(&w), &combined());
    // A loose add-on: no `_RES.TXT` of its own to read.
    m.map.push(("HUNTDAT/x.car".into(), "x.car".into()));
    let mut notes = Vec::new();
    bound(&mut m, &combined(), 2, None, &mut notes);
    assert_eq!(weapon_changes(&m), vec!["+Speargun"]);
    assert!(m.weapon_own.is_empty());
    assert!(!notes.is_empty());
}

#[test]
fn menu_weapon_files_follow_their_weapon_or_are_left_out() {
    let mut m = ModSource {
        files: vec![
            "HUNTDAT/MENU/PICS/WEAPON1.TGA".into(),
            "HUNTDAT/MENU/PICS/WEAPON3.tga".into(),
            "HUNTDAT/MENU/TXT/WEAPON3.TXT".into(),
            "HUNTDAT/MENU/PICS/WEAPON4.TGA".into(),
            "HUNTDAT/WEAPONS/BULLET3.TGA".into(),
        ],
        ..Default::default()
    };
    m.manifest.info.id = "a".into();
    let places = vec![Placed {
        id: "a".into(),
        own: Some(2),
        at: 5,
    }];
    let mut notes = Vec::new();
    place_files(std::slice::from_mut(&mut m), &places, 2, &mut notes);
    assert_eq!(
        m.files,
        vec![
            "HUNTDAT/MENU/PICS/WEAPON1.TGA",
            "HUNTDAT/MENU/PICS/WEAPON6.tga",
            "HUNTDAT/MENU/TXT/WEAPON6.TXT",
            // A bullet icon is named by its weapon block, not numbered.
            "HUNTDAT/WEAPONS/BULLET3.TGA",
        ]
    );
    assert_eq!(
        m.moved,
        vec![
            (
                "HUNTDAT/MENU/PICS/WEAPON6.tga".to_string(),
                "HUNTDAT/MENU/PICS/WEAPON3.tga".to_string()
            ),
            (
                "HUNTDAT/MENU/TXT/WEAPON6.TXT".into(),
                "HUNTDAT/MENU/TXT/WEAPON3.TXT".into()
            ),
        ]
    );
    assert!(notes
        .iter()
        .any(|n| n.contains("`HUNTDAT/MENU/PICS/WEAPON4.TGA` left out")));
}

#[test]
fn missing_files_and_a_menu_out_of_step_are_reported() {
    let mut w = base();
    w.push(weapon("Speargun", "speargun.car", 9));
    let (_t, mut m) = addon("check", &game(&w), &combined());
    bound(&mut m, &combined(), 2, None, &mut Vec::new());
    let merged = merge(&combined(), &[("check".into(), m.res_changes.clone())]);
    let mut vfs = Vfs::new();
    let mut files = c2_vfs::MemBackend::new();
    files.insert("HUNTDAT/WEAPONS/speargun.car", b"spear".to_vec());
    vfs.push("game", Box::new(files));
    let menu = res("weapons {\n{\n name = 'Pistol'\n}\n{\n name = 'Rifle'\n}\n{\n name = 'Camo Pistol'\n}\n{\n name = 'Harpoon'\n}\n}\n.\n");
    let mut notes = Vec::new();
    check(&merged, Some(&menu), &vfs, &mut notes);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("weapon 4 'Speargun'") && n.contains("`pic1` file `bullet1.tga`")),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|n| n.contains("speargun.car")),
        "{notes:?}"
    );
    assert!(notes
        .iter()
        .any(|n| n.contains("the menu lists 'Harpoon' where `_RES.TXT` has 'Speargun'")));
}
