//! Category hunt menus through the real standalone combine, in both source
//! orders (VM-CATEGORY-MERGE): each source's category animals keep the
//! menu entry their own marks name, whatever slots the combine gives it.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::menu_txt::MenuData;
use c2_formats::res_txt::ResTxt;
use c2_mods::species::identity::{resolve, Identity, Resolution};
use c2_mods::species::packed::{pack, Mapping};
use c2_mods::species::{discover, Registry, Source};
use c2_mods::standalone::{build, Ambients, Options};

fn model() -> Vec<u8> {
    use c2_formats::car::{self, Animation, Car};
    use c2_formats::model::{Mesh, Vertex};
    let mut name_raw = [0u8; 32];
    name_raw[..5].copy_from_slice(b"stand");
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![Vertex {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                owner: 0,
                hide: 0,
            }],
            faces: vec![],
            texture: vec![],
        },
        animations: vec![Animation {
            name_raw,
            kps: 2,
            frames: 1,
            data: vec![0; 3],
        }],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("c2-catcombine-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, d).expect("write");
    }
}

const TABLES: &str = "spawntable {\n spawngroup {\n  spawnmax = 3\n }\n}\n";
const PRICES: &str = "prices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";

const BASE_RES: &str = "characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n spawninfo {\n  spawngroup = 0\n }\n}\n}\n\
spawntable {\n spawngroup {\n  spawnmax = 4\n }\n}\nprices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";
const BASE_MENU: &str =
    "characters {\n{\n name = 'Raptor'\n ai = 15\n}\n}\nprices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";

/// A category game: menu entries `menu` (classes, no animal named so);
/// each animal `(name, source slot)` is marked into its class.
fn category_game(root: &Path, menu: &[&str], animals: &[(&str, usize)]) {
    let mut res =
        String::from("characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n");
    for (n, k) in animals {
        res.push_str(&format!(
            "{{\n name = '{n}'\n file = '{}.car'\n ai = 12\n callNo = -5\n spawninfo {{\n  spawngroup = 0\n }}\n\
             overwrite char{k} {{\n  radar = TRUE\n }}\n}}\n",
            n.to_ascii_lowercase()
        ));
    }
    res.push_str(&format!("}}\n{TABLES}{PRICES}"));
    let mut m = String::from("characters {\n");
    for n in menu {
        m.push_str(&format!("{{\n name = '{n}'\n ai = 12\n}}\n"));
    }
    m.push_str(&format!("}}\n{PRICES}"));
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("HUNTDAT/_RES.TXT".into(), res.into_bytes()),
        ("HUNTDAT/_MENU.TXT".into(), m.into_bytes()),
        ("HUNTDAT/hunter.car".into(), model()),
        ("HUNTDAT/AREAS/AREA1.MAP".into(), b"map".to_vec()),
        ("HUNTDAT/AREAS/AREA1.RSC".into(), b"rsc".to_vec()),
    ];
    for (n, _) in animals {
        files.push((format!("HUNTDAT/{}.car", n.to_ascii_lowercase()), model()));
    }
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(p, d)| (p.as_str(), d.as_slice()))
        .collect();
    write(root, &refs);
}

fn read_res(p: &Path) -> ResTxt {
    ResTxt::parse(&std::fs::read_to_string(p).expect("read")).expect("parse")
}

fn menu_names(res: &ResTxt) -> Vec<String> {
    MenuData::from_res(res)
        .huntables
        .into_iter()
        .map(|h| h.name)
        .collect()
}

/// The base and two category games combined in `order`, then resolved
/// from each source's own registry. Returns the combined menu and the
/// resolution.
fn combined(order: [&str; 2]) -> (Vec<String>, Resolution) {
    let base = tmp("base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", BASE_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model()),
            ("HUNTDAT/velo.car", &model()),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
            ("HUNTDAT/AREAS/AREA1.RSC", b"base rsc"),
        ],
    );
    let games = tmp("games");
    // Both name a class "Large Carnivores" at their own slot 0; the second
    // has an extra entry first, so the same marks mean different slots.
    category_game(
        &games.join("Game A"),
        &["Large Carnivores", "Small Herbivores"],
        &[("Aone", 0), ("Atwo", 1)],
    );
    category_game(
        &games.join("Game B"),
        &["Aquatic Hunters", "Giants"],
        &[("Bone", 1), ("Btwo", 0)],
    );
    let dirs: Vec<PathBuf> = order.iter().map(|g| games.join(g)).collect();
    let out = tmp(&format!("out-{}", order[0].replace(' ', "")));
    build(
        std::slice::from_ref(&base),
        &dirs,
        &out,
        &Options {
            ambients: Ambients::Tied,
            skip: Vec::new(),
            unlisted: Vec::new(),
        },
    )
    .expect("combine");
    let res = read_res(&out.join("HUNTDAT/_RES.TXT"));
    let menu = menu_names(&read_res(&out.join("HUNTDAT/_MENU.TXT")));
    let own = |dir: &Path| {
        (
            read_res(&dir.join("HUNTDAT/_RES.TXT")),
            menu_names(&read_res(&dir.join("HUNTDAT/_MENU.TXT"))),
        )
    };
    let (b_res, b_menu) = (
        read_res(&base.join("HUNTDAT/_RES.TXT")),
        menu_names(&read_res(&base.join("HUNTDAT/_MENU.TXT"))),
    );
    let mut regs: Vec<Registry> = vec![reg("base", &b_res, &b_menu)];
    let mut prefixes: Vec<Option<String>> = vec![None];
    for g in order {
        let (r, m) = own(&games.join(g));
        let id = g.to_ascii_lowercase().replace(' ', "-");
        regs.push(reg(&id, &r, &m));
        prefixes.push(Some(format!("mods/{id}")));
    }
    let sources: Vec<(&Registry, Mapping<'_>)> = regs
        .iter()
        .zip(&prefixes)
        .map(|(r, p)| (r, Mapping::Prefix(p.as_deref())))
        .collect();
    let (p, notes) = pack(&sources, &res);
    assert!(notes.is_empty(), "{notes:?}");
    let all: Vec<&Registry> = regs.iter().collect();
    let got = resolve(&p, &all, &[], &res, &menu, &[]);
    for d in [&base, &games, &out] {
        let _ = std::fs::remove_dir_all(d);
    }
    (menu, got)
}

fn reg(id: &str, res: &ResTxt, menu: &[String]) -> Registry {
    discover(&Source {
        id,
        res,
        menu,
        areas: &[1],
        loose_models: &[],
        model: None,
    })
    .expect("discover")
}

fn picks<'a>(menu: &'a [String], got: &Resolution, animal: &str) -> Option<&'a str> {
    let e = got
        .entries
        .iter()
        .find(|e| e.name.starts_with(animal))
        .unwrap_or_else(|| panic!("no {animal}"));
    match e.identity {
        Identity::Selectable { slot } => menu.get(slot).map(String::as_str),
        _ => None,
    }
}

#[test]
fn category_animals_keep_their_class_through_the_real_combine_in_both_orders() {
    for order in [["Game A", "Game B"], ["Game B", "Game A"]] {
        let (menu, got) = combined(order);
        for (animal, class) in [
            ("Aone", "Large Carnivores"),
            ("Atwo", "Small Herbivores"),
            ("Bone", "Giants"),
            ("Btwo", "Aquatic Hunters"),
        ] {
            assert_eq!(
                picks(&menu, &got, animal),
                Some(class),
                "{order:?}: {animal}"
            );
        }
        // The combine moved the slots: the base's entry comes first.
        let slot = |n: &str| {
            got.entries
                .iter()
                .find(|e| e.name.starts_with(n))
                .map(|e| e.identity.clone())
        };
        assert_ne!(
            slot("Aone"),
            Some(Identity::Selectable { slot: 0 }),
            "{order:?}"
        );
        assert_eq!(got.writes().count(), 0, "{order:?}: nothing rewritten");
        assert!(
            !got.entries
                .iter()
                .any(|e| matches!(e.identity, Identity::Unresolved(_))),
            "{order:?}: {:#?}",
            got.entries
        );
    }
}
