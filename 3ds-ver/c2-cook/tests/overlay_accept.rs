//! `--accept-overlay` through the cooker binary: a recipe's pinned overlay
//! that differs is cooked only when accepted, for both consoles, whatever
//! `--accept-base` says. Synthetic games.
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
use std::path::Path;

use weapon_fixtures::*;
use weapon_harness::*;

const NONE: &[(&str, &str)] = &[];

/// The base game, and another copy of it standing for the overlay.
fn base(root: &Path, name: &str) -> std::path::PathBuf {
    game(
        root,
        name,
        1,
        &[
            gun("Pistol", "pistol.car", NONE),
            gun("Rifle", "rifle.car", NONE),
        ],
        2,
        &[("pistol.car", 2, 2), ("rifle.car", 3, 3)],
    )
}

#[test]
fn a_differing_pinned_overlay_is_cooked_only_when_accepted() {
    let s = Scratch::new("overlay-accept");
    let (base_dir, overlay) = (base(&s.0, "base"), base(&s.0, "release"));
    const RIFLE: &str = "HUNTDAT/WEAPONS/rifle.car";
    let pin = |p: &str| {
        let data = std::fs::read(overlay.join(p)).expect(p);
        format!("\"{p}\" = \"{}\"\n", c2_mods::recipe::sha256(&data))
    };
    let recipe = format!(
        "[recipe]\nid = \"over\"\n\n[[overlays]]\nid = \"me\"\n\n[overlays.files]\n{}{}",
        pin("HUNTDAT/_RES.TXT"),
        pin(RIFLE)
    );
    write(&s.0, "over.toml", recipe.as_bytes());
    let recipe = s.0.join("over.toml");
    // The player's copy differs from the pinned one.
    write(&overlay, RIFLE, &model(7, 3));
    let given = format!("me={}", overlay.display());
    let args: [&OsStr; 4] = [
        "--recipe".as_ref(),
        recipe.as_os_str(),
        "--mods".as_ref(),
        given.as_ref(),
    ];
    for target in ["o3ds", "wiiu"] {
        for extra in [vec![], vec![OsStr::new("--accept-base")]] {
            let out = s.0.join(format!("refused-{target}-{}", extra.len()));
            let mut all: Vec<&OsStr> = vec![
                "--game".as_ref(),
                base_dir.as_os_str(),
                "--target".as_ref(),
                target.as_ref(),
                "--out".as_ref(),
                out.as_os_str(),
            ];
            all.extend(args);
            all.extend(extra);
            let (ok, text) = run(&all);
            assert!(!ok, "{target}: cooked a differing overlay:\n{text}");
            for part in ["different HUNTDAT/WEAPONS/rifle.car", "--accept-overlay me"] {
                assert!(text.contains(part), "{target}: no '{part}':\n{text}");
            }
            assert!(!out.exists(), "{target}: something was written");
        }
    }
    let (plain, accepted) = (s.0.join("plain.c2pk"), s.0.join("accepted.c2pk"));
    cook(&base_dir, &[], &plain);
    let mut extra = args.to_vec();
    extra.extend(["--accept-overlay".as_ref(), OsStr::new("me")]);
    let text = cook(&base_dir, &extra, &accepted);
    assert!(text.contains("used anyway (--accept-overlay me)"), "{text}");
    // Only the overlay's changed weapon model is different.
    let (a, b) = (contexts(&open(&plain)), contexts(&open(&accepted)));
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a.model != b.model, a.index == 1, "'{}'", a.weapon);
    }
}
