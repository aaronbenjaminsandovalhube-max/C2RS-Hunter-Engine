//! C5-C real-mod validation (local `source/` assets; skipped when absent).
#![allow(clippy::expect_used)]

mod real_data;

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

fn parse(bytes: &[u8]) -> ResTxt {
    ResTxt::parse(&String::from_utf8_lossy(bytes)).expect("parse")
}

fn written(pk: &c2_mods::Pack) -> ResTxt {
    let p = pk
        .vfs
        .resolve("huntdat/_res.txt")
        .expect("res")
        .path
        .clone();
    parse(&pk.vfs.read(&p).expect("res"))
}

struct Paths {
    base: PathBuf,
    me: PathBuf,
    mad2: PathBuf,
    ctr: PathBuf,
    tri: PathBuf,
    fk: PathBuf,
    gr: PathBuf,
}

fn paths() -> Option<Paths> {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let me_dir = s.join("mods-extracted/modders-edition");
    let p = Paths {
        base: s.join("c2-original"),
        me: me_dir.join("Carnivores Modders Edition 1.1.1/Carnivores 2"),
        mad2: me_dir.join("Map Ambient Demo 2"),
        ctr: me_dir.join("Classic Trophy Room"),
        tri: s.join("mods-extracted/triassic-mee/Triassic MEE"),
        fk: game_root(&s.join("mods-extracted/fallen-kings"))?,
        gr: game_root(&s.join("mods-extracted/genesis-redux"))?,
    };
    [&p.mad2, &p.ctr, &p.tri]
        .iter()
        .all(|d| d.join("HUNTDAT/_RES.TXT").exists())
        .then_some(p)
        .filter(|p| p.base.join("HUNTDAT").exists() && p.me.join("HUNTDAT").exists())
}

fn read_at(res: &ResTxt, area: u32) -> c2_formats::mee::Tables {
    c2_formats::mee::Tables::read(
        res,
        &c2_formats::mee::Hunt {
            area: Some(area),
            time: 1,
            picked: c2_formats::bits::Bits::NONE,
        },
    )
}

fn own_res(dir: &Path) -> ResTxt {
    parse(
        &std::fs::read(dir.join("HUNTDAT/_RES.TXT"))
            .or_else(|_| std::fs::read(dir.join("HUNTDAT/_res.txt")))
            .expect("own"),
    )
}

/// What an area's block gives the engine: its snow and its survival spot.
fn data(
    res: &ResTxt,
    area: u32,
) -> (
    Option<c2_formats::mee::Snow>,
    Option<c2_formats::mee::SurvivalSpot>,
) {
    let t = read_at(res, area);
    (t.snow, t.survival)
}

fn number(stem: &str) -> u32 {
    stem.trim_start_matches("area").parse().expect("area stem")
}

fn blocks(res: &ResTxt) -> usize {
    res.section("areatable").map_or(0, |s| s.blocks.len())
}

/// Real games, combined with the Modder's Edition under them: every kept
/// area of every standalone reads, through the engine's parser, what its
/// own game reads for the area it was; the base's areas keep what the
/// Modder's Edition gives them; an add-on changes only base areas.
#[test]
fn real_area_data_follows_its_areas() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let me = own_res(&p.me);
    let tri = own_res(&p.tri);
    let names = |d: &PathBuf| -> &'static str {
        if *d == p.fk {
            "FK"
        } else {
            "GR"
        }
    };
    let cases: Vec<(&str, Vec<PathBuf>, Vec<PathBuf>)> = vec![
        ("ME", vec![], vec![]),
        ("ME+FK", vec![p.fk.clone()], vec![]),
        ("ME+GR", vec![p.gr.clone()], vec![]),
        ("ME+FK+GR", vec![p.fk.clone(), p.gr.clone()], vec![]),
        ("ME+GR+FK", vec![p.gr.clone(), p.fk.clone()], vec![]),
        ("ME+FK+MAD2", vec![p.fk.clone()], vec![p.mad2.clone()]),
        ("ME+FK+CTR", vec![p.fk.clone()], vec![p.ctr.clone()]),
        ("ME+FK+TRI", vec![p.fk.clone()], vec![p.tri.clone()]),
        (
            "ME+FK+GR+MAD2+TRI",
            vec![p.fk.clone(), p.gr.clone()],
            vec![p.mad2.clone(), p.tri.clone()],
        ),
        ("ME+MAD2", vec![], vec![p.mad2.clone()]),
        ("ME+TRI", vec![], vec![p.tri.clone()]),
    ];
    let mut failed = Vec::new();
    for (i, (label, games, addons)) in cases.iter().enumerate() {
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../(testing)/real-area-{}-{i}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&out);
        let o = Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default(); games.len()],
            unlisted: Vec::new(),
        };
        let built = build(&[p.base.clone(), p.me.clone()], games, &out, &o).expect("build");
        let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
        let sources = addons
            .iter()
            .map(|a| c2_mods::load_mod(&v, a).expect("load"))
            .collect();
        let pk = add_on_sources(&out, sources, &built, &o, &Default::default()).expect("add-ons");
        let res = written(&pk);
        println!(
            "== {label}: {} area block(s), {} area(s) in the game",
            blocks(&res),
            built.base_areas as usize + built.games.iter().map(|g| g.areas.len()).sum::<usize>()
        );
        let tri_here = addons.contains(&p.tri);
        // The base's areas: the Modder's Edition's, but for what an add-on
        // changes (Triassic's blocks for them are its own).
        for a in 1..=built.base_areas {
            let want = if tri_here { &tri } else { &me };
            if data(&res, a) != data(want, a) {
                failed.push(format!("{label}: base area {a}"));
            }
        }
        for (g, d) in built.games.iter().zip(games) {
            let own = own_res(d);
            let mut same = 0;
            for (own_stem, comb_stem) in &g.areas {
                let (n, m) = (number(own_stem), number(comb_stem));
                let (want, got) = (data(&own, n), data(&res, m));
                let snowy = want.0.is_some();
                println!(
                    "   {} area {n} -> {m}: snow {} survival {}{}",
                    names(d),
                    want.0.map_or(0, |s| s.dens),
                    want.1.is_some(),
                    if want == got { "" } else { "  MISMATCH" }
                );
                if want != got {
                    failed.push(format!("{label}: {} area {n} -> {m}", names(d)));
                } else if snowy {
                    same += 1;
                }
            }
            println!("   {}: {same} snowing area(s) carried", names(d));
        }
        // An add-on's own blocks past the base's areas apply over the base
        // alone, and never over a combined game.
        if tri_here && games.is_empty() {
            for a in [6, 7] {
                if data(&res, a) != data(&tri, a) {
                    failed.push(format!("{label}: Triassic area {a}"));
                }
            }
            if blocks(&res) != blocks(&tri) {
                failed.push(format!(
                    "{label}: blocks {} != {}",
                    blocks(&res),
                    blocks(&tri)
                ));
            }
        }
        if tri_here
            && !games.is_empty()
            && blocks(&res)
                > built.base_areas as usize
                    + built.games.iter().map(|g| g.areas.len()).sum::<usize>()
        {
            failed.push(format!("{label}: blocks past the game's areas"));
        }
        for n in pk.notes.iter().filter(|n| n.contains("area table")) {
            println!("   note: {n}");
        }
        let _ = std::fs::remove_dir_all(&out);
    }
    assert!(failed.is_empty(), "{failed:?}");
}
