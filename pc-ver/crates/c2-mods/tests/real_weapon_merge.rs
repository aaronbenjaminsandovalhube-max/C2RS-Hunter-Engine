//! C2 real-mod validation (local `source/` assets; skipped when absent).
//! Add-ons made for the base game over combined games: no standalone weapon
//! may change, Map Ambient Demo 2's Speargun must be appended with its own
//! block, files, menu entry and price. `-- --nocapture` prints the
//! per-case report; `C2_PROBE_REPORT_ONLY=1` prints without asserting.
#![allow(clippy::expect_used)]

mod real_data;

use std::path::{Path, PathBuf};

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

fn get(b: &Block, k: &str) -> String {
    b.get(&[k])
        .unwrap_or_default()
        .trim()
        .trim_matches('\'')
        .to_string()
}

fn report_only() -> bool {
    std::env::var_os("C2_PROBE_REPORT_ONLY").is_some()
}

fn weapons(r: &ResTxt) -> Vec<Block> {
    r.section("weapons")
        .map(|s| s.blocks.clone())
        .unwrap_or_default()
}

/// A file of a folder, by case-insensitive relative path.
fn find_ci(dir: &Path, rel: &str) -> Option<PathBuf> {
    let mut at = dir.to_path_buf();
    for part in rel.split('/') {
        at = std::fs::read_dir(&at)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(part))
            })?;
    }
    Some(at)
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

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Case {
    label: &'static str,
    overlay: bool,
    games: Vec<PathBuf>,
    addons: Vec<PathBuf>,
}

struct Paths {
    base: PathBuf,
    me: PathBuf,
    mad2: PathBuf,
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
        fk: game_root(&s.join("mods-extracted/fallen-kings"))?,
        gr: game_root(&s.join("mods-extracted/genesis-redux"))?,
    };
    (p.base.join("HUNTDAT").exists()
        && p.me.join("HUNTDAT").exists()
        && p.mad2.join("HUNTDAT/_RES.TXT").exists())
    .then_some(p)
}

/// One configuration: the report, and the checks every case must pass
/// (no standalone weapon changes, menu weapon n is the game's weapon n).
/// Returns the game without and with the add-ons, and the base's weapon
/// count.
fn run(i: usize, c: &Case, p: &Paths) -> (c2_mods::Pack, c2_mods::Pack, usize) {
    let scratch = Scratch(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../(testing)/real-weapon-{}-{i}",
        std::process::id()
    )));
    let out = scratch.0.clone();
    let _ = std::fs::remove_dir_all(&out);
    let mut bases = vec![p.base.clone()];
    if c.overlay {
        bases.push(p.me.clone());
    }
    let o = Options {
        ambients: Ambients::Tied,
        skip: vec![Default::default(); c.games.len()],
        unlisted: Vec::new(),
    };
    let built = build(&bases, &c.games, &out, &o).expect("build");
    let none = add_on_sources(&out, vec![], &built, &o, &Default::default()).expect("no add-ons");
    let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
    let sources = c
        .addons
        .iter()
        .map(|a| c2_mods::load_mod(&v, a).expect("load add-on"))
        .collect();
    let pk = add_on_sources(&out, sources, &built, &o, &Default::default()).expect("add-ons");
    let ((menu0, res0), (menu1, res1)) = (written(&none), written(&pk));
    let (w0, w1) = (weapons(&res0), weapons(&res1));
    let (o0, o1) = (MenuData::from_res(&menu0), MenuData::from_res(&menu1));
    let base = built.base_weapons;
    println!(
        "== {}: _RES weapons {} -> {}, menu weapons {} -> {}, huntables {} -> {}, maps {} -> {} (base weapons {base})",
        c.label,
        w0.len(),
        w1.len(),
        o0.weapons.len(),
        o1.weapons.len(),
        o0.huntables.len(),
        o1.huntables.len(),
        o0.areas.len(),
        o1.areas.len()
    );
    let replaced: Vec<String> = (0..base.min(w0.len()))
        .filter(|&k| w0.get(k) != w1.get(k))
        .map(|k| {
            format!(
                "#{} '{}' -> '{}'",
                k + 1,
                name(&w0[k]),
                w1.get(k).map(name).unwrap_or_default()
            )
        })
        .collect();
    println!("   base weapons changed: {replaced:?}");
    // Listed weapons keep their place; the unlisted ones (past the menu's
    // list, D4) stay at the end, after the additions.
    let listed = o0.weapons.len().min(w0.len());
    let shift = w1.len() - w0.len();
    let kept = (base..w0.len())
        .filter(|&k| w0.get(k) == w1.get(if k < listed { k } else { k + shift }))
        .count();
    println!(
        "   standalone weapons byte-identical: {kept}/{}",
        w0.len().saturating_sub(base)
    );
    for (k, b) in w1.iter().enumerate().take(listed + shift).skip(listed) {
        let price = o1.weapons.get(k).map(|w| (w.name.clone(), w.price));
        println!(
            "   appended #{}: '{}' file {} pic1 {} picc {} bModel {} shots {} reload {}; menu {:?}",
            k + 1,
            name(b),
            get(b, "file"),
            get(b, "pic1"),
            get(b, "picc"),
            get(b, "bModel"),
            get(b, "shots"),
            get(b, "reload"),
            price
        );
    }
    for m in &pk.mods {
        for (to, from) in &m.moved {
            println!("   asset `{}`: {from} -> {to}", m.manifest.info.id);
        }
    }
    for (path, by) in pk.file_conflicts() {
        if path.to_ascii_lowercase().contains("weapon")
            || path.to_ascii_lowercase().contains("menu")
        {
            println!("   file conflict: {path} {by:?}");
        }
    }
    for n in &pk.notes {
        let l = n.to_ascii_lowercase();
        if l.contains("weapon") {
            println!("   note: {n}");
        }
    }
    let changed: Vec<String> = res1
        .sections
        .iter()
        .filter(|s| !s.name.eq_ignore_ascii_case("weapons"))
        .filter(|s| res0.section(&s.name) != Some(*s))
        .map(|s| s.name.clone())
        .collect();
    println!(
        "   other _RES sections changed: {changed:?} (characters {} -> {})",
        res0.section("characters").map_or(0, |s| s.blocks.len()),
        res1.section("characters").map_or(0, |s| s.blocks.len())
    );
    if !report_only() {
        // The listed ones, then an add-on's additions, then the weapons the
        // games define without listing them (D4): each as it was.
        let listed = o0.weapons.len().min(w0.len());
        assert_eq!(
            w1.get(base..listed),
            w0.get(base..listed),
            "{}: a standalone weapon changed",
            c.label
        );
        assert_eq!(
            w1.get(w1.len() - (w0.len() - listed)..),
            w0.get(listed..),
            "{}: an unlisted weapon changed or moved off the end",
            c.label
        );
        let res_names: Vec<String> = w1.iter().map(|b| name(b).to_ascii_lowercase()).collect();
        let menu_names: Vec<String> = o1
            .weapons
            .iter()
            .map(|w| w.name.to_ascii_lowercase())
            .collect();
        // A game's menu names its weapons as it wrote them ('Tactical
        // Rifle' for `_RES`'s 'Tac Rifle', D4), so only an add-on's own
        // are compared with `_RES.TXT` by name; the rest are the game
        // without it (below).
        let from = o0.weapons.len().min(menu_names.len());
        assert_eq!(
            menu_names[from..],
            res_names[from..menu_names.len().min(res_names.len())],
            "{}: menu weapon n is not _RES weapon n",
            c.label
        );
        assert!(res_names.len() >= menu_names.len(), "{}", c.label);
        // Names and prices (an add-on's menu may edit a base entry's stats,
        // C1).
        let np = |v: &[c2_formats::menu_txt::MenuItem]| -> Vec<(String, i32)> {
            v.iter().map(|m| (m.name.clone(), m.price)).collect()
        };
        assert_eq!(
            np(&o1.weapons[..o0.weapons.len()]),
            np(&o0.weapons),
            "{}: menu weapons",
            c.label
        );
        assert_eq!(
            np(&o1.huntables[..o0.huntables.len()]),
            np(&o0.huntables),
            "{}",
            c.label
        );
        let ap = |v: &[c2_formats::menu_txt::MenuArea]| -> Vec<i32> {
            v.iter().map(|a| a.price).collect()
        };
        assert_eq!(
            ap(&o1.areas[..o0.areas.len()]),
            ap(&o0.areas),
            "{}",
            c.label
        );
    }
    (none, pk, base)
}

/// Map Ambient Demo 2's Speargun in the game `pk` (`none`: without it).
fn speargun_checks(label: &str, p: &Paths, none: &c2_mods::Pack, pk: &c2_mods::Pack) {
    let ((menu0, res0), (menu1, res1)) = (written(none), written(pk));
    let (w0, w1) = (weapons(&res0), weapons(&res1));
    let (o0, o1) = (MenuData::from_res(&menu0), MenuData::from_res(&menu1));
    let at = w1
        .iter()
        .position(|b| name(b) == "Speargun")
        .unwrap_or_else(|| panic!("{label}: no Speargun"));
    // At the menu's next number: past every listed weapon, before the ones
    // a game defines without listing (D4).
    assert_eq!(at, o0.weapons.len(), "{label}: Speargun appended");
    assert_eq!(w1.len(), w0.len() + 1, "{label}");
    let s = &w1[at];
    assert_eq!(get(s, "file"), "speargun15e20.car", "{label}");
    assert_eq!(get(s, "pic1"), "bullet6.tga", "{label}");
    assert_eq!(get(s, "bModel"), "harpoon2.car", "{label}");
    assert_eq!(get(s, "harpoon"), "TRUE", "{label}");
    let own = p.mad2.join("HUNTDAT");
    for f in [
        "speargun15e20.car",
        "bullet6.tga",
        "harpoon2.car",
        "chambpoon.tga",
    ] {
        let want = std::fs::read(find_ci(&own, &format!("WEAPONS/{f}")).expect(f)).expect(f);
        let got = pk
            .vfs
            .read(&format!("HUNTDAT/WEAPONS/{f}"))
            .unwrap_or_else(|_| panic!("{label}: {f} missing"));
        assert_eq!(got, want, "{label}: {f} is not the add-on's");
    }
    // Its menu entry: its own `_MENU.TXT` lists it at its weapon 7 with 80.
    assert_eq!(o1.weapons.len(), o0.weapons.len() + 1, "{label}");
    assert_eq!(
        (o1.weapons[at].name.as_str(), o1.weapons[at].price),
        ("Speargun", 80),
        "{label}"
    );
    let pic = |pk: &c2_mods::Pack, n: usize| {
        pk.vfs
            .read(&format!("HUNTDAT/MENU/PICS/WEAPON{n}.TGA"))
            .ok()
    };
    let txt =
        |pk: &c2_mods::Pack, n: usize| pk.vfs.read(&format!("HUNTDAT/MENU/TXT/WEAPON{n}.TXT")).ok();
    let own_pic = std::fs::read(find_ci(&own, "MENU/PICS/WEAPON7.tga").expect("pic")).expect("pic");
    let own_txt = std::fs::read(find_ci(&own, "MENU/TXT/WEAPON7.TXT").expect("txt")).expect("txt");
    assert_eq!(pic(pk, at + 1), Some(own_pic), "{label}: Speargun picture");
    assert_eq!(txt(pk, at + 1), Some(own_txt), "{label}: Speargun text");
    for n in 1..=o0.weapons.len() {
        if n > 6 {
            assert_eq!(pic(pk, n), pic(none, n), "{label}: weapon {n} picture");
            assert_eq!(txt(pk, n), txt(none, n), "{label}: weapon {n} text");
        }
    }
}

#[test]
fn map_ambient_demo_2_appends_its_speargun_and_keeps_every_standalone_weapon() {
    let Some(p) = paths() else {
        real_data::skip("local base game, mods or add-on not present");
        return;
    };
    let fk_res = parse(&std::fs::read(p.fk.join("HUNTDAT/_RES.TXT")).expect("fk res"));
    let gr_res = parse(&std::fs::read(p.gr.join("HUNTDAT/_RES.TXT")).expect("gr res"));
    let cases = [
        Case {
            label: "base + MAD2",
            overlay: false,
            games: vec![],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + FK",
            overlay: false,
            games: vec![p.fk.clone()],
            addons: vec![],
        },
        Case {
            label: "base + FK + MAD2",
            overlay: false,
            games: vec![p.fk.clone()],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + GR + MAD2",
            overlay: false,
            games: vec![p.gr.clone()],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + FK + GR + MAD2",
            overlay: false,
            games: vec![p.fk.clone(), p.gr.clone()],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + GR + FK + MAD2",
            overlay: false,
            games: vec![p.gr.clone(), p.fk.clone()],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + ME + FK + MAD2",
            overlay: true,
            games: vec![p.fk.clone()],
            addons: vec![p.mad2.clone()],
        },
    ];
    for (i, c) in cases.iter().enumerate() {
        let (none, pk, base) = run(i, c, &p);
        if report_only() || c.addons.is_empty() {
            continue;
        }
        speargun_checks(c.label, &p, &none, &pk);
        let (w0, w1) = (weapons(&written(&none).1), weapons(&written(&pk).1));
        // The standalones' first weapons, which the Speargun used to replace.
        if c.games.contains(&p.fk) {
            let camo = w0
                .iter()
                .position(|b| name(b) == "Camo Pistol")
                .expect("camo");
            assert!(camo >= base);
            assert_eq!(w1[camo], w0[camo], "{}: Camo Pistol", c.label);
            assert_eq!(get(&w1[camo], "file").to_ascii_lowercase(), {
                let f = get(&weapons(&fk_res)[0], "file");
                assert!(!f.is_empty());
                w1[camo]
                    .get(&["file"])
                    .map(|v| v.trim().trim_matches('\'').to_ascii_lowercase())
                    .unwrap_or_default()
            });
        }
        if c.games.contains(&p.gr) {
            let gr_file = get(&weapons(&gr_res)[0], "file").to_ascii_lowercase();
            let rifle = w0
                .iter()
                .position(|b| get(b, "file").to_ascii_lowercase().ends_with(&gr_file))
                .expect("GR rifle");
            assert!(rifle >= base);
            assert_eq!(name(&w1[rifle]), "Rifle");
            assert_eq!(w1[rifle], w0[rifle], "{}: GR Rifle", c.label);
        }
        if c.label == "base + FK + MAD2" {
            // C1's preserved 17 / 12 / 14 (15 before D4 listed Fallen Kings'
            // DP12 Pitbull, which its menu does not), plus the Speargun.
            let o = MenuData::from_res(&written(&pk).0);
            assert_eq!(
                (o.huntables.len(), o.areas.len(), o.weapons.len()),
                (17, 12, 15),
                "{}",
                c.label
            );
        }
    }
}

/// The other local add-ons with weapon data, over base + Fallen Kings: no
/// standalone weapon may change whatever they carry.
#[test]
fn other_addons_with_weapon_data_leave_standalone_weapons_alone() {
    let Some(p) = paths() else {
        real_data::skip("local base game, mods or add-on not present");
        return;
    };
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let extra = [
        (
            "base + ME + FK + Classic Trophy Room",
            s.join("mods-extracted/modders-edition/Classic Trophy Room"),
            true,
        ),
        (
            "base + FK + C2_GIGANTSPINO",
            s.join("addons-extracted/C2_GIGANTSPINO"),
            false,
        ),
        ("base + FK + Tany", s.join("addons-extracted/Tany"), false),
    ];
    let mut cases = real_data::Cases::default();
    for (i, (label, dir, overlay)) in extra.into_iter().enumerate() {
        if !dir.exists() {
            cases.missing(label, "add-on not present");
            continue;
        }
        let c = Case {
            label,
            overlay,
            games: vec![p.fk.clone()],
            addons: vec![dir],
        };
        run(100 + i, &c, &p);
        cases.ran();
    }
    cases.finish();
}
