//! The combiner records where each standalone character went (docs/DECISIONS.md D57): same-name,
//! same-model twins stay apart, and a block the dialect conversion drops shifts nothing.
#![allow(clippy::expect_used)]

use std::path::Path;

use c2_formats::res_txt::ResTxt;
use c2_mods::standalone::{build, Ambients, Options};

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, d).expect("write");
    }
}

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

const BASE_RES: &str = "characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n spawninfo {\n  spawngroup = 0\n }\n}\n}\n\
spawntable {\n spawngroup {\n  spawnmax = 4\n }\n}\n\
prices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";
const BASE_MENU: &str =
    "characters {\n{\n name = 'Raptor'\n ai = 15\n}\n}\nprices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";

/// The Raptor is an ambient (#1) and a huntable (#3) of one model, with a
/// stray block without a name between them.
const GAME_RES: &str = "characters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'twin.car'\n ai = 1\n spawninfo {\n  spawngroup = 0\n }\n}\n\
{\n file = 'stray.car'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'twin.car'\n ai = 15\n callNo = 0\n spawninfo {\n  spawngroup = 0\n }\n}\n}\n\
spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n\
prices {\n start = 100\n area = 30\n dino = 40\n}\n.\n";

#[test]
fn twins_of_one_name_and_model_keep_their_own_combined_blocks() {
    let root = std::env::temp_dir().join(format!("c2-combine-provenance-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (base, game, out) = (root.join("base"), root.join("Game A"), root.join("out"));
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE_RES.as_bytes()),
            ("HUNTDAT/_MENU.TXT", BASE_MENU.as_bytes()),
            ("HUNTDAT/hunter.car", &model()),
            ("HUNTDAT/velo.car", b"base raptor"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
            ("HUNTDAT/MENU/DINO1.TGA", b"pic"),
        ],
    );
    write(
        &game,
        &[
            ("HUNTDAT/_RES.TXT", GAME_RES.as_bytes()),
            ("HUNTDAT/twin.car", b"twin"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"a map 1"),
            ("HUNTDAT/MENU/DINO1.TGA", b"pic"),
        ],
    );
    let o = Options {
        ambients: Ambients::Tied,
        skip: vec![Default::default()],
        unlisted: Vec::new(),
    };
    let built = build(
        std::slice::from_ref(&base),
        std::slice::from_ref(&game),
        &out,
        &o,
    )
    .expect("build");
    let text = std::fs::read_to_string(out.join("HUNTDAT/_RES.TXT")).expect("combined _RES.TXT");
    let res = ResTxt::parse(&text).expect("parse");
    let chars = &res.section("characters").expect("characters").blocks;
    let ai = |i: usize| chars[i].get(&["ai"]).map(str::trim).map(String::from);

    // The base keeps its numbers.
    assert_eq!(built.base.indices, [(0, 0), (1, 1)]);
    // The game's characters: own #1 (ambient) and #3 (huntable) follow the
    // base's two; the stray AI 0 block between them is not placed.
    let [(own_a, at_a), (own_b, at_b)] = built.games[0].indices[..] else {
        panic!("{:?}", built.games[0].indices)
    };
    assert_eq!((own_a, own_b), (1, 3));
    assert_ne!(at_a, at_b);
    assert_eq!(ai(at_a).as_deref(), Some("1"));
    assert_eq!(ai(at_b).as_deref(), Some("15"));
    assert!(at_a < at_b);
    let _ = std::fs::remove_dir_all(&root);
}
