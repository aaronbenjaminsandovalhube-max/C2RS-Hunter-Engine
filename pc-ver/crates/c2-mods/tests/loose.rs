//! Loose add-ons (a model, a pasted `_RES.TXT` entry, menu files, a hunter
//! model) over a synthetic install.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::car::{self, Animation, Car};
use c2_formats::model::{Mesh, Vertex};
use c2_mods::{build, build_with, load_mod, vanilla, BuildOptions};

const RES: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n}\ncharacters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n{\n name = 'Parasaurolophus'\n ai = 10\n}\n{\n name = 'Spinosaurus'\n file = 'spino.car'\n ai = 16\n}\n}\n.\n";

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
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../(testing)")
        .join(format!("c2-mods-loose-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// A one-vertex model with one animation per tag.
fn model(tags: &[i16]) -> Vec<u8> {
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
        animations: tags
            .iter()
            .map(|&t| Animation {
                name_raw: [0; 32],
                kps: 2,
                frames: 1,
                data: vec![t; 3],
            })
            .collect(),
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

/// The Giganotosaurus add-on's way: its `_RES` text has a Hunter entry
/// naming its own hunter model. That model is merged into the game's, not
/// copied, so the entry must keep the game's model (or the hunter's body is
/// not drawn when it dies).
#[test]
fn an_add_on_hunter_entry_keeps_the_merged_model() {
    let base = tmp("keep-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", RES.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
        ],
    );
    let a = tmp("keep-a");
    write(
        &a,
        &[
            ("gigano.car", b"giga"),
            ("HUNTER1_gigano_MEE.CAR", &model(&[0, 1, 7])),
            (
                "RES_ ENTRY.txt",
                b"{\n name = 'Giganotosaurus'\n file = 'gigano.car'\n ai = 12\n killtype{\n  hunterAnim = 2\n }\n}\n\n{\n name    = 'Hunter'\n file    = 'hunter1_gigano_mee.car'\n ai = 0\n clone = 0\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let ma = load_mod(&v, &a).expect("a");
    let pack = build(&bases, vec![ma]).expect("build");
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
        &pack.vfs.read("HUNTDAT/_RES.TXT").expect("res"),
    ))
    .expect("parse");
    let hunter = &res.section("characters").expect("characters").blocks[0];
    let file = hunter.get(&["file"]).map(str::to_string);
    let merged = car::parse(&pack.vfs.read("HUNTDAT/hunter.car").expect("hunter")).expect("car");
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&a);
    assert_eq!(file.as_deref(), Some("'hunter.car'"));
    assert_eq!(merged.animations.len(), 3);
}

#[test]
fn incompatible_addon_hunter_is_kept_for_its_killer() {
    let base = tmp("own-base");
    let addon = tmp("own-addon");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", RES.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
        ],
    );
    let mut body = car::parse(&model(&[0, 1, 7])).expect("model");
    body.mesh.vertices.push(body.mesh.vertices[0]);
    for a in &mut body.animations {
        a.data.extend_from_within(..);
    }
    write(&addon, &[("beast.car", &model(&[0])), ("HUNTER1.CAR", &car::write(&body)), ("RES_ENTRY.txt", b"{\n name = 'Beast'\n file = 'beast.car'\n ai = 18\n killtype {\n hunterAnim = 2\n eatAnim = 0\n }\n}\n")]);
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("base");
    let m = load_mod(&v, &addon).expect("addon");
    let pack = build(&bases, vec![m]).expect("pack");
    let data = pack.vfs.read("HUNTDAT/_RES.TXT").expect("res");
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(&data)).expect("parse");
    let chars = &res.section("characters").expect("characters").blocks;
    let beast = chars
        .iter()
        .find(|b| b.get(&["name"]) == Some("'Beast'"))
        .expect("beast");
    let file = beast.get(&["hunterFile"]).expect("own body");
    assert!(chars
        .iter()
        .any(|b| b.get(&["file"]) == Some(file) && b.get(&["ai"]) == Some("0")));
    let bytes = pack
        .vfs
        .read(&format!("HUNTDAT/{}", file.trim_matches('\'')))
        .expect("body");
    assert_eq!(car::parse(&bytes).expect("car").mesh.vertices.len(), 2);
    assert_eq!(
        beast
            .subs
            .iter()
            .find(|s| s.name == "killtype")
            .expect("kill")
            .block
            .get(&["hunterAnim"]),
        Some("2")
    );
    std::fs::remove_dir_all(base).expect("cleanup");
    std::fs::remove_dir_all(addon).expect("cleanup");
}

/// ARK Yutyrannus ships `MENU.txt` (its `_MENU.TXT` lines) beside its
/// `_RES.TXT` entry; Tany ships Carnivores Cordelia's whole `_RES.TXT`,
/// its animals' models not with it.
#[test]
fn the_res_entry_is_taken_and_animals_without_models_left_out() {
    let base = tmp("menu-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", RES.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
        ],
    );
    let a = tmp("menu-a");
    write(
        &a,
        &[
            ("YUTY.car", b"yuty"),
            ("MENU.txt", b"{\n name = 'Yutyrannus'\n ai = 18\n smell = 0.85\n}\n"),
            (
                "RES CARNIVORES.txt",
                b"{\n name = 'Yutyrannus'\n file = 'yuty.car'\n ai = 18\n health = 20\n}\n\n{\n name = 'Endoceras (F)'\n file = '3D/AREA1/1F.car'\n ai = 19\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let ma = load_mod(&v, &a).expect("a");
    let notes = ma.notes.clone();
    let pack = build(&bases, vec![ma]).expect("build");
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
        &pack.vfs.read("HUNTDAT/_RES.TXT").expect("res"),
    ))
    .expect("parse");
    let chars = &res.section("characters").expect("characters").blocks;
    let yuty = chars
        .iter()
        .find(|b| b.get(&["name"]) == Some("'Yutyrannus'"))
        .map(|b| {
            (
                b.get(&["file"]).map(str::to_string),
                b.get(&["health"]).map(str::to_string),
            )
        });
    let endo = chars
        .iter()
        .any(|b| b.get(&["name"]) == Some("'Endoceras (F)'"));
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&a);
    assert_eq!(yuty, Some((Some("'yuty.car'".into()), Some("20".into()))));
    assert!(!endo);
    assert!(
        notes.iter().any(|n| n.contains("'endoceras (f)' left out")),
        "{notes:?}"
    );
}

#[test]
fn loose_add_ons_are_placed_merged_and_their_hunters_combined() {
    let base = tmp("base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", RES.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
            ("HUNTDAT/MENU/PICS/DINO7.TGA", b"spino pic"),
            ("HUNTDAT/SOUNDFX/CALLS/CALL7_A.WAV", b"spino call"),
        ],
    );
    // Takes over the Spinosaurus slot: menu art, a call, an entry in the
    // readme, and a hunter with one new death animation.
    let a = tmp("a");
    write(
        &a,
        &[
            ("Raptor X/rx.car", b"rx"),
            ("Raptor X/DINO7.TGA", b"rx pic"),
            ("Raptor X/CALL7_A.wav", b"rx call"),
            ("Raptor X/hunter_rx.car", &model(&[0, 1, 7])),
            ("Raptor X/promo.png", b"png"),
            (
                "Raptor X/README.txt",
                b"Replace the Spinosaurus entry with:\r\n\r\n{\r\n name = 'Raptor X'\r\n file = 'rx.car'\r\n ai = 16\r\n killtype{\r\n  hunterAnim = 2\r\n }\r\n}\r\n",
            ),
        ],
    );
    // A new animal for the maps, with its own new death animation.
    let b = tmp("b");
    write(
        &b,
        &[
            ("big.car", b"big"),
            ("hunter_big.car", &model(&[0, 1, 9])),
            (
                "Big _RES.txt",
                b"{\n name = 'Big'\n file = 'big.car'\n ai = 12\n killtype{\n  hunterAnim = 2\n }\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let ma = load_mod(&v, &a).expect("a");
    let mb = load_mod(&v, &b).expect("b");
    assert!(ma.files.iter().any(|f| f == "HUNTDAT/MENU/PICS/DINO7.TGA"));
    assert!(ma
        .files
        .iter()
        .any(|f| f == "HUNTDAT/SOUNDFX/CALLS/CALL7_A.WAV"));
    assert!(ma.files.iter().any(|f| f == "HUNTDAT/rx.car"));
    assert!(!ma
        .files
        .iter()
        .any(|f| f.contains("hunter") || f.contains("png")));
    let pack = build(&bases, vec![ma, mb]).expect("build");

    assert_eq!(
        pack.vfs.read("HUNTDAT/MENU/PICS/DINO7.TGA").expect("pic"),
        b"rx pic"
    );
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
        &pack.vfs.read("HUNTDAT/_RES.TXT").expect("res"),
    ))
    .expect("parse");
    let chars = &res.section("characters").expect("characters").blocks;
    let names: Vec<_> = chars.iter().filter_map(|b| b.get(&["name"])).collect();
    assert_eq!(
        names,
        ["'Hunter'", "'Parasaurolophus'", "'Raptor X'", "'Big'"]
    );
    let hunter_anim = |i: usize| {
        chars[i].subs[0]
            .block
            .get(&["hunterAnim"])
            .map(str::to_owned)
    };
    // Raptor X's animation 2 stays 2; Big's moves to 3, after it.
    assert_eq!(hunter_anim(2).as_deref(), Some("2"));
    assert_eq!(hunter_anim(3).as_deref(), Some("3"));
    let hunter = car::parse(&pack.vfs.read("HUNTDAT/hunter.car").expect("hunter")).expect("car");
    let tags: Vec<i16> = hunter.animations.iter().map(|a| a.data[0]).collect();
    assert_eq!(tags, [0, 1, 7, 9]);
    let report = pack.report();
    assert!(
        report.contains("takes over characters slot 2 ('spinosaurus')"),
        "{report}"
    );
    assert!(report.contains("merged into"), "{report}");
}

/// A Modder's Edition-style base: entries with spawn tables, and the menu's
/// own `_MENU.TXT`.
const MEE_RES: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n}\ncharacters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n{\n name = 'Spinosaurus'\n file = 'spino.car'\n ai = 16\n runspd = 1.6\n wlkspd = 0.7\n killdist = 300\n runAnim = 0\n walkAnim = 1\n deathtype {\n  dieAnim = 6\n }\n overwrite char0 {\n  spawninfo{\n   spawngroup = 2\n  }\n }\n spawninfo{\n  spawngroup = 1\n }\n}\n}\n.\n";
const MEE_MENU: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n}\ncharacters {\n{\n name = 'Spinosaurus'\n ai = 16\n}\n}\nprices {\n start = 100\n dino = 250\n weapon = 20\n}\n.\n";

/// Two add-ons of the same animal, then another, and one not huntable: the
/// merge keeps one entry for the first two, so they share its slot and the
/// next animal's picture is its own (big packs showed the next one's).
#[test]
fn the_same_animal_twice_takes_one_slot() {
    let base = tmp("twice-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", MEE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", MEE_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
            ("HUNTDAT/MENU/PICS/DINO1.TGA", b"spino pic"),
        ],
    );
    // Entries (name, ai) with the add-on's slot 1 picture: an add-on can
    // bring a huntable and an ambient (the Dromeosaurus and Oviraptor one).
    let add = |dir: &str, entries: &[(&str, i32)], pic: &[u8]| {
        let d = tmp(&format!("twice-{dir}"));
        let entry: String = entries
            .iter()
            .map(|(name, ai)| format!("{{\n name = '{name}'\n file = 'x.car'\n ai = {ai}\n}}\n\n"))
            .collect();
        write(
            &d,
            &[
                ("x.car", b"x"),
                ("DINO1.TGA", pic),
                ("README.txt", entry.as_bytes()),
            ],
        );
        d
    };
    let dirs = [
        add("one", &[("Carcharodontosaurus", 16)], b"carcha one"),
        add("two", &[("Carcharodontosaurus", 16)], b"carcha two!"),
        add(
            "three",
            &[("Ovi", 2), ("Diabloceratops", 16)],
            b"diablo pic",
        ),
    ];
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let mods = dirs.iter().map(|d| load_mod(&v, d).expect("mod")).collect();
    let pack = build(&bases, mods).expect("build");
    let read = |p: &str| pack.vfs.read(p).ok();
    let menu = c2_formats::menu_txt::MenuData::from_res(
        &c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
            &read("HUNTDAT/_MENU.TXT").expect("menu"),
        ))
        .expect("parse"),
    );
    let names: Vec<_> = menu.huntables.iter().map(|d| d.name.clone()).collect();
    let pics = (
        read("HUNTDAT/MENU/PICS/DINO1.TGA"),
        read("HUNTDAT/MENU/PICS/DINO2.TGA"),
        read("HUNTDAT/MENU/PICS/DINO3.TGA"),
        read("HUNTDAT/MENU/PICS/DINO4.TGA"),
    );
    let _ = std::fs::remove_dir_all(&base);
    for d in &dirs {
        let _ = std::fs::remove_dir_all(d);
    }
    assert_eq!(
        names,
        ["Spinosaurus", "Carcharodontosaurus", "Diabloceratops"]
    );
    assert_eq!(pics.0.as_deref(), Some(&b"spino pic"[..]));
    assert_eq!(pics.1.as_deref(), Some(&b"carcha two!"[..]));
    assert_eq!(pics.2.as_deref(), Some(&b"diablo pic"[..]));
    assert_eq!(pics.3, None);
}

#[test]
fn on_a_modders_edition_base_slot_add_ons_get_their_own_slot() {
    let base = tmp("mee-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", MEE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", MEE_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
            ("HUNTDAT/MENU/PICS/DINO1.TGA", b"spino pic"),
            ("HUNTDAT/MENU/PICS/WEAPON1.TGA", b"pistol pic"),
            ("HUNTDAT/SOUNDFX/CALLS/CALL1_A.WAV", b"spino call"),
            ("HUNTDAT/WEAPONS/BULLET1.TGA", b"pistol bullet"),
        ],
    );
    // Made for the Spinosaurus slot, as an original-game entry (no spawn
    // tables), plus a weapon made for the pistol slot.
    let a = tmp("mee-a");
    write(
        &a,
        &[
            ("rx.car", b"rx"),
            ("DINO1.TGA", b"rx pic"),
            ("CALL1_A.wav", b"rx call"),
            (
                "README.txt",
                b"{\n name = 'Raptor X'\n file = 'rx.car'\n ai = 16\n runspeed = 2.0\n}\n",
            ),
            (
                "gun/_RES.TXT",
                b"{\n name = 'Gun'\n pic = 'bullet1.tga'\n power = 2\n}\n",
            ),
            ("gun/MENU/PICS/WEAPON1.TGA", b"gun pic"),
            ("gun/WEAPONS/BULLET1.TGA", b"gun bullet"),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let pack = build(&bases, vec![load_mod(&v, &a).expect("a")]).expect("build");
    let read = |p: &str| pack.vfs.read(p).expect(p);
    // The originals stay; the add-on's files moved to the new slots.
    assert_eq!(read("HUNTDAT/MENU/PICS/DINO1.TGA"), b"spino pic");
    assert_eq!(read("HUNTDAT/MENU/PICS/DINO2.TGA"), b"rx pic");
    assert_eq!(read("HUNTDAT/SOUNDFX/CALLS/CALL2_A.wav"), b"rx call");
    assert_eq!(read("HUNTDAT/MENU/PICS/WEAPON2.TGA"), b"gun pic");
    assert_eq!(read("HUNTDAT/WEAPONS/BULLET2.TGA"), b"gun bullet");
    assert_eq!(read("HUNTDAT/WEAPONS/BULLET1.TGA"), b"pistol bullet");
    let parse = |p: &str| {
        c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(&read(p))).expect("parse")
    };
    let menu = c2_formats::menu_txt::MenuData::from_res(&parse("HUNTDAT/_MENU.TXT"));
    let dinos: Vec<_> = menu
        .huntables
        .iter()
        .map(|d| (d.name.as_str(), d.price))
        .collect();
    assert_eq!(dinos, [("Spinosaurus", 250), ("Raptor X", 250)]);
    let guns: Vec<_> = menu
        .weapons
        .iter()
        .map(|w| (w.name.as_str(), w.price))
        .collect();
    assert_eq!(guns, [("Pistol", 20), ("Gun", 20)]);
    let res = parse("HUNTDAT/_RES.TXT");
    let rx = &res.section("characters").expect("characters").blocks[2];
    // The Spinosaurus slot's spawn tables, its slot condition moved along.
    let subs: Vec<_> = rx.subs.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(subs, ["deathtype", "overwrite char1", "spawninfo"]);
    // And its animation keys: an entry for the original game has none.
    assert_eq!(rx.get(&["runAnim"]), Some("0"));
    assert_eq!(rx.get(&["walkAnim"]), Some("1"));
    // Another engine's speed dropped; the slot's gait borrowed.
    assert_eq!(rx.get(&["runspeed"]), None);
    assert_eq!(rx.get(&["runspd"]), Some("1.6"));
    assert_eq!(rx.get(&["wlkspd"]), Some("0.7"));
    assert_eq!(rx.get(&["killdist"]), Some("300"));
    let gun = &res.section("weapons").expect("weapons").blocks[1];
    assert_eq!(gun.get(&["pic"]), Some("'bullet2.tga'"));
}

/// A recipe pins a loose add-on's files (from its folder) and rebuilds it
/// from those only: a different download folder with extra files gives the
/// same game.
#[test]
fn recipes_pin_loose_add_ons() {
    use c2_mods::recipe::{locate, new_recipe, prepare, Recipe};
    let base = tmp("rbase");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", RES.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
        ],
    );
    let entry: &[u8] =
        b"{\n name = 'Big'\n file = 'big.car'\n ai = 12\n killtype{\n  hunterAnim = 2\n }\n}\n";
    let authoring = tmp("rauthor");
    write(
        &authoring,
        &[
            ("Big Dino/big.car", b"big"),
            ("Big Dino/hunter_big.car", &model(&[0, 1, 9])),
            ("Big Dino/Big _RES.txt", entry),
            ("Big Dino/credits.txt", b"thanks to everyone"),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let m = load_mod(&v, &authoring.join("Big Dino")).expect("mod");
    let r = new_recipe("big", "Big", "", &[m]).expect("recipe");
    let rm = &r.mods[0];
    assert!(rm.loose);
    let pinned: Vec<&str> = rm.files.keys().map(String::as_str).collect();
    // The readme without an entry isn't pinned.
    assert_eq!(pinned, ["Big _RES.txt", "big.car", "hunter_big.car"]);
    let r = Recipe::parse(&r.to_toml()).expect("round trip");
    assert!(r.mods[0].loose);

    // Someone else's copy: another folder name, plus a stray entry file the
    // recipe doesn't list (it must not add an animal).
    let downloads = tmp("rdown");
    write(
        &downloads,
        &[
            ("bigdino_v1/big.car", b"big"),
            ("bigdino_v1/hunter_big.car", &model(&[0, 1, 9])),
            ("bigdino_v1/Big _RES.txt", entry),
            (
                "bigdino_v1/extra.txt",
                b"{\n name = 'Stray'\n file = 'big.car'\n ai = 12\n}\n",
            ),
        ],
    );
    let rpath = downloads.join("big.toml");
    let found = locate(&r, std::slice::from_ref(&downloads));
    assert!(found[0].complete(), "{found:?}");
    let (sources, opts) = prepare(&rpath, &r, &found, &v).expect("prepare");
    assert_eq!(sources[0].manifest.info.id, "big-dino");
    let pack = c2_mods::build_with(&bases, sources, &opts).expect("build");
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
        &pack.vfs.read("HUNTDAT/_RES.TXT").expect("res"),
    ))
    .expect("parse");
    let names: Vec<_> = res
        .section("characters")
        .expect("characters")
        .blocks
        .iter()
        .filter_map(|b| b.get(&["name"]))
        .collect();
    assert_eq!(
        names,
        ["'Hunter'", "'Parasaurolophus'", "'Spinosaurus'", "'Big'"]
    );
    let hunter = car::parse(&pack.vfs.read("HUNTDAT/hunter.car").expect("hunter")).expect("car");
    assert_eq!(hunter.animations.len(), 3, "the add-on's hunter is merged");

    // A changed model is caught.
    write(&downloads, &[("bigdino_v1/big.car", b"big v2")]);
    let found = locate(&r, std::slice::from_ref(&downloads));
    assert_eq!(found[0].mismatched.len(), 1);
    assert!(prepare(&rpath, &r, &found, &v).is_err());
    for d in [base, authoring, downloads] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn implicit_menu_stays_aligned_when_a_roamer_precedes_a_slotted_add_on() {
    let base = tmp("implicit-base");
    let roamer = tmp("implicit-roamer");
    let slotted = tmp("implicit-slotted");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", MEE_RES.as_bytes()),
            ("HUNTDAT/MENU/PICS/DINO1.TGA", b"spino"),
        ],
    );
    // Its source game's call 0 belongs to Spinosaurus here. Without menu
    // files, this animal must remain a separately picked roamer.
    write(&roamer, &[("roamer.car", b"roamer"), ("entry.txt", b"{\n name = 'Suchomimus'\n file = 'roamer.car'\n ai = 13\n callNo = 0\n runAnim = 0\n}\n")]);
    write(
        &slotted,
        &[
            ("diablo.car", b"diablo"),
            ("DINO1.TGA", b"diablo picture"),
            (
                "entry.txt",
                b"{\n name = 'Diabloceratops'\n file = 'diablo.car'\n pic = 'DINO1.TGA'\n ai = 18\n runAnim = 0\n overwrite char0 {\n callNo = 0\n }\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("base");
    let mods = [&roamer, &slotted]
        .into_iter()
        .map(|d| load_mod(&v, d).expect("mod"))
        .collect();
    let pack = build(&bases, mods).expect("pack");
    let parse = |p: &str| {
        c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
            &pack.vfs.read(p).expect("file"),
        ))
        .expect("parse")
    };
    let menu = c2_formats::menu_txt::MenuData::from_res(&parse("HUNTDAT/_MENU.TXT"));
    assert_eq!(
        menu.huntables
            .iter()
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>(),
        ["Spinosaurus", "Diabloceratops"]
    );
    assert_eq!(
        pack.vfs.read("HUNTDAT/MENU/PICS/DINO2.TGA").expect("pic"),
        b"diablo picture"
    );
    assert_eq!(menu.huntables[1].pic.as_deref(), Some("DINO2.TGA"));
    let res = parse("HUNTDAT/_RES.TXT");
    let chars = &res.section("characters").expect("chars").blocks;
    let find = |name: &str| {
        chars
            .iter()
            .find(|b| b.get(&["name"]) == Some(name))
            .expect("character")
    };
    let such = find("'Suchomimus'");
    assert_eq!(c2_formats::mee::menu_slot(Some(such), such), None);
    let diablo = find("'Diabloceratops'");
    assert_eq!(c2_formats::mee::menu_slot(Some(diablo), diablo), Some(1));
    for d in [base, roamer, slotted] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn mobile_style_add_on_beside_original_data_preserves_the_base_menu_and_ai() {
    let base = tmp("mixed-base");
    let addon = tmp("mixed-addon");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", RES.as_bytes()),
            ("HUNTDAT/MENU/PICS/DINO1.TGA", b"para"),
        ],
    );
    write(&addon, &[("mobile.car", b"mobile"), ("DINO1.TGA", b"mobile picture"), ("entry.txt", b"{\n name = 'Mobile animal'\n file = 'mobile.car'\n ai = 10\n runAnim = 0\n walkAnim = 1\n}\n")]);
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("base");
    let pack = build(&bases, vec![load_mod(&v, &addon).expect("mod")]).expect("pack");
    let parse = |p: &str| {
        c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
            &pack.vfs.read(p).expect("file"),
        ))
        .expect("parse")
    };
    let menu = c2_formats::menu_txt::MenuData::from_res(&parse("HUNTDAT/_MENU.TXT"));
    assert_eq!(
        menu.huntables
            .iter()
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>(),
        ["Parasaurolophus", "Spinosaurus", "Mobile animal"]
    );
    let res = parse("HUNTDAT/_RES.TXT");
    let para = &res.section("characters").expect("chars").blocks[1];
    assert_eq!(para.get(&["nativeAI"]), Some("TRUE"));
    assert_eq!(para.get(&["menuSlot"]), Some("0"));
    assert!(res.section("spawntable").is_some());
    assert_eq!(
        pack.vfs.read("HUNTDAT/MENU/PICS/DINO3.TGA").expect("pic"),
        b"mobile picture"
    );
    for d in [base, addon] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// An APK base's extra animal (AI 21 running as a kind of the PC's) lost its
/// gait once a dialect add-on joined it: the dialect's AI 21 has no animation
/// keys or speeds there (the nightmare-run copy's Oviraptor stood still).
#[test]
fn an_apk_base_animal_past_the_pc_ais_keeps_its_original_engine_ai_beside_a_dialect_add_on() {
    let base = tmp("apk-extra-base");
    let addon = tmp("apk-extra-addon");
    let res = RES.replace(
        "{\n name = 'Spinosaurus'",
        "{\n name = 'Oviraptor'\n file = 'ovi.car'\n ai = 21\n runsAs = 10\n}\n{\n name = 'Spinosaurus'\n runAnim = 0",
    );
    write(&base, &[("HUNTDAT/_RES.TXT", res.as_bytes())]);
    write(&addon, &[("mobile.car", b"mobile"), ("entry.txt", b"{\n name = 'Mobile animal'\n file = 'mobile.car'\n ai = 10\n runAnim = 0\n walkAnim = 1\n}\n")]);
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("base");
    let pack = build(&bases, vec![load_mod(&v, &addon).expect("mod")]).expect("pack");
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
        &pack.vfs.read("HUNTDAT/_RES.TXT").expect("file"),
    ))
    .expect("parse");
    let ovi = (res.section("characters").expect("chars").blocks.iter())
        .find(|b| b.get(&["name"]) == Some("'Oviraptor'"))
        .expect("character");
    assert_eq!(ovi.get(&["nativeAI"]), Some("TRUE"));
    for d in [base, addon] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn an_import_without_a_picture_keeps_its_menu_entry_and_own_calls() {
    let base = tmp("calls-base");
    let addon = tmp("calls-addon");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", MEE_RES.as_bytes()),
            ("HUNTDAT/SOUNDFX/CALLS/CALL1_A.WAV", b"base call"),
        ],
    );
    write(
        &addon,
        &[
            ("dilo.car", b"dilo"),
            ("CALL1_A.WAV", b"dilo call"),
            (
                "entry.txt",
                b"{\n name = 'Dilophosaurus'\n file = 'dilo.car'\n ai = 13\n runAnim = 0\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("base");
    let pack = build(&bases, vec![load_mod(&v, &addon).expect("mod")]).expect("pack");
    let data = pack.vfs.read("HUNTDAT/_MENU.TXT").expect("menu");
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(&data)).expect("parse");
    let menu = c2_formats::menu_txt::MenuData::from_res(&res);
    assert_eq!(menu.huntables[1].name, "Dilophosaurus");
    assert_eq!(
        pack.vfs
            .read("HUNTDAT/SOUNDFX/CALLS/CALL1_A.WAV")
            .expect("base call"),
        b"base call"
    );
    assert_eq!(
        pack.vfs
            .read("HUNTDAT/SOUNDFX/CALLS/CALL2_A.WAV")
            .expect("new call"),
        b"dilo call"
    );
    for d in [base, addon] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn zero_numbered_art_and_calls_do_not_create_slot_zero() {
    let base = tmp("zero-base");
    let addon = tmp("zero-addon");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", MEE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", MEE_MENU.as_bytes()),
        ],
    );
    write(
        &addon,
        &[
            ("rx.car", b"rx"),
            ("DINO0.TGA", b"picture"),
            ("CALL0_A.wav", b"call"),
            ("WEAPON0.TGA", b"weapon picture"),
            (
                "README.txt",
                b"{\n name = 'Raptor X'\n file = 'rx.car'\n ai = 16\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let loose = c2_mods::loose::read(&addon, &v).expect("loose addon");
    assert!(loose.slots.iter().all(|s| s.from > 0));
    assert_eq!(
        loose
            .notes
            .iter()
            .filter(|n| n.contains("numbered from 0"))
            .count(),
        3
    );
    assert!(loose
        .files
        .iter()
        .any(|(name, _)| name.ends_with("DINO0.TGA")));
    let pack = build(&bases, vec![load_mod(&v, &addon).expect("mod")]).expect("build");
    assert_eq!(
        pack.vfs
            .read("HUNTDAT/MENU/PICS/DINO0.TGA")
            .expect("retained art"),
        b"picture"
    );
    for dir in [base, addon] {
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}

/// A dialect base: a spawn table makes it one.
const DIALECT_RES: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n}\ncharacters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n{\n name = 'Parasaurolophus'\n ai = 10\n runAnim = 1\n spawninfo {\n  spawngroup = 0\n  spawnratio = 1\n }\n}\n}\nspawntable {\n spawngroup {\n  spawnmax = 4\n  spawnmin = 0\n  spawnrate = 1\n }\n}\n.\n";

fn characters(pack: &c2_mods::Pack) -> Vec<c2_formats::res_txt::Block> {
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
        &pack.vfs.read("HUNTDAT/_RES.TXT").expect("res"),
    ))
    .expect("parse");
    res.section("characters")
        .expect("characters")
        .blocks
        .clone()
}

/// The sea add-ons' way: models under `HUNTDAT`, the entry to paste only in
/// a readme beside it. Read as a folder mod, the entry was dropped and the
/// animal never spawned.
#[test]
fn an_entry_in_a_readme_beside_huntdat_is_added() {
    let base = tmp("readme-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", DIALECT_RES.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
        ],
    );
    let a = tmp("readme-a");
    write(
        &a,
        &[
            ("HUNTDAT/SEAFISH.car", &model(&[0, 1])),
            (
                "README.txt",
                b"Paste before the end of characters:\n\n{\n name = 'Sea fish'\n file = 'seafish.car'\n ai = 33\n spawngroup{\n  spawnmax = 8\n  spawnmin = 0\n  spawnrate = 0.6\n }\n maxdepth = 10000\n mindepth = 800\n walkAnim = 0\n runAnim = 1\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let m = load_mod(&v, &a).expect("add-on");
    let pack = build(&bases, vec![m]).expect("build");
    let chars = characters(&pack);
    let model_in = pack.vfs.resolve("huntdat/seafish.car").is_some();
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&a);
    let fish = chars
        .iter()
        .find(|b| b.get(&["name"]) == Some("'Sea fish'"))
        .expect("the readme's entry");
    assert_eq!(fish.get(&["ai"]), Some("33"));
    assert!(fish.subs_named("spawngroup").next().is_some());
    assert!(model_in);
}

/// An entry written for an older Modder's Edition (`clone = -4`, a spawn
/// group of its own as `spawninfo`): added with today's keys, so it spawns.
#[test]
fn an_older_modders_edition_entry_is_added_in_todays_keys() {
    let base = tmp("legacy-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", DIALECT_RES.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
        ],
    );
    let a = tmp("legacy-a");
    write(
        &a,
        &[
            ("lio.car", &model(&[0, 1, 2])),
            (
                "res.txt",
                b"Put this under the mapambients section:\n\n{\n name = 'Lio'\n file = 'lio.car'\n clone  = -4\n maxdepth = 10000\n mindepth = 800\n walkAnim = 0\n runAnim = 1\n idleAnim = 2\n overwrite area1 {\n  spawninfo {\n  spawnrate = 0.5\n  spawnmax  = 3\n  spawnmin  = 2\n }\n}\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let m = load_mod(&v, &a).expect("add-on");
    let pack = build(&bases, vec![m]).expect("build");
    let chars = characters(&pack);
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&a);
    let lio = chars
        .iter()
        .find(|b| b.get(&["name"]) == Some("'Lio'"))
        .expect("its entry");
    assert_eq!(lio.get(&["ai"]), Some("33"));
    assert!(lio.get(&["clone"]).is_none());
    assert_eq!(lio.get(&["fishIdleAnim"]), Some("2"));
    let area = lio.subs_named("overwrite area1").next().expect("its area");
    let group = area.subs_named("spawngroup").next().expect("a spawn group");
    assert_eq!(group.get(&["spawnmax"]), Some("3"));
}

/// A combined game's characters as the combine writes them (models under
/// `MODS/<slug>/`): game `a`'s roaming Carnotaurus (no `callNo`) and game
/// `b`'s Carnotaurus on its menu slot 1.
const COMBINED_RES: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n}\ncharacters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Spinosaurus'\n file = 'MODS/b/spino.car'\n ai = 16\n callNo = 0\n runAnim = 0\n walkAnim = 1\n spawninfo{\n  spawngroup = 1\n }\n}\n\
{\n name = 'Carnotaurus'\n file = 'MODS/a/MAPEXC/carnotaurus.car'\n ai = 25\n runAnim = 0\n walkAnim = 1\n overwrite area9 {\n  spawninfo{\n   spawngroup = 1\n  }\n }\n}\n\
{\n name = 'Carnotaurus (b)'\n file = 'MODS/b/carno.car'\n ai = 25\n callNo = 1\n runAnim = 0\n walkAnim = 1\n spawninfo{\n  spawngroup = 1\n }\n}\n}\n.\n";
const COMBINED_MENU: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n}\ncharacters {\n{\n name = 'Spinosaurus'\n ai = 16\n}\n{\n name = 'Carnotaurus'\n ai = 25\n}\n}\nprices {\n start = 100\n dino = 250\n weapon = 20\n}\n.\n";

/// The mixed recipe's slot-26 case (docs/SPECIES-VARIANTS.md §8.11): with
/// an add-on merged over a combined game, a combined game's roamer is never
/// given another game's same-name menu slot; a character whose own
/// `callNo` already names that slot keeps it written.
#[test]
fn an_add_on_never_gives_a_combined_roamer_another_games_menu_slot() {
    let base = tmp("combined-roamer");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", COMBINED_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", COMBINED_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model(&[0, 1])),
            ("HUNTDAT/MODS/a/MAPEXC/carnotaurus.car", &model(&[0, 1])),
            ("HUNTDAT/MODS/b/carno.car", &model(&[0, 1])),
            ("HUNTDAT/MODS/b/spino.car", &model(&[0, 1])),
        ],
    );
    let a = tmp("combined-roamer-addon");
    write(
        &a,
        &[
            ("rx.car", &model(&[0, 1])),
            (
                "README.txt",
                b"{\n name = 'Raptor X'\n file = 'rx.car'\n ai = 16\n runspeed = 2.0\n}\n",
            ),
        ],
    );
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    // As the combine merges add-ons (`add_on_sources`): with its record of
    // the base's weapons, without which a combined game takes none (C6-F5).
    let record = BuildOptions {
        base_weapons: Some(1),
        ..Default::default()
    };
    let sources = vec![load_mod(&v, &a).expect("add-on")];
    let pack = build_with(&bases, sources, &record).expect("build");
    let chars = characters(&pack);
    let slot = |name: &str| {
        let b = chars
            .iter()
            .find(|b| b.get(&["name"]) == Some(&format!("'{name}'")[..]))
            .unwrap_or_else(|| panic!("no {name}"));
        b.get(&["menuSlot"]).map(str::to_string)
    };
    assert_eq!(slot("Carnotaurus"), None, "still a roamer of its own game");
    assert_eq!(slot("Spinosaurus").as_deref(), Some("0"), "its own callNo");
    let _ = std::fs::remove_dir_all(&base);
    let _ = std::fs::remove_dir_all(&a);
}
