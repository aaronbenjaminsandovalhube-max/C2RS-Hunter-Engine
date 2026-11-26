//! D2 real-mod validation (local `source/` assets; reports when skipped).
//! Every kill of every animal of a standalone, on every map and time of day,
//! plays the same animation data in the combined game as in its own game.
//! Fallen Kings changes its hunter's model per map (six models); Triassic
//! MEE changes it on two maps.
#![allow(clippy::expect_used)]

mod common;

mod real_data;

use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::Tables;
use c2_formats::menu_txt::MenuData;
use c2_mods::standalone::{add_on_sources, build, Ambients, Options};
use common::hunter::*;
use common::*;

fn game_root(dir: &Path) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("huntdat")
                    && p.join("_RES.TXT").exists()
                {
                    return Some(d);
                }
                stack.push(p);
            }
        }
    }
    None
}

struct Paths {
    base: PathBuf,
    me: PathBuf,
    mad2: PathBuf,
    fk: PathBuf,
    gr: PathBuf,
    tri: PathBuf,
}

fn paths() -> Option<Paths> {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let me_dir = s.join("mods-extracted/modders-edition");
    let p = Paths {
        base: s.join("c2-original"),
        me: me_dir.join("Carnivores Modders Edition 1.1.1/Carnivores 2"),
        mad2: me_dir.join("Map Ambient Demo 2"),
        fk: game_root(&s.join("mods-extracted/fallen-kings"))?,
        gr: game_root(&s.join("mods-extracted/genesis-redux"))?,
        tri: s.join("mods-extracted/triassic-mee/Triassic MEE"),
    };
    (p.base.join("HUNTDAT").exists() && p.me.join("HUNTDAT").exists() && p.mad2.exists())
        .then_some(p)
}

fn res_of(root: &Path) -> c2_formats::res_txt::ResTxt {
    parse(&std::fs::read(root.join("HUNTDAT/_RES.TXT")).expect("read"))
}

/// Compares every animal of `games[i]` (all of them with a kill type)
/// against its own game; returns (cases, mismatches, cases with no kill in
/// the source).
fn compare(
    built: &c2_mods::standalone::Built,
    g: &Game,
    games: &[PathBuf],
    base: &Path,
) -> (usize, usize) {
    let (mut cases, mut bad) = (0, 0);
    let menu = MenuData::from_res(&parse(&g.pk.vfs.read("HUNTDAT/_MENU.TXT").expect("menu")));
    for (i, root) in games.iter().enumerate() {
        let src = res_of(root);
        let src_menu_path = if root.join("HUNTDAT/_MENU.TXT").exists() {
            root.join("HUNTDAT/_MENU.TXT")
        } else {
            root.join("HUNTDAT/_RES.TXT")
        };
        let src_menu = MenuData::from_res(&parse(&std::fs::read(src_menu_path).expect("menu")));
        let (n_areas, n_slots) = (src_menu.areas.len() as u32, src_menu.huntables.len());
        let placed = &built.games[i];
        let first = src_menu.huntables[0].name.to_ascii_lowercase();
        let slot0 = menu
            .huntables
            .iter()
            .position(|h| h.name.to_ascii_lowercase().starts_with(&first))
            .expect("first slot");
        let from = Bits::first(n_slots);
        let to = (0..n_slots).fold(Bits::NONE, |mut b, k| {
            b.set(slot0 + k);
            b
        });
        // A game ships over the base install: a model it lacks is the base's.
        let cars_src = Cars::new(|p| {
            [root.as_path(), base]
                .iter()
                .find_map(|d| c2_mods::pack::find_path(d, p))
                .and_then(|f| std::fs::read(f).ok())
        });
        let cars_out = Cars::new(|p| g.pk.vfs.read(p).ok());
        for k in 1..=n_areas {
            let a = placed
                .areas
                .iter()
                .find(|(s, _)| s.eq_ignore_ascii_case(&format!("area{k}")))
                .map(|(_, t)| t[4..].parse::<u32>().expect("number"))
                .expect("area kept");
            for time in 0..=2u8 {
                let t_src = Tables::read(&src, &hunt(k, time, from));
                let t_out = Tables::read(&g.res, &hunt(a, time, to));
                for (own, combined) in &placed.indices {
                    for which in ["hunterAnim", "hunterCarryAnim"] {
                        let want = kill_in(&t_src, &cars_src, *own, which);
                        let got = kill_in(&t_out, &cars_out, *combined, which);
                        if want.is_none() && got.is_none() {
                            continue;
                        }
                        cases += 1;
                        let same = want.as_ref().map(|k| &k.anim) == got.as_ref().map(|k| &k.anim);
                        if !same {
                            bad += 1;
                            eprintln!(
                                "MISMATCH game {i} char {own} area {k} time {time} {which}: {:?} vs {:?}",
                                want.map(|k| (k.model, k.anim.map(|a| a.0))),
                                got.map(|k| (k.model, k.anim.map(|a| a.0)))
                            );
                        }
                    }
                }
            }
        }
    }
    (cases, bad)
}

fn run(
    p: &Paths,
    tag: &str,
    overlay: bool,
    games: &[&PathBuf],
    addons: &[&PathBuf],
) -> (usize, usize) {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../(testing)/real-hunter-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&out);
    let mut bases = vec![p.base.clone()];
    if overlay {
        bases.push(p.me.clone());
    }
    let o = Options {
        ambients: Ambients::Tied,
        skip: vec![Default::default(); games.len()],
        unlisted: Vec::new(),
    };
    let games: Vec<PathBuf> = games.iter().map(|g| (*g).clone()).collect();
    let built = build(&bases, &games, &out, &o).expect("build");
    let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
    let sources = addons
        .iter()
        .map(|a| c2_mods::load_mod(&v, a).expect("load add-on"))
        .collect();
    let pk = add_on_sources(&out, sources, &built, &o, &Default::default()).expect("add-ons");
    let g = finish(pk);
    let r = compare(&built, &g, &games, &p.base);
    // Every hunter model a character names exists in the combined game.
    for b in &g.res.section("characters").expect("characters").blocks {
        if b.get(&["ai"]).map(c2_formats::res_txt::c_atoi) == Some(0) {
            let mut files = Vec::new();
            fn walk(b: &c2_formats::res_txt::Block, out: &mut Vec<String>) {
                out.extend(
                    b.all("file")
                        .map(|f| f.trim().trim_matches('\'').to_string()),
                );
                for s in &b.subs {
                    walk(&s.block, out);
                }
            }
            walk(b, &mut files);
            for f in files {
                let there = g.pk.vfs.read(&format!("HUNTDAT/{f}")).is_ok();
                // A game's own models are files of the output; an add-on's
                // reference to a model of another install (the Modder's
                // Edition's) is its own requirement.
                if f.starts_with("MODS/") {
                    assert!(there, "hunter model {f} missing ({tag})");
                } else if !there {
                    eprintln!("{tag}: hunter model {f} is not in this install");
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    eprintln!("{tag}: {} kill cases, {} mismatches", r.0, r.1);
    r
}

#[test]
fn every_kill_plays_the_sources_animation_in_combined_games() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let mut total = (0, 0);
    let mut cases = real_data::Cases::default();
    let mut add = |r: (usize, usize)| {
        total.0 += r.0;
        total.1 += r.1;
        cases.ran();
    };
    add(run(&p, "fk", false, &[&p.fk], &[]));
    add(run(&p, "fk-me", true, &[&p.fk], &[]));
    add(run(&p, "fk-gr", false, &[&p.fk, &p.gr], &[]));
    add(run(&p, "gr-fk", false, &[&p.gr, &p.fk], &[]));
    add(run(&p, "fk-gr-me", true, &[&p.fk, &p.gr], &[]));
    add(run(&p, "fk-mad2", false, &[&p.fk], &[&p.mad2]));
    add(run(&p, "fk-mad2-me", true, &[&p.fk], &[&p.mad2]));
    if p.tri.join("HUNTDAT/_RES.TXT").exists() {
        add(run(&p, "tri-fk", false, &[&p.tri, &p.fk], &[]));
        add(run(&p, "fk-tri", false, &[&p.fk, &p.tri], &[]));
    } else {
        cases.missing("tri-fk, fk-tri", "Triassic MEE not extracted");
    }
    eprintln!("total: {} kill cases, {} mismatches", total.0, total.1);
    assert!(total.0 > 0, "no kill was compared");
    assert_eq!(total.1, 0);
    cases.finish();
}
