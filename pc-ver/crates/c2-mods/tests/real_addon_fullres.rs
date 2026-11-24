//! ADDON-FULLRES on the real games (local `source/` assets; skipped when
//! absent). A whole-`_RES.TXT` add-on (Map Ambient Demo 2) laid over the
//! combined game must leave every standalone character, and every combined
//! context character (Fallen Kings #78), where the combine put it.
//! `-- --nocapture` prints the per-case report.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::res_txt::ResTxt;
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

fn names(r: &ResTxt) -> Vec<String> {
    r.section("characters")
        .expect("characters")
        .blocks
        .iter()
        .map(|b| {
            b.get(&["name"])
                .unwrap_or_default()
                .trim_matches('\'')
                .to_string()
        })
        .collect()
}

#[test]
fn map_ambient_demo_2_keeps_every_standalone_character() {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let base = s.join("c2-original");
    let me = s.join("mods-extracted/modders-edition/Map Ambient Demo 2");
    let (Some(fk), Some(gr)) = (
        game_root(&s.join("mods-extracted/fallen-kings")),
        game_root(&s.join("mods-extracted/genesis-redux")),
    ) else {
        eprintln!("skipped: local mod assets not present");
        return;
    };
    if !base.join("HUNTDAT").exists() || !me.join("HUNTDAT/_RES.TXT").exists() {
        eprintln!("skipped: local base game or add-on not present");
        return;
    }
    let cases: [(&str, Vec<&PathBuf>); 5] = [
        ("base", vec![]),
        ("base + FK", vec![&fk]),
        ("base + GR", vec![&gr]),
        ("base + FK + GR", vec![&fk, &gr]),
        ("base + GR + FK", vec![&gr, &fk]),
    ];
    for (i, (tag, games)) in cases.iter().enumerate() {
        let out = std::env::temp_dir().join(format!("c2-real-fullres-{}-{i}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let games: Vec<PathBuf> = games.iter().map(|g| (*g).clone()).collect();
        let o = Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default(); games.len()],
            unlisted: Vec::new(),
        };
        let built = build(std::slice::from_ref(&base), &games, &out, &o).expect("build");
        let combined = names(
            &ResTxt::parse(&std::fs::read_to_string(out.join("HUNTDAT/_RES.TXT")).expect("res"))
                .expect("parse"),
        );
        let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
        let m = c2_mods::load_mod(&v, &me).expect("load add-on");
        let pk = add_on_sources(&out, vec![m], &built, &o, &Default::default()).expect("add-ons");
        let after = names(&pk.merged.res);
        let replaced: Vec<usize> = (0..combined.len())
            .filter(|&k| after.get(k) != Some(&combined[k]))
            .collect();
        println!(
            "== {tag}: combined {} -> {} (appended {}), changed slots {replaced:?}",
            combined.len(),
            after.len(),
            after.len() - combined.len().min(after.len())
        );
        // Only base slots (below `base_chars`) may change.
        assert!(
            replaced.iter().all(|&k| k < built.base_chars),
            "{tag}: standalone slots replaced: {replaced:?}"
        );
        assert!(after.len() >= combined.len(), "{tag}");
        let _ = std::fs::remove_dir_all(&out);
    }
}
