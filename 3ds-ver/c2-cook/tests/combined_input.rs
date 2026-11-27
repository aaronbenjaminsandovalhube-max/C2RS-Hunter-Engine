//! C6-F5, through the cooker binary: `--mod` over a combined game is refused
//! (it would replace another game's weapons by number) and writes nothing;
//! the combined folder, an add-on over the base alone, a raw overlay and the
//! recipe's own merge cook as before. Synthetic games.
//!
//! `C2_COOK_BIN` runs another cooker binary, to show a test fails without
//! the change it covers.
#![allow(clippy::expect_used)]

#[path = "../../c2-3ds/src/pack_info.rs"]
#[allow(dead_code)]
mod pack_info;
#[path = "../../c2-3ds/src/rules.rs"]
#[allow(dead_code)]
mod rules;
mod weapon_fixtures;
mod weapon_harness;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use c2_mods::standalone::{add_on_sources, build, Ambients, Built, Options};
use weapon_fixtures::*;
use weapon_harness::*;

const NONE: &[(&str, &str)] = &[];

fn base(root: &Path) -> PathBuf {
    game(
        root,
        "base",
        1,
        &[
            gun("Pistol", "pistol.car", NONE),
            gun("Rifle", "rifle.car", NONE),
        ],
        2,
        &[("pistol.car", 2, 2), ("rifle.car", 3, 3)],
    )
}

/// A standalone with one weapon and one animal (what marks the combined
/// game).
fn kings(root: &Path) -> PathBuf {
    let dir = game(
        root,
        "kings",
        1,
        &[gun("Camo Pistol", "camo.car", NONE)],
        1,
        &[("camo.car", 4, 4)],
    );
    for (file, from, to) in [
        (
            "HUNTDAT/_RES.TXT",
            "ai = 0\n}\n}\n",
            "ai = 0\n}\n{\n name = 'Hadro'\n file = 'hadro.car'\n ai = 10\n spawninfo {\n  \
             spawngroup = 0\n }\n}\n}\n",
        ),
        (
            "HUNTDAT/_MENU.TXT",
            "characters {\n}\n",
            "characters {\n{\n name = 'Hadro'\n ai = 10\n}\n}\n",
        ),
    ] {
        let text = std::fs::read_to_string(dir.join(file)).expect(file);
        assert!(text.contains(from), "{file}: {text}");
        write(&dir, file, text.replace(from, to).as_bytes());
    }
    write(&dir, "HUNTDAT/hadro.car", &model(5, 1));
    dir
}

/// An add-on made for the base game: a third weapon.
fn speargun(root: &Path) -> PathBuf {
    game(
        root,
        "speargun",
        1,
        &[
            gun("Pistol", "pistol.car", NONE),
            gun("Rifle", "rifle.car", NONE),
            gun("Speargun", "spear.car", NONE),
        ],
        3,
        &[
            ("pistol.car", 2, 2),
            ("rifle.car", 3, 3),
            ("spear.car", 6, 6),
        ],
    )
}

fn options() -> Options {
    Options {
        ambients: Ambients::Tied,
        skip: vec![Default::default()],
        unlisted: Vec::new(),
    }
}

fn combine(root: &Path) -> (PathBuf, PathBuf, Built) {
    let (base, kings) = (base(root), kings(root));
    let out = root.join("combined");
    let built = build(std::slice::from_ref(&base), &[kings], &out, &options()).expect("combine");
    (base, out, built)
}

/// The pack's weapons in order: name and the model file it holds one for.
fn weapons(pack: &Path) -> Vec<(String, String)> {
    let p = open(pack);
    let mut out = Vec::new();
    for c in contexts(&p) {
        if c.index == out.len() {
            assert!(c.model.is_some(), "'{}' has no model", c.weapon);
            out.push((c.weapon, c.file.to_ascii_lowercase()));
        }
    }
    out
}

fn named(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(n, f)| (n.to_string(), f.to_string()))
        .collect()
}

const COMBINED: &[(&str, &str)] = &[
    ("Pistol", "pistol.car"),
    ("Rifle", "rifle.car"),
    ("Camo Pistol", "kings_camo.car"),
];

#[test]
fn a_mod_over_a_combined_game_is_refused_for_both_consoles() {
    let s = Scratch::new("cb-refuse");
    let (_, combined, _) = combine(&s.0);
    let addon = speargun(&s.0);
    let overlay = s.0.join("skin");
    write(&overlay, "HUNTDAT/WEAPONS/rifle.car", &model(7, 3));
    for (target, extra) in [
        ("o3ds", vec![]),
        ("n3ds", vec![]),
        ("wiiu", vec![]),
        ("o3ds", vec![OsStr::new("--overlay"), overlay.as_os_str()]),
    ] {
        let out = s.0.join(format!("refused-{target}-{}", extra.len()));
        let mut args: Vec<&OsStr> = vec![
            "--game".as_ref(),
            combined.as_os_str(),
            "--mod".as_ref(),
            addon.as_os_str(),
            "--target".as_ref(),
            target.as_ref(),
            "--out".as_ref(),
            out.as_os_str(),
        ];
        args.extend(extra);
        let (ok, text) = run(&args);
        assert!(!ok, "{target}: cooked a mod over a combined game:\n{text}");
        for part in ["combined from standalones", "`speargun`", "recipe build"] {
            assert!(text.contains(part), "{target}: no '{part}':\n{text}");
        }
        assert!(!out.exists(), "{target}: something was written");
    }
}

#[test]
fn a_combined_game_and_a_raw_overlay_cook_as_before() {
    let s = Scratch::new("cb-raw");
    let (_, combined, _) = combine(&s.0);
    let alone = s.0.join("alone.c2pk");
    cook(&combined, &[], &alone);
    assert_eq!(weapons(&alone), named(COMBINED));
    let overlay = s.0.join("skin");
    let skin = model(7, 3);
    write(&overlay, "HUNTDAT/WEAPONS/rifle.car", &skin);
    let out = s.0.join("overlaid.c2pk");
    cook(
        &combined,
        &["--overlay".as_ref(), overlay.as_os_str()],
        &out,
    );
    assert_eq!(weapons(&out), named(COMBINED));
    // Only the overlaid weapon's model (mesh and skin) changed.
    let (a, b) = (contexts(&open(&alone)), contexts(&open(&out)));
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a.model != b.model, a.index == 1, "'{}'", a.weapon);
    }
}

#[test]
fn a_mod_over_the_base_game_still_cooks() {
    let s = Scratch::new("cb-base");
    let base = base(&s.0);
    let addon = speargun(&s.0);
    let out = s.0.join("modded.c2pk");
    cook(&base, &["--mod".as_ref(), addon.as_os_str()], &out);
    assert_eq!(
        weapons(&out),
        named(&[
            ("Pistol", "pistol.car"),
            ("Rifle", "rifle.car"),
            ("Speargun", "spear.car"),
        ])
    );
}

#[test]
fn the_combines_own_add_on_merge_cooks_with_the_weapon_appended() {
    let s = Scratch::new("cb-recipe");
    let (_, combined, built) = combine(&s.0);
    let addon = speargun(&s.0);
    let vanilla = c2_mods::vanilla(std::slice::from_ref(&combined)).expect("combined");
    let source = c2_mods::load_mod(&vanilla, &addon).expect("add-on");
    let pack = add_on_sources(
        &combined,
        vec![source],
        &built,
        &options(),
        &Default::default(),
    )
    .expect("merge");
    let written = s.0.join("recipe-built");
    c2_mods::pack::materialize(&pack, &written).expect("write");
    let out = s.0.join("recipe.c2pk");
    cook(&written, &[], &out);
    let mut want = named(COMBINED);
    want.push(("Speargun".into(), "spear.car".into()));
    assert_eq!(weapons(&out), want);
}
