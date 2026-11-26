//! C6-F2 real-mod validation (local `source/` assets; skipped when absent).
//! Fallen Kings and Triassic MEE give their weapons other models by map and
//! time of day. In a combined game, every weapon of the base and of each
//! standalone must resolve, on every map and time and with nothing or all of
//! its game's animals picked, to the values and model files it resolves to in
//! its own game; on another game's map, to what it is on a map its own
//! conditions never name. `-- --nocapture` prints the counts.
#![allow(clippy::expect_used)]

mod real_data;

use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::{resolve, Hunt};
use c2_formats::menu_txt::MenuData;
use c2_formats::res_txt::{Block, ResTxt};
use c2_mods::standalone::{build, Ambients, Options};

const FILE_KEYS: [&str; 5] = ["file", "pic", "pic1", "picc", "bmodel"];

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

fn parse(bytes: &[u8]) -> ResTxt {
    ResTxt::parse(&String::from_utf8_lossy(bytes)).expect("parse")
}

fn unquote(v: &str) -> &str {
    v.trim().trim_matches('\'').trim()
}

fn blocks<'a>(r: &'a ResTxt, name: &str) -> &'a [Block] {
    r.section(name).map_or(&[], |s| &s.blocks)
}

/// A game's files: its folders, the later ones where the first lacks a file
/// (a game ships over the base install).
struct Files(Vec<PathBuf>);

impl Files {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0
            .iter()
            .find_map(|d| c2_mods::pack::find_path(d, path))
            .and_then(|f| std::fs::read(f).ok())
    }

    fn res(&self) -> ResTxt {
        parse(&self.read("HUNTDAT/_RES.TXT").expect("_RES.TXT"))
    }

    fn menu(&self) -> MenuData {
        let m = self
            .read("HUNTDAT/_MENU.TXT")
            .map_or_else(|| self.res(), |d| parse(&d));
        MenuData::from_res(&m)
    }
}

/// What a hunt reads of weapon `b`: every value, a file key as the file's
/// content (its length and bytes).
fn read_in(files: &Files, b: &Block, hunt: &Hunt) -> Vec<(String, Vec<u8>)> {
    resolve(b, hunt)
        .entries
        .iter()
        .map(|e| {
            let k = e.key.to_ascii_lowercase();
            let v = unquote(&e.value);
            let value = if FILE_KEYS.contains(&k.as_str()) && !v.is_empty() {
                files
                    .read(&format!("HUNTDAT/WEAPONS/{v}"))
                    .unwrap_or_else(|| b"(missing)".to_vec())
            } else {
                v.as_bytes().to_vec()
            };
            (k, value)
        })
        .collect()
}

/// One source of a combined game: its files, its maps' combined numbers
/// `(own, combined)`, its first huntable slot, and its weapons' files'
/// prefix there (`None`: the base's, unprefixed).
struct Source {
    name: &'static str,
    files: Files,
    maps: Vec<(u32, u32)>,
    slot0: usize,
    slug: Option<String>,
}

/// The combined weapon that stands for source weapon `b`.
fn stand_in(out: &Files, all: &[Block], s: &Source, index: usize, b: &Block) -> usize {
    let Some(slug) = &s.slug else {
        return index; // The base's keep their positions.
    };
    let name = |b: &Block| {
        b.get(&["name"])
            .map(unquote)
            .unwrap_or_default()
            .to_string()
    };
    let file = |b: &Block| {
        b.get(&["file"])
            .map(unquote)
            .unwrap_or_default()
            .to_string()
    };
    let own = format!("{slug}_{}", file(b).replace(['\\', '/'], "_"));
    let by_file: Vec<usize> = (0..all.len())
        .filter(|&i| name(&all[i]) == name(b) && file(&all[i]).eq_ignore_ascii_case(&own))
        .collect();
    if let [i] = by_file[..] {
        return i;
    }
    // Shared with an earlier source: the same name and model.
    let model = |f: &Files, b: &Block| f.read(&format!("HUNTDAT/WEAPONS/{}", file(b)));
    (0..all.len())
        .find(|&i| name(&all[i]) == name(b) && model(out, &all[i]) == model(&s.files, b))
        .unwrap_or_else(|| panic!("{}: no combined weapon for '{}'", s.name, name(b)))
}

/// Compares every weapon of `s`; returns (comparisons, differences).
fn compare(out: &Files, s: &Source, total: u32) -> (usize, usize) {
    let all_res = out.res();
    let all = blocks(&all_res, "weapons");
    let own_res = s.files.res();
    let slots = s.files.menu().huntables.len();
    let (mut checked, mut bad) = (0, 0);
    for (index, b) in blocks(&own_res, "weapons").iter().enumerate() {
        let c = &all[stand_in(out, all, s, index, b)];
        // Every context: (own map or none, combined map, picked).
        let mut contexts = vec![(None, None, false)]; // the trophy room
        for area in 1..=total {
            let own = s.maps.iter().find(|m| m.1 == area).map(|m| m.0);
            for pick in [false, true] {
                contexts.push((Some(own.unwrap_or(0)), Some(area), pick && own.is_some()));
            }
        }
        for (own, combined, pick) in contexts {
            for time in 0..=2u8 {
                let picked = |from: usize| {
                    let mut p = Bits::NONE;
                    if pick {
                        (from..from + slots).for_each(|k| p.set(k));
                    }
                    p
                };
                let want = read_in(
                    &s.files,
                    b,
                    &Hunt {
                        area: own,
                        time,
                        picked: picked(0),
                    },
                );
                let got = read_in(
                    out,
                    c,
                    &Hunt {
                        area: combined,
                        time,
                        picked: picked(s.slot0),
                    },
                );
                checked += 1;
                if want != got {
                    bad += 1;
                    if bad <= 4 {
                        let keys: Vec<&String> = want
                            .iter()
                            .zip(&got)
                            .filter(|(a, b)| a != b)
                            .map(|(a, _)| &a.0)
                            .collect();
                        eprintln!(
                            "   DIFF {} weapon {index} '{}' own {own:?} combined {combined:?} time {time} pick {pick}: {keys:?} ({} / {} values)",
                            s.name,
                            b.get(&["name"]).map(unquote).unwrap_or_default(),
                            want.len(),
                            got.len()
                        );
                    }
                }
            }
        }
    }
    (checked, bad)
}

/// Builds `games` over `base`, and compares every source's weapons.
fn run(tag: &str, base: &Path, games: &[(&'static str, &PathBuf)]) -> (usize, usize) {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../(testing)/real-wcond-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&out);
    let dirs: Vec<PathBuf> = games.iter().map(|g| g.1.clone()).collect();
    let o = Options {
        ambients: Ambients::Tied,
        skip: vec![Default::default(); games.len()],
        unlisted: Vec::new(),
    };
    let built = build(&[base.to_path_buf()], &dirs, &out, &o).expect("build");
    let combined = Files(vec![out.clone()]);
    let res = combined.res();
    let total = u32::try_from(combined.menu().areas.len()).expect("areas");
    let base_files = Files(vec![base.to_path_buf()]);
    let mut slot0 = base_files.menu().huntables.len();
    let mut sources = vec![Source {
        name: "base",
        maps: (1..=built.base_areas).map(|n| (n, n)).collect(),
        slot0: 0,
        slug: None,
        files: base_files,
    }];
    for ((name, dir), placed) in games.iter().zip(&built.games) {
        let files = Files(vec![(*dir).clone(), base.to_path_buf()]);
        let slug = placed
            .indices
            .iter()
            .find_map(|&(_, at)| {
                let f = blocks(&res, "characters")[at].get(&["file"])?;
                Some(
                    unquote(f)
                        .strip_prefix("MODS/")?
                        .split('/')
                        .next()?
                        .to_string(),
                )
            })
            .expect("the game's folder");
        let number = |s: &str| s.trim_start_matches("area").parse().expect("area");
        let slots = files.menu().huntables.len();
        sources.push(Source {
            name,
            maps: placed
                .areas
                .iter()
                .map(|(a, b)| (number(a), number(b)))
                .collect(),
            slot0,
            slug: Some(slug),
            files,
        });
        slot0 += slots;
    }
    let mut sum = (0, 0);
    for s in &sources {
        let (checked, bad) = compare(&combined, s, total);
        eprintln!("{tag} {}: {checked} weapon contexts, {bad} differ", s.name);
        sum = (sum.0 + checked, sum.1 + bad);
    }
    let _ = std::fs::remove_dir_all(&out);
    sum
}

#[test]
fn every_weapon_resolves_as_in_its_own_game_in_combined_games() {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let base = s.join("c2-original");
    if !base.join("HUNTDAT").exists() {
        real_data::skip("local base game not present");
        return;
    }
    let find = |dir: &str| game_root(&s.join("mods-extracted").join(dir));
    let (fk, gr, tri) = (
        find("fallen-kings"),
        find("genesis-redux"),
        find("triassic-mee"),
    );
    let combos: [(&str, &[&str]); 5] = [
        ("fk", &["fk"]),
        ("fk-gr", &["fk", "gr"]),
        ("gr-fk", &["gr", "fk"]),
        ("fk-tri", &["fk", "tri"]),
        ("tri-fk", &["tri", "fk"]),
    ];
    let mut cases = real_data::Cases::default();
    let mut total = (0, 0);
    for (tag, names) in combos {
        let games: Option<Vec<(&'static str, &PathBuf)>> = names
            .iter()
            .map(|&n| match n {
                "fk" => fk.as_ref().map(|d| ("Fallen Kings", d)),
                "gr" => gr.as_ref().map(|d| ("Genesis Redux", d)),
                _ => tri.as_ref().map(|d| ("Triassic MEE", d)),
            })
            .collect();
        let Some(games) = games else {
            cases.missing(tag, "a standalone of it is not extracted");
            continue;
        };
        let (checked, bad) = run(tag, &base, &games);
        total = (total.0 + checked, total.1 + bad);
        cases.ran();
    }
    eprintln!("total: {} weapon contexts, {} differ", total.0, total.1);
    assert_eq!(total.1, 0);
    cases.finish();
}
