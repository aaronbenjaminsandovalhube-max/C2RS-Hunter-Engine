//! C1 real-mod validation (local `source/` assets; skipped when absent).
//! An add-on's `_MENU.TXT` laid over a combined game must keep every
//! standalone menu entry (huntable licences, maps, weapons) and apply only
//! what the add-on changes against the base game it was made for.
//! `-- --nocapture` prints the per-case report; `C2_PROBE_REPORT_ONLY=1`
//! prints without asserting.
#![allow(clippy::expect_used)]

mod real_data;

use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::{self, Hunt};
use c2_formats::menu_txt::MenuData;
use c2_formats::res_txt::{Block, ResTxt};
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

fn name(b: &Block) -> String {
    b.get(&["name"])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

fn report_only() -> bool {
    std::env::var_os("C2_PROBE_REPORT_ONLY").is_some()
}

/// What a hunt menu offers: huntables, areas, weapons, with prices.
#[derive(Debug, Clone, PartialEq)]
struct Offer {
    huntables: Vec<(String, i32)>,
    areas: Vec<i32>,
    weapons: Vec<(String, i32)>,
    start: i32,
}

fn offer(menu: &ResTxt) -> Offer {
    let m = MenuData::from_res(menu);
    Offer {
        huntables: m
            .huntables
            .iter()
            .map(|h| (h.name.clone(), h.price))
            .collect(),
        areas: m.areas.iter().map(|a| a.price).collect(),
        weapons: m
            .weapons
            .iter()
            .map(|w| (w.name.clone(), w.price))
            .collect(),
        start: m.start,
    }
}

/// The characters each menu slot picks (`menuSlot`/`callNo`/radar marks).
fn slot_members(res: &ResTxt) -> Vec<(usize, Vec<String>)> {
    let mut out: Vec<(usize, Vec<String>)> = Vec::new();
    for b in &res.section("characters").expect("characters").blocks {
        if let Some(k) = mee::menu_slot(Some(b), b) {
            match out.iter_mut().find(|(s, _)| *s == k) {
                Some((_, v)) => v.push(name(b)),
                None => out.push((k, vec![name(b)])),
            }
        }
    }
    out.sort();
    out
}

/// Phase 2: Fallen Kings' menu entries and the characters behind them,
/// read from its own files only.
#[test]
fn fallen_kings_licences_map_to_characters() {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let Some(fk) = game_root(&s.join("mods-extracted/fallen-kings")) else {
        real_data::skip("Fallen Kings not present");
        return;
    };
    let read = |f: &str| parse(&std::fs::read(fk.join("HUNTDAT").join(f)).expect("read"));
    let (menu, res) = (read("_MENU.TXT"), read("_RES.TXT"));
    let m = MenuData::from_res(&menu);
    let chars = &res.section("characters").expect("characters").blocks;
    println!(
        "== Fallen Kings: {} huntable menu entries, {} areas, {} weapons, start {}",
        m.huntables.len(),
        m.areas.len(),
        m.weapons.len(),
        m.start
    );
    for (slot, h) in m.huntables.iter().enumerate() {
        println!(
            "-- slot {slot} (char{slot}) '{}' ai {} price {}",
            h.name, h.ai, h.price
        );
        for (i, b) in chars.iter().enumerate() {
            let declared = mee::menu_slot(Some(b), b) == Some(slot);
            let refs = mee::picked_by(b).contains(&slot);
            if !declared && !refs {
                continue;
            }
            // Per area, with only this slot picked, at day: the resolved animal.
            let mut ctx = Vec::new();
            for area in 1..=m.areas.len() as u32 {
                let mut picked = Bits::NONE;
                picked.set(slot);
                let r = mee::resolve(
                    b,
                    &Hunt {
                        area: Some(area),
                        time: 1,
                        picked,
                    },
                );
                let base = mee::resolve(
                    b,
                    &Hunt {
                        area: Some(area),
                        time: 1,
                        picked: Bits::NONE,
                    },
                );
                let (n, ai) = (
                    name(&r),
                    r.get(&["ai"]).map_or(0, c2_formats::res_txt::c_atoi),
                );
                let radar = r.get(&["radar"]).map(|v| v.trim().to_ascii_uppercase());
                if r != base || area == 1 {
                    ctx.push(format!(
                        "a{area}:{n}/ai{ai}{}{}",
                        radar.map_or(String::new(), |v| format!("/radar={v}")),
                        if r == base { "" } else { "*" }
                    ));
                }
            }
            println!(
                "   #{i} '{}' ai {} {} | {}",
                name(b),
                b.get(&["ai"]).unwrap_or("?").trim(),
                if declared { "declared" } else { "referenced" },
                ctx.join(" ")
            );
        }
    }
    if report_only() {
        return;
    }
    // Eight classes, each declared by more than one animal: a licence is a
    // group, not a species.
    assert_eq!(m.huntables.len(), 8);
    for slot in 0..m.huntables.len() {
        let members = chars
            .iter()
            .filter(|b| mee::menu_slot(Some(b), b) == Some(slot))
            .count();
        assert!(members > 1, "slot {slot}: {members} members");
    }
    // #10 is Proceratosaurus, and Lusotitan under Giant Herbivores on map 6.
    let mut picked = Bits::NONE;
    picked.set(5);
    let at = |area: u32, picked: Bits| {
        name(&mee::resolve(
            &chars[10],
            &Hunt {
                area: Some(area),
                time: 1,
                picked,
            },
        ))
    };
    assert_eq!(at(6, picked), "Lusotitan");
    assert_eq!(at(5, picked), "Proceratosaurus");
    assert_eq!(at(6, Bits::NONE), "Proceratosaurus");
}

struct Case {
    label: &'static str,
    overlay: bool,
    games: Vec<PathBuf>,
}

/// The written game's menu and `_RES.TXT`.
fn written(pk: &c2_mods::Pack) -> (ResTxt, ResTxt) {
    let res_path = pk
        .vfs
        .resolve("huntdat/_res.txt")
        .expect("res")
        .path
        .clone();
    let res = parse(&pk.vfs.read(&res_path).expect("res"));
    let menu = match pk.vfs.resolve("huntdat/_menu.txt") {
        Some(r) => parse(&pk.vfs.read(&r.path.clone()).expect("menu")),
        None => res.clone(),
    };
    (menu, res)
}

/// Fallen Kings' licences in the written game: for each source slot, the
/// combined slots its characters answer (by provenance, not name) and the
/// combined menu entry's name there.
fn licences(
    fk_res: &ResTxt,
    indices: &[(usize, usize)],
    menu: &ResTxt,
    res: &ResTxt,
) -> Vec<(usize, Vec<usize>, Vec<String>)> {
    let src = &fk_res.section("characters").expect("characters").blocks;
    let dst = &res.section("characters").expect("characters").blocks;
    let names: Vec<String> = MenuData::from_res(menu)
        .huntables
        .into_iter()
        .map(|h| h.name)
        .collect();
    let mut out: Vec<(usize, Vec<usize>, Vec<String>)> = Vec::new();
    for &(s, c) in indices {
        let Some(k) = mee::menu_slot(Some(&src[s]), &src[s]) else {
            continue;
        };
        let to = mee::menu_slot(Some(&dst[c]), &dst[c]);
        let at = match out.iter().position(|(x, _, _)| *x == k) {
            Some(p) => p,
            None => {
                out.push((k, Vec::new(), Vec::new()));
                out.len() - 1
            }
        };
        if let Some(t) = to {
            if !out[at].1.contains(&t) {
                out[at].1.push(t);
                out[at]
                    .2
                    .push(names.get(t).cloned().unwrap_or_else(|| "(no entry)".into()));
            }
        }
    }
    out.sort();
    out
}

/// Fallen Kings #10 and #78 in the written game, picked by the combined
/// slot of their licence on the combined number of their map: the animal
/// the condition resolves to.
fn outcomes(
    indices: &[(usize, usize)],
    areas: &[(String, String)],
    lic: &[(usize, Vec<usize>, Vec<String>)],
    res: &ResTxt,
) -> Vec<String> {
    let dst = &res.section("characters").expect("characters").blocks;
    let area = |a: &str| {
        areas
            .iter()
            .find(|(s, _)| s == a)
            .and_then(|(_, c)| c.trim_start_matches("area").parse::<u32>().ok())
    };
    let slot = |k: usize| {
        lic.iter()
            .find(|(s, _, _)| *s == k)
            .and_then(|(_, c, _)| c.first().copied())
    };
    let mut out = Vec::new();
    // (source index, its licence, its map, expected)
    for (src, k, a) in [(10usize, 5usize, "area6"), (78, 6, "area2")] {
        let Some(&(_, c)) = indices.iter().find(|(s, _)| *s == src) else {
            continue;
        };
        let (Some(ca), Some(cs)) = (area(a), slot(k)) else {
            continue;
        };
        let mut picked = Bits::NONE;
        picked.set(cs);
        let r = mee::resolve(
            &dst[c],
            &Hunt {
                area: Some(ca),
                time: 1,
                picked,
            },
        );
        out.push(format!(
            "FK #{src} (licence {k} -> {cs}, {a} -> area{ca}): {} ai {}",
            name(&r),
            r.get(&["ai"]).unwrap_or("?").trim()
        ));
    }
    out
}

/// Phase 7: Map Ambient Demo 2 over each configuration, against the same
/// pipeline without it.
#[test]
fn map_ambient_demo_2_keeps_every_combined_menu_entry() {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let base = s.join("c2-original");
    let me_dir = s.join("mods-extracted/modders-edition");
    let me = me_dir.join("Carnivores Modders Edition 1.1.1/Carnivores 2");
    let addon = me_dir.join("Map Ambient Demo 2");
    let (Some(fk), Some(gr)) = (
        game_root(&s.join("mods-extracted/fallen-kings")),
        game_root(&s.join("mods-extracted/genesis-redux")),
    ) else {
        real_data::skip("local mod assets not present");
        return;
    };
    if !base.join("HUNTDAT").exists() || !addon.join("HUNTDAT/_MENU.TXT").exists() {
        real_data::skip("local base game or add-on not present");
        return;
    }
    let fk_res = parse(&std::fs::read(fk.join("HUNTDAT/_RES.TXT")).expect("fk res"));
    let cases = [
        Case {
            label: "base",
            overlay: false,
            games: vec![],
        },
        Case {
            label: "base + ME",
            overlay: true,
            games: vec![],
        },
        Case {
            label: "base + FK",
            overlay: false,
            games: vec![fk.clone()],
        },
        Case {
            label: "base + ME + FK",
            overlay: true,
            games: vec![fk.clone()],
        },
        Case {
            label: "base + GR",
            overlay: false,
            games: vec![gr.clone()],
        },
        Case {
            label: "base + FK + GR",
            overlay: false,
            games: vec![fk.clone(), gr.clone()],
        },
        Case {
            label: "base + GR + FK",
            overlay: false,
            games: vec![gr.clone(), fk.clone()],
        },
    ];
    let mut coverage = real_data::Cases::default();
    for (i, c) in cases.iter().enumerate() {
        // Beside the sources (hard links, not copies), removed on drop.
        let scratch = Scratch(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../(testing)/real-menu-{}-{i}",
            std::process::id()
        )));
        let out = scratch.0.clone();
        let _ = std::fs::remove_dir_all(&out);
        let mut bases = vec![base.clone()];
        if c.overlay {
            if !me.join("HUNTDAT").exists() {
                coverage.missing(c.label, "no Modder's Edition overlay");
                continue;
            }
            bases.push(me.clone());
        }
        let o = Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default(); c.games.len()],
            unlisted: Vec::new(),
        };
        let built = build(&bases, &c.games, &out, &o).expect("build");
        let none =
            add_on_sources(&out, vec![], &built, &o, &Default::default()).expect("no add-ons");
        let (menu0, res0) = written(&none);
        let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
        let m = c2_mods::load_mod(&v, &addon).expect("load add-on");
        let pk = add_on_sources(&out, vec![m], &built, &o, &Default::default()).expect("add-ons");
        let (menu1, res1) = written(&pk);
        let (before, after) = (offer(&menu0), offer(&menu1));
        let n_weapons = |r: &ResTxt| r.section("weapons").map_or(0, |s| s.blocks.len());
        println!(
            "== {}: huntables {} -> {}, maps {} -> {}, weapons {} -> {} (_RES weapons {} -> {}), start {} -> {}",
            c.label,
            before.huntables.len(),
            after.huntables.len(),
            before.areas.len(),
            after.areas.len(),
            before.weapons.len(),
            after.weapons.len(),
            n_weapons(&res0),
            n_weapons(&res1),
            before.start,
            after.start,
        );
        let diff = |a: &[(String, i32)], b: &[(String, i32)]| -> Vec<String> {
            (0..a.len().max(b.len()))
                .filter(|&k| a.get(k) != b.get(k))
                .map(|k| format!("#{}: {:?} -> {:?}", k + 1, a.get(k), b.get(k)))
                .collect()
        };
        println!(
            "   huntable changes {:?}",
            diff(&before.huntables, &after.huntables)
        );
        println!(
            "   weapon changes {:?}",
            diff(&before.weapons, &after.weapons)
        );
        println!("   map prices {:?} -> {:?}", before.areas, after.areas);
        // Menu weapon n is _RES.TXT weapon n.
        let res_w: Vec<String> = res1
            .section("weapons")
            .map(|s| s.blocks.iter().map(name).collect())
            .unwrap_or_default();
        // A game's menu names its weapons as it wrote them ('Tactical
        // Rifle' for `_RES`'s 'Tac Rifle', D4) and `_RES` may define more
        // weapons than the menu lists, so only an add-on's own are compared
        // by name; the combined game's are D4's tests.
        let mismatched: Vec<String> = (before.weapons.len()..after.weapons.len().max(res_w.len()))
            .filter(|&k| {
                k < after.weapons.len() && {
                    after.weapons.get(k).map(|w| w.0.to_ascii_lowercase())
                        != res_w.get(k).map(|r| r.to_ascii_lowercase())
                }
            })
            .map(|k| {
                format!(
                    "#{}: menu {:?} / _RES {:?}",
                    k + 1,
                    after.weapons.get(k).map(|w| &w.0),
                    res_w.get(k)
                )
            })
            .collect();
        println!("   menu/_RES weapon mismatches: {mismatched:?}");
        let (m0, m1) = (slot_members(&res0), slot_members(&res1));
        let changed: Vec<String> = m1
            .iter()
            .filter(|m| !m0.contains(m))
            .map(|(k, v)| {
                format!(
                    "slot {k}: {:?} -> {v:?}",
                    m0.iter().find(|(x, _)| x == k).map(|(_, v)| v)
                )
            })
            .collect();
        println!("   slot members changed: {changed:?}");
        let gi = c.games.iter().position(|g| *g == fk);
        let mut fk_checks = Vec::new();
        if let Some(gi) = gi {
            let p = &built.games[gi];
            let (l0, l1) = (
                licences(&fk_res, &p.indices, &menu0, &res0),
                licences(&fk_res, &p.indices, &menu1, &res1),
            );
            for (k, to, names) in &l1 {
                println!("   FK licence {k} -> combined {to:?} {names:?}");
            }
            let (o0, o1) = (
                outcomes(&p.indices, &p.areas, &l0, &res0),
                outcomes(&p.indices, &p.areas, &l1, &res1),
            );
            for o in &o1 {
                println!("   {o}");
            }
            fk_checks.push((l0, l1, o0, o1));
        }
        for n in &pk.notes {
            if n.contains("_MENU.TXT") || n.contains("licence") {
                println!("   note: {n}");
            }
        }
        coverage.ran();
        if report_only() {
            continue;
        }
        // Every combined licence and map stays, at its slot, with its price.
        assert_eq!(
            after.huntables[..before.huntables.len()],
            before.huntables[..],
            "{}: huntable entries changed",
            c.label
        );
        assert_eq!(
            after.areas[..before.areas.len()],
            before.areas[..],
            "{}: maps changed",
            c.label
        );
        assert_eq!(after.start, before.start, "{}", c.label);
        // Weapons: none lost; the menu still lists the game's weapons in
        // order. (Which block a weapon slot holds is C2's.)
        assert!(
            after.weapons.len() >= before.weapons.len(),
            "{}: weapons lost",
            c.label
        );
        assert!(
            mismatched.is_empty(),
            "{}: menu and _RES weapons disagree: {mismatched:?}",
            c.label
        );
        // Every character keeps the slot it had without the add-on.
        for (k, v) in &m0 {
            let after = m1.iter().find(|(x, _)| x == k).map(|(_, v)| v);
            assert!(
                after.is_some_and(|a| v.iter().all(|n| a.contains(n))),
                "{}: slot {k} lost members: {v:?} -> {after:?}",
                c.label
            );
        }
        // Fallen Kings: each licence translates to one combined slot whose
        // entry is that licence, identically with and without the add-on;
        // its conditional animals resolve the same.
        for (l0, l1, o0, o1) in &fk_checks {
            assert_eq!(l0, l1, "{}: FK licence mapping changed", c.label);
            assert_eq!(l1.len(), 8, "{}: FK licences", c.label);
            let fk_menu = MenuData::from_res(&parse(
                &std::fs::read(fk.join("HUNTDAT/_MENU.TXT")).expect("fk menu"),
            ));
            for (k, to, names) in l1 {
                assert_eq!(to.len(), 1, "{}: FK licence {k} split: {to:?}", c.label);
                assert_eq!(
                    names[0], fk_menu.huntables[*k].name,
                    "{}: FK licence {k}",
                    c.label
                );
            }
            assert_eq!(o0, o1, "{}: FK conditional outcomes changed", c.label);
            assert!(
                o1.iter().any(|o| o.contains("Lusotitan")),
                "{}: {o1:?}",
                c.label
            );
        }
    }
    coverage.finish();
}

/// A scratch folder removed when dropped (also when a check fails).
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
