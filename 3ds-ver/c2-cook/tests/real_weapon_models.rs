//! Real-game weapon model parity (local assets, never in the repository).
//! Cooks each game for the Old and New 3DS and compares, for every area, time
//! of day and pick, the model the 3DS would load with the one cooked from the
//! file the hunt's rules name; with an older cooker, its pack too.
//!
//! Not run by `cargo test`: it needs your games and several GB of disk.
//!
//!     C2_SOURCE_DIR=<source> C2_PARITY_DIR=<work> \
//!     [C2_COOK_BIN_BEFORE=<old c2-cook>] [C2_PARITY_GAMES=name=dir:...] \
//!     [C2_PARITY_ONLY=name,...] [C2_PARITY_TARGETS=o3ds,n3ds] \
//!     cargo test --release -p c2-cook --test real_weapon_models -- --ignored --nocapture
#![allow(clippy::expect_used)]

#[path = "../../c2-3ds/src/pack_info.rs"]
#[allow(dead_code)]
mod pack_info;
#[path = "../../c2-3ds/src/rules.rs"]
#[allow(dead_code)]
mod rules;
mod weapon_fixtures;
mod weapon_harness;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use c2_mods::standalone::{add_on_sources, build, Ambients, Options};
use weapon_harness::*;

/// The folder under `dir` that holds `HUNTDAT/_RES.TXT`.
fn game_root(dir: &Path) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if c2_mods::pack::find_path(&d, "HUNTDAT/_RES.TXT").is_some() {
            return Some(d);
        }
        let mut subs: Vec<PathBuf> = std::fs::read_dir(&d)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subs.sort();
        stack.extend(subs.into_iter().rev());
    }
    None
}

/// `games` combined over `bases` into `out`, with `addon` over them, as
/// `c2-pc recipe build` does it. An add-on merged over the written folder
/// instead would take its weapons by number, over another game's.
fn combine(bases: &[PathBuf], games: &[PathBuf], addon: Option<&Path>, out: &Path) {
    let options = Options {
        ambients: Ambients::Tied,
        skip: vec![Default::default(); games.len()],
        unlisted: Vec::new(),
    };
    let Some(addon) = addon else {
        build(bases, games, out, &options).expect("combine");
        return;
    };
    let under = out.with_extension("combined");
    let _ = std::fs::remove_dir_all(&under);
    let built = build(bases, games, &under, &options).expect("combine");
    let vanilla = c2_mods::vanilla(std::slice::from_ref(&under)).expect("combined");
    let source = c2_mods::load_mod(&vanilla, addon).expect("add-on");
    let pack =
        add_on_sources(&under, vec![source], &built, &options, &Default::default()).expect("merge");
    // `under` stays: the written game can link to its files.
    c2_mods::pack::materialize(&pack, out).expect("write");
}

/// The games to check: name and folder.
fn games(source: &Path, work: &Path) -> Vec<(String, PathBuf)> {
    let base = source.join("c2-original");
    let fk = game_root(&source.join("mods-extracted/fallen-kings"));
    let gr = game_root(&source.join("mods-extracted/genesis-redux"));
    let tri = game_root(&source.join("mods-extracted/triassic-mee"));
    let dg = game_root(&source.join("addons-extracted/Carnivores_Dangergrounds_patch_1"));
    // The Modder's Edition overlay, and the add-on made for it (without the
    // overlay, four of the base's weapons then name files the game lacks).
    let me = source.join("mods-extracted/modders-edition");
    let overlay = Some(me.join("Carnivores Modders Edition 1.1.1/Carnivores 2"))
        .filter(|d| d.join("HUNTDAT").exists());
    let mad2 = Some(me.join("Map Ambient Demo 2")).filter(|d| d.exists());
    let only = std::env::var("C2_PARITY_ONLY").ok();
    let wanted = |n: &str| only.as_ref().is_none_or(|o| o.split(',').any(|w| w == n));
    let mut out = Vec::new();
    for (name, dir) in [
        ("fk-alone", &fk),
        ("triassic-alone", &tri),
        ("dangergrounds-alone", &dg),
    ] {
        match dir {
            Some(d) if wanted(name) => out.push((name.to_string(), d.clone())),
            None if wanted(name) => println!("MISSING SOURCE: {name}"),
            _ => {}
        }
    }
    let plain = [&Some(base.clone())];
    let modded = [&Some(base.clone()), &overlay];
    // Name, the base layers, the standalones in order, an add-on over them.
    type Combo<'a> = (
        &'a str,
        &'a [&'a Option<PathBuf>],
        &'a [&'a Option<PathBuf>],
        Option<&'a Option<PathBuf>>,
    );
    let combos: [Combo; 14] = [
        ("base-fk", &plain, &[&fk], None),
        ("base-fk-gr", &plain, &[&fk, &gr], None),
        ("base-gr-fk", &plain, &[&gr, &fk], None),
        ("base-tri", &plain, &[&tri], None),
        ("base-fk-tri", &plain, &[&fk, &tri], None),
        ("base-tri-fk", &plain, &[&tri, &fk], None),
        ("base-dangergrounds", &plain, &[&dg], None),
        ("base-me-fk-gr", &modded, &[&fk, &gr], None),
        ("base-me-gr-fk", &modded, &[&gr, &fk], None),
        ("base-fk-gr-mad2", &plain, &[&fk, &gr], Some(&mad2)),
        ("base-gr-fk-mad2", &plain, &[&gr, &fk], Some(&mad2)),
        ("base-me-fk-gr-mad2", &modded, &[&fk, &gr], Some(&mad2)),
        ("base-me-gr-fk-mad2", &modded, &[&gr, &fk], Some(&mad2)),
        ("base-fk-triaddon", &plain, &[&fk], Some(&tri)),
    ];
    for (name, bases, list, addon) in combos {
        if !wanted(name) {
            continue;
        }
        let all = |l: &[&Option<PathBuf>]| l.iter().map(|d| (*d).clone()).collect();
        let bases: Option<Vec<PathBuf>> = all(bases);
        let list: Option<Vec<PathBuf>> = all(list);
        let addon = addon.map(Option::as_deref);
        let (Some(bases), Some(list)) = (bases.filter(|_| base.join("HUNTDAT").exists()), list)
        else {
            println!("MISSING SOURCE: {name}");
            continue;
        };
        if addon == Some(None) {
            println!("MISSING SOURCE: {name}");
            continue;
        }
        let dir = work.join(name);
        let _ = std::fs::remove_dir_all(&dir);
        combine(&bases, &list, addon.flatten(), &dir);
        out.push((name.to_string(), dir));
    }
    for g in std::env::var("C2_PARITY_GAMES")
        .unwrap_or_default()
        .split(':')
        .filter(|g| !g.is_empty())
    {
        let (name, dir) = g.split_once('=').expect("C2_PARITY_GAMES: name=dir");
        if wanted(name) {
            out.push((name.to_string(), dir.into()));
        }
    }
    out
}

/// A pack's `--plan` as `bin` prints it, without its first line (the path).
fn plan(bin: &Path, pack: &Path) -> Vec<String> {
    let (ok, text) = run_with(bin, &["--plan".as_ref(), pack.as_os_str()]);
    assert!(ok, "--plan:\n{text}");
    text.lines().skip(1).map(str::to_string).collect()
}

/// The contexts of `pack` that differ, by how.
fn mismatches(all: &[Context], want: &BTreeMap<String, Held>) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for c in all {
        if let Some(how) = difference(c, want) {
            *out.entry(how).or_default() += 1;
        }
    }
    out
}

fn size(p: &Path) -> f64 {
    std::fs::metadata(p).expect("pack").len() as f64 / 1048576.0
}

#[test]
#[ignore = "needs local games: C2_SOURCE_DIR and C2_PARITY_DIR"]
fn every_hunt_of_every_local_game_loads_its_weapons_models() {
    let var = |n: &str| PathBuf::from(std::env::var_os(n).expect(n));
    let (source, work) = (var("C2_SOURCE_DIR"), var("C2_PARITY_DIR"));
    let before = std::env::var_os("C2_COOK_BIN_BEFORE").map(PathBuf::from);
    let targets = std::env::var("C2_PARITY_TARGETS").unwrap_or_else(|_| "o3ds,n3ds".into());
    std::fs::create_dir_all(&work).expect("work");
    let games = games(&source, &work);
    assert!(!games.is_empty(), "no games");
    let mut wrong = 0;
    for (name, dir) in &games {
        for target in targets.split(',') {
            let out = work.join(format!("{name}-{target}.c2pk"));
            let log = cook_for(target, dir, &[], &out);
            let pack = open(&out);
            let all = contexts(&pack);
            let files: BTreeSet<String> = all.iter().map(|c| c.file.clone()).collect();
            let scratch = work.join(format!("ref-{name}-{target}"));
            let _ = std::fs::remove_dir_all(&scratch);
            let want = reference(target, &scratch, &[dir], &files);
            let now = mismatches(&all, &want);
            let absent: BTreeSet<&str> = all
                .iter()
                .filter(|c| !want.contains_key(&pack_info::weapon_key(&c.file)))
                .map(|c| c.file.as_str())
                .collect();
            // A hunt without its file has no model to be right about.
            let supported = all
                .iter()
                .filter(|c| want.contains_key(&pack_info::weapon_key(&c.file)))
                .count();
            wrong += now.values().sum::<usize>();
            println!(
                "== {name} {target}: {} weapons, {} areas, {} contexts ({supported} with a model \
                 in the game), {} model files named, {} absent from the game {absent:?}",
                all.iter().map(|c| c.index + 1).max().unwrap_or(0),
                pack.info
                    .areas
                    .iter()
                    .filter(|a| a.starts_with("AREA"))
                    .count(),
                all.len(),
                files.len(),
                absent.len()
            );
            println!("   after: {} differ {now:?}", now.values().sum::<usize>());
            let extra: Vec<&(u32, Vec<u8>)> = pack
                .entries
                .iter()
                .filter(|(n, _)| n.contains("WALT"))
                .map(|(_, e)| e)
                .collect();
            let own: BTreeSet<u32> = pack
                .entries
                .iter()
                .filter(|(n, _)| !n.contains("WALT"))
                .map(|(_, e)| e.0)
                .collect();
            let stored: BTreeMap<u32, usize> = extra
                .iter()
                .filter(|e| !own.contains(&e.0))
                .map(|e| (e.0, e.1.len()))
                .collect();
            println!(
                "   other models {}, extra entries {}, their bytes {:.1} MiB, stored {:.1} MiB; \
                 pack {:.1} MiB",
                pack.info.weapon_alts.len(),
                extra.len(),
                extra.iter().map(|e| e.1.len()).sum::<usize>() as f64 / 1048576.0,
                stored.values().sum::<usize>() as f64 / 1048576.0,
                size(&out)
            );
            // What each hunt's weapon is charged, against the weapon's own
            // figures (all an older pack charges).
            let mut delta = [(0i64, 0i64); 2];
            let mut dearer = 0;
            let mut largest = (0, 0);
            for c in &all {
                let scope = pack.info.weapon_scope(c.index, &c.file);
                let own = format!("wpn{}", c.index);
                let now = (pack.info.cost(&scope), pack.info.heap(&scope));
                let was = (pack.info.cost(&own), pack.info.heap(&own));
                for (d, v) in delta
                    .iter_mut()
                    .zip([now.0 as i64 - was.0 as i64, now.1 as i64 - was.1 as i64])
                {
                    *d = (d.0.min(v), d.1.max(v));
                }
                dearer += usize::from(now.0 > was.0 || now.1 > was.1);
                largest = (largest.0.max(now.0), largest.1.max(now.1));
            }
            println!(
                "   weapon charge against its own figures: linear {:?} KiB, heap {:?} KiB, {dearer} \
                 contexts dearer; costliest weapon linear {} heap {} KiB",
                delta[0], delta[1], largest.0, largest.1
            );
            for line in log.lines().filter(|l| l.contains("weapon '")) {
                println!("   {}", line.trim());
            }
            if let Some(bin) = &before {
                let old_out = work.join(format!("{name}-{target}.before.c2pk"));
                cook_with(bin, target, dir, &[], &old_out);
                let old = open(&old_out);
                let was = mismatches(&contexts(&old), &want);
                println!("   before: {} differ {was:?}", was.values().sum::<usize>());
                // Everything but the new entries and lines is as it was.
                let changed: Vec<&String> = old
                    .entries
                    .iter()
                    .filter(|(n, e)| {
                        n.as_str() != "C2RS/INFO.TXT"
                            && pack.entries.get(*n).map(|x| &x.1) != Some(&e.1)
                    })
                    .map(|(n, _)| n)
                    .collect();
                let info = |p: &Pack| -> BTreeSet<String> {
                    String::from_utf8_lossy(&p.entries["C2RS/INFO.TXT"].1)
                        .lines()
                        .map(str::to_string)
                        .collect()
                };
                let (a, b) = (info(&old), info(&pack));
                let dropped: Vec<&String> = a.difference(&b).collect();
                println!(
                    "   against before: {} entries changed or gone {changed:?}, INFO lines \
                     changed or gone {dropped:?}, added {}; pack {:.1} -> {:.1} MiB{}",
                    changed.len(),
                    b.difference(&a).count(),
                    size(&old_out),
                    size(&out),
                    if std::fs::read(&old_out).ok() == std::fs::read(&out).ok() {
                        " (identical bytes)"
                    } else {
                        ""
                    }
                );
                let (p0, p1) = (plan(bin, &old_out), plan(&cooker(), &out));
                let differ: Vec<(&String, &String)> =
                    p0.iter().zip(&p1).filter(|(a, b)| a != b).collect();
                let refused =
                    |p: &[String]| p.iter().filter(|l| l.contains("DOES NOT FIT")).count();
                println!(
                    "   memory plan: {} of {} lines differ, refused {} -> {}",
                    differ.len() + p0.len().abs_diff(p1.len()),
                    p1.len(),
                    refused(&p0),
                    refused(&p1)
                );
                for (a, b) in differ.iter().take(4) {
                    println!("     - {}\n     + {}", a.trim(), b.trim());
                }
                let _ = std::fs::remove_file(&old_out);
            }
            let _ = std::fs::remove_dir_all(&scratch);
        }
    }
    assert_eq!(wrong, 0, "contexts that load another model, or none");
}
