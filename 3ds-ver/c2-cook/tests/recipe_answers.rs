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
