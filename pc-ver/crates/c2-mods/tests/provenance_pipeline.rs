//! P0.1 (docs/DECISIONS.md D57): the source-to-packed mapping through the
//! real combine (`standalone::build`, add-ons over it), not hand-made
//! indices. Twins share a name, a model and a top-level AI and differ only
//! by position and conditional blocks (the shape of Fallen Kings'
//! Creosaurus), so only the combiner's provenance and the source's order
//! can tell them apart.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::res_txt::ResTxt;
use c2_mods::species::addon::discover_addons;
use c2_mods::species::packed::{base_indices, check_sources, infer_prefix, pack, Mapping, Packed};
use c2_mods::species::{discover, Registry, Source};
use c2_mods::standalone::{add_on_sources, build, Ambients, Built, Options};

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, d).expect("write");
    }
}

fn model() -> Vec<u8> {
    use c2_formats::car::{self, Animation, Car};
    use c2_formats::model::{Mesh, Vertex};
    let mut name_raw = [0u8; 32];
    name_raw[..5].copy_from_slice(b"stand");
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![Vertex {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                owner: 0,
                hide: 0,
            }],
            faces: vec![],
            texture: vec![],
        },
        animations: vec![Animation {
            name_raw,
            kps: 2,
            frames: 1,
            data: vec![0; 3],
        }],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

const TAIL: &str = "spawntable {\n spawngroup {\n  spawnmax = 3\n }\n}\n\
prices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";
const LINK: &str = " spawninfo {\n  spawngroup = 0\n }\n";

/// A game: the hunter, then `body`.
fn res(body: &str) -> String {
    format!(
        "characters {{\n{{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}}\n{body}}}\n{TAIL}"
    )
}

/// Two characters of one name, model and AI (a roamer and a menu animal),
/// a filler between them, and optionally a stray nameless block that the
/// combine leaves out.
fn twins(name: &str, file: &str, stray: bool) -> String {
    let stray = if stray {
        "{\n file = 'stray.car'\n ai = 0\n}\n"
    } else {
        ""
    };
    res(&format!(
        "{{\n name = '{name}'\n file = '{file}'\n ai = 15\n{LINK}}}\n\
         {{\n name = 'Filler {name}'\n file = 'filler_{file}'\n ai = 1\n{LINK}}}\n\
         {stray}\
         {{\n name = '{name}'\n file = '{file}'\n ai = 15\n callNo = 0\n{LINK}}}\n"
    ))
}

const MENU_TAIL: &str = "prices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";

struct World {
    root: PathBuf,
    base: PathBuf,
    games: Vec<PathBuf>,
    out: PathBuf,
}

impl World {
    /// A base with one Raptor, and one standalone per `(folder, name, stray)`.
    fn new(tag: &str, games: &[(&str, &str, bool)]) -> Self {
        let root = std::env::temp_dir().join(format!("c2-provenance-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("base");
        write(
            &base,
            &[
                (
                    "HUNTDAT/_RES.TXT",
                    res(&format!(
                        "{{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n{LINK}}}\n"
                    ))
                    .as_bytes(),
                ),
                (
                    "HUNTDAT/_MENU.TXT",
                    format!("characters {{\n{{\n name = 'Raptor'\n ai = 15\n}}\n}}\n{MENU_TAIL}")
                        .as_bytes(),
                ),
                ("HUNTDAT/hunter.car", &model()),
                ("HUNTDAT/velo.car", b"base raptor"),
                ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
                ("HUNTDAT/MENU/DINO1.TGA", b"pic"),
            ],
        );
        let mut dirs = Vec::new();
        for (folder, name, stray) in games {
            let d = root.join(folder);
            let file = format!("{}.car", name.to_ascii_lowercase());
            let filler = format!("filler_{file}");
            write(
                &d,
                &[
                    ("HUNTDAT/_RES.TXT", twins(name, &file, *stray).as_bytes()),
                    (&format!("HUNTDAT/{file}"), name.as_bytes()),
                    (&format!("HUNTDAT/{filler}"), b"filler"),
                    ("HUNTDAT/AREAS/AREA1.MAP", b"a map"),
                    ("HUNTDAT/MENU/DINO1.TGA", b"pic"),
                ],
            );
            dirs.push(d);
        }
        let out = root.join("out");
        World {
            root,
            base,
            games: dirs,
            out,
        }
    }

    fn options(&self) -> Options {
        Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default(); self.games.len()],
            unlisted: Vec::new(),
        }
    }

    fn build(&self) -> Built {
        build(
            std::slice::from_ref(&self.base),
            &self.games,
            &self.out,
            &self.options(),
        )
        .expect("build")
    }

    fn combined_res(&self) -> ResTxt {
        let text = std::fs::read_to_string(self.out.join("HUNTDAT/_RES.TXT")).expect("_RES.TXT");
        ResTxt::parse(&text).expect("parse")
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn registry(
    id: &str,
    res: &ResTxt,
    menu: &[&str],
    combined: Option<Vec<(usize, usize)>>,
) -> Registry {
    let menu: Vec<String> = menu.iter().map(|s| s.to_string()).collect();
    let mut r = discover(&Source {
        id,
        res,
        menu: &menu,
        areas: &[1],
        loose_models: &[],
        model: None,
    })
    .expect("discover");
    r.combined = combined;
    r
}

fn read(dir: &Path) -> ResTxt {
    let t = std::fs::read_to_string(dir.join("HUNTDAT/_RES.TXT")).expect("_RES.TXT");
    ResTxt::parse(&t).expect("parse")
}

/// `(source character, combined index)` of every packed variant of `source`.
fn placed(p: &Packed, source: &str) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = p
        .sources
        .iter()
        .filter(|s| s.id == source)
        .flat_map(|s| &s.species)
        .flat_map(|s| &s.morphs)
        .flat_map(|m| &m.variants)
        .map(|v| (v.source_index, v.index))
        .collect();
    v.sort();
    v
}

/// The base and each standalone (`names`, in the combine's order) mapped
/// the way a build does: the combiner's own provenance, base included.
fn pack_world(w: &World, built: &Built, names: &[&str]) -> (Vec<Registry>, ResTxt) {
    let res = w.combined_res();
    let mut regs = vec![registry(
        c2_mods::variants::BASE,
        &read(&w.base),
        &["Raptor"],
        Some(built.base.indices.clone()),
    )];
    for ((dir, name), placed) in w.games.iter().zip(names).zip(&built.games) {
        regs.push(registry(
            name,
            &read(dir),
            &[name],
            Some(placed.indices.clone()),
        ));
    }
    (regs, res)
}

/// Each source's file prefix in the combined game (the base has none).
fn prefixes(regs: &[Registry], res: &ResTxt) -> Vec<Option<String>> {
    regs.iter()
        .map(|r| {
            (r.source != c2_mods::variants::BASE)
                .then(|| infer_prefix(r, res))
                .flatten()
        })
        .collect()
}

fn mappings<'a>(
    regs: &'a [Registry],
    prefixes: &'a [Option<String>],
) -> Vec<(&'a Registry, Mapping<'a>)> {
    regs.iter()
        .zip(prefixes)
        .map(|(r, prefix)| {
            let indices = r.combined.as_deref().expect("provenance");
            (
                r,
                Mapping::Combined {
                    prefix: prefix.as_deref(),
                    indices,
                },
            )
        })
        .collect()
}

/// Base + two standalones, in both orders: each source's twins are the
/// combiner's blocks, and a swap of the twins is caught by the order alone.
#[test]
fn twins_keep_their_blocks_in_both_standalone_orders() {
    for (tag, order) in [
        ("ab", [("Game A", "Alpha", true), ("Game B", "Beta", false)]),
        ("ba", [("Game B", "Beta", false), ("Game A", "Alpha", true)]),
    ] {
        let w = World::new(tag, &order);
        let built = w.build();
        let names: Vec<&str> = order.iter().map(|o| o.1).collect();
        let (regs, res) = pack_world(&w, &built, &names);
        let pre = prefixes(&regs, &res);
        let (p, notes) = pack(&mappings(&regs, &pre), &res);
        assert!(notes.is_empty(), "{tag}: {notes:?}");
        let check = check_sources(&p, &regs.iter().collect::<Vec<_>>(), &res);
        assert!(check.mismatches.is_empty(), "{tag}: {:?}", check.mismatches);
        assert!(check.unverified.is_empty(), "{tag}: {:?}", check.unverified);
        // The base and each game are where the combiner put them, and the
        // two orders give disjoint, increasing ranges.
        assert_eq!(placed(&p, "base"), [(1, 1)], "{tag}");
        let mut last = 1;
        for (name, g) in names.iter().zip(&built.games) {
            let got = placed(&p, name);
            let mut want = g.indices.clone();
            want.sort();
            // The roamer, the filler and the menu animal; the stray is not
            // placed.
            assert_eq!(got, want, "{tag} {name}");
            assert!(got.iter().all(|&(_, at)| at > last), "{tag} {name}");
            last = got.last().expect("placed").1;
        }
        // Swap one game's twins to each other's blocks: model and AI agree
        // (so `pack` itself accepts it), only the order disagrees.
        let g = &built.games[0].indices;
        let mut swapped = g.clone();
        let (first, last_twin) = (0, g.len() - 1);
        let (a, b) = (swapped[first].1, swapped[last_twin].1);
        swapped[first].1 = b;
        swapped[last_twin].1 = a;
        let mut bad = regs.clone();
        bad[1].combined = Some(swapped);
        let (p, _) = pack(&mappings(&bad, &pre), &res);
        let got = check_sources(&p, &bad.iter().collect::<Vec<_>>(), &res).mismatches;
        assert!(
            got.iter().any(|m| m.contains("order is not kept")),
            "{tag}: the swap of identical twins must fail: {got:?}"
        );
    }
}

/// Base alone: its characters are placed by their own indices, twins of the
/// base included, with or without the combiner's help.
#[test]
fn a_base_with_twins_maps_by_its_own_indices() {
    let root = std::env::temp_dir().join(format!("c2-provenance-{}-base", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    write(
        &root,
        &[(
            "HUNTDAT/_RES.TXT",
            twins("Creo", "creo.car", false).as_bytes(),
        )],
    );
    let res = read(&root);
    let mut base = registry(c2_mods::variants::BASE, &res, &["Creo"], None);
    let own = base_indices(&base).expect("the base has its own provenance");
    assert_eq!(own, [(0, 0), (1, 1), (2, 2), (3, 3)]);
    base.combined = Some(own.clone());
    let sources = [(
        &base,
        Mapping::Combined {
            prefix: None,
            indices: &own,
        },
    )];
    let (p, notes) = pack(&sources, &res);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(placed(&p, "base"), [(1, 1), (2, 2), (3, 3)]);
    let check = check_sources(&p, &[&base], &res);
    assert!(check.mismatches.is_empty(), "{:?}", check.mismatches);
    // No other source has provenance of its own to assume.
    let mut other = base.clone();
    other.source = "elsewhere".into();
    assert!(base_indices(&other).is_none());
    let _ = std::fs::remove_dir_all(&root);
}

/// A source character the combine leaves out (a nameless stray) is a gap,
/// not a failure, and shifts nothing after it.
#[test]
fn a_skipped_source_character_is_a_gap_not_a_failure() {
    let w = World::new("gap", &[("Game A", "Alpha", true)]);
    let built = w.build();
    let (regs, res) = pack_world(&w, &built, &["Alpha"]);
    let own: Vec<usize> = built.games[0].indices.iter().map(|i| i.0).collect();
    assert_eq!(own, [1, 2, 4], "the stray #3 is not placed");
    let pre = prefixes(&regs, &res);
    let (p, notes) = pack(&mappings(&regs, &pre), &res);
    assert!(notes.is_empty(), "{notes:?}");
    let check = check_sources(&p, &regs.iter().collect::<Vec<_>>(), &res);
    assert!(check.mismatches.is_empty(), "{:?}", check.mismatches);
}

/// No registry among the ones given: named, not skipped without a word.
#[test]
fn a_missing_source_registry_is_reported() {
    let w = World::new("missing", &[("Game A", "Alpha", false)]);
    let built = w.build();
    let (regs, res) = pack_world(&w, &built, &["Alpha"]);
    let pre = prefixes(&regs, &res);
    let (p, _) = pack(&mappings(&regs, &pre), &res);
    let only_base = [&regs[0]];
    let check = check_sources(&p, &only_base, &res);
    assert_eq!(check.unverified.len(), 1, "{:?}", check.unverified);
    assert!(check.unverified[0].starts_with("Alpha:"));
    assert!(check.mismatches.is_empty(), "{:?}", check.mismatches);
    // Two registries of one ID cannot be held to either.
    let twice = [&regs[0], &regs[1], &regs[1]];
    let check = check_sources(&p, &twice, &res);
    assert_eq!(check.unverified.len(), 1, "{:?}", check.unverified);
    assert!(check.unverified[0].contains("more than one"));
}

/// An add-on over a combined build: it replaces the base's Raptor (the
/// block keeps its model and AI, so only the merge's claim tells it from
/// the base's) and appends an animal. The base's Raptor is not mapped
/// twice; nothing is flagged; the standalone's twins stay put. Two add-ons
/// replacing the same character leave the later one the owner.
#[test]
fn add_ons_over_a_combined_build_do_not_disturb_provenance() {
    let w = World::new("addon", &[("Game A", "Alpha", false)]);
    let built = w.build();
    let games_dir = w.out.clone();
    // An add-on made for the combined game: its `_RES.TXT` is that game's
    // with the Raptor's health changed and `extra` appended.
    let addon = |name: &str, health: u32, extra: Option<&str>| {
        let mut r = w.combined_res();
        let blocks = &mut r
            .sections
            .iter_mut()
            .find(|s| s.name == "characters")
            .expect("characters")
            .blocks;
        blocks[1].entries.push(c2_formats::res_txt::Entry {
            key: "health".into(),
            value: health.to_string(),
        });
        if let Some(e) = extra {
            let more = ResTxt::parse(&res(e)).expect("extra");
            blocks.push(more.section("characters").expect("characters").blocks[1].clone());
        }
        let d = w.root.join(name);
        write(
            &d,
            &[
                ("HUNTDAT/_RES.TXT", r.write().as_bytes()),
                ("HUNTDAT/newbie.car", b"newbie"),
            ],
        );
        d
    };
    let first = addon(
        "addon-one",
        50,
        Some(&format!(
            "{{\n name = 'Newbie'\n file = 'newbie.car'\n ai = 16\n{LINK}}}\n"
        )),
    );
    let second = addon("addon-two", 60, None);
    let v = c2_mods::vanilla(std::slice::from_ref(&games_dir)).expect("vanilla");
    let load = |dir: &Path, id: &str| {
        let mut m = c2_mods::load_mod(&v, dir).expect("load");
        m.variant_origin = Some((id.into(), None));
        m
    };
    let o = w.options();
    let pack_res = |mods: Vec<c2_mods::ModSource>| {
        let pk = add_on_sources(
            &games_dir,
            mods,
            &built,
            &o,
            &c2_mods::BuildOptions::default(),
        )
        .expect("add-ons");
        let addons: Vec<_> = discover_addons(&pk)
            .into_iter()
            .map(|r| r.expect("addon registry"))
            .collect();
        (pk, addons)
    };
    for (tag, mods) in [
        ("one", vec![load(&first, "one")]),
        ("both", vec![load(&first, "one"), load(&second, "two")]),
    ] {
        let (pk, addons) = pack_res(mods);
        let res = pk.merged.res.clone();
        let (mut regs, _) = pack_world(&w, &built, &["Alpha"]);
        regs.truncate(2);
        let pre = prefixes(&regs, &res);
        let mut sources = mappings(&regs, &pre);
        for a in &addons {
            sources.push((&a.registry, Mapping::Indices(&a.indices)));
        }
        let (p, notes) = pack(&sources, &res);
        // The base's Raptor was replaced: the add-on owns that block.
        assert!(
            notes.iter().any(|n| n.starts_with("base:velo.car")),
            "{tag}: {notes:?}"
        );
        assert!(
            placed(&p, "base").is_empty(),
            "{tag}: {:?}",
            placed(&p, "base")
        );
        let mut all: Vec<&Registry> = regs.iter().collect();
        all.extend(addons.iter().map(|a| &a.registry));
        let check = check_sources(&p, &all, &res);
        assert!(check.mismatches.is_empty(), "{tag}: {:?}", check.mismatches);
        assert!(check.unverified.is_empty(), "{tag}: {:?}", check.unverified);

        // The standalone's characters are where the combine put them.
        let mut want = built.games[0].indices.clone();
        want.sort();
        assert_eq!(placed(&p, "Alpha"), want, "{tag}");
        // The appended animal is mapped to its own, new block.
        let blocks = &res.section("characters").expect("characters").blocks;
        let newbie = placed(&p, "one");
        // The Raptor stays the first add-on's only until a later add-on
        // replaces it too, and then it is that one's.
        let raptor_owner = if tag == "both" { "two" } else { "one" };
        assert_eq!(
            placed(&p, raptor_owner).first().map(|p| p.1),
            Some(1),
            "{tag}"
        );
        assert_eq!(
            newbie.len(),
            if tag == "both" { 1 } else { 2 },
            "{tag}: {newbie:?}"
        );
        assert!(
            newbie.iter().any(|&(_, at)| blocks[at]
                .get(&["name"])
                .is_some_and(|n| n.contains("Newbie"))),
            "{tag}: {newbie:?}"
        );
    }
}

/// ADDON-FULLRES: an add-on whose `_RES.TXT` is a whole copy of the *base*
/// game, laid over a combined build, keeps the standalone's characters. Its
/// extra block is appended, and provenance maps every animal.
#[test]
fn a_whole_base_copy_add_on_appends_and_keeps_the_standalones_animals() {
    let w = World::new("copy", &[("Game A", "Alpha", false)]);
    let built = w.build();
    let d = w.root.join("whole-copy");
    let copy = res(&format!(
        "{{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n health = 9\n{LINK}}}\n\
         {{\n name = 'Newbie'\n file = 'newbie.car'\n ai = 16\n{LINK}}}\n"
    ));
    write(
        &d,
        &[
            ("HUNTDAT/_RES.TXT", copy.as_bytes()),
            ("HUNTDAT/newbie.car", b"newbie"),
        ],
    );
    let v = c2_mods::vanilla(std::slice::from_ref(&w.out)).expect("vanilla");
    let mut m = c2_mods::load_mod(&v, &d).expect("load");
    m.variant_origin = Some(("copy".into(), None));
    let pk = add_on_sources(
        &w.out,
        vec![m],
        &built,
        &w.options(),
        &c2_mods::BuildOptions::default(),
    )
    .expect("add-ons");
    let addons: Vec<_> = discover_addons(&pk)
        .into_iter()
        .map(|r| r.expect("addon registry"))
        .collect();
    let res = pk.merged.res.clone();
    let (mut regs, _) = pack_world(&w, &built, &["Alpha"]);
    regs.truncate(2);
    let pre = prefixes(&regs, &res);
    let mut sources = mappings(&regs, &pre);
    for a in &addons {
        sources.push((&a.registry, Mapping::Indices(&a.indices)));
    }
    let (p, notes) = pack(&sources, &res);
    // Nothing of Alpha's is overwritten: no provenance note, and the
    // combined game's characters are intact, Newbie appended after them.
    assert!(notes.iter().all(|n| !n.starts_with("Alpha:")), "{notes:?}");
    let names: Vec<String> = res
        .section("characters")
        .expect("characters")
        .blocks
        .iter()
        .map(|b| {
            b.get(&["name"])
                .unwrap_or_default()
                .trim_matches('\'')
                .to_string()
        })
        .collect();
    let before: Vec<String> = w
        .combined_res()
        .section("characters")
        .expect("characters")
        .blocks
        .iter()
        .map(|b| {
            b.get(&["name"])
                .unwrap_or_default()
                .trim_matches('\'')
                .to_string()
        })
        .collect();
    assert_eq!(names[..before.len()], before[..], "{names:?}");
    assert_eq!(names.len(), before.len() + 1, "{names:?}");
    assert_eq!(names.last().map(String::as_str), Some("Newbie"));
    let mut all: Vec<&Registry> = regs.iter().collect();
    all.extend(addons.iter().map(|a| &a.registry));
    let check = check_sources(&p, &all, &res);
    assert!(check.mismatches.is_empty(), "{:?}", check.mismatches);
    // Every Alpha character keeps its combine placement.
    let mut want = built.games[0].indices.clone();
    want.sort();
    assert_eq!(placed(&p, "Alpha"), want);
}

/// ADDON-FULLRES: the base game's own slots still take positional
/// replacements (a renamed block at a base index), and an unchanged full
/// copy changes nothing. Characters are asserted by name, in order.
#[test]
fn full_copy_add_ons_replace_base_slots_only() {
    let w = World::new(
        "fullres",
        &[("Game A", "Alpha", false), ("Game B", "Beta", false)],
    );
    let built = w.build();
    let names = |r: &ResTxt| -> Vec<String> {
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
    };
    let before = names(&w.combined_res());
    let v = c2_mods::vanilla(std::slice::from_ref(&w.out)).expect("vanilla");
    let run = |tag: &str, edit: &dyn Fn(&mut Vec<c2_formats::res_txt::Block>)| {
        let mut r = w.combined_res();
        edit(
            &mut r
                .sections
                .iter_mut()
                .find(|s| s.name == "characters")
                .expect("characters")
                .blocks,
        );
        let d = w.root.join(tag);
        write(&d, &[("HUNTDAT/_RES.TXT", r.write().as_bytes())]);
        let mut m = c2_mods::load_mod(&v, &d).expect("load");
        m.variant_origin = Some((tag.into(), None));
        let pk = add_on_sources(&w.out, vec![m], &built, &w.options(), &Default::default())
            .expect("add-ons");
        names(&pk.merged.res)
    };
    // Unchanged copy: identical list.
    assert_eq!(run("same", &|_| {}), before);
    // A base slot renamed (the Raptor, #1): replaced in place, rest intact.
    let got = run("rename-base", &|b| {
        let n = b[1]
            .entries
            .iter()
            .position(|e| e.key == "name")
            .expect("name");
        b[1].entries[n].value = "'Deinonychus'".into();
    });
    assert_eq!(got[1], "Deinonychus");
    assert_eq!(got[2..], before[2..]);
    // Every standalone slot renamed (as a full copy of another game would
    // be): none replaced, each rename appended.
    let got = run("rename-standalone", &|b| {
        for blk in b.iter_mut().skip(2) {
            let n = blk
                .entries
                .iter()
                .position(|e| e.key == "name")
                .expect("name");
            let v = blk.entries[n].value.clone();
            blk.entries[n].value = format!("{}X'", v.trim_end_matches('\''));
        }
    });
    assert_eq!(got[..before.len()], before[..], "{got:?}");
    assert_eq!(got.len(), before.len() + (before.len() - 2));
}

/// ADDON-IDENTITY (C3, C4): an add-on's blocks that share a name stay
/// distinct blocks, none collides with the game's names, the area tie
/// reaches only the add-on's own blocks (not a base animal of the same
/// name), and provenance places each at the index the merge gave it.
#[test]
fn same_named_add_on_blocks_stay_distinct_and_restrictions_follow_indices() {
    let w = World::new("identity", &[("Game A", "Alpha", false)]);
    let built = w.build();
    let combined = w.combined_res();
    let d = w.root.join("twins-addon");
    let extra = format!(
        "{{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n{LINK}}}\n\
         {{\n name = 'Raptor'\n file = 'velo2.car'\n ai = 15\n{LINK}}}\n\
         {{\n name = 'Newbie'\n file = 'newbie.car'\n ai = 16\n{LINK}}}\n\
         {{\n name = 'Newbie'\n file = 'newbie2.car'\n ai = 16\n{LINK}}}\n"
    );
    let mut r = combined.clone();
    let more = ResTxt::parse(&res(&extra)).expect("extra");
    r.sections
        .iter_mut()
        .find(|s| s.name == "characters")
        .expect("characters")
        .blocks
        .extend(more.section("characters").expect("characters").blocks[1..].to_vec());
    write(
        &d,
        &[
            ("HUNTDAT/_RES.TXT", r.write().as_bytes()),
            ("HUNTDAT/newbie.car", b"n1"),
            ("HUNTDAT/newbie2.car", b"n2"),
            ("HUNTDAT/velo2.car", b"v2"),
        ],
    );
    let v = c2_mods::vanilla(std::slice::from_ref(&w.out)).expect("vanilla");
    let mut m = c2_mods::load_mod(&v, &d).expect("load");
    m.variant_origin = Some(("twins".into(), None));
    let pk = add_on_sources(
        &w.out,
        vec![m],
        &built,
        &w.options(),
        &c2_mods::BuildOptions::default(),
    )
    .expect("add-ons");
    let blocks = &pk
        .merged
        .res
        .section("characters")
        .expect("characters")
        .blocks;
    let before = combined
        .section("characters")
        .expect("characters")
        .blocks
        .len();
    // Four intended additions, four appended, none lost.
    assert_eq!(blocks.len(), before + 4);
    let name = |b: &c2_formats::res_txt::Block| {
        b.get(&["name"])
            .unwrap_or_default()
            .trim_matches('\'')
            .to_string()
    };
    let tail: Vec<String> = blocks[before..].iter().map(name).collect();
    assert_eq!(
        tail,
        [
            "Raptor (add-on)",
            "Raptor (add-on 2)",
            "Newbie",
            "Newbie (add-on)"
        ]
    );
    // Names are unique across the whole game, and the files stayed theirs.
    let all: Vec<String> = blocks.iter().map(|b| name(b).to_lowercase()).collect();
    let mut dedup = all.clone();
    dedup.sort();
    dedup.dedup();
    assert_eq!(dedup.len(), all.len(), "{all:?}");
    // The game's own animals keep their blocks (no area tie on a namesake).
    let base = combined.section("characters").expect("characters");
    // The area tie is in the pack's written `_RES.TXT`.
    let path = pk
        .vfs
        .resolve("huntdat/_res.txt")
        .expect("res")
        .path
        .clone();
    let written =
        ResTxt::parse(&String::from_utf8_lossy(&pk.vfs.read(&path).expect("read"))).expect("parse");
    let tied = &written.section("characters").expect("characters").blocks;
    for (got, want) in tied[..before].iter().zip(&base.blocks) {
        assert_eq!(got.subs, want.subs, "{}", name(want));
    }
    for b in &tied[before..] {
        assert!(
            b.subs.iter().any(|s| s.name.contains("area")),
            "added block not tied to the base areas: {b:?}"
        );
    }
    // The source's own names are kept.
    assert!(pk.mods[0]
        .renamed
        .iter()
        .any(|(n, o)| n == "raptor (add-on 2)" && o == "Raptor"));
    // Provenance places each block where the merge put it.
    let addons: Vec<_> = discover_addons(&pk)
        .into_iter()
        .map(|r| r.expect("addon registry"))
        .collect();
    let at: Vec<usize> = addons[0].indices.iter().map(|&(_, c)| c).collect();
    assert!(
        (before..before + 4).all(|i| at.contains(&i)),
        "indices {at:?}"
    );
}

/// ADDON-IDENTITY (C3/C4): four `Hornet` blocks of one add-on with the same
/// name, model and AI but different conditional data all survive, in source
/// order. Authored area lists are kept as written, an area-less condition
/// and a bare spawn are tied to the base areas, and the base animals are
/// untouched. Two add-ons that differ on the same `Hornet` conflict.
#[test]
fn four_hornets_with_different_conditions_all_survive() {
    let w = World::new("hornets", &[("Game A", "Alpha", false)]);
    let built = w.build();
    let combined = w.combined_res();
    let hornet =
        |cond: &str| format!("{{\n name = 'Hornet'\n file = 'hornet.car'\n ai = 15\n{cond}}}\n");
    let conds = [
        // authored area list
        " addition area3 {\n  spawninfo {\n   spawngroup = 0\n  }\n }\n".to_string(),
        // authored overwrite with areas
        " overwrite area2 {\n  spawninfo {\n   spawngroup = 0\n  }\n }\n".to_string(),
        // a condition naming no area
        " overwrite char1 {\n  spawninfo {\n   spawngroup = 0\n  }\n }\n".to_string(),
        // bare spawn
        LINK.to_string(),
    ];
    let make = |tag: &str, conds: &[String]| {
        let mut r = combined.clone();
        let body: String = conds.iter().map(|c| hornet(c)).collect();
        let more = ResTxt::parse(&res(&body)).expect("hornets");
        r.sections
            .iter_mut()
            .find(|s| s.name == "characters")
            .expect("characters")
            .blocks
            .extend(more.section("characters").expect("characters").blocks[1..].to_vec());
        let d = w.root.join(tag);
        write(
            &d,
            &[
                ("HUNTDAT/_RES.TXT", r.write().as_bytes()),
                ("HUNTDAT/hornet.car", b"h"),
            ],
        );
        let v = c2_mods::vanilla(std::slice::from_ref(&w.out)).expect("vanilla");
        let mut m = c2_mods::load_mod(&v, &d).expect("load");
        m.variant_origin = Some((tag.into(), None));
        m
    };
    let pk = add_on_sources(
        &w.out,
        vec![make("hornets-a", &conds)],
        &built,
        &w.options(),
        &c2_mods::BuildOptions::default(),
    )
    .expect("add-ons");
    let before = combined
        .section("characters")
        .expect("characters")
        .blocks
        .len();
    let path = pk
        .vfs
        .resolve("huntdat/_res.txt")
        .expect("res")
        .path
        .clone();
    let written =
        ResTxt::parse(&String::from_utf8_lossy(&pk.vfs.read(&path).expect("read"))).expect("parse");
    let blocks = &written.section("characters").expect("characters").blocks;
    assert_eq!(blocks.len(), before + 4);
    let subs: Vec<Vec<String>> = blocks[before..]
        .iter()
        .map(|b| b.subs.iter().map(|s| s.name.to_ascii_lowercase()).collect())
        .collect();
    assert_eq!(subs[0], ["addition area3"], "authored list kept");
    assert_eq!(subs[1], ["overwrite area2"], "authored list kept");
    assert!(
        subs[2][0].starts_with("overwrite char1 area") && subs[2][0].matches("area").count() >= 1,
        "{subs:?}"
    );
    assert!(subs[3][0].starts_with("addition area"), "{subs:?}");
    // No duplicated or contradictory area words in any condition.
    for s in subs.iter().flatten() {
        let words: Vec<&str> = s
            .split_whitespace()
            .filter(|w| w.starts_with("area"))
            .collect();
        let mut u = words.clone();
        u.sort();
        u.dedup();
        assert_eq!(words, u, "{s}");
    }
    // Order and source indices: Hornet, then the suffixed ones, in order.
    let names: Vec<String> = blocks[before..]
        .iter()
        .map(|b| {
            b.get(&["name"])
                .unwrap_or_default()
                .trim_matches('\'')
                .to_string()
        })
        .collect();
    assert_eq!(
        names,
        [
            "Hornet",
            "Hornet (add-on)",
            "Hornet (add-on 2)",
            "Hornet (add-on 3)"
        ]
    );
    let addons: Vec<_> = discover_addons(&pk)
        .into_iter()
        .map(|r| r.expect("addon registry"))
        .collect();
    let at: Vec<usize> = addons[0].indices.iter().map(|&(_, c)| c).collect();
    assert_eq!(at, (before..before + 4).collect::<Vec<_>>());
    // Base animals: no area words added by the add-on's ties.
    let base = combined.section("characters").expect("characters");
    for (got, want) in blocks[..before].iter().zip(&base.blocks) {
        assert_eq!(got.subs, want.subs);
    }

    // Two add-ons that differ on the same `Hornet`: reported, later wins.
    let pk = add_on_sources(
        &w.out,
        vec![
            make("hornets-b", &conds[..1]),
            make("hornets-c", &conds[1..2]),
        ],
        &built,
        &w.options(),
        &c2_mods::BuildOptions::default(),
    )
    .expect("add-ons");
    assert!(
        pk.merged
            .conflicts
            .iter()
            .any(|c| c.section == "characters" && c.what.contains("hornet")),
        "{:?}",
        pk.merged.conflicts
    );
}

/// ADDON-IDENTITY (C3, ownership): two add-ons each change the base Raptor
/// and add a `Newbie` of the same name but different content; one also adds
/// a second same-named block of its own. The shared targets are reported
/// conflicts won by the later add-on, nothing else is lost, and provenance
/// agrees with the merged game block for block.
#[test]
fn add_ons_meeting_on_one_target_conflict_and_ownership_follows_the_merge() {
    let w = World::new("meeting", &[("Game A", "Alpha", false)]);
    let built = w.build();
    let combined = w.combined_res();
    let before = combined
        .section("characters")
        .expect("characters")
        .blocks
        .len();
    let v = c2_mods::vanilla(std::slice::from_ref(&w.out)).expect("vanilla");
    let blk = |name: &str, file: &str| {
        format!("{{\n name = '{name}'\n file = '{file}'\n ai = 16\n{LINK}}}\n")
    };
    let make = |tag: &str, health: u32, extras: &str| {
        let mut r = combined.clone();
        let chars = &mut r
            .sections
            .iter_mut()
            .find(|s| s.name == "characters")
            .expect("characters")
            .blocks;
        chars[1].entries.push(c2_formats::res_txt::Entry {
            key: "health".into(),
            value: health.to_string(),
        });
        let more = ResTxt::parse(&res(extras)).expect("extras");
        chars.extend(more.section("characters").expect("characters").blocks[1..].to_vec());
        let d = w.root.join(tag);
        write(
            &d,
            &[
                ("HUNTDAT/_RES.TXT", r.write().as_bytes()),
                ("HUNTDAT/n_a.car", b"a"),
                ("HUNTDAT/n_b.car", b"b"),
                ("HUNTDAT/n_c.car", b"c"),
            ],
        );
        let mut m = c2_mods::load_mod(&v, &d).expect("load");
        m.variant_origin = Some((tag.into(), None));
        m
    };
    let a = make(
        "meet-a",
        11,
        &format!("{}{}", blk("Newbie", "n_a.car"), blk("Newbie", "n_c.car")),
    );
    let b = make("meet-b", 22, &blk("Newbie", "n_b.car"));
    let pk = add_on_sources(
        &w.out,
        vec![a, b],
        &built,
        &w.options(),
        &Default::default(),
    )
    .expect("add-ons");
    let blocks = &pk
        .merged
        .res
        .section("characters")
        .expect("characters")
        .blocks;
    let file = |i: usize| blocks[i].get(&["file"]).unwrap_or_default().to_string();
    // Raptor (base #1): the later add-on's change.
    assert_eq!(blocks[1].get(&["health"]), Some("22"));
    // First Newbie slot: the later add-on's block replaces the earlier's;
    // the earlier add-on's second Newbie keeps its own slot.
    assert_eq!(blocks.len(), before + 2);
    assert!(file(before).contains("n_b.car"), "{}", file(before));
    assert!(file(before + 1).contains("n_c.car"), "{}", file(before + 1));
    assert_eq!(
        [name_of(&blocks[before]), name_of(&blocks[before + 1])],
        ["Newbie", "Newbie (add-on)"].map(String::from)
    );
    let conflicts: Vec<(String, String)> = pk
        .merged
        .conflicts
        .iter()
        .map(|c| (c.section.clone(), c.what.clone()))
        .collect();
    assert!(
        conflicts.contains(&("characters".into(), "#1".into())),
        "{conflicts:?}"
    );
    assert!(
        conflicts.contains(&("characters".into(), "+newbie".into())),
        "{conflicts:?}"
    );
    assert_eq!(conflicts.len(), 2, "{conflicts:?}");
    // Provenance: add-on B owns Raptor and the first Newbie slot; add-on A
    // owns only its second Newbie and records being superseded.
    let addons: Vec<_> = discover_addons(&pk)
        .into_iter()
        .map(|r| r.expect("addon registry"))
        .collect();
    let at = |i: usize| -> Vec<usize> { addons[i].indices.iter().map(|&(_, c)| c).collect() };
    assert_eq!(at(1), vec![1, before]);
    assert_eq!(at(0), vec![before + 1]);
    assert!(addons[0]
        .relations
        .iter()
        .any(|r| matches!(r, c2_mods::species::addon::Relation::Superseded { .. })));
}

fn name_of(b: &c2_formats::res_txt::Block) -> String {
    b.get(&["name"])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}
