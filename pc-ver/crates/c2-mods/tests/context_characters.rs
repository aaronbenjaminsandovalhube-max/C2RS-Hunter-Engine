//! VM-BASILO-78 (docs/DECISIONS.md): a standalone game's character whose
//! top-level AI is 0 but which a condition (`overwrite ...`) turns into an
//! animal is carried into the combined game, with its conditions, its
//! provenance and its place in the source's order. It is not a menu entry.
//! Run through the real combine (`standalone::build`).
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::res_txt::{c_atoi, Block, ResTxt};
use c2_mods::standalone::{build, Ambients, Built, Options};

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, d).expect("write");
    }
}

fn hunter_model() -> Vec<u8> {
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

const TAIL: &str = "spawntable {\n spawngroup {\n  spawnmax = 3\n }\n}\n\
prices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";
const LINK: &str = " spawninfo {\n  spawngroup = 0\n }\n";

fn res(body: &str) -> String {
    format!(
        "characters {{\n{{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}}\n{body}}}\n{TAIL}"
    )
}

/// One standalone game's characters, by their source index:
/// 1 `Menu {n}` huntable (slot 0), conditionally ambient;
/// 2 `Shy {n}` AI 0, huntable (AI 18) on area 1 when slot 0 is picked: context only;
/// 3 `Pond {n}` ambient (AI 1), huntable (AI 17) on area 1;
/// 4 a stray AI 0 block with a condition that leaves the AI alone: left out;
/// 5 a stray AI 0 block with no condition: left out.
fn game_res(n: &str) -> String {
    res(&format!(
        "{{\n name = 'Menu {n}'\n file = 'menu.car'\n ai = 15\n callNo = 0\n{LINK}\
         overwrite char0 area1 {{\n ai = 1\n}}\n}}\n\
         {{\n name = 'Shy {n}'\n file = 'blank.car'\n ai = 0\n{LINK}\
         overwrite char0 area1 time0 {{\n file = 'shy.car'\n ai = 18\n health = 14\n radar = TRUE\n radR = 250\n}}\n}}\n\
         {{\n name = 'Pond {n}'\n file = 'pond.car'\n ai = 1\n{LINK}\
         overwrite area1 {{\n ai = 17\n}}\n}}\n\
         {{\n name = 'Idle {n}'\n file = 'blank.car'\n ai = 0\n\
         overwrite area1 {{\n health = 3\n}}\n}}\n\
         {{\n file = 'stray.car'\n ai = 0\n}}\n"
    ))
}

struct World {
    root: PathBuf,
    base: PathBuf,
    games: Vec<PathBuf>,
    out: PathBuf,
}

impl World {
    fn new(tag: &str, games: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!("c2-context-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("base");
        write(
            &base,
            &[
                (
                    "HUNTDAT/_RES.TXT",
                    res(&format!(
                        "{{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n{LINK}}}\n"
                    ))
                    .as_bytes(),
                ),
                (
                    "HUNTDAT/_MENU.TXT",
                    b"characters {\n{\n name = 'Raptor'\n ai = 15\n}\n}\nprices {\n start = 100\n area = 10\n dino = 20\n}\n.\n",
                ),
                ("HUNTDAT/hunter.car", &hunter_model()),
                ("HUNTDAT/velo.car", b"base raptor"),
                ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
                ("HUNTDAT/MENU/DINO1.TGA", b"pic"),
            ],
        );
        let mut dirs = Vec::new();
        for n in games {
            let d = root.join(n);
            write(
                &d,
                &[
                    ("HUNTDAT/_RES.TXT", game_res(n).as_bytes()),
                    ("HUNTDAT/menu.car", b"menu"),
                    ("HUNTDAT/shy.car", b"shy"),
                    ("HUNTDAT/pond.car", b"pond"),
                    ("HUNTDAT/blank.car", b"blank"),
                    ("HUNTDAT/AREAS/AREA1.MAP", b"a map"),
                    ("HUNTDAT/MENU/DINO1.TGA", b"pic"),
                ],
            );
            dirs.push(d);
        }
        let out = root.join("out");
        World {
            root,
            base,
            games: dirs,
            out,
        }
    }

    fn build(&self) -> Built {
        let o = Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default(); self.games.len()],
            unlisted: Vec::new(),
        };
        build(std::slice::from_ref(&self.base), &self.games, &self.out, &o).expect("build")
    }

    fn file(&self, p: &str) -> ResTxt {
        let t = std::fs::read_to_string(self.out.join(p)).expect(p);
        ResTxt::parse(&t).expect("parse")
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn chars(r: &ResTxt) -> &[Block] {
    &r.section("characters").expect("characters").blocks
}

fn name(b: &Block) -> String {
    b.get(&["name"])
        .map(|n| n.trim_matches('\'').to_string())
        .unwrap_or_default()
}

fn ai(b: &Block) -> i32 {
    b.get(&["ai"]).map_or(0, c_atoi)
}

#[test]
fn a_context_character_survives_in_both_standalone_orders() {
    for (tag, order) in [("ab", ["Alpha", "Beta"]), ("ba", ["Beta", "Alpha"])] {
        let w = World::new(tag, &order);
        let built = w.build();
        let res = w.file("HUNTDAT/_RES.TXT");
        let all = chars(&res);
        // One hunter (the base's), the base's Raptor, and each game's
        // Menu, Shy and Pond; Idle and the stray are left out.
        let names: Vec<String> = all.iter().map(name).collect();
        assert_eq!(names.iter().filter(|n| n.starts_with("Shy")).count(), 2);
        assert!(!names.iter().any(|n| n.starts_with("Idle")), "{names:?}");
        assert_eq!(
            all.iter().filter(|b| ai(b) == 0).count(),
            1 + 2,
            "{names:?}"
        );
        assert_eq!(all.len(), 2 + 2 * 3, "{tag}: {names:?}");
        for (g, game) in order.iter().zip(&built.games) {
            // Source order is kept: Menu (1), Shy (2), Pond (3), and each
            // character sits at the index the provenance says.
            let src: Vec<usize> = game.indices.iter().map(|&(s, _)| s).collect();
            assert_eq!(src, [1, 2, 3], "{tag} {g}");
            for (&(s, at), want) in game.indices.iter().zip(["Menu", "Shy", "Pond"]) {
                assert!(
                    name(&all[at]).starts_with(want),
                    "{tag} {g}: source #{s} -> {at} is {}",
                    name(&all[at])
                );
            }
            let at: Vec<usize> = game.indices.iter().map(|&(_, a)| a).collect();
            assert!(at.windows(2).all(|w| w[0] + 1 == w[1]), "{tag} {at:?}");
        }
    }
}

#[test]
fn the_carried_character_keeps_its_conditions_and_follows_the_moved_slot() {
    let w = World::new("cond", &["Alpha", "Beta"]);
    let built = w.build();
    let res = w.file("HUNTDAT/_RES.TXT");
    let all = chars(&res);
    // Beta's menu animal is the third huntable slot (base Raptor 0, Alpha 1,
    // Beta 2); the condition on Beta's Shy names that slot, not slot 0.
    let (_, shy) = built.games[1].indices[1];
    let b = &all[shy];
    assert_eq!(ai(b), 0);
    assert_eq!(b.get(&["file"]).map(|f| f.contains("blank")), Some(true));
    let cond = b
        .subs
        .iter()
        .find(|s| s.name.to_ascii_lowercase().starts_with("overwrite"))
        .expect("its overwrite survives");
    assert!(
        cond.name.to_ascii_lowercase().contains("char2"),
        "{}",
        cond.name
    );
    assert_eq!(ai(&cond.block), 18);
    assert_eq!(cond.block.get(&["health"]).map(c_atoi), Some(14));
    // Authored radar metadata is untouched.
    assert_eq!(cond.block.get(&["radR"]).map(c_atoi), Some(250));
    assert!(cond
        .block
        .get(&["radar"])
        .is_some_and(|v| v.eq_ignore_ascii_case("TRUE")));
    // Its own menu animal moved to the same slot.
    let (_, menu) = built.games[1].indices[0];
    assert_eq!(all[menu].get(&["callNo"]).map(c_atoi), Some(2));
    // The conditional change in the other two kinds is kept as authored.
    assert_eq!(ai(&all[menu]), 15);
    assert!(all[menu].subs.iter().any(|s| ai(&s.block) == 1));
    let (_, pond) = built.games[1].indices[2];
    assert_eq!(ai(&all[pond]), 1);
    assert!(all[pond].subs.iter().any(|s| ai(&s.block) == 17));
}

#[test]
fn a_context_only_character_is_not_a_menu_entry() {
    let w = World::new("menu", &["Alpha", "Beta"]);
    w.build();
    let menu = w.file("HUNTDAT/_MENU.TXT");
    let names: Vec<String> = chars(&menu).iter().map(name).collect();
    assert!(!names.iter().any(|n| n.starts_with("Shy")), "{names:?}");
    // The base's animal and each game's one huntable.
    assert_eq!(chars(&menu).iter().filter(|b| ai(b) >= 10).count(), 3);
}

#[test]
fn a_game_without_context_characters_combines_as_before() {
    // Only a menu animal, an ambient and the two stray AI 0 blocks (one with
    // a condition that leaves the AI at 0): the strays stay behind.
    let w = World::new("plain", &["Alpha"]);
    let plain = res("{\n name = 'Menu Alpha'\n file = 'menu.car'\n ai = 15\n callNo = 0\n spawninfo {\n  spawngroup = 0\n }\n}\n\
         {\n name = 'Pond Alpha'\n file = 'pond.car'\n ai = 1\n}\n\
         {\n name = 'Idle Alpha'\n file = 'blank.car'\n ai = 0\n overwrite area1 {\n health = 3\n }\n}\n\
         {\n file = 'stray.car'\n ai = 0\n}\n");
    write(&w.games[0], &[("HUNTDAT/_RES.TXT", plain.as_bytes())]);
    let built = w.build();
    let src: Vec<usize> = built.games[0].indices.iter().map(|&(s, _)| s).collect();
    assert_eq!(src, [1, 2]);
    assert_eq!(chars(&w.file("HUNTDAT/_RES.TXT")).len(), 2 + 2);
}
