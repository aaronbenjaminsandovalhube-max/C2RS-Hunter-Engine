//! Registry fixtures (docs/SPECIES-VARIANTS.md P0a) and R5-R10, R21, R22.
//! Synthetic data shaped like the real sources, never their files.

use c2_formats::res_txt::ResTxt;

use super::rebind::{known, proposals};
use super::*;

fn parse(text: &str) -> ResTxt {
    ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"))
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn reg(id: &str, res: &ResTxt, menu: &[String], areas: &[u32]) -> Registry {
    discover(&Source {
        id,
        res,
        menu,
        areas,
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"))
}

fn species<'a>(r: &'a Registry, id: &str) -> &'a SpeciesEntry {
    r.species.iter().find(|s| s.id.0 == id).unwrap_or_else(|| {
        panic!(
            "no {id} in {:#?}",
            r.species.iter().map(|s| &s.id).collect::<Vec<_>>()
        )
    })
}

fn ids(s: &SpeciesEntry) -> Vec<&str> {
    s.variants().map(|v| v.id.0.as_str()).collect()
}

const TABLES: &str = "spawntable {\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 0\n overwrite area4 {\n spawnmax = 2\n }\n}\n\
spawngroup {\n spawnmax = 3\n}\n\
spawngroup {\n spawnmax = 1\n spawnrate = 0.05\n randomise = TRUE\n}\n\
}\n\
packtable {\n\
packgroup {\n packmin = 1\n packmax = 3\n spawninfo{\n spawngroup = 0\n spawnratio = 1\n }\n}\n\
}\n";

/// Anachronous-like: duplicate names, `callNo`, an albino in its own spawn
/// group with its own stats, a rare normal bound only by a slot condition,
/// a roaming pair with complementary ratios, and a roaming pair in
/// different groups.
fn anachronous() -> ResTxt {
    parse(&format!(
        "{TABLES}characters {{\n\
{{\n name = 'Hunter'\n ai = 0\n file = 'hunter.car'\n}}\n\
{{\n name = 'Aerosteon'\n file = 'MODELS\\HUNTABLES\\aerosteon.car'\n ai = 10\n callNo = 0\n basescore = 14\n\
overwrite char0 {{\n basescore = 20\n radar = TRUE\n radR = 0\n radG = 240\n radB = 0\nspawninfo{{\n spawngroup = 6\n spawnratio = 1\n}}\n}}\n\
 health = 26\n runspd = 2.1\n}}\n\
{{\n name = 'Ingentia'\n file = 'MODELS\\HUNTABLES\\ingentia.car'\n ai = 11\n callNo = 1\n basescore = 9\n\
overwrite char1 {{\nspawninfo{{\n spawngroup = 5\n spawnratio = 0.8\n}}\n}}\n health = 40\n}}\n\
{{\n name = 'Ingentia'\n file = 'MODELS\\HUNTABLES\\ingentia2.car'\n ai = 11\n callNo = -1\n basescore = 9\n\
overwrite char1 {{\nspawninfo{{\n spawngroup = 5\n spawnratio = 0.2\n}}\n}}\n health = 40\n}}\n\
{{\n name = 'Carnotaurus'\n file = 'MODELS\\ROAM\\carnotaurus.car'\n ai = 25\n callNo = -1\n\
overwrite area4 {{\nspawninfo{{\n spawngroup = 8\n spawnratio = 0.85\n}}\n}}\n}}\n\
{{\n name = 'Rauisuchus'\n file = 'MODELS\\ROAM\\rauisuchus.car'\n ai = 21\n callNo = -1\n\
spawninfo{{\n spawngroup = 3\n spawnratio = 1\n}}\n}}\n\
{{\n name = 'Aerosteon'\n file = 'MODELS\\HUNTABLES\\ALBINO\\aerosteonalb.car'\n ai = 10\n callNo = 0\n basescore = 50\n\
overwrite char0 {{\n radar = TRUE\n radR = 165\n radG = 0\n radB = 200\n}}\n\
spawninfo{{\n spawngroup = 10\n spawnratio = 1\n}}\n health = 25\n runspd = 1.9\n}}\n\
{{\n name = 'Carnotaurus'\n file = 'MODELS\\ROAM\\carnotaurus2.car'\n ai = 25\n callNo = -1\n\
overwrite area4 {{\nspawninfo{{\n spawngroup = 8\n spawnratio = 0.15\n}}\n}}\n}}\n\
{{\n name = 'Rauisuchus'\n file = 'MODELS\\ROAM\\rauisuchus2.car'\n ai = 21\n callNo = -1\n\
spawninfo{{\n spawngroup = 1\n spawnratio = 1\n}}\n}}\n\
}}\n"
    ))
}

fn anachronous_menu() -> Vec<String> {
    names(&["Aerosteon", "Ingentia"])
}

#[test]
fn anachronous_menu_species_keep_every_skin_and_its_stats() {
    let res = anachronous();
    let r = reg("anachronous", &res, &anachronous_menu(), &[1, 2, 3, 4]);
    // R1: the normal is the default; the albino is a skin.
    let a = species(&r, "anachronous:menu:aerosteon");
    assert_eq!(a.kind, Kind::Menu { slot: 0 });
    assert_eq!(
        ids(a),
        [
            "anachronous:models/huntables/aerosteon.car",
            "anachronous:models/huntables/albino/aerosteonalb.car"
        ]
    );
    assert_eq!(a.default.0, "anachronous:models/huntables/aerosteon.car");
    assert!(matches!(a.grouping, Grouping::Confirmed { .. }));
    // R10: the albino keeps its own health, speed and score.
    let alb = a.variants().nth(1).unwrap_or_else(|| panic!("albino"));
    assert_eq!(alb.unpicked.get(&["health"]), Some("25"));
    assert_eq!(alb.unpicked.get(&["runspd"]), Some("1.9"));
    assert_eq!(alb.score.base, 50.0);
    assert!(alb.support.contains(&Support::RareRadar));
    assert!(alb.support.contains(&Support::FilePattern));
    let normal = a.default_variant().unwrap_or_else(|| panic!("default"));
    assert_eq!(
        (normal.score.unpicked, normal.score.picked),
        (14.0, Some(20.0))
    );
    assert!(normal.score.differs());
    // The albino's own spawn group spawns it unpicked; the normal only
    // when picked.
    let cells = |v: &VariantEntry, f: fn(&Cell) -> bool| {
        v.eligible
            .as_ref()
            .map_or(0, |c| c.iter().filter(|c| f(c)).count())
    };
    assert_eq!(cells(normal, |c| c.unpicked), 0);
    assert_eq!(cells(normal, |c| c.picked), 12);
    assert_eq!(cells(alb, |c| c.unpicked), 12);
    // Two skins, each its own morph keyed by its model stem.
    assert_eq!(
        a.morphs
            .iter()
            .map(|m| (m.key.as_str(), m.key_from))
            .collect::<Vec<_>>(),
        [
            ("aerosteon", KeyFrom::VariantId),
            ("aerosteonalb", KeyFrom::VariantId)
        ]
    );

    // R2: S1 and S2 (the rare normal has no callNo, only `overwrite char1`).
    let i = species(&r, "anachronous:menu:ingentia");
    assert_eq!(i.default.0, "anachronous:models/huntables/ingentia.car");
    let rare = i.variants().nth(1).unwrap_or_else(|| panic!("rare"));
    assert_eq!(rare.binding, [Evidence::SlotCondition { slot: 1 }]);
    // Indices are the source's own; nothing was renamed or reordered.
    assert_eq!(r.characters.len(), 9);
    assert_eq!(r.characters[6].name, "Aerosteon");
}

#[test]
fn anachronous_roamers_group_on_a_shared_selection_only() {
    let res = anachronous();
    let r = reg("anachronous", &res, &anachronous_menu(), &[1, 2, 3, 4]);
    // R3: one roaming Carnotaurus with the rare skin; spawns on area 4 only.
    let c = species(&r, "anachronous:roam:models/roam/carnotaurus.car");
    assert_eq!(c.kind, Kind::Roaming);
    assert_eq!(ids(c).len(), 2);
    assert_eq!(
        c.variants().next().map(|v| v.binding.clone()),
        Some(vec![Evidence::SharedSelection {
            kind: LinkKind::Spawn,
            group: 8,
            condition: "overwrite area4".into()
        }])
    );
    let areas: Vec<u32> = c
        .default_variant()
        .and_then(|v| v.eligible.clone())
        .unwrap_or_default()
        .iter()
        .filter(|c| c.unpicked)
        .map(|c| c.area)
        .collect();
    assert_eq!(areas, [4, 4, 4]);
    // R8: same name and AI, different groups: probable, not grouped.
    let first = species(&r, "anachronous:roam:models/roam/rauisuchus.car");
    let second = species(&r, "anachronous:roam:models/roam/rauisuchus2.car");
    assert_eq!((ids(first).len(), ids(second).len()), (1, 1));
    assert!(r.candidates.iter().any(|c| matches!(c,
        Candidate::Probable { species, variant, support }
            if species == &first.id
                && variant.0 == "anachronous:models/roam/rauisuchus2.car"
                && support.contains(&Support::FilePattern))));
}

/// Genesis-like: sex suffixes, morphs × sexes sharing a pack group, an
/// unpaired morph, and a Troodon whose `callNo` is the Stegosaurus slot.
fn genesis() -> ResTxt {
    let mut chars = String::new();
    for (stem, sex) in [
        ("stego_f", "F"),
        ("stego_m", "M"),
        ("stego_mojf", "F"),
        ("stego_mojm", "M"),
        ("stego_albf", "F"),
        ("stego_albm", "M"),
        ("stego_leucf", "F"),
    ] {
        chars.push_str(&format!(
            "{{\n name = 'Stegosaurus ({sex})'\n file = 'models/main_hunt/{stem}.car'\n ai = 10\n callNo = 0\n basescore = 12\n\
packinfo{{\n group = 0\n ratio = 0.75\n}}\n health = 30\n}}\n"
        ));
    }
    chars.push_str(
        "{\n name = 'Troodon'\n file = 'models/night/troodon.car'\n ai = 13\n callNo = 0\n\
overwrite area1 time2 {\npackinfo{\n group = 0\n ratio = 1\n}\n}\n}\n",
    );
    parse(&format!("{TABLES}characters {{\n{chars}}}\n"))
}

#[test]
fn genesis_sexes_pair_under_morphs() {
    let res = genesis();
    let r = reg("genesis", &res, &names(&["Stegosaurus"]), &[1, 2]);
    // R6: the first S1 variant is the default; 7 entries kept.
    let s = species(&r, "genesis:menu:stegosaurus");
    assert_eq!(s.default.0, "genesis:models/main_hunt/stego_f.car");
    assert_eq!(s.variants().count(), 7);
    let morphs: Vec<(&str, KeyFrom, usize)> = s
        .morphs
        .iter()
        .map(|m| (m.key.as_str(), m.key_from, m.subvariants.len()))
        .collect();
    assert_eq!(
        morphs,
        [
            ("stego", KeyFrom::FilePattern, 2),
            ("moj", KeyFrom::FilePattern, 2),
            ("alb", KeyFrom::FilePattern, 2),
            // Unpaired: stands alone, keyed by its own stem.
            ("stego_leucf", KeyFrom::VariantId, 1),
        ]
    );
    assert_eq!(s.morphs[1].id.0, "genesis:menu:stegosaurus/moj");
    assert_eq!(
        s.morphs[1]
            .subvariants
            .iter()
            .map(|v| v.sex)
            .collect::<Vec<_>>(),
        [Some(Sex::Female), Some(Sex::Male)]
    );
    // A raw key until the user names it.
    assert_eq!(s.morphs[1].display(), "moj");
    // Identical stats apart from the file.
    assert!(s.morphs[1].subvariants[0]
        .support
        .contains(&Support::SameRulesApartFromSkin));
    // R7: Troodon is not grouped, though its callNo is slot 0.
    let t = species(&r, "genesis:roam:models/night/troodon.car");
    assert_eq!(ids(t).len(), 1);
    assert!(!r.candidates.iter().any(|c| matches!(c,
        Candidate::Probable { variant, .. } if variant.0.contains("troodon"))));
    // Night on area 1 only.
    let cells: Vec<(u32, u8)> = t
        .default_variant()
        .and_then(|v| v.eligible.clone())
        .unwrap_or_default()
        .iter()
        .filter(|c| c.unpicked)
        .map(|c| (c.area, c.time))
        .collect();
    assert_eq!(cells, [(1, 2)]);
}

/// Fallen-Kings-like placeholders and CClassic-like shared model paths.
#[test]
fn r21_placeholders_and_shared_models_get_distinct_ids() {
    let res = parse(
        "characters {\n\
{\n name = 'Rex'\n file = 'blank.car'\n ai = 18\n overwrite area1 {\n file = 'rex1.car'\n }\n}\n\
{\n name = 'Allo'\n file = 'blank.car'\n ai = 15\n overwrite area2 {\n file = 'allo2.car'\n }\n}\n\
{\n name = 'Lifran'\n file = 'lifran3.car'\n ai = 12\n}\n\
{\n name = 'Lifran Rare'\n file = 'lifran3.car'\n ai = 12\n}\n\
{\n name = 'Twin'\n file = 'twin.car'\n ai = 12\n}\n\
{\n name = 'Twin'\n file = 'twin.car'\n ai = 12\n}\n\
}\n",
    );
    let r = reg("fk", &res, &[], &[]);
    let got: Vec<(&str, bool)> = r
        .characters
        .iter()
        .map(|c| (c.id.0.as_str(), c.weak_id))
        .collect();
    assert_eq!(
        got,
        [
            ("fk:blank.car|rex1.car", false),
            ("fk:blank.car|allo2.car", false),
            ("fk:lifran3.car|lifran", false),
            ("fk:lifran3.car|lifran rare", false),
            ("fk:twin.car|#1", true),
            ("fk:twin.car|#2", true),
        ]
    );
    // R5: different names never group, whatever they share.
    assert!(r
        .species
        .iter()
        .all(|s| s.variants().count() == 1 || s.display_name == "Twin"));
}

#[test]
fn r9_identical_rigs_with_different_names_are_not_grouped() {
    let res = parse(
        "characters {\n\
{\n name = 'Saurophaganax'\n file = 'sauro.car'\n ai = 15\n callNo = 0\n}\n\
{\n name = 'Allosaurus'\n file = 'allo.car'\n ai = 15\n callNo = 0\n}\n\
}\n",
    );
    let read = |_: &str| -> Option<Vec<u8>> { None };
    let r = discover(&Source {
        id: "add",
        res: &res,
        menu: &names(&["Saurophaganax"]),
        areas: &[],
        loose_models: &names(&["Variants/VariantA/sauro.car", "sauro.car"]),
        model: Some(&read),
    })
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        ids(species(&r, "add:menu:saurophaganax")),
        ["add:sauro.car"]
    );
    assert_eq!(ids(species(&r, "add:roam:allo.car")), ["add:allo.car"]);
    assert!(!r
        .candidates
        .iter()
        .any(|c| matches!(c, Candidate::Probable { .. })));
    // A loose model is a model-only candidate; one in use is not.
    assert_eq!(
        r.candidates,
        [Candidate::ModelOnly {
            file: "Variants/VariantA/sauro.car".into()
        }]
    );
}

#[test]
fn menu_names_without_a_slot_bind_by_name_only() {
    // Original-engine games: no callNo; the one character with the name.
    let res = parse(
        "characters {\n{\n name = 'Velociraptor'\n file = 'velo.car'\n ai = 13\n}\n\
{\n name = 'Moschops'\n file = 'mosh.car'\n ai = 1\n}\n}\n",
    );
    let r = reg("base", &res, &names(&["Velociraptor", "Spinosaurus"]), &[]);
    let v = species(&r, "base:menu:velociraptor");
    assert_eq!(
        v.variants().next().map(|v| v.binding.clone()),
        Some(vec![Evidence::NameOnly])
    );
    assert_eq!(v.grouping, Grouping::Single);
    assert!(v.default_variant().is_some_and(|v| v.eligible.is_none()));
    assert_eq!(r.unbound_menu, [(1, "Spinosaurus".to_string())]);
    // Ambients are species of their own kind (P12), never a menu's.
    assert_eq!(r.species.len(), 2);
    assert!(!r.characters[1].huntable);
    let m = species(&r, "base:ambient:mosh.car");
    assert_eq!(m.kind, Kind::Wild(super::Wild::Ambient));
}

#[test]
fn a_menu_name_twice_is_refused() {
    let res = parse("characters {\n}\n");
    let e = discover(&Source {
        id: "x",
        res: &res,
        menu: &names(&["Rex", "rex"]),
        areas: &[],
        loose_models: &[],
        model: None,
    });
    assert!(matches!(
        e,
        Err(SpeciesError::MenuNameTwice {
            first: 0,
            second: 1,
            ..
        })
    ));
}

#[test]
fn r22_ids_survive_reorder_rename_and_restat() {
    let res = anachronous();
    let menu = anachronous_menu();
    let before = reg("anachronous", &res, &menu, &[4]);
    // Reorder (albino first), rename a roamer and re-stat the albino.
    let mut after_res = res.clone();
    if let Some(sec) = after_res
        .sections
        .iter_mut()
        .find(|s| s.name.contains("characters"))
    {
        let set = |b: &mut c2_formats::res_txt::Block, k: &str, v: &str| {
            if let Some(e) = b.entries.iter_mut().find(|e| e.key.eq_ignore_ascii_case(k)) {
                e.value = v.into();
            }
        };
        set(&mut sec.blocks[6], "basescore", "75");
        set(&mut sec.blocks[4], "name", "'Carnotaurus Red'");
        sec.blocks.swap(1, 6);
    }
    let after = reg("anachronous", &after_res, &menu, &[4]);
    let set = |r: &Registry| {
        let mut v: Vec<String> = r.characters.iter().map(|c| c.id.0.clone()).collect();
        v.sort();
        v
    };
    assert_eq!(set(&before), set(&after));
    // The re-stat is a fingerprint change, not an identity change.
    let fp = |r: &Registry, id: &str| {
        r.characters
            .iter()
            .find(|c| c.id.0 == id)
            .map(|c| c.fingerprint)
    };
    let alb = "anachronous:models/huntables/albino/aerosteonalb.car";
    assert_ne!(fp(&before, alb), fp(&after, alb));
    assert!(proposals(&known(&before), &after).is_empty());
    // Deterministic.
    assert_eq!(reg("anachronous", &res, &menu, &[4]), before);
}

#[test]
fn r22_a_moved_model_yields_a_proposal_never_a_bind() {
    let res = anachronous();
    let menu = anachronous_menu();
    let before = reg("anachronous", &res, &menu, &[4]);
    let moved = parse(
        &res.write()
            .replace("ALBINO\\aerosteonalb.car", "SKINS\\aerosteon_albino.car"),
    );
    let after = reg("anachronous", &moved, &menu, &[4]);
    let rb = proposals(&known(&before), &after);
    assert_eq!(rb.len(), 1);
    assert_eq!(
        rb[0].old.id.0,
        "anachronous:models/huntables/albino/aerosteonalb.car"
    );
    let p = rb[0].single().unwrap_or_else(|| panic!("{rb:?}"));
    assert_eq!(
        p.id.0,
        "anachronous:models/huntables/skins/aerosteon_albino.car"
    );
    // Only the path moved: the block apart from `file` is the same.
    assert!(p.same_content);
    // The registry itself still has only the new ID: nothing was bound.
    assert!(after.characters.iter().all(|c| c.id != rb[0].old.id));
    // Another source's IDs are never proposed for.
    let other = reg("genesis", &genesis(), &names(&["Stegosaurus"]), &[]);
    assert!(proposals(&known(&before), &other).is_empty());
}

#[test]
fn the_report_never_shows_ratios_as_percentages() {
    let res = anachronous();
    let r = reg("anachronous", &res, &anachronous_menu(), &[1, 4]);
    let t = report::text(&r);
    assert!(!t.contains('%'), "{t}");
    assert!(t.contains("ratio 0.85"), "{t}");
    assert!(
        t.contains("probable anachronous:models/roam/rauisuchus2.car"),
        "{t}"
    );
    // In the source alone the first 'Aerosteon' is the default: no diff.
    assert!(report::lookup_diffs(&r).is_empty());
}

#[test]
fn packed_maps_onto_combined_indices_by_slug_and_model() {
    let res = anachronous();
    let r = reg("anachronous", &res, &anachronous_menu(), &[4]);
    // As the combine writes it: prefixed files, a clash renamed.
    let combined = parse(
        "characters {\n\
{\n name = 'Velociraptor'\n file = 'velo.car'\n ai = 13\n}\n\
{\n name = 'Aerosteon'\n file = 'MODS/anachronous/MODELS\\HUNTABLES\\aerosteon.car'\n ai = 10\n}\n\
{\n name = 'Aerosteon (Anachronous)'\n file = 'MODS/anachronous/MODELS\\HUNTABLES\\ALBINO\\aerosteonalb.car'\n ai = 10\n}\n\
}\n",
    );
    assert_eq!(
        packed::infer_prefix(&r, &combined).as_deref(),
        Some("mods/anachronous")
    );
    let (p, notes) = packed::pack(
        &[(&r, packed::Mapping::Prefix(Some("mods/anachronous")))],
        &combined,
    );
    let a = p.sources[0]
        .species
        .iter()
        .find(|s| s.id.0 == "anachronous:menu:aerosteon")
        .unwrap_or_else(|| panic!("{p:#?}"));
    let got: Vec<(usize, &str)> = a
        .morphs
        .iter()
        .flat_map(|m| &m.variants)
        .map(|v| (v.index, v.name.as_str()))
        .collect();
    assert_eq!(got, [(1, "Aerosteon"), (2, "Aerosteon (Anachronous)")]);
    // The rest of the source is not in this combined fixture.
    assert!(notes.iter().any(|n| n.contains("ingentia")), "{notes:?}");
    let text = p.to_toml().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(packed::Packed::parse(&text), Ok(p));
}

#[test]
fn sexed_skins_compare_with_the_default_of_their_sex() {
    let res = genesis();
    let r = reg("genesis", &res, &names(&["Stegosaurus"]), &[]);
    let s = species(&r, "genesis:menu:stegosaurus");
    let moj_m = &s.morphs[1].subvariants[1];
    assert_eq!(moj_m.sex, Some(Sex::Male));
    assert_eq!(
        s.comparison_base(moj_m).map(|v| v.id.0.as_str()),
        Some("genesis:models/main_hunt/stego_m.car")
    );
    // An unpaired female compares with the default female.
    let leuc = &s.morphs[3].subvariants[0];
    assert_eq!(
        s.comparison_base(leuc).map(|v| v.id.0.as_str()),
        Some("genesis:models/main_hunt/stego_f.car")
    );
}

#[test]
fn the_load_check_names_what_no_longer_matches() {
    let res = anachronous();
    let r = reg("anachronous", &res, &anachronous_menu(), &[4]);
    // A combined game that combined another one again: nested prefix, the
    // area-4 link tied to the combined game's own area numbers.
    let nested = |albino_name: &str, ratio: &str| {
        parse(&format!(
            "characters {{\n\
{{\n name = 'Velociraptor'\n file = 'velo.car'\n ai = 13\n}}\n\
{{\n name = 'Aerosteon'\n file = 'MODS/files/MODS/anachronous/MODELS\\HUNTABLES\\aerosteon.car'\n ai = 10\n callNo = 12\n\
overwrite char12 {{\nspawninfo{{\n spawngroup = 26\n spawnratio = 1\n}}\n}}\n}}\n\
{{\n name = '{albino_name}'\n file = 'MODS/files/MODS/anachronous/MODELS\\HUNTABLES\\ALBINO\\aerosteonalb.car'\n ai = 10\n callNo = 12\n\
spawninfo{{\n spawngroup = 30\n spawnratio = {ratio}\n}}\n}}\n\
}}\n"
        ))
    };
    let good = nested("Aerosteon (Anachronous)", "1");
    let prefix = packed::infer_prefix(&r, &good);
    assert_eq!(prefix.as_deref(), Some("mods/files/mods/anachronous"));
    let (p, _) = packed::pack(&[(&r, packed::Mapping::Prefix(prefix.as_deref()))], &good);
    let c = packed::check(&p, &good);
    assert_eq!(
        (c.variants, c.mismatches.len()),
        (2, 0),
        "{:?}",
        c.mismatches
    );
    // Renamed, and a link changed: both named.
    let bad = nested("Aerosteon Albino", "1");
    assert!(packed::check(&p, &bad).mismatches[0].contains("is 'Aerosteon Albino'"));
    let relinked = nested("Aerosteon (Anachronous)", "0.5");
    assert_eq!(
        packed::check(&p, &relinked).mismatches,
        ["anachronous:models/huntables/albino/aerosteonalb.car: spawn links differ from the source's"]
    );
}

#[test]
fn a_model_referenced_with_a_doubled_slash_is_not_model_only() {
    let res = parse(
        "characters {\n{\n name = 'Sauro'\n file = 'Dir//sauro.car'\n ai = 15\n callNo = 0\n}\n}\n",
    );
    let read = |_: &str| -> Option<Vec<u8>> { None };
    let r = discover(&Source {
        id: "add",
        res: &res,
        menu: &names(&["Sauro"]),
        areas: &[],
        loose_models: &names(&["Dir/sauro.car", "Dir/other.car"]),
        model: Some(&read),
    })
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        r.candidates,
        [Candidate::ModelOnly {
            file: "Dir/other.car".into()
        }]
    );
}

#[test]
fn placeholders_and_hunter_models_are_not_model_only_candidates() {
    let res = parse(
        "characters {\n{\n name = 'Sauro'\n file = 'a/sauro.car'\n ai = 15\n callNo = 0\n}\n}\n",
    );
    let read = |_: &str| -> Option<Vec<u8>> { None };
    let r = discover(&Source {
        id: "add",
        res: &res,
        menu: &names(&["Sauro"]),
        areas: &[],
        loose_models: &names(&[
            "a/sauro.car",
            "a/blank.car",
            "Hunters/hunter4.car",
            "a/real.car",
        ]),
        model: Some(&read),
    })
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        r.candidates,
        [Candidate::ModelOnly {
            file: "a/real.car".into()
        }]
    );
}

#[test]
fn a_skin_only_on_a_missing_area_is_not_a_probable_but_zero_eligibility_alone_is() {
    let body = |n: &str, area: u32| {
        format!(
            "{{\n name = 'Proc'\n file = 'p{n}.car'\n ai = 13\n overwrite area{area} {{\n spawninfo {{\n spawngroup = 1\n spawnratio = 1\n}}\n}}\n}}\n"
        )
    };
    let res = parse(&format!(
        "characters {{\n{{\n name = 'Proc'\n file = 'p0.car'\n ai = 13\n callNo = 0\n}}\n{}{}}}\n",
        body("1", 9),
        body("2", 1)
    ));
    let r = discover(&Source {
        id: "add",
        res: &res,
        menu: &names(&["Proc"]),
        areas: &[1, 2, 3],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let probable: Vec<_> = r
        .candidates
        .iter()
        .filter(|c| matches!(c, Candidate::Probable { .. }))
        .collect();
    // p1 (area 9) is never offered; p2 (area 1) is, as before.
    assert!(
        probable
            .iter()
            .all(|c| !format!("{c:?}").contains("p1.car")),
        "{probable:?}"
    );
    assert_eq!(probable.len(), 1, "{probable:?}");
}

/// Eligibility of animals in a category menu (Fallen Kings shape): the
/// menu entry names a class, animals join it through `radar` marks, and
/// their spawn rules wait on that slot. Reporting only: no spawn changes.
#[test]
fn category_animals_are_eligible_when_their_declared_slot_is_picked() {
    let animal = |name: &str, file: &str, rules: &str, mark: bool| {
        let radar = if mark {
            "overwrite char0 {\n radar = TRUE\n}\n"
        } else {
            ""
        };
        format!(
            "{{\n name = '{name}'\n file = '{file}'\n ai = 12\n callNo = -5\n{radar}{rules}}}\n"
        )
    };
    let res = parse(&format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n file = 'hunter.car'\n}}\n{}{}{}{}}}\n",
        // Everywhere once the category is picked.
        animal(
            "Alpha",
            "a/alpha.car",
            "overwrite char0 {\nspawninfo{\n spawngroup = 0\n spawnratio = 1\n}\n}\n",
            true
        ),
        // Only on area 4, and only picked.
        animal(
            "Beta",
            "a/beta.car",
            "overwrite area4 char0 {\nspawninfo{\n spawngroup = 0\n spawnratio = 1\n}\n}\n",
            true
        ),
        // No radar mark and no slot condition: nothing declares its slot.
        animal(
            "Gamma",
            "a/gamma.car",
            "overwrite area4 {\nspawninfo{\n spawngroup = 0\n spawnratio = 1\n}\n}\n",
            false
        ),
        // Marked, spawning with nothing picked on every map.
        animal(
            "Delta",
            "a/delta.car",
            "spawninfo{\n spawngroup = 0\n spawnratio = 1\n}\n",
            true
        ),
    ));
    let r = reg("fk", &res, &names(&["Large Carnivores"]), &[1, 4]);
    let cells = |name: &str, f: fn(&Cell) -> usize| {
        let s = r
            .species
            .iter()
            .find(|s| s.display_name == name)
            .unwrap_or_else(|| panic!("no {name}"));
        let v = s.default_variant().expect("default");
        let c = v.eligible.clone().expect("a dialect with spawns");
        (s.category, c.iter().map(f).sum::<usize>())
    };
    // Every animal is its own species, whatever it shares.
    assert_eq!(r.species.len(), 4);
    let picked = |c: &Cell| usize::from(c.picked);
    let unpicked = |c: &Cell| usize::from(c.unpicked);
    assert_eq!(cells("Alpha", picked), (Some(0), 6), "2 areas x 3 times");
    assert_eq!(cells("Alpha", unpicked), (Some(0), 0));
    assert_eq!(cells("Beta", picked), (Some(0), 3), "area 4 only");
    assert_eq!(cells("Gamma", picked), (None, 0), "no declared slot");
    assert_eq!(
        cells("Gamma", unpicked),
        (None, 3),
        "area 4, by its own rule"
    );
    assert_eq!(cells("Delta", unpicked), (Some(0), 6));
    assert_eq!(cells("Delta", picked), (Some(0), 6));
}

/// The picked score of a category animal is read with its declared
/// category slot picked, like a menu species'; an animal with no slot has
/// none. Reporting only: scaling and the game use the source's base.
#[test]
fn category_animals_have_a_picked_score() {
    let res = parse(&format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n file = 'hunter.car'\n}}\n\
{{\n name = 'Alpha'\n file = 'a/alpha.car'\n ai = 12\n callNo = -5\n basescore = 14\n\
overwrite char0 {{\n radar = TRUE\n basescore = 20\n}}\n}}\n\
{{\n name = 'Gamma'\n file = 'a/gamma.car'\n ai = 12\n callNo = -5\n basescore = 14\n\
overwrite area4 {{\n basescore = 30\n}}\n}}\n}}\n"
    ));
    let r = reg("fk", &res, &names(&["Large Carnivores"]), &[1, 4]);
    let score = |name: &str| {
        let s = r
            .species
            .iter()
            .find(|s| s.display_name == name)
            .unwrap_or_else(|| panic!("no {name}"));
        let v = s.default_variant().expect("default");
        (v.score.base, v.score.unpicked, v.score.picked)
    };
    assert_eq!(score("Alpha"), (14.0, 14.0, Some(20.0)));
    assert_eq!(score("Gamma"), (14.0, 14.0, None), "no declared slot");
}
