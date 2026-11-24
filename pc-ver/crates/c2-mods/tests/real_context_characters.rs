//! VM-BASILO-78 on the real games (Fallen Kings, Genesis Redux), when the
//! local `source/` assets exist (they are not in the repository: skipped
//! otherwise). `cargo test -p c2-mods --test real_context_characters -- --nocapture`
//! prints the per-case report used for docs/DECISIONS.md.
#![allow(clippy::expect_used)]

mod real_data;

use std::path::{Path, PathBuf};

use c2_formats::menu_txt::MenuData;
use c2_formats::res_txt::{c_atoi, ResTxt};
use c2_mods::species::packed::{check_sources, infer_prefix, pack, Mapping};
use c2_mods::species::{discover, Registry, Source};
use c2_mods::standalone::{build, Ambients, Options};

fn registry(id: &str, dir: &Path, combined: Vec<(usize, usize)>) -> Registry {
    let read = |n: &str| {
        let t = std::fs::read_to_string(dir.join("HUNTDAT").join(n)).ok()?;
        ResTxt::parse(&t).ok()
    };
    let res = read("_RES.TXT").expect("_RES.TXT");
    let menu: Vec<String> = MenuData::from_res(&read("_MENU.TXT").unwrap_or_else(|| res.clone()))
        .huntables
        .iter()
        .map(|h| h.name.clone())
        .collect();
    let mut r = discover(&Source {
        id,
        res: &res,
        menu: &menu,
        areas: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        loose_models: &[],
        model: None,
    })
    .expect("discover");
    r.combined = Some(combined);
    r
}

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source")
}

fn game_root(dir: &Path) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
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

fn chars(path: &Path) -> Vec<(String, i32, usize)> {
    let t = std::fs::read_to_string(path).expect("_RES.TXT");
    let t = ResTxt::parse(&String::from_utf8_lossy(t.as_bytes())).expect("parse");
    t.section("characters")
        .expect("characters")
        .blocks
        .iter()
        .map(|b| {
            let n = b.get(&["name"]).map(|n| n.trim_matches('\'').to_string());
            let ai = b.get(&["ai"]).map_or(0, c_atoi);
            let conds = b
                .subs
                .iter()
                .filter(|s| {
                    let n = s.name.to_ascii_lowercase();
                    n.starts_with("overwrite") || n.starts_with("addition")
                })
                .count();
            (n.unwrap_or_default(), ai, conds)
        })
        .collect()
}

#[test]
fn fallen_kings_basilophosaurus_survives_every_combination() {
    let s = source();
    let base = s.join("c2-original");
    let (Some(fk), Some(gr)) = (
        game_root(&s.join("mods-extracted/fallen-kings")),
        game_root(&s.join("mods-extracted/genesis-redux")),
    ) else {
        real_data::skip("local mod assets not present");
        return;
    };
    if !base.join("HUNTDAT").exists() {
        real_data::skip("local base game not present");
        return;
    }
    let src_fk = chars(&fk.join("HUNTDAT/_RES.TXT"));
    let src_gr = chars(&gr.join("HUNTDAT/_RES.TXT"));
    println!(
        "source characters: FK {} (AI 0: {}), GR {} (AI 0: {})",
        src_fk.len(),
        src_fk.iter().filter(|c| c.1 == 0).count(),
        src_gr.len(),
        src_gr.iter().filter(|c| c.1 == 0).count()
    );
    assert_eq!(src_fk[78].0, "Basilophosaurus");
    assert_eq!(src_fk[78].1, 0);
    let cases: [(&str, Vec<&PathBuf>); 4] = [
        ("base + FK", vec![&fk]),
        ("base + GR", vec![&gr]),
        ("base + FK + GR", vec![&fk, &gr]),
        ("base + GR + FK", vec![&gr, &fk]),
    ];
    let mut bases = Vec::new();
    for (tag, games) in &cases {
        let out = std::env::temp_dir().join(format!(
            "c2-real-ctx-{}-{}",
            std::process::id(),
            bases.len()
        ));
        let _ = std::fs::remove_dir_all(&out);
        let o = Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default(); games.len()],
            unlisted: Vec::new(),
        };
        let games: Vec<PathBuf> = games.iter().map(|g| (*g).clone()).collect();
        let built = build(std::slice::from_ref(&base), &games, &out, &o).expect("build");
        let comb = chars(&out.join("HUNTDAT/_RES.TXT"));
        println!("== {tag}: combined characters {}", comb.len());
        for (g, p) in games.iter().zip(&built.games) {
            let is_fk = *g == fk;
            let src = if is_fk { &src_fk } else { &src_gr };
            let placed: Vec<usize> = p.indices.iter().map(|i| i.0).collect();
            let missing: Vec<usize> = (0..src.len()).filter(|i| !placed.contains(i)).collect();
            println!(
                "   {}: source {}, placed {}, left out {} (all AI 0: {})",
                if is_fk { "FK" } else { "GR" },
                src.len(),
                placed.len(),
                missing.len(),
                missing.iter().all(|&i| src[i].1 == 0)
            );
            println!("      left out: {missing:?}");
            if is_fk && std::env::var("C2_CTX_BASELINE").is_err() {
                let at = p.indices.iter().find(|i| i.0 == 78).expect("#78 placed").1;
                let (n, ai, conds) = &comb[at];
                println!("      #78 -> combined {at}: {n:?} AI {ai}, {conds} conditions");
                assert!(n.starts_with("Basilophosaurus"));
                assert_eq!(*ai, 0);
                assert!(*conds >= 1);
            }
            if is_fk {
                // Source order is kept.
                let order: Vec<usize> = p.indices.iter().map(|i| i.1).collect();
                assert!(order.windows(2).all(|w| w[0] < w[1]));
            }
            // Never a hunter.
            assert!(!placed.contains(&0));
        }
        // The species pipeline over the real build.
        let res = {
            let t = std::fs::read_to_string(out.join("HUNTDAT/_RES.TXT")).expect("res");
            ResTxt::parse(&t).expect("parse")
        };
        let mut regs = vec![registry("base", &base, built.base.indices.clone())];
        for (g, p) in games.iter().zip(&built.games) {
            let id = if *g == fk {
                "fallen-kings"
            } else {
                "genesis-redux"
            };
            regs.push(registry(id, g, p.indices.clone()));
        }
        let pre: Vec<Option<String>> = regs
            .iter()
            .map(|r| {
                (r.source != "base")
                    .then(|| infer_prefix(r, &res))
                    .flatten()
            })
            .collect();
        let maps: Vec<(&Registry, Mapping)> = regs
            .iter()
            .zip(&pre)
            .map(|(r, p)| {
                (
                    r,
                    Mapping::Combined {
                        prefix: p.as_deref(),
                        indices: r.combined.as_deref().expect("p"),
                    },
                )
            })
            .collect();
        let (packed, notes) = pack(&maps, &res);
        let check = check_sources(&packed, &regs.iter().collect::<Vec<_>>(), &res);
        println!(
            "   pack notes {}, mismatches {}, unverified {}",
            notes.len(),
            check.mismatches.len(),
            check.unverified.len()
        );
        for n in notes
            .iter()
            .chain(&check.mismatches)
            .chain(&check.unverified)
            .take(10)
        {
            println!("      {n}");
        }
        assert!(check.mismatches.is_empty(), "{:?}", check.mismatches);
        if let Ok(dump) = std::env::var("C2_CTX_DUMP") {
            let d = Path::new(&dump).join(tag.replace([' ', '+'], "_"));
            std::fs::create_dir_all(&d).expect("dump dir");
            std::fs::copy(out.join("HUNTDAT/_RES.TXT"), d.join("_RES.TXT")).expect("copy");
            std::fs::write(d.join("SPECIES.TOML"), packed.to_toml().expect("toml")).expect("toml");
        }
        bases.push(out);
    }
    for d in bases {
        let _ = std::fs::remove_dir_all(d);
    }
}
