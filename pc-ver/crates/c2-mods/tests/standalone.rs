//! Standalone games combined beside a synthetic dialect base (README M16).
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::car::{self, Animation, Car};
use c2_formats::model::{Mesh, Vertex};
use c2_formats::res_txt::ResTxt;
use c2_mods::standalone::{add_ons, build, Ambients, Options};

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(p, d).expect("write");
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("c2-standalone-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// A one-vertex model with animations of these names.
fn model(names: &[&str]) -> Vec<u8> {
    let v = Vertex {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        owner: 0,
        hide: 0,
    };
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![v],
            faces: vec![],
            texture: vec![],
        },
        animations: names
            .iter()
            .map(|n| {
                let mut name_raw = [0u8; 32];
                name_raw[..n.len()].copy_from_slice(n.as_bytes());
                Animation {
                    name_raw,
                    kps: 2,
                    frames: 1,
                    data: vec![0; 3],
                }
            })
            .collect(),
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

const BASE_RES: &str = "weapons {\n{\n name = 'Pistol'\n file = 'pistol.car'\n power = 1\n}\n}\n\
characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n runAnim = 0\n walkAnim = 1\n\
 deathtype {\n  dieAnim = 2\n }\n overwrite char0 {\n  basescore = 12\n  spawninfo {\n   spawngroup = 1\n  }\n }\n\
 spawninfo {\n  spawngroup = 0\n }\n}\n}\n\
spawntable {\n spawngroup {\n  spawnmax = 4\n }\n spawngroup {\n  spawnmax = 8\n }\n}\n\
prices {\n start = 100\n area = 10\n dino = 20\n weapon = 5\n}\n.\n";

const BASE_MENU: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n}\n\
characters {\n{\n name = 'Raptor'\n ai = 15\n}\n}\nprices {\n start = 100\n area = 10\n dino = 20\n weapon = 5\n}\n.\n";

/// A dialect standalone with an animal named like the base's.
const A_RES: &str = "weapons {\n{\n name = 'Bow'\n file = 'bow.car'\n power = 3\n}\n}\n\
characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'raptor_a.car'\n ai = 15\n callNo = 0\n runAnim = 0\n\
 overwrite area1 {\n  file = 'raptor_snow.car'\n }\n spawninfo {\n  spawngroup = 0\n }\n}\n}\n\
spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n\
prices {\n start = 100\n area = 30\n dino = 40\n weapon = 7\n}\n.\n";

/// An original-engine standalone: no spawn tables, an AI the base has and
/// one it hasn't (a patched engine's extra slot); its prices list two
/// areas, it ships one map; its hunter in a section of its own (its first
/// character a menu animal).
const B_RES: &str = "weapons {\n{\n name = 'Rifle'\n file = 'rifle.car'\n power = 4\n}\n}\n\
hunterinfo {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n}\n\
characters {\n{\n name = 'Utahraptor'\n file = 'utah.car'\n ai = 15\n health = 9\n}\n\
{\n name = 'Big'\n file = 'big.car'\n ai = 19\n health = 50\n danger = TRUE\n}\n}\n\
prices {\n start = 100\n area = 50\n area = 55\n dino = 60\n dino = 65\n weapon = 9\n}\n.\n";

#[test]
fn standalones_are_renumbered_tied_to_their_maps_and_original_ones_converted() {
    let base = tmp("base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", BASE_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&["stand"])),
            ("HUNTDAT/velo.car", &model(&["run", "walk", "die"])),
            ("HUNTDAT/WEAPONS/pistol.car", b"pistol"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"base rsc"),
        ],
    );
    let games = tmp("games");
    let a = games.join("Game A");
    write(
        &a,
        &[
            ("HUNTDAT/_RES.TXT", A_RES.as_bytes()),
            ("HUNTDAT/raptor_a.car", &model(&["run"])),
            ("HUNTDAT/raptor_snow.car", &model(&["run"])),
            ("HUNTDAT/WEAPONS/bow.car", b"bow"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"a map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"a rsc"),
            ("HUNTDAT/MENU/DINO1.TGA", b"a pic"),
        ],
    );
    let b = games.join("Game B");
    write(
        &b,
        &[
            ("HUNTDAT/_RES.TXT", B_RES.as_bytes()),
            ("HUNTDAT/utah.car", &model(&["Ut_run", "Ut_wlk", "Ut_die"])),
            (
                "HUNTDAT/big.car",
                &model(&["Bg_walk", "Bg_run", "Bg_idle1", "Bg_die", "Bg_slp"]),
            ),
            ("HUNTDAT/WEAPONS/rifle.car", b"rifle"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"b map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"b rsc"),
            // A spare copy in a folder: not the map.
            ("HUNTDAT/AREAS/New Folder/area1.map", b"b old map"),
        ],
    );
    let out = tmp("out");
    let built = build(
        std::slice::from_ref(&base),
        &[a.clone(), b.clone()],
        &out,
        &Options {
            ambients: Ambients::Tied,
            skip: Vec::new(),
            unlisted: Vec::new(),
        },
    )
    .expect("combine");
    let report = &built.report;
    assert!(report.contains("original engine"), "{report}");
    assert!(
        report.contains("lists 2 areas, it has maps for 1"),
        "{report}"
    );

    // Areas: base 1, A 2, B 3 (B's second, without a map, left out).
    let h = out.join("HUNTDAT");
    assert_eq!(
        std::fs::read(h.join("AREAS/AREA2.MAP")).ok(),
        Some(b"a map".to_vec())
    );
    assert_eq!(
        std::fs::read(h.join("AREAS/AREA3.MAP")).ok(),
        Some(b"b map".to_vec())
    );
    assert!(!h.join("AREAS/AREA4.MAP").exists());
    // Menu files follow the slots: A's first huntable is slot 2.
    assert!(h.join("MENU/DINO2.TGA").exists());

    let res =
        ResTxt::parse(&std::fs::read_to_string(h.join("_RES.TXT")).expect("res")).expect("parse");
    let chars = &res.section("characters").expect("characters").blocks;
    let by = |n: &str| {
        chars
            .iter()
            .find(|c| c.get(&["name"]).is_some_and(|v| v.contains(n)))
            .cloned()
            .unwrap_or_else(|| panic!("no {n}"))
    };
    // A's Raptor: renamed, its models (its area's too) under MODS, kept to
    // its area.
    let ra = by("Raptor (Game A)");
    assert_eq!(ra.get(&["file"]), Some("'MODS/game-a/raptor_a.car'"));
    let snow = ra
        .subs
        .iter()
        .find(|s| s.name.starts_with("overwrite area2"))
        .expect("A's area 1 is area 2");
    assert_eq!(
        snow.block.get(&["file"]),
        Some("'MODS/game-a/raptor_snow.car'")
    );
    assert!(ra.subs.iter().any(|s| s.name == "addition area2"));
    // B's Utahraptor: the base raptor's animations and spawns, its picked
    // spawn at its own slot (3: after the base's and A's), on area 3 only.
    let u = by("Utahraptor");
    assert_eq!(u.get(&["runAnim"]), Some("0"));
    assert_eq!(u.get(&["health"]), Some("9"), "its own numbers stay");
    assert_eq!(u.get(&["callNo"]), Some("2"));
    let picked = u
        .subs
        .iter()
        .find(|s| s.name.starts_with("overwrite char2"))
        .expect("picked condition at its slot");
    assert!(picked.name.contains("area3"));
    assert!(
        picked.block.get(&["basescore"]).is_none(),
        "not the donor's score"
    );
    assert!(u.subs.iter().any(|s| s.name == "addition area3"));
    // B's Big (AI 19): a hunter's kind, animations by their names.
    let big = by("Big");
    assert_eq!(big.get(&["ai"]), Some("15"));
    assert_eq!(big.get(&["walkAnim"]), Some("0"));
    assert_eq!(big.get(&["runAnim"]), Some("1"));
    assert_eq!(big.get(&["health"]), Some("50"));
    // The base's own animal stays on the base's map.
    let base_raptor = chars
        .iter()
        .find(|c| c.get(&["name"]) == Some("'Raptor'"))
        .expect("base raptor");
    assert!(base_raptor.subs.iter().any(|s| s.name == "addition area1"));

    // Menu: 4 huntables, 3 weapons, 3 areas.
    let menu = c2_formats::menu_txt::MenuData::from_res(
        &ResTxt::parse(&std::fs::read_to_string(h.join("_MENU.TXT")).expect("menu"))
            .expect("parse"),
    );
    assert_eq!(menu.huntables.len(), 4);
    assert_eq!(menu.weapons.len(), 3);
    assert_eq!(menu.areas.len(), 3);

    // An add-on named like a standalone's animal, its picture drawn for
    // slot 1: an animal of its own in a slot of its own (5), its picture
    // renumbered, the base's slot 1 picture left alone.
    let addon = tmp("utah-addon");
    write(
        &addon,
        &[
            (
                "Utah _RES.txt",
                b"{\n name = 'Utahraptor'\n file = 'utah2.car'\n ai = 15\n runAnim = 0\n}\n",
            ),
            ("utah2.car", &model(&["run"])),
            ("DINO1.TGA", b"utah pic"),
        ],
    );
    let pack = add_ons(
        &out,
        std::slice::from_ref(&addon),
        &built,
        &Options {
            ambients: Ambients::Tied,
            skip: Vec::new(),
            unlisted: Vec::new(),
        },
    )
    .expect("add-ons");
    assert_eq!(
        pack.vfs.read("HUNTDAT/MENU/PICS/DINO5.TGA").ok(),
        Some(b"utah pic".to_vec())
    );
    assert_ne!(
        pack.vfs.read("HUNTDAT/MENU/PICS/DINO1.TGA").ok(),
        Some(b"utah pic".to_vec())
    );
    for d in [base, games, out, addon] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// A dialect game without spawn tables, played on its own, gets the
/// default ones (else none of its animals would come).
#[test]
fn spawnless_dialect_games_get_default_spawns() {
    let game = tmp("spawnless");
    let res = "characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Moth'\n file = 'moth.car'\n ai = 3\n runAnim = 0\n}\n\
{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n runAnim = 0\n killdist = 300\n\
 deathtype {\n  dieAnim = 2\n }\n}\n}\n\
prices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";
    write(&game, &[("HUNTDAT/_RES.TXT", res.as_bytes())]);
    let v = c2_mods::vanilla(std::slice::from_ref(&game)).expect("vanilla");
    let out = ResTxt::parse(&String::from_utf8_lossy(
        &v.read("HUNTDAT/_RES.TXT").expect("res"),
    ))
    .expect("parse");
    assert!(out.section("spawntable").is_some());
    let chars = &out.section("characters").expect("characters").blocks;
    let groups = |b: &c2_formats::res_txt::Block| -> Vec<String> {
        b.subs
            .iter()
            .flat_map(|s| {
                std::iter::once(s)
                    .chain(s.block.subs.iter())
                    .filter(|x| x.name == "spawninfo")
                    .filter_map(|x| x.block.get(&["spawngroup"]).map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    assert_eq!(groups(&chars[1]), ["0"], "ambient");
    assert_eq!(groups(&chars[2]), ["1", "2"], "random roster, and picked");
    assert_eq!(chars[2].get(&["callNo"]), Some("0"));
    assert!(chars[2].subs.iter().any(|s| s.name == "overwrite char0"));
    let _ = std::fs::remove_dir_all(game);

    // The hunter in a section of its own: the first character is a menu
    // animal, and is one.
    let game = tmp("spawnless-hunterinfo");
    let res = "hunterinfo {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n}\n\
characters {\n{\n name = 'Para'\n file = 'para.car'\n ai = 10\n runAnim = 0\n\
 deathtype {\n  dieAnim = 2\n }\n}\n}\n\
prices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";
    write(&game, &[("HUNTDAT/_RES.TXT", res.as_bytes())]);
    let v = c2_mods::vanilla(std::slice::from_ref(&game)).expect("vanilla");
    let out = ResTxt::parse(&String::from_utf8_lossy(
        &v.read("HUNTDAT/_RES.TXT").expect("res"),
    ))
    .expect("parse");
    let chars = &out.section("characters").expect("characters").blocks;
    assert_eq!(chars[0].get(&["callNo"]), Some("0"));
    assert!(chars[0].subs.iter().any(|s| s.name == "overwrite char0"));
    let _ = std::fs::remove_dir_all(game);
}

#[test]
fn a_hunter_of_another_body_is_kept_for_its_own_animals_kills() {
    let base = tmp("body-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", BASE_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&["stand"])),
            ("HUNTDAT/velo.car", &model(&["run", "walk", "die"])),
            ("HUNTDAT/WEAPONS/pistol.car", b"pistol"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"base rsc"),
        ],
    );
    // A hunter of two vertices (the base's has one).
    let mut two = car::parse(&model(&["dead", "rex kill"])).expect("model");
    two.mesh.vertices.push(two.mesh.vertices[0]);
    for a in &mut two.animations {
        a.data = vec![0; 6];
    }
    let game = tmp("body-games").join("Game C");
    write(
        &game,
        &[
            (
                "HUNTDAT/_RES.TXT",
                b"weapons {\n{\n name = 'Bow'\n file = 'bow.car'\n power = 3\n}\n}\n\
characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Rex'\n file = 'rex.car'\n ai = 18\n callNo = 0\n runAnim = 0\n\
 killtype {\n  hunterAnim = 1\n }\n spawninfo {\n  spawngroup = 0\n }\n}\n}\n\
spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n\
prices {\n start = 100\n area = 30\n dino = 40\n weapon = 7\n}\n.\n",
            ),
            ("HUNTDAT/hunter.car", &car::write(&two)),
            ("HUNTDAT/rex.car", &model(&["run"])),
            ("HUNTDAT/WEAPONS/bow.car", b"bow"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"c map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"c rsc"),
        ],
    );
    let out = tmp("body-out");
    let built = build(
        std::slice::from_ref(&base),
        std::slice::from_ref(&game),
        &out,
        &Options {
            ambients: Ambients::Tied,
            skip: Vec::new(),
            unlisted: Vec::new(),
        },
    )
    .expect("combine");
    assert!(built.report.contains("another body"), "{}", built.report);
    let res = ResTxt::parse(&std::fs::read_to_string(out.join("HUNTDAT/_RES.TXT")).expect("res"))
        .expect("parse");
    let chars = &res.section("characters").expect("characters").blocks;
    let rex = chars
        .iter()
        .find(|c| c.get(&["name"]) == Some("'Rex'"))
        .expect("rex");
    assert_eq!(rex.get(&["hunterFile"]), Some("'MODS/game-c/hunter.car'"));
    // Its kill keeps its own hunter's animation number.
    let kill = rex
        .subs
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case("killtype"))
        .expect("killtype");
    assert_eq!(kill.block.get(&["hunterAnim"]), Some("1"));
    let own = chars
        .iter()
        .find(|c| c.get(&["name"]) == Some("'Hunter (Game C)'"))
        .expect("its own hunter");
    assert_eq!(own.get(&["file"]), Some("'MODS/game-c/hunter.car'"));
    assert_eq!(own.get(&["ai"]), Some("0"));
    // The base's hunter is still the first.
    assert_eq!(chars[0].get(&["file"]), Some("'hunter.car'"));
    for d in [base, game, out] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn left_out_parts_are_not_combined_and_the_rest_closes_up() {
    use c2_mods::standalone::Skip;
    let base = tmp("skip-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", BASE_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&["stand"])),
            ("HUNTDAT/velo.car", &model(&["run", "walk", "die"])),
            ("HUNTDAT/WEAPONS/pistol.car", b"pistol"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
        ],
    );
    let b = tmp("skip-games").join("Game B");
    write(
        &b,
        &[
            ("HUNTDAT/_RES.TXT", B_RES.as_bytes()),
            ("HUNTDAT/utah.car", &model(&["Ut_run", "Ut_wlk", "Ut_die"])),
            (
                "HUNTDAT/big.car",
                &model(&["Bg_walk", "Bg_run", "Bg_idle1", "Bg_die", "Bg_slp"]),
            ),
            ("HUNTDAT/WEAPONS/rifle.car", b"rifle"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"b map"),
            ("HUNTDAT/MENU/DINO1.TGA", b"utah pic"),
            ("HUNTDAT/MENU/DINO2.TGA", b"big pic"),
        ],
    );
    let parts = c2_mods::standalone::parts(&b).expect("a game");
    assert_eq!(parts.areas, 1, "two areas listed, one map");
    assert_eq!(parts.huntables, ["Utahraptor", "Big"]);
    assert_eq!(parts.weapons, ["Rifle"]);
    let out = tmp("skip-out");
    let built = build(
        std::slice::from_ref(&base),
        std::slice::from_ref(&b),
        &out,
        &Options {
            ambients: Ambients::Tied,
            skip: vec![Skip {
                huntables: vec![1],
                weapons: vec![1],
                ..Default::default()
            }],
            unlisted: Vec::new(),
        },
    )
    .expect("combine");
    assert!(built.report.contains("left out"), "{}", built.report);
    let h = out.join("HUNTDAT");
    // Big (B's second) takes the slot after the base's: DINO2.
    assert_eq!(
        std::fs::read(h.join("MENU/DINO2.TGA")).ok(),
        Some(b"big pic".to_vec())
    );
    assert!(!h.join("MENU/DINO3.TGA").exists());
    let res =
        ResTxt::parse(&std::fs::read_to_string(h.join("_RES.TXT")).expect("res")).expect("parse");
    let names: Vec<String> = res
        .section("characters")
        .expect("characters")
        .blocks
        .iter()
        .filter_map(|c| c.get(&["name"]).map(str::to_owned))
        .collect();
    assert!(!names.iter().any(|n| n.contains("Utahraptor")), "{names:?}");
    let big = res
        .section("characters")
        .expect("characters")
        .blocks
        .iter()
        .find(|c| c.get(&["name"]).is_some_and(|n| n.contains("Big")))
        .expect("Big kept");
    assert_eq!(big.get(&["callNo"]), Some("1"));
    let weapons: Vec<String> = res
        .section("weapons")
        .expect("weapons")
        .blocks
        .iter()
        .filter_map(|c| c.get(&["name"]).map(str::to_owned))
        .collect();
    assert!(!weapons.iter().any(|n| n.contains("Rifle")), "{weapons:?}");
    let menu = c2_formats::menu_txt::MenuData::from_res(
        &ResTxt::parse(&std::fs::read_to_string(h.join("_MENU.TXT")).expect("menu"))
            .expect("parse"),
    );
    assert_eq!(menu.huntables.len(), 2);
    assert_eq!(menu.weapons.len(), 1);
}

#[test]
fn a_base_without_menu_txt_uses_its_res_txt_as_the_menu() {
    // As a game built from a mobile APK: `_RES.TXT` lists the areas itself.
    let base = tmp("apk-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE_RES.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&["stand"])),
            ("HUNTDAT/velo.car", &model(&["run", "walk", "die"])),
            ("HUNTDAT/WEAPONS/pistol.car", b"pistol"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"base rsc"),
            ("HUNTDAT/MOBILE/MAPS/AREA1.MAP", b"base map"),
            ("HUNTDAT/MOBILE/SPRITES.CFG", b"sprite button_dino_active_1 { texture = gui tc_x = 0 tc_y = 0 tc_width = 1 tc_height = 1 }\nsprite button_weapon_active_1 { texture = gui tc_x = 0 tc_y = 0 tc_width = 1 tc_height = 1 }\n"),
        ],
    );
    let a = tmp("apk-game").join("Game A");
    write(
        &a,
        &[
            ("HUNTDAT/_RES.TXT", A_RES.as_bytes()),
            ("HUNTDAT/raptor_a.car", &model(&["run"])),
            ("HUNTDAT/raptor_snow.car", &model(&["run"])),
            ("HUNTDAT/WEAPONS/bow.car", b"bow"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"a map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"a rsc"),
            ("HUNTDAT/MENU/PICS/DINO1.TGA", b"addon animal"),
            ("HUNTDAT/MENU/PICS/WEAPON1.TGA", b"addon weapon"),
        ],
    );
    let out = tmp("apk-out");
    let o = Options {
        ambients: Ambients::Tied,
        skip: vec![],
        unlisted: Vec::new(),
    };
    let built = build(std::slice::from_ref(&base), &[a], &out, &o).expect("build");
    assert_eq!(built.base_areas, 1);
    let menu = ResTxt::parse(
        &std::fs::read_to_string(out.join("HUNTDAT/_MENU.TXT")).expect("a _MENU.TXT"),
    )
    .expect("parse");
    let m = c2_formats::menu_txt::MenuData::from_res(&menu);
    assert_eq!(m.areas.len(), 2);
    assert_eq!(m.huntables.len(), 2);
    assert_eq!(m.weapons.len(), 2);
    assert!(out.join("HUNTDAT/AREAS/AREA2.MAP").is_file());

    // The exported APK base keeps its UI while all its playable parts go.
    let mut vfs = c2_vfs::Vfs::new();
    vfs.push("combined", Box::new(c2_vfs::DirBackend::new(&out).unwrap()));
    c2_mods::standalone::leave_out::push(
        &mut vfs,
        &c2_mods::standalone::Skip {
            areas: vec![1],
            huntables: vec![1],
            weapons: vec![1],
        },
    )
    .unwrap();
    assert_eq!(vfs.read("HUNTDAT/AREAS/AREA1.MAP").unwrap(), b"a map");
    assert_eq!(
        vfs.read("HUNTDAT/MENU/PICS/DINO1.TGA").unwrap(),
        b"addon animal"
    );
    assert_eq!(
        vfs.read("HUNTDAT/MENU/PICS/WEAPON1.TGA").unwrap(),
        b"addon weapon"
    );
    let mut sprites = std::collections::BTreeMap::new();
    c2_formats::mobile_ui::parse(
        &String::from_utf8_lossy(&vfs.read("HUNTDAT/MOBILE/SPRITES.CFG").unwrap()),
        &mut sprites,
    );
    assert!(!sprites.contains_key("button_dino_active_1"));
    assert!(!sprites.contains_key("button_weapon_active_1"));
    // The provenance stays with the APK terrain, so the reused slot cannot
    // accidentally select its painted artwork for the addon terrain.
    assert_ne!(
        vfs.read("HUNTDAT/MOBILE/MAPS/AREA1.MAP").unwrap(),
        vfs.read("HUNTDAT/AREAS/AREA1.MAP").unwrap()
    );

    // Without areas in its `_RES.TXT` either, it still needs a menu file.
    let bare = tmp("bare-base");
    write(
        &bare,
        &[(
            "HUNTDAT/_RES.TXT",
            A_RES.replace("area = 30\n", "").as_bytes(),
        )],
    );
    let err = build(std::slice::from_ref(&bare), &[], &tmp("bare-out"), &o)
        .err()
        .map(|e| e.to_string());
    assert!(err.unwrap_or_default().contains("_MENU.TXT"));
    for d in [base, out, bare] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// An original-engine game with an AI 6 animal (the original's brachiosaur
/// slot) before its huntables: converted to the base's brachiosaur AI (30),
/// it must not take a menu slot, or every name shifts one slot against its
/// picture and price.
#[test]
fn an_original_games_ai_6_animal_takes_no_menu_slot() {
    let base_res = BASE_RES.replace(
        "{\n name = 'Raptor'\n file = 'velo.car'",
        "{\n name = 'Brachiosaurus'\n file = 'brachio.car'\n ai = 30\n walkAnim = 0\n}\n\
         {\n name = 'Raptor'\n file = 'velo.car'",
    );
    let base = tmp("ai6-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", base_res.as_bytes()),
            ("HUNTDAT/_MENU.TXT", BASE_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&["stand"])),
            ("HUNTDAT/velo.car", &model(&["run", "walk", "die"])),
            ("HUNTDAT/brachio.car", &model(&["walk"])),
            ("HUNTDAT/WEAPONS/pistol.car", b"pistol"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"base rsc"),
        ],
    );
    let g_res = "weapons {\n{\n name = 'Rifle'\n file = 'rifle.car'\n power = 4\n}\n}\n\
characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Sauropod'\n file = 'sauro.car'\n ai = 6\n}\n\
{\n name = 'Small'\n file = 'small.car'\n ai = 15\n}\n\
{\n name = 'Tall'\n file = 'tall.car'\n ai = 15\n}\n}\n\
prices {\n start = 100\n area = 50\n dino = 60\n dino = 65\n weapon = 9\n}\n.\n";
    let g = tmp("ai6-games").join("Game C");
    write(
        &g,
        &[
            ("HUNTDAT/_RES.TXT", g_res.as_bytes()),
            ("HUNTDAT/sauro.car", &model(&["walk"])),
            ("HUNTDAT/small.car", &model(&["run"])),
            ("HUNTDAT/tall.car", &model(&["run"])),
            ("HUNTDAT/WEAPONS/rifle.car", b"rifle"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"c map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"c rsc"),
            ("HUNTDAT/MENU/PICS/DINO1.TGA", b"small pic"),
            ("HUNTDAT/MENU/PICS/DINO2.TGA", b"tall pic"),
        ],
    );
    let out = tmp("ai6-out");
    let o = Options {
        ambients: Ambients::Tied,
        skip: vec![],
        unlisted: Vec::new(),
    };
    build(
        std::slice::from_ref(&base),
        std::slice::from_ref(&g),
        &out,
        &o,
    )
    .expect("build");
    let h = out.join("HUNTDAT");
    let m = c2_formats::menu_txt::MenuData::from_res(
        &ResTxt::parse(&std::fs::read_to_string(h.join("_MENU.TXT")).expect("menu"))
            .expect("parse"),
    );
    let names: Vec<_> = m.huntables.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["Raptor", "Small", "Tall"]);
    let prices: Vec<_> = m.huntables.iter().map(|d| d.price).collect();
    assert_eq!(prices, [20, 60, 65]);
    assert_eq!(
        std::fs::read(h.join("MENU/PICS/DINO2.TGA")).ok(),
        Some(b"small pic".to_vec())
    );
    assert_eq!(
        std::fs::read(h.join("MENU/PICS/DINO3.TGA")).ok(),
        Some(b"tall pic".to_vec())
    );
    // The sauropod still roams, as the base's brachiosaur kind.
    let res =
        ResTxt::parse(&std::fs::read_to_string(h.join("_RES.TXT")).expect("res")).expect("parse");
    let sauro = res
        .section("characters")
        .expect("characters")
        .blocks
        .iter()
        .find(|c| c.get(&["name"]).is_some_and(|n| n.contains("Sauropod")))
        .expect("sauropod kept");
    assert_eq!(sauro.get(&["ai"]), Some("30"));
    for d in [base, g, out] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Leaving out a base area renumbers the maps after it, the standalones'
/// included: a map group naming a `game` must still hold that game's maps.
#[test]
fn a_games_map_group_follows_the_maps_left_out_of_the_base() {
    use c2_formats::dhc::{Dhc, PATH};
    use c2_mods::recipe::{apply_settings, Recipe};

    let base = tmp("group-base");
    let menu = BASE_MENU.replace("area = 10\n", "area = 10\n area = 15\n");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", menu.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&["stand"])),
            ("HUNTDAT/velo.car", &model(&["run", "walk", "die"])),
            ("HUNTDAT/WEAPONS/pistol.car", b"pistol"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map 1"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"base rsc 1"),
            ("HUNTDAT/AREAS/AREA2.MAP", b"base map 2"),
            ("HUNTDAT/AREAS/AREA2.RSC", b"base rsc 2"),
        ],
    );
    let games = tmp("group-games");
    let a = games.join("Game A");
    write(
        &a,
        &[
            ("HUNTDAT/_RES.TXT", A_RES.as_bytes()),
            ("HUNTDAT/raptor_a.car", &model(&["run"])),
            ("HUNTDAT/raptor_snow.car", &model(&["run"])),
            ("HUNTDAT/WEAPONS/bow.car", b"bow"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"a map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"a rsc"),
        ],
    );
    let b = games.join("Game B");
    write(
        &b,
        &[
            ("HUNTDAT/_RES.TXT", B_RES.as_bytes()),
            ("HUNTDAT/utah.car", &model(&["Ut_run", "Ut_wlk", "Ut_die"])),
            (
                "HUNTDAT/big.car",
                &model(&["Bg_walk", "Bg_run", "Bg_idle1", "Bg_die", "Bg_slp"]),
            ),
            ("HUNTDAT/WEAPONS/rifle.car", b"rifle"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"b map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"b rsc"),
        ],
    );
    let recipe = Recipe::parse(
        "[recipe]\nid = 'worlds'\n[recipe.skip]\nareas = [1]\n\
         [settings.dhc]\nenabled = true\n\
         [[settings.dhc.map_groups]]\nname = 'A'\ngame = 'a'\n\
         [[settings.dhc.map_groups]]\nname = 'B'\ngame = 'b'\n\
         [[settings.dhc.map_groups]]\nname = 'Base'\ngame = 'base'\n",
    )
    .expect("recipe");
    let out = tmp("group-out");
    let o = Options {
        ambients: Ambients::Tied,
        skip: vec![],
        unlisted: Vec::new(),
    };
    let built = build(std::slice::from_ref(&base), &[a, b], &out, &o).expect("build");
    let residents = built.residents(&["a".into(), "b".into()]);
    let mut pack = add_ons(&out, &[], &built, &o).expect("add-ons");
    apply_settings(&mut pack, &recipe, &residents).expect("settings");

    let dhc = Dhc::parse(&pack.vfs.read(PATH).expect("_DHC.TXT"));
    let held: Vec<(&str, Vec<Vec<u8>>)> = dhc
        .groups
        .iter()
        .map(|g| {
            let maps = g.maps.iter().map(|m| {
                let path = format!("HUNTDAT/AREAS/{m}.MAP");
                pack.vfs.read(&path).expect("the group's map")
            });
            (g.name.as_str(), maps.collect())
        })
        .collect();
    assert_eq!(
        held,
        [
            ("A", vec![b"a map".to_vec()]),
            ("B", vec![b"b map".to_vec()]),
            ("Base", vec![b"base map 2".to_vec()]),
        ]
    );
    // Every held map is one the menu lists.
    let listed: Vec<String> = c2_mods::balance::area_maps(&pack.vfs)
        .expect("areas")
        .into_iter()
        .map(|(_, stem)| stem)
        .collect();
    assert_eq!(listed, ["area1", "area2", "area3"]);
    for m in dhc.groups.iter().flat_map(|g| &g.maps) {
        assert!(listed.contains(m), "{m} has no menu entry");
    }
    for d in [base, games, out] {
        let _ = std::fs::remove_dir_all(d);
    }
}
