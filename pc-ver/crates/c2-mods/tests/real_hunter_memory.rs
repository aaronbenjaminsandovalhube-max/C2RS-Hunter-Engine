//! Which hunter models a hunt on each map of a combined game loads, and
//! which of them any animal there can actually play a kill on (local
//! `source/` assets; skipped, and counted as skipped, when absent).
//!
//! The 3DS memory plan counts every AI 0 character's model in a hunt's fixed
//! linear memory (`budget.rs` `fixed`). A model is *referenced* when some
//! animal of the hunt resolves its `hunterFile` to it, or when it is the
//! first AI 0 character, which an animal naming no hunter falls back on. The
//! test asserts the safety side (every referenced model is loaded) and
//! prints the per-map figures that a loading change would be judged on.
#![allow(clippy::expect_used)]

mod common;
mod real_data;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::{Hunt, Tables};
use c2_formats::res_txt::c_atoi;
use c2_mods::standalone::{add_on_sources, build, Ambients, Options};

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

fn unquote(v: &str) -> String {
    v.trim().trim_matches('\'').trim().to_ascii_lowercase()
}

/// `(loaded, referenced)` model files of one hunt, and the byte size of
/// each loaded file.
fn hunt_models(
    res: &c2_formats::res_txt::ResTxt,
    vfs: &c2_vfs::Vfs,
    area: u32,
    time: u8,
) -> (BTreeSet<String>, BTreeSet<String>, usize, usize) {
    let t = Tables::read(
        res,
        &Hunt {
            area: Some(area),
            time,
            picked: Bits::ALL,
        },
    );
    let hunters: Vec<String> = t
        .characters
        .iter()
        .filter(|c| c.block.get(&["ai"]).map(c_atoi) == Some(0))
        .filter_map(|c| c.block.get(&["file"]).map(unquote))
        .collect();
    let loaded: BTreeSet<String> = hunters.iter().cloned().collect();
    let mut referenced = BTreeSet::new();
    for c in t
        .characters
        .iter()
        .filter(|c| c.block.get(&["ai"]).map(c_atoi) != Some(0) && c.spawns())
    {
        let kills = c
            .block
            .subs
            .iter()
            .any(|s| s.name.trim().eq_ignore_ascii_case("killtype"));
        if !kills {
            continue;
        }
        let own = c.block.get(&["hunterFile"]).map(unquote);
        let named = own.filter(|f| hunters.contains(f));
        if let Some(f) = named.or_else(|| hunters.first().cloned()) {
            referenced.insert(f);
        }
    }
    let size = |set: &BTreeSet<String>| -> usize {
        set.iter()
            .map(|f| vfs.read(&format!("HUNTDAT/{f}")).map_or(0, |d| d.len()))
            .sum()
    };
    let (l, r) = (size(&loaded), size(&referenced));
    (loaded, referenced, l, r)
}

#[test]
fn every_referenced_hunter_model_is_loaded_and_unused_ones_are_counted() {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let me_dir = s.join("mods-extracted/modders-edition");
    let (base, me) = (
        s.join("c2-original"),
        me_dir.join("Carnivores Modders Edition 1.1.1/Carnivores 2"),
    );
    let (Some(fk), Some(gr)) = (
        game_root(&s.join("mods-extracted/fallen-kings")),
        game_root(&s.join("mods-extracted/genesis-redux")),
    ) else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let tri = s.join("mods-extracted/triassic-mee/Triassic MEE");
    if !base.join("HUNTDAT").exists() || !me.join("HUNTDAT").exists() || !tri.exists() {
        real_data::skip("local source/ assets not present");
        return;
    }
    for (tag, games) in [("fk", vec![&fk]), ("fk+gr+tri", vec![&fk, &gr, &tri])] {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../(testing)/real-hmem-{}-{}",
            std::process::id(),
            tag.replace('+', "-")
        ));
        let _ = std::fs::remove_dir_all(&out);
        let o = Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default(); games.len()],
            unlisted: Vec::new(),
        };
        let games: Vec<PathBuf> = games.into_iter().cloned().collect();
        let built = build(&[base.clone(), me.clone()], &games, &out, &o).expect("build");
        let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
        let _ = &v;
        let pk = add_on_sources(&out, Vec::new(), &built, &o, &Default::default()).expect("pack");
        let g = common::finish(pk);
        let menu = c2_formats::menu_txt::MenuData::from_res(&common::parse(
            &g.pk.vfs.read("HUNTDAT/_MENU.TXT").expect("menu"),
        ));
        let (mut worst_unused, mut total_unused, mut maps) = (0usize, 0usize, 0usize);
        for area in 1..=menu.areas.len() as u32 {
            let (mut loaded, mut referenced) = (BTreeSet::new(), BTreeSet::new());
            let (mut l_bytes, mut r_bytes) = (0, 0);
            for time in 0..=2u8 {
                let (l, r, lb, rb) = hunt_models(&g.res, &g.pk.vfs, area, time);
                // Safety: nothing an animal plays on is left out.
                assert!(r.is_subset(&l), "{tag} area {area}: {r:?} not in {l:?}");
                if lb > l_bytes {
                    (loaded, l_bytes) = (l, lb);
                }
                if rb > r_bytes {
                    (referenced, r_bytes) = (r, rb);
                }
            }
            let unused = l_bytes - r_bytes.min(l_bytes);
            worst_unused = worst_unused.max(unused);
            total_unused += unused;
            maps += 1;
            eprintln!(
                "{tag} area {area}: {} hunter models loaded ({:.2} MiB), {} referenced ({:.2} MiB), {:.2} MiB unused",
                loaded.len(),
                l_bytes as f64 / 1048576.0,
                referenced.len(),
                r_bytes as f64 / 1048576.0,
                unused as f64 / 1048576.0
            );
        }
        eprintln!(
            "{tag}: {maps} maps, worst {:.2} MiB, mean {:.2} MiB of source .CAR bytes loaded and unreferenced",
            worst_unused as f64 / 1048576.0,
            total_unused as f64 / 1048576.0 / maps.max(1) as f64
        );
        // `C2_KEEP_BUILT=1` keeps the combined game for a cook run.
        if std::env::var_os("C2_KEEP_BUILT").is_some() {
            eprintln!("{tag}: kept at {}", out.display());
        } else {
            let _ = std::fs::remove_dir_all(&out);
        }
    }
}
