//! The PC build, which the Android package copies, writes the content
//! fingerprint the console builds of the same recipe do
//! (`c2_mods::fingerprint`; the cooker's side is its `tests/fingerprint.rs`).
//! Synthetic game.

use std::path::{Path, PathBuf};

use c2_formats::net::{PackIdentity, INFO_PATH};

use crate::mods_cli::build_recipe;

#[path = "../../../../3ds-ver/c2-cook/tests/fingerprint_fixture/mod.rs"]
mod fingerprint_fixture;
#[path = "../../../../3ds-ver/c2-cook/tests/weapon_fixtures/mod.rs"]
mod weapon_fixtures;

use fingerprint_fixture::{fixture, Fixture, EXPECTED};
use weapon_fixtures::Scratch;

fn build(f: &Fixture, bases: &[PathBuf], balance: Option<&Path>, out: &Path) -> PackIdentity {
    build_recipe(&f.recipe, bases, &[], balance, out, true, &[], false, None)
        .unwrap_or_else(|e| panic!("building {}: {e:#}", out.display()));
    identity(out)
}

fn identity(out: &Path) -> PackIdentity {
    let info = std::fs::read_to_string(out.join(INFO_PATH)).expect("INFO.TXT");
    PackIdentity::parse(&info).expect("an identity")
}

fn computed(game: &Path) -> String {
    let vfs = c2_mods::vanilla(&[game.to_path_buf()]).expect("game");
    c2_mods::fingerprint::compute(&vfs)
        .expect("fingerprint")
        .to_string()
}

#[test]
fn the_pc_and_android_builds_have_the_pinned_fingerprint() {
    let s = Scratch::new("pc-fingerprint");
    let f = fixture(&s.0);
    let pc = s.0.join("pc");
    let plain = build(&f, std::slice::from_ref(&f.game), None, &pc);
    assert_eq!(plain.fingerprint.to_string(), EXPECTED);
    assert_eq!(plain.protocol, c2_formats::net::PROTOCOL_VERSION);
    // The built folder read back, as `c2-cook` reads a combined instance's.
    assert_eq!(computed(&pc), EXPECTED);
    // The recipe's spawn group is part of it.
    let vfs = c2_mods::vanilla(std::slice::from_ref(&pc)).expect("game");
    let files = c2_mods::fingerprint::Files::read(&vfs).expect("files");
    assert_ne!(files.finish(None), plain.fingerprint);

    // Android: the phone's UI overlay over the same recipe, its balance file
    // beside the game or (from the command line) built in.
    let with_ui = [f.game.clone(), f.phone_ui.clone()];
    let android = s.0.join("android");
    assert_eq!(build(&f, &with_ui, None, &android), plain);
    assert!(android.join("HUNTDAT/MOBILE/phone-ui.txt").is_file());
    let balanced = s.0.join("balanced");
    assert_eq!(build(&f, &with_ui, Some(&f.balance), &balanced), plain);
    let menu = |d: &Path| std::fs::read(d.join("HUNTDAT/_MENU.TXT")).expect("menu");
    assert_ne!(menu(&balanced), menu(&pc), "the balance was applied");

    // Another model is another modset.
    let model = f.game.join("HUNTDAT/stego_m.car");
    std::fs::write(model, weapon_fixtures::model(9, 3)).expect("model");
    let changed = build(
        &f,
        std::slice::from_ref(&f.game),
        None,
        &s.0.join("changed"),
    );
    assert_ne!(changed.fingerprint, plain.fingerprint);
}
