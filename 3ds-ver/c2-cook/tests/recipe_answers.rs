//! `c2-cook --recipe` applies the recipe's weapon restrictions and species
//! answers as `c2-pc recipe build` does, instead of dropping them.
//! Synthetic games.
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

/// Cooks `game` with the recipe text `body` (after `[recipe]`); the
/// result of the run and what it said.
fn cook_recipe(s: &Scratch, game: &Path, name: &str, body: &str) -> (bool, String, PathBuf) {
    let recipe = s.0.join(format!("{name}.toml"));
    std::fs::write(&recipe, format!("[recipe]\nid = \"{name}\"\n{body}")).expect("recipe");
    let out = s.0.join(format!("{name}.c2pk"));
    let args: [&OsStr; 8] = [
        "--game".as_ref(),
        game.as_os_str(),
        "--recipe".as_ref(),
        recipe.as_os_str(),
        "--target".as_ref(),
        "o3ds".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ];
    let (ok, text) = run(&args);
    (ok, text, out)
}

#[test]
fn a_weapon_restriction_is_applied_and_a_wrong_name_stops_the_cook() {
    let s = Scratch::new("cook-restrictions");
    let g = base(&s.0);
    let (ok, text, out) = cook_recipe(
        &s,
        &g,
        "restrict",
        "[[settings.weapon_restrictions]]\nname = \"Rifle\"\nallow_tranq = false\n",
    );
    assert!(ok, "{text}");
    let res = open(&out).vfs.read("HUNTDAT/_RES.TXT").expect("_RES.TXT");
    assert!(
        String::from_utf8_lossy(&res).contains("c2rs_allow_tranq"),
        "the restriction did not reach the pack"
    );
    let (ok, text, _) = cook_recipe(
        &s,
        &g,
        "misspelt",
        "[[settings.weapon_restrictions]]\nname = \"Railgun\"\nallow_tranq = false\n",
    );
    assert!(!ok && text.contains("no such weapon"), "{text}");
}

#[test]
fn species_answers_are_checked_as_a_build_checks_them() {
    let s = Scratch::new("cook-species");
    let g = base(&s.0);
    let (ok, text, _) = cook_recipe(
        &s,
        &g,
        "rarity",
        "[[settings.species.rarity]]\nspecies = \"x\"\n[settings.species.rarity.weights]\na = 10\n",
    );
    assert!(!ok && text.contains("must total 100"), "{text}");
}

/// The original game's folder (the parent of `HUNTDAT`): `C2_ORIGINAL_HUNTDAT`
/// as the PC tests read it, else the local reference copy.
fn original_game() -> Option<PathBuf> {
    let huntdat = std::env::var_os("C2_ORIGINAL_HUNTDAT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../source/c2-original/HUNTDAT")
        });
    let game = huntdat.parent()?.to_path_buf();
    huntdat.join("_RES.TXT").is_file().then_some(game)
}

/// The `key = value` of the first `key` after `name = '<name>'` in `res`.
fn value_after(res: &str, name: &str, key: &str) -> Option<String> {
    let at = res.find(&format!("name = '{name}'"))?;
    res[at..].lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_string())
    })
}

#[test]
fn species_score_and_radar_answers_reach_the_cooked_game() {
    let Some(game) = original_game() else {
        eprintln!("skipped: no original game (set C2_ORIGINAL_HUNTDAT to its HUNTDAT)");
        return;
    };
    let s = Scratch::new("cook-answers");
    let (ok, text, out) = cook_recipe(
        &s,
        &game,
        "answers",
        "[[settings.species.score]]\nspecies = \"base:menu:t-rex\"\ntarget = 99\n\
         [[settings.species.radar]]\nid = \"base:tirex.car\"\ndot = \"#112233\"\n",
    );
    assert!(ok, "{text}");
    assert!(!text.contains("no such species"), "{text}");
    let res = open(&out).vfs.read("HUNTDAT/_RES.TXT").expect("_RES.TXT");
    let res = String::from_utf8_lossy(&res);
    // T-Rex is 25 in the original game; the answer is its score as played.
    assert_eq!(
        value_after(&res, "T-Rex", "basescore").as_deref(),
        Some("99")
    );
    for (key, v) in [
        ("radarDotR", "17"),
        ("radarDotG", "34"),
        ("radarDotB", "51"),
    ] {
        assert_eq!(value_after(&res, "T-Rex", key).as_deref(), Some(v), "{key}");
    }
}
