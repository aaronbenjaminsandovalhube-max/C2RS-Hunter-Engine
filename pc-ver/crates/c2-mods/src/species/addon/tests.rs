//! Add-on discovery on synthetic builds (D29): replacements, additions,
//! a shared model file name, a shared character name, and load order.

use std::path::{Path, PathBuf};

use super::*;
use crate::pack::{build, load_mod, vanilla, ModSource};

const BASE: &str = "characters {\n\
{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Velociraptor'\n file = 'velo.car'\n ai = 13\n health = 5\n}\n\
{\n name = 'T-Rex'\n file = 'tirex.car'\n ai = 18\n health = 1024\n basescore = 25\n}\n\
}\n";

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{e}"));
        }
        std::fs::write(p, d).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// A fresh folder per call: tests run in parallel in one process.
fn tmp(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "c2-species-addon-{}-{n}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// A whole game copy (`HUNTDAT/_RES.TXT`) whose characters are `extra`
/// after the base's, with `t_rex` replacing the base T-Rex block.
fn addon(name: &str, t_rex: Option<&str>, extra: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let dir = tmp(name);
    let mut res = BASE.to_string();
    if let Some(t) = t_rex {
        res = res.replace(
            "{\n name = 'T-Rex'\n file = 'tirex.car'\n ai = 18\n health = 1024\n basescore = 25\n}\n",
            t,
        );
    }
    let res = res.replace("}\n}\n", &format!("}}\n{extra}}}\n"));
    let mut all: Vec<(&str, &[u8])> = vec![("HUNTDAT/_RES.TXT", res.as_bytes())];
    all.extend_from_slice(files);
    write(&dir, &all);
    dir
}

struct Fixture {
    base: PathBuf,
    a: PathBuf,
    b: PathBuf,
}

fn fixture() -> Fixture {
    let base = tmp("base");
    write(
        &base,
        &[
            ("HUNTDAT/_RES.TXT", BASE.as_bytes()),
            ("HUNTDAT/TIREX.CAR", b"rex"),
            ("HUNTDAT/VELO.CAR", b"velo"),
        ],
    );
    // A: replaces the T-Rex (its own model and stats) and adds a Saurus.
    let a = addon(
        "a",
        Some("{\n name = 'T-Rex'\n file = 'rex_a.car'\n ai = 18\n health = 900\n basescore = 30\n}\n"),
        "{\n name = 'Saurus'\n file = 'saurus.car'\n ai = 15\n health = 40\n basescore = 12\n}\n\
{\n name = 'Saurus'\n file = 'saurus_alb.car'\n ai = 15\n health = 38\n basescore = 30\n}\n",
        &[
            ("HUNTDAT/REX_A.CAR", b"rex a"),
            ("HUNTDAT/SAURUS.CAR", b"saurus a"),
            ("HUNTDAT/SAURUS_ALB.CAR", b"albino a"),
            ("HUNTDAT/LOOSE_SKIN.CAR", b"unused"),
        ],
    );
    // B: another Saurus (same name), shipping a model with the same file
    // name as A's.
    let b = addon(
        "b",
        None,
        "{\n name = 'Saurus Rex'\n file = 'saurus.car'\n ai = 16\n health = 70\n}\n",
        &[("HUNTDAT/SAURUS.CAR", b"saurus b")],
    );
    Fixture { base, a, b }
}

fn load(f: &Fixture, dir: &Path, id: &str) -> ModSource {
    let v = vanilla(std::slice::from_ref(&f.base)).unwrap_or_else(|e| panic!("{e}"));
    let mut m = load_mod(&v, dir).unwrap_or_else(|e| panic!("{e}"));
    m.variant_origin = Some((id.into(), None));
    m
}

fn sources(f: &Fixture, order: &[(&Path, &str)]) -> Vec<AddonSource> {
    let mods = order.iter().map(|(d, id)| load(f, d, id)).collect();
    let pack = build(std::slice::from_ref(&f.base), mods).unwrap_or_else(|e| panic!("{e}"));
    discover_addons(&pack)
        .into_iter()
        .map(|r| r.unwrap_or_else(|e| panic!("{e}")))
        .collect()
}

fn find<'a>(s: &'a [AddonSource], id: &str) -> &'a AddonSource {
    s.iter()
        .find(|a| a.registry.source == id)
        .unwrap_or_else(|| panic!("no source {id}"))
}

fn ids(a: &AddonSource) -> Vec<&str> {
    a.registry
        .characters
        .iter()
        .map(|c| c.id.0.as_str())
        .collect()
}

#[test]
fn addons_are_sources_of_their_own_with_their_own_blocks() {
    let f = fixture();
    let s = sources(&f, &[(&f.a, "addon-a"), (&f.b, "addon-b")]);
    let a = find(&s, "addon-a");
    assert!(a.stable_id);
    assert_eq!(
        ids(a),
        [
            "addon-a:rex_a.car",
            "addon-a:saurus.car",
            "addon-a:saurus_alb.car"
        ]
    );
    // Its own stats and score, as written.
    let rex = &a.registry.species[0];
    let v = rex.default_variant().unwrap_or_else(|| panic!("rex"));
    assert_eq!(v.unpicked.get(&["health"]), Some("900"));
    assert_eq!(v.score.base, 30.0);
    // Its T-Rex replaces the base's at the same index.
    assert!(a.relations.contains(&Relation::Replaces {
        character: 0,
        combined: 2,
        replaced: "t-rex".into()
    }));
    assert!(a.indices.contains(&(0, 2)));
    // Its unused model is a model-only candidate.
    assert!(a.registry.candidates.iter().any(|c| matches!(c,
        crate::species::Candidate::ModelOnly { file } if file.to_ascii_lowercase().ends_with("loose_skin.car"))));
    // The two same-name characters inside A share nothing the source
    // declares: probable, not grouped.
    assert!(a.registry.species.iter().all(|s| s.variants().count() == 1));
    assert!(a.registry.candidates.iter().any(|c| matches!(c,
        crate::species::Candidate::Probable { variant, .. } if variant.0 == "addon-a:saurus_alb.car")));
}

#[test]
fn other_sources_are_reported_never_grouped() {
    let f = fixture();
    let s = sources(&f, &[(&f.a, "addon-a"), (&f.b, "addon-b")]);
    let (a, b) = (find(&s, "addon-a"), find(&s, "addon-b"));
    assert_eq!(ids(b), ["addon-b:saurus.car"]);
    // Same model file name: B's copy is what the game loads.
    let shared = b
        .relations
        .iter()
        .find_map(|r| match r {
            Relation::SharedModel {
                providers, winner, ..
            } => Some((providers.clone(), winner.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{:?}", b.relations));
    assert_eq!(
        shared,
        (
            vec!["addon-a".to_string(), "addon-b".to_string()],
            "addon-b".to_string()
        )
    );
    assert!(a.relations.iter().any(|r| matches!(r,
        Relation::SharedModel { character: 1, winner, .. } if winner == "addon-b")));
    // Separate registries: nothing of A is in B's species or the reverse.
    assert!(b
        .registry
        .species
        .iter()
        .all(|s| s.id.0.starts_with("addon-b:")));
    // Same-name characters in two add-ons: reported only.
    let f2 = fixture();
    let c = addon(
        "c",
        None,
        "{\n name = 'Saurus'\n file = 'saurus_c.car'\n ai = 15\n health = 40\n}\n",
        &[("HUNTDAT/SAURUS_C.CAR", b"c")],
    );
    let s = sources(&f2, &[(&f2.a, "addon-a"), (&c, "addon-c")]);
    let c = find(&s, "addon-c");
    assert!(c.relations.iter().any(|r| matches!(r,
        Relation::SharedName { other, .. } if other == "addon-a")));
    // The later add-on's Saurus takes A's place in the combined game.
    let a = find(&s, "addon-a");
    assert!(a.relations.iter().any(|r| matches!(r,
        Relation::Superseded { by, .. } if by == "addon-c")));
    assert!(c
        .registry
        .species
        .iter()
        .all(|s| s.id.0.starts_with("addon-c:")));
}

#[test]
fn ids_do_not_depend_on_load_order() {
    let f = fixture();
    let ab = sources(&f, &[(&f.a, "addon-a"), (&f.b, "addon-b")]);
    let ba = sources(&f, &[(&f.b, "addon-b"), (&f.a, "addon-a")]);
    for id in ["addon-a", "addon-b"] {
        assert_eq!(ids(find(&ab, id)), ids(find(&ba, id)));
        let tokens = |s: &[AddonSource]| -> Vec<u64> {
            find(s, id)
                .registry
                .species
                .iter()
                .flat_map(|s| s.variants().map(|v| v.trophy_token).collect::<Vec<_>>())
                .collect()
        };
        assert_eq!(tokens(&ab), tokens(&ba));
    }
    // The combined index of an appended character follows load order; the
    // identity does not.
    assert_ne!(find(&ab, "addon-b").indices, find(&ba, "addon-b").indices);
}

#[test]
fn ids_without_a_recipe_are_marked_unstable_and_collisions_named() {
    let f = fixture();
    let v = vanilla(std::slice::from_ref(&f.base)).unwrap_or_else(|e| panic!("{e}"));
    let m = load_mod(&v, &f.b).unwrap_or_else(|e| panic!("{e}"));
    let pack = build(std::slice::from_ref(&f.base), vec![m]).unwrap_or_else(|e| panic!("{e}"));
    let s = discover_addons(&pack);
    let only = s[0].as_ref().unwrap_or_else(|e| panic!("{e}"));
    assert!(!only.stable_id);
    assert_eq!(
        id_collisions(&["base".into(), "addon-a".into(), "addon-a".into()]),
        [("addon-a".to_string(), 2)]
    );
    assert_eq!(
        source_id(&Some(("Sauro".into(), Some("C+".into()))), "x"),
        ("sauro/c+".to_string(), true)
    );
}

#[test]
fn indices_follow_characters_a_later_step_removes() {
    let parse = |t: &str| ResTxt::parse(t).unwrap_or_else(|e| panic!("{e}"));
    let merged = parse(
        "characters {\n{\n name = 'Hunter'\n}\n{\n name = 'Velo'\n file = 'v.car'\n}\n\
{\n name = 'Rex'\n file = 'r.car'\n}\n{\n name = 'Saurus'\n file = 's.car'\n}\n}\n",
    );
    // `skip` left the Velociraptor out.
    let written = parse(
        "characters {\n{\n name = 'Hunter'\n}\n\
{\n name = 'Rex'\n file = 'r.car'\n menuSlot = 0\n}\n{\n name = 'Saurus'\n file = 's.car'\n}\n}\n",
    );
    let (kept, lost) = follow(&[(0, 1), (1, 2), (2, 3)], &merged, &written);
    assert_eq!(kept, [(1, 1), (2, 2)]);
    assert_eq!(lost, [0]);
}

#[test]
fn packed_claims_merge_indices_before_the_base() {
    let f = fixture();
    let mods = vec![load(&f, &f.a, "addon-a")];
    let pack = build(std::slice::from_ref(&f.base), mods).unwrap_or_else(|e| panic!("{e}"));
    let a = discover_addons(&pack)
        .remove(0)
        .unwrap_or_else(|e| panic!("{e}"));
    let base_res = ResTxt::parse(BASE).unwrap_or_else(|e| panic!("{e}"));
    let base = discover(&Source {
        id: "base",
        res: &base_res,
        menu: &[],
        areas: &[],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    use crate::species::packed::{check, pack as pack_species, Mapping};
    let (p, notes) = pack_species(
        &[
            (&base, Mapping::Prefix(None)),
            (&a.registry, Mapping::Indices(&a.indices)),
        ],
        &pack.merged.res,
    );
    // The base's T-Rex was replaced: not mapped to the add-on's block.
    assert!(
        notes.iter().any(|n| n.starts_with("base:tirex.car")),
        "{notes:?}"
    );
    let index_of = |src: usize, id: &str| {
        p.sources[src]
            .species
            .iter()
            .flat_map(|s| &s.morphs)
            .flat_map(|m| &m.variants)
            .find(|v| v.id.0 == id)
            .map(|v| v.index)
    };
    assert_eq!(index_of(0, "base:velo.car"), Some(1));
    assert_eq!(index_of(1, "addon-a:rex_a.car"), Some(2));
    assert!(p.sources[1].from_merge);
    let c = check(&p, &pack.merged.res);
    assert!(c.mismatches.is_empty(), "{:?}", c.mismatches);
}

#[test]
fn a_stats_only_replacement_is_not_also_mapped_to_the_base() {
    use crate::species::packed::{pack as pack_species, Mapping};
    let parse = |t: &str| ResTxt::parse(t).unwrap_or_else(|e| panic!("{e}"));
    let reg = |id: &str, res: &ResTxt| {
        discover(&Source {
            id,
            res,
            menu: &[],
            areas: &[],
            loose_models: &[],
            model: None,
        })
        .unwrap_or_else(|e| panic!("{e}"))
    };
    let base_res = parse(BASE);
    let base = reg("base", &base_res);
    // The add-on's Velociraptor keeps `velo.car` with new stats.
    let addon_res =
        parse("characters {\n{\n name = 'Velociraptor'\n file = 'velo.car'\n ai = 13\n health = 9\n}\n}\n");
    let addon = reg("tougher", &addon_res);
    let combined = parse(&BASE.replace("health = 5", "health = 9"));
    let (p, notes) = pack_species(
        &[
            (&base, Mapping::Prefix(None)),
            (&addon, Mapping::Indices(&[(0, 1)])),
        ],
        &combined,
    );
    assert!(
        notes.iter().any(|n| n.starts_with("base:velo.car")),
        "{notes:?}"
    );
    let mapped: Vec<(&str, usize)> = p
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .flat_map(|s| &s.morphs)
        .flat_map(|m| &m.variants)
        .map(|v| (v.id.0.as_str(), v.index))
        .collect();
    assert!(mapped.contains(&("tougher:velo.car", 1)));
    assert!(!mapped.contains(&("base:velo.car", 1)));
}

#[test]
fn superseded_lists_the_earlier_add_ons_replaced_character() {
    let f = fixture();
    let c = addon(
        "c",
        None,
        "{\n name = 'Saurus'\n file = 'saurus_c.car'\n ai = 15\n health = 40\n}\n",
        &[("HUNTDAT/SAURUS_C.CAR", b"c")],
    );
    let mods = vec![load(&f, &f.a, "addon-a"), load(&f, &c, "addon-c")];
    let pack = build(std::slice::from_ref(&f.base), mods).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        super::superseded(&pack),
        [super::Superseded {
            source: "addon-a".into(),
            name: "Saurus".into(),
            by: "addon-c".into(),
        }]
    );
    // One add-on alone replaces nothing of another.
    let pack = build(
        std::slice::from_ref(&f.base),
        vec![load(&f, &f.a, "addon-a")],
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(super::superseded(&pack).is_empty());
}
