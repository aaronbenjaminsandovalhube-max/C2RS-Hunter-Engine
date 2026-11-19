//! Characterization of today's copy precedence for an add-on that ships a
//! copy per game (docs/SPECIES-VARIANTS.md P0b, F11): `C+/` and `C2/`
//! folders, an `ME_Res/` entry, a `HunterModel/` and `Variants/` with
//! alternate models and pictures. Synthetic files in the real add-on's
//! layout, with different bytes per copy so the winner shows.
//!
//! These pin the current behaviour; they are not a statement that it is
//! right. Which copy wins depends on the folder the add-on is read from:
//!
//! - **Read as one loose add-on** (its download folder, which holds a
//!   single subfolder): the first match in sorted path order wins, so the
//!   `C+/` copy's model, picture and entry are used.
//! - **Read as a collection** (the folder with the copies): each copy is an
//!   add-on of its own, loaded in name order; `C2/` loads after `C+/` and
//!   wins every shared file and the shared entry. `ME_Res/` has no model of
//!   its own and is left out.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_mods::{build, expand_addons, load_mod, vanilla};

const BASE_RES: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'T-Rex'\n file = 'tirex.car'\n ai = 18\n health = 1024\n}\n}\n";

fn entry(health: u32) -> String {
    format!(
        "{{\n name = 'Saurophaganax'\n file = 'phaganax4.CAR'\n ai = 18\n health = {health}\n basescore = 25\n}}\n"
    )
}

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, d).expect("write");
    }
}

/// A fresh folder per call (tests run in parallel in one process).
fn tmp(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("c2-sauro-{}-{n}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// The base game, and the add-on's download folder (`SaurophaganaxV2/`
/// holding `Saurophaganax/`).
fn fixture() -> (PathBuf, PathBuf) {
    let base = tmp("base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE_RES.as_bytes()),
            ("HUNTDAT/TIREX.CAR", b"base rex"),
            ("HUNTDAT/MENU/PICS/DINO9.TGA", b"base picture"),
        ],
    );
    let download = tmp("download");
    let (plus, c2, me) = (entry(257), entry(258), entry(1024));
    write(
        &download.join("Saurophaganax"),
        &[
            ("C+/_Res.txt", plus.as_bytes()),
            ("C+/Phaganax4.car", b"model C+"),
            ("C+/Images/dino9.tga", b"picture C+"),
            ("C2/_Res.txt", c2.as_bytes()),
            ("C2/Phaganax4.car", b"model C2"),
            ("C2/Images/Dino9.tga", b"picture C2"),
            ("ME_Res/_Res.txt", me.as_bytes()),
            ("HunterModel/HUNTER2.car", b"hunter"),
            ("Variants/VariantA/SaurianTarget.car", b"variant A"),
            ("Variants/VariantA/Images/C2/Dino9.tga", b"picture A C2"),
            ("Variants/VariantA/Images/C+/DINO9.tga", b"picture A C+"),
            ("README.txt", b"Place everything inside HUNTDAT."),
        ],
    );
    (base, download)
}

struct Built {
    model: Vec<u8>,
    picture: Vec<u8>,
    health: Option<String>,
    variant_model: bool,
}

fn built(base: &Path, mods: Vec<c2_mods::ModSource>) -> Built {
    let pack = build(std::slice::from_ref(&base.to_path_buf()), mods).expect("build");
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
        &pack.vfs.read("HUNTDAT/_RES.TXT").expect("res"),
    ))
    .expect("parse");
    let sauro = res
        .section("characters")
        .and_then(|s| {
            s.blocks
                .iter()
                .find(|b| b.get(&["name"]) == Some("'Saurophaganax'"))
        })
        .cloned();
    Built {
        model: pack.vfs.read("HUNTDAT/PHAGANAX4.CAR").expect("model"),
        picture: pack
            .vfs
            .read("HUNTDAT/MENU/PICS/DINO9.TGA")
            .expect("picture"),
        health: sauro.and_then(|b| b.get(&["health"]).map(str::to_string)),
        variant_model: pack.vfs.resolve("HUNTDAT/SaurianTarget.car").is_some(),
    }
}

#[test]
fn read_as_one_loose_addon_the_carnivores_plus_copy_wins() {
    let (base, download) = fixture();
    // One subfolder: not a collection.
    assert_eq!(expand_addons(&download), vec![download.clone()]);
    let v = vanilla(std::slice::from_ref(&base)).expect("vanilla");
    let m = load_mod(&v, &download).expect("load");
    let b = built(&base, vec![m]);
    assert_eq!(b.model, b"model C+");
    assert_eq!(b.picture, b"picture C+");
    // The first `_Res.txt` in path order; `ME_Res/`'s entry is not taken.
    assert_eq!(b.health.as_deref(), Some("257"));
    // Alternate models are added as new files, with no entry.
    assert!(b.variant_model);
}

#[test]
fn read_as_a_collection_the_c2_copy_wins_and_me_res_is_left_out() {
    let (base, download) = fixture();
    let inner = download.join("Saurophaganax");
    let children = expand_addons(&inner);
    let names: Vec<String> = children
        .iter()
        .map(|c| c.file_name().expect("name").to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["C+", "C2", "HunterModel", "ME_Res", "Variants"]);
    let v = vanilla(std::slice::from_ref(&base)).expect("vanilla");
    let mods: Vec<_> = children
        .iter()
        .map(|c| load_mod(&v, c).expect("load"))
        .collect();
    let me_res = mods
        .iter()
        .find(|m| m.root.ends_with("ME_Res"))
        .expect("ME_Res");
    assert!(me_res.res_changes.is_empty());
    assert!(
        me_res
            .notes
            .iter()
            .any(|n| n.contains("in neither the game nor the add-on")),
        "{:?}",
        me_res.notes
    );
    let b = built(&base, mods);
    assert_eq!(b.model, b"model C2");
    assert_eq!(b.picture, b"picture C2");
    assert_eq!(b.health.as_deref(), Some("258"));
    assert!(b.variant_model);
}
