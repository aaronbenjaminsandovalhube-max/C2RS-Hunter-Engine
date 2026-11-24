//! P0 (docs/DECISIONS.md D57): a packed variant is the source character
//! the combiner placed, not a name or model lookalike. Synthetic data
//! shaped like Fallen Kings' same-model twins (an ambient and a huntable of
//! one model, one name), never its files.

use c2_formats::res_txt::ResTxt;

use super::packed::{check, check_sources, pack, Mapping, Packed};
use super::*;

fn parse(text: &str) -> ResTxt {
    ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"))
}

/// One character of a dialect game (it has spawn tables).
fn block(name: &str, file: &str, ai: i32, extra: &str) -> String {
    format!("{{\n name = '{name}'\n file = '{file}'\n ai = {ai}\n{extra}}}\n")
}

fn game(blocks: &[String]) -> String {
    format!(
        "spawntable {{\nspawngroup {{\n spawnmax = 3\n}}\n}}\ncharacters {{\n{{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}}\n{}}}\n",
        blocks.concat()
    )
}

fn registry(id: &str, res: &ResTxt, menu: &[&str]) -> Registry {
    let menu: Vec<String> = menu.iter().map(|s| s.to_string()).collect();
    discover(&Source {
        id,
        res,
        menu: &menu,
        areas: &[1],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"))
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

/// An ambient at #1 and a huntable at #3, one name and one model.
fn twins(prefix: &str) -> String {
    game(&[
        block(
            "Twin",
            &format!("{prefix}twin.car"),
            1,
            " spawninfo {\n  spawngroup = 0\n }\n",
        ),
        block(
            "Filler",
            &format!("{prefix}filler.car"),
            1,
            " spawninfo {\n  spawngroup = 0\n }\n",
        ),
        block(
            "Twin",
            &format!("{prefix}twin.car"),
            13,
            " callNo = 0\n spawninfo {\n  spawngroup = 0\n }\n",
        ),
    ])
}

#[test]
fn same_model_twins_keep_their_own_blocks_in_source_order() {
    // P1/P2: the single-source path (no combiner provenance), where the
    // old name-and-model search handed the first twin block to whichever
    // species came first.
    let res = parse(&twins(""));
    let r = registry("g", &res, &["Twin"]);
    let (p, notes) = pack(&[(&r, Mapping::Prefix(None))], &res);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(placed(&p, "g"), [(1, 1), (2, 2), (3, 3)]);
    assert!(check_sources(&p, &[&r], &res).mismatches.is_empty());
}

#[test]
fn a_combined_source_is_placed_by_the_combiners_indices_whatever_the_order() {
    // Two sources with identical names and models, combined in the
    // opposite order of their registries, each renamed on its clash.
    let (a, b) = (parse(&twins("")), parse(&twins("")));
    let (ra, rb) = (registry("a", &a, &["Twin"]), registry("b", &b, &["Twin"]));
    const LINK: &str = " spawninfo {\n  spawngroup = 0\n }\n";
    let text = game(&[
        block("Twin", "mods/b/twin.car", 1, LINK),
        block("Filler", "mods/b/filler.car", 1, LINK),
        block(
            "Twin (b)",
            "mods/b/twin.car",
            13,
            &format!(" callNo = 0\n{LINK}"),
        ),
        block("Twin", "mods/a/twin.car", 1, LINK),
        block("Filler (a)", "mods/a/filler.car", 1, LINK),
        block(
            "Twin (a)",
            "mods/a/twin.car",
            13,
            &format!(" callNo = 1\n{LINK}"),
        ),
    ]);
    let combined = parse(&text);
    let (ia, ib) = ([(1, 4), (2, 5), (3, 6)], [(1, 1), (2, 2), (3, 3)]);
    let (p, notes) = pack(
        &[
            (
                &ra,
                Mapping::Combined {
                    prefix: Some("mods/a"),
                    indices: &ia,
                },
            ),
            (
                &rb,
                Mapping::Combined {
                    prefix: Some("mods/b"),
                    indices: &ib,
                },
            ),
        ],
        &combined,
    );
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(placed(&p, "a"), ia);
    assert_eq!(placed(&p, "b"), ib);
    let got = check_sources(&p, &[&ra, &rb], &combined).mismatches;
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn a_block_that_is_not_the_sources_is_left_out_not_searched_for() {
    // P3: the combiner's index points at a block with another AI: noted,
    // never replaced by a lookalike elsewhere.
    let src = parse(&twins(""));
    let r = registry("a", &src, &["Twin"]);
    let combined = parse(&game(&[
        block("Twin", "mods/a/twin.car", 1, ""),
        block("Filler", "mods/a/filler.car", 1, ""),
        block("Twin (a)", "mods/a/twin.car", 13, " callNo = 0\n"),
    ]));
    // Swapped: the ambient's index at the huntable's block and the reverse.
    let swapped = [(1, 3), (2, 2), (3, 1)];
    let (p, notes) = pack(
        &[(
            &r,
            Mapping::Combined {
                prefix: Some("mods/a"),
                indices: &swapped,
            },
        )],
        &combined,
    );
    assert_eq!(placed(&p, "a"), [(2, 2)]);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes.iter().all(|n| n.contains("is not it (its AI is")),
        "{notes:?}"
    );
}

#[test]
fn the_check_flags_a_swapped_index_the_blocks_alone_cannot() {
    // P4: names and files copied from the wrong blocks agree with those
    // blocks; only the source's own facts disagree.
    let src = parse(&twins(""));
    let r = registry("g", &src, &["Twin"]);
    let (mut p, _) = pack(&[(&r, Mapping::Prefix(None))], &src);
    assert!(check_sources(&p, &[&r], &src).mismatches.is_empty());
    let blocks = &src.section("characters").map_or(&[][..], |s| &s.blocks[..]);
    let field = |i: usize, k: &str| {
        blocks[i]
            .get(&[k])
            .map(|s| s.trim().trim_matches('\'').to_string())
            .unwrap_or_default()
    };
    let v: Vec<&mut super::packed::PackedVariant> = p
        .sources
        .iter_mut()
        .flat_map(|s| &mut s.species)
        .flat_map(|s| &mut s.morphs)
        .flat_map(|m| &mut m.variants)
        .filter(|v| v.source_index == 1 || v.source_index == 3)
        .collect();
    for v in v {
        v.index = if v.index == 1 { 3 } else { 1 };
        v.name = field(v.index, "name");
        v.file = field(v.index, "file");
    }
    assert!(
        check(&p, &src).mismatches.is_empty(),
        "the plain check copies the block's own name and file"
    );
    let got = check_sources(&p, &[&r], &src).mismatches;
    // Each swapped variant's own facts disagree, and the crossing shows in
    // the order too (P0.1).
    let facts = got
        .iter()
        .filter(|m| m.contains("is not its source's character"));
    assert_eq!(facts.count(), 2, "{got:?}");
    assert!(
        got.iter().any(|m| m.contains("order is not kept")),
        "{got:?}"
    );
}

/// Fallen Kings' Creosaurus shape: two characters of one name, model and
/// top-level AI, told apart only by their conditional blocks and position.
fn identical_twins() -> String {
    game(&[
        block(
            "Creo",
            "creo.car",
            13,
            " spawninfo {\n  spawngroup = 0\n }\n",
        ),
        block(
            "Creo",
            "creo.car",
            13,
            " callNo = 0\n spawninfo {\n  spawngroup = 0\n }\n",
        ),
    ])
}

#[test]
fn identical_twins_swapped_pass_every_block_fact_and_fail_the_order() {
    let res = parse(&identical_twins());
    let r = registry("g", &res, &["Creo"]);
    let right = [(1, 1), (2, 2)];
    let swapped = [(1, 2), (2, 1)];
    let run = |indices: &[(usize, usize)]| {
        let (p, notes) = pack(
            &[(
                &r,
                Mapping::Combined {
                    prefix: None,
                    indices,
                },
            )],
            &res,
        );
        // Nothing about the blocks refuses either mapping.
        assert!(notes.is_empty(), "{notes:?}");
        (placed(&p, "g"), check_sources(&p, &[&r], &res).mismatches)
    };
    let (placed_right, got) = run(&right);
    assert_eq!(placed_right, right);
    assert!(got.is_empty(), "{got:?}");
    let (placed_swapped, got) = run(&swapped);
    assert_eq!(placed_swapped, swapped);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("order is not kept"), "{got:?}");
}

#[test]
fn a_replaced_base_character_is_left_out_not_flagged() {
    // An add-on replaced the base's character #1 with another model: the
    // base's own provenance still points at it, and the claim wins quietly.
    let base_res = parse(&twins(""));
    let base = registry(crate::variants::BASE, &base_res, &["Twin"]);
    let own = super::packed::base_indices(&base).expect("base provenance");
    let addon_res = parse(&game(&[block("Replacement", "new.car", 20, "")]));
    let addon = registry("addon", &addon_res, &[]);
    let combined = parse(&game(&[
        block("Replacement", "new.car", 20, ""),
        block(
            "Filler",
            "filler.car",
            1,
            " spawninfo {\n  spawngroup = 0\n }\n",
        ),
        block(
            "Twin",
            "twin.car",
            13,
            " callNo = 0\n spawninfo {\n  spawngroup = 0\n }\n",
        ),
    ]));
    let (p, notes) = pack(
        &[
            (
                &base,
                Mapping::Combined {
                    prefix: None,
                    indices: &own,
                },
            ),
            (&addon, Mapping::Indices(&[(1, 1)])),
        ],
        &combined,
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("combined character 1 is already another's")),
        "{notes:?}"
    );
    assert_eq!(placed(&p, crate::variants::BASE), [(2, 2), (3, 3)]);
    let got = check_sources(&p, &[&base, &addon], &combined);
    assert!(got.mismatches.is_empty(), "{:?}", got.mismatches);
}

#[test]
fn one_combined_character_is_never_two_variants() {
    let src = parse(&twins(""));
    let r = registry("g", &src, &["Twin"]);
    let (mut p, _) = pack(&[(&r, Mapping::Prefix(None))], &src);
    for v in p
        .sources
        .iter_mut()
        .flat_map(|s| &mut s.species)
        .flat_map(|s| &mut s.morphs)
        .flat_map(|m| &mut m.variants)
        .filter(|v| v.source_index == 3)
    {
        v.index = 1;
    }
    let got = check_sources(&p, &[&r], &src).mismatches;
    assert!(got.iter().any(|m| m.contains("is also")), "{got:?}");
}

#[test]
fn ids_do_not_change_with_the_mapping() {
    // Never `VariantId`s: they come from the source's registry, packed or not.
    let src = parse(&twins(""));
    let r = registry("g", &src, &["Twin"]);
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &src);
    let mut packed: Vec<String> = p
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .flat_map(|s| &s.morphs)
        .flat_map(|m| &m.variants)
        .map(|v| v.id.0.clone())
        .collect();
    let mut own: Vec<String> = r
        .species
        .iter()
        .flat_map(|s| &s.morphs)
        .flat_map(|m| &m.subvariants)
        .map(|v| v.id.0.clone())
        .collect();
    packed.sort();
    own.sort();
    assert_eq!(packed, own);
}
