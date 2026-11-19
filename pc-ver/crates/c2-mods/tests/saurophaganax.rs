//! Which copy an add-on that ships one per game uses
//! (docs/SPECIES-VARIANTS.md P0b, F11, D35): the Saurophaganax's `C+/` and
//! `C2/` folders, its `ME_Res/` entry, a `HunterModel/` and `Variants/`
//! with alternate models and pictures. Synthetic files in the real add-on's
//! layout, with different bytes per copy so the winner shows.
//!
//! What each base uses, from the add-on's own evidence (§8.6): the `C+`
//! copy is for Carnivores+, another game (its menu pictures are 733x208;
//! Carnivores 2's and the Modder's Edition's are 357x208), so it is never
//! used. The model, calls, pictures and text come from `C2/` on both
//! supported bases. The entry is `C2/`'s on the original game's data and
//! `ME_Res/`'s (the Modder's Edition's keys and animation indices) on a
//! Modder's Edition base. The download folder and the folder with the
//! copies read the same.
//!
//! Baseline before this correction (`b2dd1ef`), kept for review:
//!
//! | Read from | Model, picture, entry | `ME_Res/` |
//! |---|---|---|
//! | Download folder (one loose add-on) | `C+` (first in path order), on either base | Not taken |
//! | Folder with the copies (a collection of 5) | `C2` (loaded after `C+`), on either base | Left out: no model of its own |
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
    let (plus, c2) = (entry(257), entry(258));
    // As the real `ME_Res/` entry: the Modder's Edition's keys, its own
    // animation indices (those of the Modder's Edition's T-Rex).
    let me = "{\n name = 'Saurophaganax'\n file = 'phaganax4.car'\n ai = 18\n health = 1024\n\
 basescore = 25\n runspd = 1.70\n runAnim = 0\n walkAnim = 1\n roarAnim = 2\n\
deathtype{\n dieAnim = 8\n}\n waterLevel = 560\n}\n"
        .to_string();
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

/// A Modder's Edition base: its T-Rex with spawn tables and animation
/// keys (the slot the add-on's menu files name).
const MEE_RES: &str = "spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n\
characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'T-Rex'\n file = 'tirex_tt.car'\n ai = 18\n callNo = 0\n\
overwrite char0 {\n  spawninfo {\n   spawngroup = 0\n   spawnratio = 1\n  }\n }\n\
 health = 1024\n runAnim = 0\n walkAnim = 1\n}\n}\n";

fn mee_base() -> PathBuf {
    let base = tmp("mee-base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", MEE_RES.as_bytes()),
            ("HUNTDAT/TIREX_TT.CAR", b"base rex"),
            ("HUNTDAT/MENU/PICS/DINO1.TGA", b"base picture"),
        ],
    );
    base
}

struct Built {
    model: Vec<u8>,
    /// The base's slot-9 menu picture (`MENU/PICS/DINO9.TGA`).
    dino9: Option<Vec<u8>>,
    /// Every file's bytes, to find where a copy's picture went (a Modder's
    /// Edition base gives the animal a slot of its own).
    files: Vec<Vec<u8>>,
    health: Option<String>,
    /// A key only the `ME_Res/` entry has.
    water_level: bool,
    variant_model: bool,
    notes: Vec<String>,
}

impl Built {
    fn has(&self, bytes: &[u8]) -> bool {
        self.files.iter().any(|f| f == bytes)
    }
}

fn built(base: &Path, mods: Vec<c2_mods::ModSource>) -> Built {
    let notes = mods.iter().flat_map(|m| m.notes.clone()).collect();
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
    let paths: Vec<String> = pack.vfs.files().map(|(p, _)| p.to_string()).collect();
    Built {
        model: pack.vfs.read("HUNTDAT/PHAGANAX4.CAR").expect("model"),
        dino9: pack.vfs.read("HUNTDAT/MENU/PICS/DINO9.TGA").ok(),
        files: paths.iter().filter_map(|p| pack.vfs.read(p).ok()).collect(),
        health: sauro
            .as_ref()
            .and_then(|b| b.get(&["health"]).map(str::to_string)),
        water_level: sauro.is_some_and(|b| b.get(&["waterLevel"]).is_some()),
        variant_model: pack.vfs.resolve("HUNTDAT/SaurianTarget.car").is_some(),
        notes,
    }
}

/// The add-on read from `dir` as the launcher and `--mod` would: each
/// add-on `expand_addons` finds there.
fn read(base: &Path, dir: &Path) -> Built {
    let v = vanilla(std::slice::from_ref(&base.to_path_buf())).expect("vanilla");
    let mods: Vec<_> = expand_addons(dir)
        .iter()
        .map(|c| load_mod(&v, c).expect("load"))
        .collect();
    built(base, mods)
}

/// What both supported bases share: the `C2/` copy's files, never `C+/`'s.
fn uses_the_c2_copy(b: &Built) {
    assert_eq!(b.model, b"model C2");
    assert!(b.has(b"picture C2"), "C2 menu picture");
    assert!(!b.has(b"picture C+"), "no Carnivores+ picture");
    assert!(!b.has(b"model C+"));
    assert!(
        b.notes.iter().any(|n| n.contains("for Carnivores+")),
        "{:?}",
        b.notes
    );
    // Alternate models are still added as new files, with no entry.
    assert!(b.variant_model);
}

#[test]
fn the_download_and_inner_folders_are_one_add_on() {
    let (_, download) = fixture();
    let inner = download.join("Saurophaganax");
    assert_eq!(expand_addons(&download), vec![download.clone()]);
    // Before: a collection of five (C+, C2, HunterModel, ME_Res, Variants).
    assert_eq!(expand_addons(&inner), vec![inner.clone()]);
}

#[test]
fn on_the_original_games_data_the_c2_copy_and_entry_are_used() {
    let (base, download) = fixture();
    for dir in [download.clone(), download.join("Saurophaganax")] {
        let b = read(&base, &dir);
        uses_the_c2_copy(&b);
        // C2/'s entry; ME_Res/'s is for the other engine.
        assert_eq!(b.health.as_deref(), Some("258"), "{}", dir.display());
        assert!(!b.water_level);
        // It takes over the slot its menu files name (the T-Rex's).
        assert_eq!(b.dino9.as_deref(), Some(&b"picture C2"[..]));
    }
}

#[test]
fn on_a_modders_edition_base_me_res_is_the_entry_with_the_c2_files() {
    let (_, download) = fixture();
    let base = mee_base();
    for dir in [download.clone(), download.join("Saurophaganax")] {
        let b = read(&base, &dir);
        uses_the_c2_copy(&b);
        assert_eq!(b.health.as_deref(), Some("1024"), "{}", dir.display());
        assert!(b.water_level, "ME_Res/'s own keys");
        assert!(
            !b.notes.iter().any(|n| n.contains("no animation keys")),
            "its own animation keys, none copied: {:?}",
            b.notes
        );
    }
}
