//! D3 real-mod validation (local `source/` assets; skipped when absent).
//! Fallen Kings' conditions that name areas or characters it does not have
//! (`area8`, `area9`, `area44`, ...) must hold on no map of a combined game
//! where its own game did not, in either order; and a scan lists such words
//! in every extracted standalone (printed with `-- --nocapture`).
#![allow(clippy::expect_used)]

mod real_data;

use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::{applies, Hunt};
use c2_formats::menu_txt::MenuData;
use c2_formats::res_txt::{Block, ResTxt};
use c2_mods::standalone::{build, Ambients, Options};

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

fn parse(path: &Path) -> ResTxt {
    ResTxt::parse(&String::from_utf8_lossy(
        &std::fs::read(path).expect("read"),
    ))
    .expect("parse")
}

fn name(b: &Block) -> String {
    b.get(&["name"])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

/// What holds for a character in a hunt: each applying condition's model
/// and spawn / pack link count (a spawn or model change either way shows).
fn active(b: &Block, area: Option<u32>, picked: Bits) -> Vec<String> {
    let hunt = Hunt {
        area,
        time: 1,
        picked,
    };
    b.subs
        .iter()
        // An `addition` without a model is the combine's own tie of a
        // spawn to its game's maps (`tie`), not something the source had.
        .filter(|s| {
            let tie = s.name.starts_with("addition") && s.block.get(&["file"]).is_none();
            // D2: an `overwrite` that only names the map's hunter model keeps
            // the source's per-map hunter; the source's own file had no such
            // block.
            let hunter_only = s.name.starts_with("overwrite")
                && s.block.subs.is_empty()
                && !s.block.entries.is_empty()
                && s.block
                    .entries
                    .iter()
                    .all(|e| e.key.eq_ignore_ascii_case("hunterFile"));
            (s.name.starts_with("overwrite") || s.name.starts_with("addition"))
                && !tie
                && !hunter_only
                && applies(&s.name, &hunt)
        })
        .map(|s| {
            let f = s.block.get(&["file"]).unwrap_or_default();
            let f = f.trim_matches('\'');
            format!(
                "{}:{}:{}",
                s.name.split_whitespace().next().unwrap_or_default(),
                f.rsplit(['/', '\\']).next().unwrap_or(f),
                s.block.subs.len()
            )
        })
        .collect()
}

fn paths() -> Option<(PathBuf, PathBuf, PathBuf)> {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let base = s.join("c2-original");
    let fk = game_root(&s.join("mods-extracted/fallen-kings"))?;
    let gr = game_root(&s.join("mods-extracted/genesis-redux"))?;
    base.join("HUNTDAT").exists().then_some((base, fk, gr))
}

#[test]
fn fallen_kings_stray_conditions_hold_on_no_other_map() {
    let Some((base, fk, gr)) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let src_res = parse(&fk.join("HUNTDAT/_RES.TXT"));
    let src_menu = MenuData::from_res(&parse(&fk.join("HUNTDAT/_MENU.TXT")));
    let (n_areas, n_slots) = (src_menu.areas.len() as u32, src_menu.huntables.len());
    let first_huntable = src_menu.huntables[0].name.to_ascii_lowercase();
    for (i, order) in [[&fk, &gr], [&gr, &fk]].into_iter().enumerate() {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../(testing)/real-cond-{}-{i}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&out);
        let games: Vec<PathBuf> = order.iter().map(|g| (*g).clone()).collect();
        let o = Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default(); 2],
            unlisted: Vec::new(),
        };
        let built = build(std::slice::from_ref(&base), &games, &out, &o).expect("build");
        let res = parse(&out.join("HUNTDAT/_RES.TXT"));
        let menu = MenuData::from_res(&parse(&out.join("HUNTDAT/_MENU.TXT")));
        let at = built
            .games
            .iter()
            .position(|g| g.name.to_ascii_lowercase().contains("fallen"));
        let placed = &built.games[at.unwrap_or(if i == 0 { 0 } else { 1 })];
        let slot0 = menu
            .huntables
            .iter()
            .position(|h| h.name.to_ascii_lowercase().starts_with(&first_huntable))
            .expect("fk slot");
        let total = menu.areas.len() as u32;
        let area_of = |k: u32| -> u32 {
            let stem = format!("area{k}");
            let to = &placed
                .areas
                .iter()
                .find(|(a, _)| a.eq_ignore_ascii_case(&stem))
                .expect("area")
                .1;
            to[4..].parse().expect("number")
        };
        let mine: Vec<u32> = (1..=n_areas).map(area_of).collect();
        let src_chars = src_res
            .section("characters")
            .expect("characters")
            .blocks
            .as_slice();
        let out_chars = res
            .section("characters")
            .expect("characters")
            .blocks
            .as_slice();
        let (mut checked, mut stray_conditions) = (0, 0);
        for (own, combined) in &placed.indices {
            let (s, c) = (&src_chars[*own], &out_chars[*combined]);
            stray_conditions += s.subs.len() - active(s, None, Bits::NONE).len().min(s.subs.len());
            let from = Bits::first(n_slots);
            let to = (0..n_slots).fold(Bits::NONE, |mut b, k| {
                b.set(slot0 + k);
                b
            });
            for a in 1..=total {
                let want = mine
                    .iter()
                    .position(|&m| m == a)
                    .map_or_else(Vec::new, |k| active(s, Some(k as u32 + 1), from));
                let got = active(c, Some(a), to);
                assert_eq!(got, want, "{} on combined area {a}, order {i}", name(c));
                checked += 1;
            }
            // Nothing of the source is dropped: the trophy room sees all.
            assert_eq!(
                active(c, None, Bits::NONE).len(),
                active(s, None, Bits::NONE).len(),
                "{} conditions kept",
                name(c)
            );
        }
        let _ = stray_conditions;
        eprintln!("order {i}: {checked} character/area pairs match Fallen Kings' own behaviour");
        assert!(built.report.contains("area44"), "{}", built.report);
        let _ = std::fs::remove_dir_all(&out);
    }
}

/// Every extracted standalone: the area / char words past what it lists.
#[test]
fn scan_extracted_games_for_stray_condition_words() {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source/mods-extracted");
    let Ok(dirs) = std::fs::read_dir(&s) else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let mut cases = real_data::Cases::default();
    for d in dirs.flatten() {
        let Some(root) = game_root(&d.path()) else {
            continue;
        };
        let res_path = root.join("HUNTDAT/_RES.TXT");
        let menu_path = if root.join("HUNTDAT/_MENU.TXT").exists() {
            root.join("HUNTDAT/_MENU.TXT")
        } else {
            res_path.clone()
        };
        let (res, menu) = (parse(&res_path), MenuData::from_res(&parse(&menu_path)));
        let (areas, slots) = (menu.areas.len() as u32, menu.huntables.len() as u32);
        let mut stray = std::collections::BTreeSet::new();
        fn walk(b: &Block, areas: u32, slots: u32, out: &mut std::collections::BTreeSet<String>) {
            for s in &b.subs {
                if s.name.starts_with("overwrite") || s.name.starts_with("addition") {
                    for w in s.name.split_whitespace() {
                        let l = w.to_ascii_lowercase();
                        if let Some(n) = l.strip_prefix("area").and_then(|d| d.parse::<u32>().ok())
                        {
                            if n > areas {
                                out.insert(l);
                            }
                        } else if let Some(n) =
                            l.strip_prefix("char").and_then(|d| d.parse::<u32>().ok())
                        {
                            if n >= slots {
                                out.insert(l);
                            }
                        }
                    }
                }
                walk(&s.block, areas, slots, out);
            }
        }
        for b in &res
            .section("characters")
            .map_or(&[][..], |c| c.blocks.as_slice())
            .to_vec()
        {
            walk(b, areas, slots, &mut stray);
        }
        eprintln!(
            "{}: {areas} areas, {slots} huntables, stray words: {stray:?}",
            d.file_name().to_string_lossy()
        );
        cases.ran();
    }
    // No game found at all is a skip.
    cases.finish();
}
