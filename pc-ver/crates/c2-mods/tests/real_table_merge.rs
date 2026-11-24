//! C5-A real-mod validation (local `source/` assets; skipped when absent).
//! Add-ons made for the base game over combined games: every spawn, pack
//! and trophy link of an add-on's characters must resolve to the group its
//! own game meant (the group's content, compared through the links it
//! holds), no standalone's link may change, and an add-on's intended change
//! to a base group must survive. `-- --nocapture` prints the per-case
//! report; `C2_PROBE_REPORT_ONLY=1` prints without asserting.
#![allow(clippy::expect_used)]

mod real_data;

use std::path::{Path, PathBuf};

use c2_formats::res_txt::{Block, ResTxt};
use c2_mods::standalone::{add_on_sources, build, Ambients, Options};
use c2_mods::table_merge::Class;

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

/// A group of a game, as text with the groups its links reach spelled out.
fn resolved(res: &ResTxt, table: &str, sub: &str, g: usize) -> Option<String> {
    let v = c2_mods::table_merge::View::of(res);
    let l = match table {
        "spawntable" => c2_mods::table_merge::Link::Spawn,
        "packtable" => c2_mods::table_merge::Link::Pack,
        _ => c2_mods::table_merge::Link::Trophy,
    };
    let _ = sub;
    v.canon(l, i64::try_from(g).ok()?)
}

/// What every link of character `b` resolves to, in link order.
fn reach(res: &ResTxt, b: &Block) -> Vec<(String, Option<String>)> {
    c2_mods::table_merge::links(b)
        .into_iter()
        .map(|(l, v)| {
            let (t, s) = match l {
                c2_mods::table_merge::Link::Spawn => ("spawntable", "spawngroup"),
                c2_mods::table_merge::Link::Pack => ("packtable", "packgroup"),
                c2_mods::table_merge::Link::Trophy => ("trophytable", "trophygroup"),
            };
            (
                l.word().to_string(),
                usize::try_from(v).ok().and_then(|g| resolved(res, t, s, g)),
            )
        })
        .collect()
}

struct Case {
    label: &'static str,
    overlay: bool,
    games: Vec<PathBuf>,
    addons: Vec<PathBuf>,
}

fn run(i: usize, c: &Case, p: &Paths) -> (ResTxt, ResTxt, c2_mods::Pack, usize) {
    let (a, b, pk, n, _) = run_full(i, c, p);
    (a, b, pk, n)
}

/// [`run`], also with where each combined game's groups went.
fn run_full(
    i: usize,
    c: &Case,
    p: &Paths,
) -> (
    ResTxt,
    ResTxt,
    c2_mods::Pack,
    usize,
    c2_mods::table_merge::Layout,
) {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../(testing)/real-tables-{}-{i}",
        std::process::id()
    ));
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
    let base_chars = built.base_chars;
    let ids: Vec<String> = c
        .games
        .iter()
        .map(|g| {
            if *g == p.fk {
                "fk".into()
            } else if *g == p.gr {
                "gr".into()
            } else {
                g.display().to_string()
            }
        })
        .collect();
    let layout = built.layout(&ids);
    let res = (written(&none), written(&pk));
    let _ = std::fs::remove_dir_all(&out);
    (res.0, res.1, pk, base_chars, layout)
}

#[test]
fn real_add_ons_keep_their_own_groups() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let cases = [
        Case {
            label: "base + MAD2",
            overlay: false,
            games: vec![],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + ME + MAD2",
            overlay: true,
            games: vec![],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + ME + FK + MAD2",
            overlay: true,
            games: vec![p.fk.clone()],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + ME + GR + MAD2",
            overlay: true,
            games: vec![p.gr.clone()],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + ME + FK + GR + MAD2",
            overlay: true,
            games: vec![p.fk.clone(), p.gr.clone()],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + ME + GR + FK + MAD2",
            overlay: true,
            games: vec![p.gr.clone(), p.fk.clone()],
            addons: vec![p.mad2.clone()],
        },
        Case {
            label: "base + ME + FK + Classic Trophy Room",
            overlay: true,
            games: vec![p.fk.clone()],
            addons: vec![p.ctr.clone()],
        },
        Case {
            label: "base + ME + FK + Triassic MEE",
            overlay: true,
            games: vec![p.fk.clone()],
            addons: vec![p.tri.clone()],
        },
        Case {
            label: "base + ME + FK + CTR + Triassic",
            overlay: true,
            games: vec![p.fk.clone()],
            addons: vec![p.ctr.clone(), p.tri.clone()],
        },
        Case {
            label: "base + ME + FK + Triassic + CTR",
            overlay: true,
            games: vec![p.fk.clone()],
            addons: vec![p.tri.clone(), p.ctr.clone()],
        },
        Case {
            label: "base + ME + FK + GR + all three",
            overlay: true,
            games: vec![p.fk.clone(), p.gr.clone()],
            addons: vec![p.mad2.clone(), p.ctr.clone(), p.tri.clone()],
        },
    ];
    let mut failed = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let (before, after, pk, base_chars) = run(i, c, &p);
        let t = &pk.tables;
        let ids: Vec<String> = pk.mods.iter().map(|m| m.manifest.info.id.clone()).collect();
        let own = |class| {
            t.findings
                .iter()
                .filter(|f| ids.contains(&f.source) && f.class == class)
                .count()
        };
        let sc = |r: &ResTxt, k: &str| r.section(k).map(|s| s.subs.len()).unwrap_or_default();
        println!(
            "== {}: valid {} dangling {} cross {} ambiguous {}; add-on links dangling {} cross {}; spawn groups {} -> {}",
            c.label,
            t.valid,
            t.count(Class::Dangling),
            t.count(Class::CrossSource),
            t.count(Class::Ambiguous),
            own(Class::Dangling),
            own(Class::CrossSource),
            sc(&before, "spawntable"),
            sc(&after, "spawntable"),
        );
        for n in pk.notes.iter().filter(|n| n.contains("link(s)")) {
            println!("   {n}");
        }
        // Every link an add-on's character makes resolves to its own group.
        let bad = own(Class::Dangling) + own(Class::CrossSource);
        // Characters of the combine (past the base's) reach what they did.
        let (cb, ca) = (
            before.section("characters").expect("characters"),
            after.section("characters").expect("characters"),
        );
        let mut moved = 0;
        for (k, b) in cb.blocks.iter().enumerate().skip(base_chars) {
            if ca.blocks.get(k) == Some(b) || ca.blocks.get(k).is_some_and(|a| name(a) == name(b)) {
                // Same character (not an add-on's replacement): same targets,
                // judged by the content they resolve to, not the number.
                let a = &ca.blocks[k];
                let spawn_pack = |r: &[(String, Option<String>)]| {
                    r.iter()
                        .filter(|(w, _)| !w.starts_with("tropgroup"))
                        .cloned()
                        .collect::<Vec<_>>()
                };
                if spawn_pack(&reach(&before, b)) != spawn_pack(&reach(&after, a)) {
                    moved += 1;
                    println!("   standalone '{}' reaches other groups", name(b));
                }
            }
        }
        println!("   standalone characters whose spawn/pack targets changed: {moved}");
        if !report_only() && (bad != 0 || moved != 0) {
            failed.push(c.label);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// Map Ambient Demo 2's Velociraptor pack is its own definition, never a
/// Fallen Kings or Genesis Redux pack.
#[test]
fn map_ambient_demo_two_velociraptor_pack_is_its_own() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let own = parse(&std::fs::read(p.mad2.join("HUNTDAT/_RES.TXT")).expect("own"));
    let want = own
        .section("characters")
        .expect("characters")
        .blocks
        .iter()
        .filter(|b| name(b) == "Velociraptor")
        .map(|b| reach(&own, b))
        .collect::<Vec<_>>();
    assert!(!want.is_empty());
    for (i, games) in [
        vec![p.fk.clone()],
        vec![p.gr.clone()],
        vec![p.fk.clone(), p.gr.clone()],
        vec![p.gr.clone(), p.fk.clone()],
    ]
    .into_iter()
    .enumerate()
    {
        let c = Case {
            label: "velociraptor",
            overlay: true,
            games,
            addons: vec![p.mad2.clone()],
        };
        let (_, after, _, _) = run(100 + i, &c, &p);
        let got: Vec<_> = after
            .section("characters")
            .expect("characters")
            .blocks
            .iter()
            .filter(|b| name(b).starts_with("Velociraptor"))
            .map(|b| reach(&after, b))
            .collect();
        // Every Velociraptor of the merged game that carries a pack link
        // reaches the add-on's definition.
        for w in want
            .iter()
            .filter(|w| w.iter().any(|(k, _)| k.starts_with("packinfo")))
        {
            assert!(got.contains(w), "case {i}: {w:?} not in {got:?}");
        }
    }
}

/// Triassic MEE's changes to the base's spawn groups are kept.
#[test]
fn triassic_changes_to_the_base_spawn_group_are_kept() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let own = parse(&std::fs::read(p.tri.join("HUNTDAT/_RES.TXT")).expect("own"));
    let me = parse(&std::fs::read(p.me.join("HUNTDAT/_RES.TXT")).expect("me"));
    let changed: Vec<usize> = (0..3)
        .filter(|&g| {
            resolved(&own, "spawntable", "spawngroup", g)
                != resolved(&me, "spawntable", "spawngroup", g)
        })
        .collect();
    assert!(!changed.is_empty(), "Triassic changes a base spawn group");
    let c = Case {
        label: "triassic",
        overlay: true,
        games: vec![p.fk.clone()],
        addons: vec![p.tri.clone()],
    };
    let (_, after, _, _) = run(200, &c, &p);
    for g in changed {
        assert_eq!(
            resolved(&after, "spawntable", "spawngroup", g),
            resolved(&own, "spawntable", "spawngroup", g),
            "base spawn group {g}"
        );
    }
}

/// The `tropPos` of every spot the engine gives each character of `res`,
/// by name, as `Tables::read` binds them in the trophy room.
fn engine_spots(res: &ResTxt) -> Vec<(String, Vec<usize>)> {
    let hunt = c2_formats::mee::Hunt {
        area: None,
        time: 1,
        picked: c2_formats::bits::Bits::NONE,
    };
    let t = c2_formats::mee::Tables::read(res, &hunt);
    res.section("characters")
        .expect("characters")
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let mut v: Vec<usize> = t
                .trophies
                .iter()
                .filter(|s| s.chars.contains(&i))
                .map(|s| s.pos)
                .collect();
            v.sort_unstable();
            (name(b), v)
        })
        .collect()
}

/// C5-D: an add-on's characters get the trophy spots its own game gives
/// them, read by the engine's parser, not by the merge's own view.
#[test]
fn real_add_on_trophy_spots_are_what_the_engine_binds() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let mut failed = Vec::new();
    for (label, addon) in [
        ("Map Ambient Demo 2", &p.mad2),
        ("Classic Trophy Room", &p.ctr),
        ("Triassic MEE", &p.tri),
    ] {
        let own = engine_spots(&parse(
            &std::fs::read(addon.join("HUNTDAT/_RES.TXT")).expect("own"),
        ));
        for (k, games) in [vec![], vec![p.fk.clone()], vec![p.fk.clone(), p.gr.clone()]]
            .into_iter()
            .enumerate()
        {
            let c = Case {
                label: "spots",
                overlay: true,
                games,
                addons: vec![addon.clone()],
            };
            let (_, after, _, _) = run(300 + k, &c, &p);
            let got = engine_spots(&after);
            let mut with = 0;
            let mut wrong = 0;
            for (n, want) in own.iter().filter(|(_, w)| !w.is_empty()) {
                // The merged game's characters of that name (a standalone
                // may carry the name too).
                with += 1;
                // A name the game has gets the add-on after it.
                let same = |m: &str| m == n || m.starts_with(&format!("{n} ("));
                if !got.iter().any(|(m, g)| same(m) && g == want) {
                    wrong += 1;
                    println!(
                        "   {label} #{k}: {n:?} wants {want:?}, has {:?}",
                        got.iter()
                            .filter(|(m, _)| same(m))
                            .map(|(_, g)| g.clone())
                            .collect::<Vec<_>>()
                    );
                }
            }
            println!("== {label}, {k} standalone(s): {with} characters with spots, {wrong} without theirs");
            if wrong != 0 {
                failed.push(format!("{label} #{k}"));
            }
        }
    }
    assert!(report_only() || failed.is_empty(), "{failed:?}");
}

/// Spots a character gets through its `trophygroup`s (not inline ones), as
/// the engine binds them: (name, `tropPos` list).
fn group_spots(res: &ResTxt) -> Vec<(String, Vec<usize>)> {
    let hunt = c2_formats::mee::Hunt {
        area: None,
        time: 1,
        picked: c2_formats::bits::Bits::NONE,
    };
    let t = c2_formats::mee::Tables::read(res, &hunt);
    res.section("characters")
        .expect("characters")
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let mut v: Vec<usize> = t
                .trophies
                .iter()
                .filter(|s| s.group.is_some() && s.chars.contains(&i))
                .map(|s| s.pos)
                .collect();
            v.sort_unstable();
            (name(b), v)
        })
        .collect()
}

/// C5-B: Fallen Kings' and Genesis Redux's own trophy groups reach their
/// own animals in every combination (`C2_PROBE_REPORT_ONLY=1` prints only).
#[test]
fn real_standalone_trophy_groups_are_preserved() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let own = |dir: &Path| {
        let r = parse(
            &std::fs::read(dir.join("HUNTDAT/_RES.TXT"))
                .or_else(|_| std::fs::read(dir.join("HUNTDAT/_res.txt")))
                .expect("own"),
        );
        let groups = c2_mods::table_merge::View::of(&r);
        let n = groups.len(c2_mods::table_merge::Link::Trophy);
        let spots = group_spots(&r);
        (n, spots)
    };
    let read_own = |dir: &Path| {
        parse(
            &std::fs::read(dir.join("HUNTDAT/_RES.TXT"))
                .or_else(|_| std::fs::read(dir.join("HUNTDAT/_res.txt")))
                .expect("own"),
        )
    };
    let (fk_res, gr_res) = (read_own(&p.fk), read_own(&p.gr));
    let (fk_n, fk) = own(&p.fk);
    let (gr_n, gr) = own(&p.gr);
    let total = |v: &[(String, Vec<usize>)]| v.iter().map(|(_, s)| s.len()).sum::<usize>();
    let linked = |v: &[(String, Vec<usize>)]| v.iter().filter(|(_, s)| !s.is_empty()).count();
    println!(
        "source: Fallen Kings {fk_n} groups, {} characters, {} authored group spots; Genesis Redux {gr_n} groups, {} characters, {} spots",
        linked(&fk),
        total(&fk),
        linked(&gr),
        total(&gr)
    );
    let mut failed = Vec::new();
    for (label, games, owners) in [
        ("FK", vec![p.fk.clone()], vec![("FK", &fk)]),
        ("GR", vec![p.gr.clone()], vec![("GR", &gr)]),
        (
            "FK+GR",
            vec![p.fk.clone(), p.gr.clone()],
            vec![("FK", &fk), ("GR", &gr)],
        ),
        (
            "GR+FK",
            vec![p.gr.clone(), p.fk.clone()],
            vec![("GR", &gr), ("FK", &fk)],
        ),
    ] {
        let c = Case {
            label: "trophies",
            overlay: true,
            games,
            addons: vec![],
        };
        let (_, after, pk, _, layout) = run_full(400 + failed.len(), &c, &p);
        let got = group_spots(&after);
        let v = c2_mods::table_merge::View::of(&after);
        println!(
            "== {label}: combined trophy groups {}; dangling {} cross {} ambiguous {}",
            v.len(c2_mods::table_merge::Link::Trophy),
            pk.tables.count(Class::Dangling),
            pk.tables.count(Class::CrossSource),
            pk.tables.count(Class::Ambiguous)
        );
        for (src, spots) in owners {
            // The game's characters, in order, are where its indices put them.
            let want = total(spots);
            let kept: usize = spots
                .iter()
                .filter(|(_, s)| !s.is_empty())
                .map(|(n, s)| {
                    let same = |m: &str| m == n || m.starts_with(&format!("{n} ("));
                    let has = got.iter().any(|(m, g)| same(m) && g == s);
                    if has {
                        s.len()
                    } else {
                        0
                    }
                })
                .sum();
            println!("   {src}: authored group spots {want}, resolved identically {kept}");
            // The game's own trophy groups, spot for spot, where they went.
            let id = src.to_lowercase();
            let (own_res, _) = if src == "FK" {
                (&fk_res, 0)
            } else {
                (&gr_res, 0)
            };
            let own_spots = group_tropinfos(own_res, 0..usize::MAX);
            let range = layout
                .games
                .iter()
                .find(|x| x.source == id)
                .map(|x| x.groups[2].clone())
                .expect("placed");
            let moved = group_tropinfos(&after, range.clone());
            println!(
                "   {src}: group spots authored {own_spots}, in combined groups {range:?}: {moved}"
            );
            if own_spots != moved {
                failed.push(format!("{label}/{src}: group spots {moved}/{own_spots}"));
            }
            if kept != want {
                failed.push(format!("{label}/{src}: {kept}/{want}"));
            }
        }
        // Positions several groups of different sources share (reported only).
        let t = c2_formats::mee::Tables::read(
            &after,
            &c2_formats::mee::Hunt {
                area: None,
                time: 1,
                picked: c2_formats::bits::Bits::NONE,
            },
        );
        let src_of = |g: i32| -> String {
            let g = g as usize;
            if g < layout.base[2] {
                return "base".into();
            }
            layout
                .games
                .iter()
                .find(|x| x.groups[2].contains(&g))
                .map_or("add-on".into(), |x| x.source.clone())
        };
        let mut by_pos: std::collections::BTreeMap<
            usize,
            std::collections::BTreeSet<(String, i32)>,
        > = Default::default();
        for s in t.trophies.iter().filter(|s| s.group.is_some()) {
            let g = s.group.unwrap_or(0);
            by_pos.entry(s.pos).or_default().insert((src_of(g), g));
        }
        let cross: Vec<_> = by_pos
            .iter()
            .filter(|(_, v)| {
                v.iter()
                    .map(|(s, _)| s)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    > 1
            })
            .collect();
        println!(
            "   group spots {}; landing cells they use {} (highest {}); positions shared by groups of different sources: {}",
            t.trophies.iter().filter(|s| s.group.is_some()).count(),
            by_pos.len(),
            by_pos.keys().max().copied().unwrap_or(0),
            cross.len()
        );
        for (pos, v) in cross.iter().take(8) {
            println!("     tropPos {pos}: {v:?}");
        }
    }
    assert!(report_only() || failed.is_empty(), "{failed:?}");
}

/// `tropinfo` spots held by the trophy groups numbered in `range`.
fn group_tropinfos(res: &ResTxt, range: std::ops::Range<usize>) -> usize {
    c2_mods::table_merge::groups(res, c2_mods::table_merge::Link::Trophy)
        .iter()
        .enumerate()
        .filter(|(i, _)| range.contains(i))
        .map(|(_, g)| {
            g.block
                .subs
                .iter()
                .filter(|s| s.name.contains("tropinfo"))
                .count()
        })
        .sum()
}
