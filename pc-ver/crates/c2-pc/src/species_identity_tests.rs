//! The species registry gate on recipe builds (docs/SPECIES-VARIANTS.md P5,
//! F5, R7): off and shadow builds keep today's menu identities; an active
//! build stops a Genesis-like Troodon from being picked with Stegosaurus.
//! Synthetic data only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::Hunt;
use c2_formats::res_txt::ResTxt;

use crate::mods_cli::{build_recipe, SpeciesMode};

/// Genesis-like: Stegosaurus's two sexes on slot 0, and a Troodon whose
/// `callNo` is that slot, spawned by its own night rule on map 1.
const RES: &str = "weapons {\r\n{\r\n name = 'Pistol'\r\n power = 1\r\n}\r\n}\r\n\
spawntable {\r\n spawngroup {\r\n  spawnmin = 1\r\n  spawnmax = 2\r\n }\r\n}\r\n\
characters {\r\n{\r\n name = 'Hunter'\r\n ai = 0\r\n file = 'hunter.car'\r\n}\r\n\
{\r\n name = 'Stegosaurus (F)'\r\n file = 'stego_f.car'\r\n ai = 10\r\n callNo = 0\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 0.75\r\n }\r\n}\r\n\
{\r\n name = 'Stegosaurus (M)'\r\n file = 'stego_m.car'\r\n ai = 10\r\n callNo = 0\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 0.25\r\n }\r\n}\r\n\
{\r\n name = 'Troodon'\r\n file = 'troodon.car'\r\n ai = 13\r\n callNo = 0\r\n\
 overwrite area1 time2 {\r\n  spawninfo {\r\n   spawngroup = 0\r\n   spawnratio = 1\r\n  }\r\n }\r\n}\r\n}\r\n\
prices {\r\n start = 100\r\n area = 0\r\n area = 0\r\n}\r\n.\r\n";
const MENU: &str = "characters {\r\n{\r\n name = 'Stegosaurus'\r\n ai = 10\r\n}\r\n}\r\n\
prices {\r\n start = 100\r\n area = 0\r\n area = 0\r\n dino = 0\r\n}\r\n.\r\n";

fn fixture(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("c2rs-species-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let h = dir.join("game/HUNTDAT");
    std::fs::create_dir_all(&h).expect("game");
    std::fs::write(h.join("_RES.TXT"), RES).expect("res");
    std::fs::write(h.join("_MENU.TXT"), MENU).expect("menu");
    for m in ["stego_f.car", "stego_m.car", "troodon.car", "hunter.car"] {
        std::fs::write(h.join(m), b"model").expect("car");
    }
    let recipe = dir.join("genesis.toml");
    std::fs::write(&recipe, "[recipe]\nid = \"genesis-like\"\n").expect("recipe");
    (dir.clone(), recipe, dir.join("game"))
}

fn build(recipe: &Path, game: &Path, out: &Path, mode: SpeciesMode) -> BTreeMap<String, Vec<u8>> {
    build_recipe(
        recipe,
        &[game.to_path_buf()],
        &[],
        None,
        out,
        true,
        false,
        mode,
    )
    .unwrap_or_else(|e| panic!("building {}: {e:#}", out.display()));
    let mut files = BTreeMap::new();
    for p in [
        "HUNTDAT/_RES.TXT",
        "HUNTDAT/SPECIES.TOML",
        "HUNTDAT/_MENU.TXT",
    ] {
        if let Ok(b) = std::fs::read(out.join(p)) {
            files.insert(p.to_string(), b);
        }
    }
    files
}

fn res(files: &BTreeMap<String, Vec<u8>>) -> ResTxt {
    let text = String::from_utf8_lossy(&files["HUNTDAT/_RES.TXT"]).into_owned();
    ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"))
}

/// Whether Troodon (character 3) is placed on `area` at `time` with
/// `picked`, as a hunt reads the built game.
fn troodon_spawns(res: &ResTxt, area: u32, time: u8, picked: Bits) -> bool {
    let h = Hunt {
        area: Some(area),
        time,
        picked,
    };
    c2_core::mee::read_picked_anywhere(res, &h, &[])
        .tables
        .characters[3]
        .spawns()
}

#[test]
fn only_an_active_build_changes_menu_identity() {
    let (dir, recipe, game) = fixture("gate");
    let off = build(&recipe, &game, &dir.join("off"), SpeciesMode::Off);
    let shadow = build(&recipe, &game, &dir.join("shadow"), SpeciesMode::Shadow);
    let active = build(&recipe, &game, &dir.join("active"), SpeciesMode::Active);

    // Off and shadow: today's game; shadow only adds SPECIES.TOML.
    assert!(!off.contains_key("HUNTDAT/SPECIES.TOML"));
    assert_eq!(off["HUNTDAT/_RES.TXT"], shadow["HUNTDAT/_RES.TXT"]);
    assert!(shadow.contains_key("HUNTDAT/SPECIES.TOML"));
    // Active: the same registry, and only Troodon's identity written.
    assert_eq!(
        shadow["HUNTDAT/SPECIES.TOML"],
        active["HUNTDAT/SPECIES.TOML"]
    );
    assert_eq!(off["HUNTDAT/_MENU.TXT"], active["HUNTDAT/_MENU.TXT"]);
    let (before, after) = (res(&off), res(&active));
    let chars = |r: &ResTxt| r.section("characters").map(|s| s.blocks.clone());
    let (a, b) = (
        chars(&before).unwrap_or_default(),
        chars(&after).unwrap_or_default(),
    );
    assert_eq!(a.len(), b.len(), "character order and count kept");
    for i in 0..3 {
        assert_eq!(a[i], b[i], "character {i} unchanged");
    }
    assert_eq!(b[3].get(&["menuSlot"]), Some("-2"));
    assert_eq!(b[3].get(&["callNo"]), Some("0"), "still answers its call");
    assert_eq!(a[3].subs, b[3].subs, "its own spawn rule kept");

    // R7 / F5: picking Stegosaurus brings Troodon to map 2 by day today,
    // not with the registry active.
    assert!(troodon_spawns(&before, 2, 1, Bits::bit(0)), "baseline");
    assert!(!troodon_spawns(&after, 2, 1, Bits::bit(0)));
    // Its own rule holds either way: map 1 at night, picked or not; never
    // by day.
    for picked in [Bits::NONE, Bits::bit(0)] {
        assert!(troodon_spawns(&after, 1, 2, picked));
        assert!(!troodon_spawns(&after, 1, 1, picked));
    }
    // Not offered as a roaming animal on the hunt menu.
    assert!(c2_core::mee::roamers(&after, 1).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
