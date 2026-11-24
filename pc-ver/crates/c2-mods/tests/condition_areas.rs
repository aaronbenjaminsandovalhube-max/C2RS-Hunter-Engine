//! D3: a conditional header's `areaN` / `charN` that its own game has
//! nothing for must not come to name another game's area or slot when the
//! numbers move. Judged by the engine's own matcher (`mee::applies`) against
//! what the source game does on its own maps, not by the written indices.
#![allow(clippy::expect_used)]

mod common;

use std::path::PathBuf;

use c2_formats::bits::Bits;
use c2_formats::mee::{applies, Hunt};
use c2_formats::res_txt::Block;
use common::*;

const F_CONDS: &str = " overwrite area1 {\n  file = 'f_a1.car'\n }\n\
 overwrite area2 {\n  file = 'f_a2.car'\n }\n\
 overwrite area3 {\n  file = 'f_a3trop.car'\n }\n\
 overwrite area9 {\n  file = 'f_a9trop.car'\n }\n\
 overwrite area44 {\n  file = 'f_a44trop.car'\n }\n\
 overwrite area2 area9 {\n  file = 'f_a2or9.car'\n }\n\
 overwrite char0 area1 {\n  file = 'f_c0a1.car'\n }\n\
 overwrite char9 {\n  file = 'f_c9.car'\n }\n\
 overwrite char0 char7 {\n  file = 'f_c0c7.car'\n }\n";

fn menu_of(name: &str, areas: usize) -> String {
    let lines = " area = 10\n".repeat(areas);
    menu()
        .replace("Raptor", name)
        .replace(" area = 10\n", &lines)
}

/// A standalone with `listed` areas in its prices, `maps` map files (more
/// than listed: the extras are present but not part of its game), and one
/// animal with `body`.
fn game(w: &World, dir: &str, name: &str, listed: usize, maps: usize, body: &str) -> PathBuf {
    let d = w.root.join(dir);
    let res = res(&ch(name, "a.car", 10, body), &tables(&[31], &[], None))
        .replace(" area = 10\n", &" area = 10\n".repeat(listed));
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("HUNTDAT/_RES.TXT".into(), res.into_bytes()),
        (
            "HUNTDAT/_MENU.TXT".into(),
            menu_of(name, listed).into_bytes(),
        ),
        ("HUNTDAT/hunter.car".into(), model()),
        ("HUNTDAT/a.car".into(), name.as_bytes().to_vec()),
    ];
    for n in 1..=maps {
        files.push((
            format!("HUNTDAT/AREAS/AREA{n}.MAP"),
            format!("{dir}{n}").into_bytes(),
        ));
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(p, d)| (p.as_str(), d.as_slice()))
        .collect();
    write(&d, &files);
    d
}

/// Both games: F (Fallen Kings' shape: two listed areas, a third map that is
/// there but not listed) and G (eight areas, so F's stray numbers have
/// somewhere to land in the combined game).
fn world(tag: &str) -> (World, PathBuf, PathBuf) {
    let w = World::new(tag, false);
    let f = game(&w, "f", "Fk", 2, 3, F_CONDS);
    let g = game(
        &w,
        "g",
        "Gen",
        8,
        8,
        " overwrite area2 {\n  file = 'g_a2.car'\n }\n overwrite area5 {\n  file = 'g_a5.car'\n }\n",
    );
    (w, f, g)
}

/// The `file` of every condition of `b` that holds in this hunt.
fn active(b: &Block, area: Option<u32>, picked: Bits) -> Vec<String> {
    let hunt = Hunt {
        area,
        time: 1,
        picked,
    };
    b.subs
        .iter()
        .filter(|s| s.name.starts_with("overwrite") && applies(&s.name, &hunt))
        .filter_map(|s| s.block.get(&["file"]))
        .map(|f| {
            let f = f.trim_matches('\'');
            f.rsplit('/').next().unwrap_or(f).to_string()
        })
        .collect()
}

fn source(w: &World, dir: &str, name: &str) -> Block {
    let bytes = std::fs::read(w.root.join(dir).join("HUNTDAT/_RES.TXT")).expect("read");
    let g = Game {
        pk: c2_mods::build(std::slice::from_ref(&w.base), Vec::new()).expect("pack"),
        res: parse(&bytes),
    };
    g.character(name).clone()
}

/// The combined area (from 1) of each of a game's own areas, from the order.
fn first_area(order: &[&str], dir: &str, base_areas: u32, f_areas: u32, g_areas: u32) -> u32 {
    let mut at = base_areas;
    for d in order {
        if *d == dir {
            return at + 1;
        }
        at += if *d == "f" { f_areas } else { g_areas };
    }
    unreachable!()
}

#[test]
fn a_stray_area_or_char_never_holds_in_a_hunt_and_valid_ones_follow_their_areas() {
    for order in [["f", "g"], ["g", "f"]] {
        let (w, f, g) = world(&format!("cond-{}", order[0]));
        let games: Vec<&PathBuf> = order
            .iter()
            .map(|d| if *d == "f" { &f } else { &g })
            .collect();
        let built = w.combine(&games);
        let combined = over(&w, &built, &[]);
        let fk = combined.character("Fk");
        let src = source(&w, "f", "Fk");
        let base_areas = 1;
        let f0 = first_area(&order, "f", base_areas, 2, 8);
        let total = base_areas + 2 + 8;
        // The slot F's animal took: its valid char0 word.
        let slot = fk
            .subs
            .iter()
            .find_map(|s| {
                s.name
                    .split_whitespace()
                    .find_map(|w| w.strip_prefix("char")?.parse::<usize>().ok())
                    .filter(|_| s.name.contains("area"))
            })
            .expect("valid char word");
        let only_f = Bits::bit(slot);
        let src_picked = Bits::bit(0);
        // Every combined area: F's on its own areas as its game does there,
        // nothing of F's anywhere else (area 3, 9 and 44 least of all).
        for a in 1..=total {
            let want: Vec<String> = if (f0..f0 + 2).contains(&a) {
                active(&src, Some(a - f0 + 1), src_picked)
            } else {
                Vec::new()
            };
            assert_eq!(
                active(fk, Some(a), only_f),
                want,
                "area {a} of order {order:?}"
            );
            // Any picks at all: the invalid `char9` and `char0 char7` stay
            // off outside what the source did (char7 is not a slot of F's).
            let all = active(fk, Some(a), Bits::ALL);
            for stray in ["f_a3trop.car", "f_a9trop.car", "f_a44trop.car", "f_c9.car"] {
                assert!(
                    !all.iter().any(|f| f == stray),
                    "{stray} on area {a}, {order:?}"
                );
            }
        }
        // Source data kept: the trophy room (every condition) still sees them.
        let room = active(fk, None, Bits::NONE);
        for kept in ["f_a3trop.car", "f_a9trop.car", "f_a44trop.car", "f_c9.car"] {
            assert!(
                room.iter().any(|f| f == kept),
                "{kept} kept for the trophy room"
            );
        }
        assert_eq!(room.len(), src.subs.len(), "no condition was dropped");
        // The report names them.
        assert!(
            built.report.contains("area9") && built.report.contains("area44"),
            "{}",
            built.report
        );
        // The other game's own conditions are untouched by F's.
        let gen = combined.character("Gen");
        let g0 = first_area(&order, "g", base_areas, 2, 8);
        assert_eq!(active(gen, Some(g0 + 1), Bits::ALL), ["g_a2.car"]);
        assert_eq!(active(gen, Some(g0 + 4), Bits::ALL), ["g_a5.car"]);
    }
}

/// Alone over the base (the ordinary build), the source behaves as before.
#[test]
fn a_game_alone_behaves_as_in_its_own_game() {
    let (w, f, _) = world("cond-alone");
    let built = w.combine(&[&f]);
    let combined = over(&w, &built, &[]);
    let fk = combined.character("Fk");
    let src = source(&w, "f", "Fk");
    for a in 1..=4u32 {
        let want = if (2..=3).contains(&a) {
            active(&src, Some(a - 1), Bits::bit(0))
        } else {
            Vec::new()
        };
        assert_eq!(active(fk, Some(a), Bits::bit(1)), want, "area {a}");
    }
}

/// A conditional header the game's maps all answer to is written as before.
#[test]
fn valid_headers_are_renumbered_exactly_as_before() {
    let (w, f, g) = world("cond-valid");
    let built = w.combine(&[&f, &g]);
    let fk = over(&w, &built, &[]);
    let heads: Vec<&str> = fk
        .character("Fk")
        .subs
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert!(heads.contains(&"overwrite area2"), "{heads:?}");
    assert!(heads.contains(&"overwrite area3"), "{heads:?}");
    assert!(
        heads.iter().any(|h| h.contains("area_unmapped9")),
        "{heads:?}"
    );
    assert!(
        heads.iter().any(|h| h.contains("area_unmapped44")),
        "{heads:?}"
    );
    assert!(
        heads.iter().any(|h| h.contains("char_unmapped9")),
        "{heads:?}"
    );
}
