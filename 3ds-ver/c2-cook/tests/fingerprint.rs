//! The Wii U, New 3DS and Old 3DS builds of one recipe carry the content
//! fingerprint the PC build does (`c2_mods::fingerprint`). Synthetic game.
#![allow(clippy::expect_used)]

mod fingerprint_fixture;
mod weapon_fixtures;

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use c2_formats::net::PackIdentity;
use c2_vfs::{PackBackend, Vfs};
use fingerprint_fixture::{fixture, Fixture, EXPECTED};
use weapon_fixtures::Scratch;

/// Cooks the fixture's recipe and reads the identity out of the result.
fn cooked(f: &Fixture, target: &str, extra: &[&OsStr], out: &Path) -> PackIdentity {
    let run = Command::new(env!("CARGO_BIN_EXE_c2-cook"))
        .arg("--game")
        .arg(&f.game)
        .arg("--recipe")
        .arg(&f.recipe)
        .args(["--target", target])
        .arg("--out")
        .arg(out)
        .args(extra)
        .output()
        .expect("c2-cook");
    let text = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{target}: {text}");
    let info = if target == "wiiu" {
        std::fs::read(out.join("INFO.TXT")).expect("INFO.TXT")
    } else {
        let mut vfs = Vfs::new();
        vfs.push("pack", Box::new(PackBackend::open(out).expect("pack")));
        vfs.read(c2_formats::net::INFO_PATH).expect("INFO.TXT")
    };
    PackIdentity::parse(&String::from_utf8_lossy(&info)).expect("an identity")
}

#[test]
fn every_console_build_has_the_pc_builds_fingerprint() {
    let s = Scratch::new("fingerprint");
    let f = fixture(&s.0);
    let expected =
        PackIdentity::new(c2_formats::net::Fingerprint::parse(EXPECTED).expect("EXPECTED"));
    // What a platform or a player adds does not change it: a phone UI
    // overlay, a balance file, the survival switch.
    let added: [&OsStr; 5] = [
        "--overlay".as_ref(),
        f.phone_ui.as_os_str(),
        "--balance".as_ref(),
        f.balance.as_os_str(),
        "--offer-survival".as_ref(),
    ];
    for (target, out) in [("wiiu", "wiiu"), ("n3ds", "n.c2pk"), ("o3ds", "o.c2pk")] {
        assert_eq!(
            cooked(&f, target, &[], &s.0.join(out)),
            expected,
            "{target}"
        );
        assert_eq!(
            cooked(&f, target, &added, &s.0.join(format!("added-{out}"))),
            expected,
            "{target} with additions"
        );
    }
}
