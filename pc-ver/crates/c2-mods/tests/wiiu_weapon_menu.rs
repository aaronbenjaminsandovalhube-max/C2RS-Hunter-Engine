//! The Wii U's weapon menu follows the game's `_MENU.TXT` (D4): it offers
//! the listed weapons, in order, under their menu names, and never one that
//! `_RES.TXT` only defines, so a hunt's k-th pick is `_RES.TXT`'s k-th
//! weapon. The console's own `install.rs` and `hunt_setup.rs`, over
//! synthetic games: a single folder, and the real combine and add-on merge.
#![allow(clippy::expect_used)]

extern crate alloc;

// The Wii U sources keep their own workspace's style.
#[allow(dead_code)]
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/install.rs"]
mod install;
#[allow(dead_code)]
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/hunt_setup.rs"]
mod hunt_setup;
mod weapon_fixtures;

use std::path::Path;

use c2_formats::car::{self, Animation, Car};
use c2_formats::map::{self, Map, CELLS, HALF_CELLS};
use c2_formats::model::{Mesh, Vertex};
use c2_formats::rsc::{self, Rsc};
use c2_vfs::{MemBackend, Vfs};
use weapon_fixtures::*;

/// A model that loads, told from every other by its vertex's `x`.
fn tagged(tag: u8) -> Vec<u8> {
    let mut name_raw = [0u8; 32];
    name_raw[..5].copy_from_slice(b"stand");
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![Vertex {
                x: f32::from(tag),
                y: 0.0,
                z: 0.0,
                owner: 0,
                hide: 0,
            }],
            faces: vec![],
            texture: vec![],
        },
        // Enough for any animation index an AI or a weapon asks for.
        animations: (0..24)
            .map(|_| Animation {
                name_raw,
                kps: 10,
                frames: 2,
                data: vec![0; 6],
            })
            .collect(),
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

/// A flat, dry map a hunt can start on.
fn area() -> (Vec<u8>, Vec<u8>) {
    let map = Map {
        height: vec![10; CELLS],
        texture1: vec![0; CELLS],
        texture2: vec![0; CELLS],
        objects: vec![c2_core::area::NO_OBJECT; CELLS],
        flags: vec![0; CELLS],
        light: [vec![128; CELLS], vec![128; CELLS], vec![128; CELLS]],
        water: vec![0; CELLS],
        object_height: vec![0; CELLS],
        fogs: vec![0; HALF_CELLS],
        ambient: vec![0; HALF_CELLS],
    };
    let rsc = Rsc {
        fade_rgb: [[0; 3]; 3],
        trans_rgb: [[0; 3]; 3],
        textures: vec![vec![0; 128 * 128]],
        objects: vec![],
        skies: [vec![0; 256 * 256], vec![0; 256 * 256], vec![0; 256 * 256]],
        sky_map: vec![0; 128 * 128],
        fogs: vec![],
        random_sounds: vec![],
        ambients: vec![],
        waters: vec![],
    };
    (map::write(&map), rsc::write(&rsc))
}

fn info() -> install::Info {
    install::Info {
        areas: vec!["AREA1".into()],
        ..Default::default()
    }
}

/// A weapon the menu offers: its name, price, and the model of the
/// definition at its position.
type Offered<'a> = (&'a str, i32, u8);

/// Checks the whole positional mapping: the menu's names and prices, and
/// that a hunt with each weapon alone, and with all of them, carries the
/// definition at that position. Every bit past the list is ignored.
fn check_mapping(inst: &install::Install, want: &[Offered<'_>], defined: usize) {
    let names: Vec<&str> = inst.weapons.iter().map(String::as_str).collect();
    assert_eq!(names, want.iter().map(|w| w.0).collect::<Vec<_>>());
    for (k, w) in want.iter().enumerate() {
        let item = &inst.rules.menu.weapons[k];
        assert_eq!((item.name.as_str(), item.price), (w.0, w.1), "menu {k}");
    }
    // Unlisted definitions stay defined for the game.
    let rules = inst
        .rules
        .hunt("AREA1", c2_core::area::TimeOfDay::Day, Default::default());
    assert_eq!(rules.res.weapons.len(), defined);

    // The base animal: the shared fixtures' standalones have menu classes
    // with no animals behind them.
    let raptor = inst
        .animals
        .iter()
        .position(|a| a.name == "Raptor")
        .expect("the base's animal");
    let all: u32 = (1 << want.len()) - 1;
    let picks = (0..want.len()).map(|k| 1u32 << k).chain([all, u32::MAX]);
    for weapons in picks {
        let choice = hunt_setup::HuntChoice {
            weapons,
            animals: 1 << raptor,
            ..Default::default()
        };
        let l = hunt_setup::load(Some(inst), &choice, &hunt_setup::new_save(), 7)
            .unwrap_or_else(|e| panic!("weapons {weapons:#b}: load error {e}"));
        let ids: Vec<usize> = (0..want.len())
            .filter(|&k| weapons & (1 << k) != 0)
            .collect();
        assert_eq!(l.weapon_ids, ids, "weapons {weapons:#b}");
        for (slot, &k) in l.weapon_ids.iter().enumerate() {
            assert_eq!(l.weapon_names[slot], want[k].0, "weapons {weapons:#b}");
            assert_eq!(
                l.weapon_cars[slot].mesh.vertices[0].x,
                f32::from(want[k].2),
                "weapon {k} '{}' carries another model",
                want[k].0
            );
        }
        assert_eq!(l.hunt.weapons.info.len(), ids.len());
    }
}

/// One game folder in memory: `defs` (name, model tag) in `_RES.TXT`, and
/// `listed` (name, price) on its menu.
fn single(defs: &[(&str, u8)], listed: &[(&str, i32)]) -> install::Install {
    let weapons: String = defs
        .iter()
        .map(|(n, t)| weapon(n, &format!("w{t}.car"), "bullet1.tga", 1))
        .collect();
    let characters = format!(
        "characters {{\n{HUNTER}{{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n{LINK}}}\n}}\n"
    );
    let res = format!(
        "weapons {{\n{weapons}}}\n{characters}{TABLES}{}.\n",
        prices(100, &[10], &[20], &vec![0; defs.len()])
    );
    let names: Vec<&str> = listed.iter().map(|w| w.0).collect();
    let costs: Vec<i32> = listed.iter().map(|w| w.1).collect();
    let menu = menu(
        &[("Raptor", 10)],
        &names,
        &prices(100, &[10], &[20], &costs),
    );
    let (map, rsc) = area();
    let mut mem = MemBackend::new();
    mem.insert("HUNTDAT/_RES.TXT", res.into_bytes());
    mem.insert("HUNTDAT/_MENU.TXT", menu.into_bytes());
    mem.insert("HUNTDAT/hunter.car", tagged(200));
    mem.insert("HUNTDAT/velo.car", tagged(201));
    for (_, t) in defs {
        mem.insert(&format!("HUNTDAT/WEAPONS/w{t}.car"), tagged(*t));
    }
    mem.insert("HUNTDAT/AREAS/AREA1.MAP", map);
    mem.insert("HUNTDAT/AREAS/AREA1.RSC", rsc);
    let mut vfs = Vfs::new();
    vfs.push("game", Box::new(mem));
    install::Install::open(vfs, info()).expect("rules")
}

#[test]
fn a_definition_past_the_menu_is_not_offered_and_never_carried() {
    // Fewer than the console's cap, so nothing else hides the third; its
    // name would also make it the survival weapon if it were listed.
    let inst = single(
        &[("Pistol", 1), ("Tac Rifle", 2), ("Shotgun", 3)],
        &[("Pistol", 5), ("Tactical Rifle", 450)],
    );
    check_mapping(&inst, &[("Pistol", 5, 1), ("Tactical Rifle", 450, 2)], 3);
    assert_eq!(inst.survival_weapon(), Some(1));
}

#[test]
fn the_menu_stops_at_the_consoles_cap_in_menu_order() {
    let defs: Vec<(String, u8)> = (1..=11).map(|t| (format!("def{t}"), t)).collect();
    let defs: Vec<(&str, u8)> = defs.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let listed: Vec<(String, i32)> = (1..=10).map(|t| (format!("gun{t}"), t * 10)).collect();
    let listed: Vec<(&str, i32)> = listed.iter().map(|(n, p)| (n.as_str(), *p)).collect();
    let inst = single(&defs, &listed);
    let want: Vec<Offered<'_>> = listed[..install::MAX_WEAPONS]
        .iter()
        .enumerate()
        .map(|(k, &(n, p))| (n, p, k as u8 + 1))
        .collect();
    check_mapping(&inst, &want, 11);
}

#[test]
fn a_menu_entry_without_a_definition_is_not_offered() {
    // Nothing could be carried for it.
    let inst = single(&[("Pistol", 1)], &[("Pistol", 5), ("Rifle", 6)]);
    check_mapping(&inst, &[("Pistol", 5, 1)], 1);
}

/// The shared fixtures' files made loadable, each weapon model tagged.
fn loadable(w: &World, extra: &[&Path]) {
    let tags: [(&Path, &str, u8); 7] = [
        (&w.base, "pistol.car", 1),
        (&w.base, "rifle.car", 2),
        (&w.kings, "camo.car", 3),
        (&w.kings, "tac.car", 4),
        (&w.kings, "dp12.car", 5),
        (&w.redux, "c2allo.car", 6),
        (&w.redux, "shotgun.car", 7),
    ];
    for (root, file, tag) in tags {
        write(root, &[(&format!("HUNTDAT/WEAPONS/{file}"), &tagged(tag))]);
    }
    for root in extra {
        write(root, &[("HUNTDAT/WEAPONS/speargun.car", &tagged(8))]);
    }
    let (map, rsc) = area();
    for root in [&w.base, &w.kings, &w.redux] {
        write(
            root,
            &[
                ("HUNTDAT/AREAS/AREA1.MAP", &map),
                ("HUNTDAT/AREAS/AREA1.RSC", &rsc),
            ],
        );
    }
    write(
        &w.base,
        &[
            ("HUNTDAT/hunter.car", &tagged(200)),
            ("HUNTDAT/velo.car", &tagged(201)),
        ],
    );
    for root in [&w.kings, &w.redux] {
        write(
            root,
            &[
                ("HUNTDAT/a.car", &tagged(202)),
                ("HUNTDAT/b.car", &tagged(203)),
            ],
        );
    }
}

const KINGS: [Offered<'static>; 2] = [("Camo Pistol", 45, 3), ("Tactical Rifle", 450, 4)];
const REDUX: [Offered<'static>; 2] = [("Rifle", 60, 6), ("OU Shotgun", 300, 7)];
const BASE: [Offered<'static>; 2] = [("Pistol", 5, 1), ("Rifle", 6, 2)];

#[test]
fn a_combined_games_menu_maps_each_weapon_to_its_own_definition() {
    // In source order the first game's unlisted definition lies between the
    // two games' weapons; with an add-on, and in either order.
    for (order, add) in [(0, false), (0, true), (1, false), (1, true)] {
        let w = World::new(&format!("wiiu{order}{add}"));
        let sp = spear(&w);
        loadable(&w, &[&sp]);
        let games = if order == 0 {
            [&w.kings, &w.redux]
        } else {
            [&w.redux, &w.kings]
        };
        let built = w.build(&games);
        let addons: &[_] = if add { &[&sp] } else { &[] };
        let g = over(&w, &built, 2, addons);
        let (first, second) = if order == 0 {
            (KINGS, REDUX)
        } else {
            (REDUX, KINGS)
        };
        let mut want = [BASE, first, second].concat();
        if add {
            want.push(("Speargun", 80, 8));
        }
        let defined = want.len() + 1; // the DP12 Pitbull
        let inst = install::Install::open(g.pk.vfs, info()).expect("rules");
        check_mapping(&inst, &want, defined);
    }
}

#[test]
fn a_single_standalone_under_the_cap_hides_its_unlisted_weapon() {
    let w = World::new("wiiukings");
    loadable(&w, &[]);
    let built = w.build(&[&w.kings]);
    let g = over(&w, &built, 1, &[]);
    let inst = install::Install::open(g.pk.vfs, info()).expect("rules");
    check_mapping(&inst, &[BASE, KINGS].concat(), 5);
}
