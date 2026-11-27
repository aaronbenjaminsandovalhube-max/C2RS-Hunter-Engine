//! C6-F5: add-ons merged straight over a combined game, or over a folder
//! built with add-ons (`c2-cook --mod`, `c2-pc mod build`, `--recipe` over
//! such a folder), are refused, since they would replace weapons by number;
//! the combine's own route (`add_on_sources`) and raw overlays work as
//! before. Synthetic games.
#![allow(clippy::expect_used)]

mod weapon_fixtures;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c2_mods::{BuildOptions, ModError, ModSource};
use weapon_fixtures::*;

/// Every file under `dir`, with its bytes.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).expect("dir").flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.clone(), std::fs::read(p).expect("file"));
            }
        }
    }
    out
}

fn sources(bases: &[PathBuf], addons: &[&PathBuf]) -> Vec<ModSource> {
    let v = c2_mods::vanilla(bases).expect("vanilla");
    addons
        .iter()
        .map(|a| c2_mods::load_mod(&v, a).expect("load"))
        .collect()
}

/// The message refusing `addons` over `bases`.
fn refused(bases: &[PathBuf], addons: &[&PathBuf]) -> String {
    match c2_mods::build(bases, sources(bases, addons)) {
        Err(e @ ModError::CombinedBase { .. }) => e.to_string(),
        Err(e) => panic!("another error: {e}"),
        Ok(p) => panic!(
            "merged over a combined game: weapons {:?}",
            weapon_names(&p)
        ),
    }
}

fn weapon_names(p: &c2_mods::Pack) -> Vec<String> {
    p.merged
        .res
        .section("weapons")
        .expect("weapons")
        .blocks
        .iter()
        .map(|b| get(b, "name"))
        .collect()
}

/// A merge's files as the game reads them.
fn read(pk: c2_mods::Pack) -> Game {
    let text = |p: &str| {
        let path = pk.vfs.resolve(p).expect(p).path.clone();
        parse(&pk.vfs.read(&path).expect(p))
    };
    let (res, menu) = (text("huntdat/_res.txt"), text("huntdat/_menu.txt"));
    Game { pk, menu, res }
}

#[test]
fn an_add_on_over_a_combined_folder_is_refused_and_nothing_changes() {
    let w = World::new("cb-refuse");
    let addon = spear(&w);
    w.build(&[&w.kings, &w.redux]);
    let before = snapshot(&w.out);
    // The base's two weapons come first; the add-on's third would land on
    // Fallen Kings' Camo Pistol.
    let message = refused(std::slice::from_ref(&w.out), &[&addon]);
    for part in [
        "`spear`",
        "recipe build",
        "c2-pc combine",
        "without add-ons",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert!(message.contains(&w.out.display().to_string()), "{message}");
    assert!(snapshot(&w.out) == before, "the combined folder changed");
}

#[test]
fn a_recipe_merge_over_a_combined_folder_is_refused_too() {
    let w = World::new("cb-options");
    let addon = spear(&w);
    w.build(&[&w.kings]);
    // What `--recipe` without standalones passes: decisions, no record.
    let bases = [w.out.clone()];
    let result = c2_mods::build_with(&bases, sources(&bases, &[&addon]), &BuildOptions::default());
    assert!(matches!(result, Err(ModError::CombinedBase { .. })));
}

#[test]
fn an_overlay_does_not_hide_a_combined_game() {
    let w = World::new("cb-overlays");
    let addon = spear(&w);
    w.build(&[&w.kings]);
    let skin = w.root.join("skin");
    write(&skin, &[("HUNTDAT/WEAPONS/rifle.car", b"new skin")]);
    // Over it, under it, and with its rules replaced by an overlay's.
    refused(&[w.out.clone(), skin.clone()], &[&addon]);
    refused(&[w.base.clone(), w.out.clone()], &[&addon]);
    refused(&[w.out.clone(), w.base.clone()], &[&addon]);
}

#[test]
fn a_raw_overlay_over_a_combined_game_still_works_without_add_ons() {
    let w = World::new("cb-raw");
    w.build(&[&w.kings, &w.redux]);
    let alone = read(c2_mods::build(std::slice::from_ref(&w.out), Vec::new()).expect("alone"));
    let skin = w.root.join("skin");
    write(&skin, &[("HUNTDAT/WEAPONS/rifle.car", b"new skin")]);
    let bases = [w.out.clone(), skin];
    let over = read(c2_mods::build(&bases, Vec::new()).expect("overlay"));
    assert_eq!(over.weapons(), alone.weapons());
    assert_eq!(over.offer(), alone.offer());
    assert_eq!(
        over.read("HUNTDAT/WEAPONS/rifle.car").as_deref(),
        Some(&b"new skin"[..])
    );
    assert_eq!(
        over.read("HUNTDAT/WEAPONS/kings_camo.car"),
        alone.read("HUNTDAT/WEAPONS/kings_camo.car")
    );
}

#[test]
fn an_add_on_over_a_base_and_its_overlay_still_works() {
    let w = World::new("cb-base");
    let addon = spear(&w);
    let skin = w.root.join("skin");
    write(&skin, &[("HUNTDAT/WEAPONS/rifle.car", b"new skin")]);
    let bases = [w.base.clone(), skin];
    let g = read(c2_mods::build(&bases, sources(&bases, &[&addon])).expect("add-on"));
    let names: Vec<String> = g.defined().into_iter().map(|d| d.0).collect();
    assert_eq!(names, ["Pistol", "Rifle", "Speargun"]);
    assert_eq!(
        g.read("HUNTDAT/WEAPONS/rifle.car").as_deref(),
        Some(&b"new skin"[..])
    );
}

#[test]
fn the_combine_appends_the_add_on_and_keeps_hidden_weapons() {
    let w = World::new("cb-recipe");
    let addon = spear(&w);
    let built = w.build(&[&w.kings, &w.redux]);
    assert_eq!(built.merged_base, None);
    let before: Vec<(String, Vec<u8>)> = {
        let g = read(c2_mods::build(std::slice::from_ref(&w.out), Vec::new()).expect("alone"));
        g.defined()
            .into_iter()
            .map(|(n, f)| {
                let model = g.read(&format!("HUNTDAT/WEAPONS/{f}")).expect("model");
                (n, model)
            })
            .collect()
    };
    let g = over(&w, &built, 2, &[&addon]);
    let names: Vec<String> = g.defined().into_iter().map(|d| d.0).collect();
    let offered: Vec<String> = g.offer().into_iter().map(|(n, _)| n).collect();
    // Menu weapons in order, the add-on's last of them, then the weapon no
    // menu lists (D4).
    assert_eq!(
        offered,
        [
            "Pistol",
            "Rifle",
            "Camo Pistol",
            "Tactical Rifle",
            "Rifle",
            "OU Shotgun",
            "Speargun"
        ]
    );
    assert_eq!(names.len(), offered.len() + 1);
    assert_eq!(names.last().map(String::as_str), Some("DP12 Pitbull"));
    assert_eq!(names[offered.len() - 1], "Speargun");
    // Every weapon that was there keeps its definition's model.
    for (n, model) in before {
        let kept = g.defined().iter().any(|(m, f)| {
            *m == n && g.read(&format!("HUNTDAT/WEAPONS/{f}")).as_ref() == Some(&model)
        });
        assert!(kept, "'{n}' lost its model");
    }
}

#[test]
fn a_combined_game_used_as_a_base_takes_no_add_ons() {
    let w = World::new("cb-nested");
    let addon = spear(&w);
    w.build(&[&w.kings]);
    let again = w.root.join("again");
    let built = c2_mods::standalone::build(
        std::slice::from_ref(&w.out),
        std::slice::from_ref(&w.redux),
        &again,
        &options(1),
    )
    .expect("a further combine");
    assert_eq!(built.merged_base.as_ref().map(|b| &b.path), Some(&w.out));
    let bases = [again.clone()];
    let result = c2_mods::standalone::add_on_sources(
        &again,
        sources(&bases, &[&addon]),
        &built,
        &options(1),
        &Default::default(),
    );
    match result {
        Err(ModError::CombinedBase { base, .. }) => assert_eq!(base, w.out),
        Err(e) => panic!("another error: {e}"),
        Ok(_) => panic!("add-on merged over a nested combine"),
    }
    let none = c2_mods::standalone::add_on_sources(
        &again,
        Vec::new(),
        &built,
        &options(1),
        &Default::default(),
    );
    assert!(none.is_ok(), "a combine without add-ons is unchanged");
}

/// A second add-on made for the base game, its third weapon too.
fn net_gun(w: &World) -> PathBuf {
    let res = base_res().replace(
        "}\ncharacters",
        &format!(
            "{}}}\ncharacters",
            weapon("Net Gun", "net.car", "bullet6.tga", 3)
        ),
    );
    let d = w.root.join("net");
    write(
        &d,
        &[
            ("HUNTDAT/_RES.TXT", res.as_bytes()),
            ("HUNTDAT/WEAPONS/net.car", b"net model"),
        ],
    );
    d
}

/// A built folder's weapons, by name.
fn built_with(w: &World, folder: &str, addons: &[&PathBuf]) -> (PathBuf, Vec<String>) {
    let bases = [w.base.clone()];
    let pack = c2_mods::build(&bases, sources(&bases, addons)).expect("build");
    let out = w.root.join(folder);
    c2_mods::pack::materialize(&pack, &out).expect("write");
    (out, weapon_names(&pack))
}

#[test]
fn add_ons_are_not_stacked_on_a_folder_built_with_add_ons() {
    let w = World::new("cb-stacked");
    let (first, second) = (spear(&w), net_gun(&w));
    // Together over the base game, both are appended.
    let (_, together) = built_with(&w, "together", &[&first, &second]);
    assert_eq!(together, ["Pistol", "Rifle", "Speargun", "Net Gun"]);
    // One over a folder that already has the other would replace it.
    let (one, _) = built_with(&w, "one", &[&first]);
    let before = snapshot(&one);
    let message = refused(std::slice::from_ref(&one), &[&second]);
    for part in [
        "already built with add-ons (`spear`)",
        "`net`",
        "--mod A --mod B",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert!(snapshot(&one) == before, "the built folder changed");
    // Nor under a combine's add-ons.
    let built = c2_mods::standalone::build(
        std::slice::from_ref(&one),
        std::slice::from_ref(&w.redux),
        &w.root.join("over-one"),
        &options(1),
    )
    .expect("combine");
    assert_eq!(
        built.merged_base.map(|b| b.addons),
        Some(vec!["spear".to_string()])
    );
}

#[test]
fn a_folder_built_without_add_ons_takes_them() {
    let w = World::new("cb-plain-build");
    let addon = spear(&w);
    let (plain, _) = built_with(&w, "plain", &[]);
    let bases = [plain];
    let g = read(c2_mods::build(&bases, sources(&bases, &[&addon])).expect("add-on"));
    let names: Vec<String> = g.defined().into_iter().map(|d| d.0).collect();
    assert_eq!(names, ["Pistol", "Rifle", "Speargun"]);
}
