//! Skin placements and merges (docs/SPECIES-VARIANTS.md D53), on synthetic
//! data shaped like Genesis plus a second source: never the real files.

use c2_formats::res_txt::ResTxt;
use c2_formats::species_reg::GroupKind;

use super::super::cooked;
use super::super::packed::{check, pack, record_names, Mapping};
use super::super::settings::{Entry, IdentityChoice, MenuChoice, MergeChoice, SpeciesSettings};
use super::super::{discover, identity, Source};
use super::*;

/// Stegosaurus's sexes on slot 0; Troodon (F) and (M), each spawned by a
/// rule of its own (two roaming species).
const GENESIS: &str = "spawntable {\nspawngroup {\n spawnmax = 3\n}\nspawngroup {\n spawnmax = 3\n}\n}\n\
packtable {\npackgroup {\n packmin = 1\n packmax = 3\n spawninfo{\n spawngroup = 0\n spawnratio = 1\n }\n}\n}\n\
characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Stegosaurus (F)'\n file = 'models/stego_f.car'\n ai = 10\n callNo = 0\n packinfo{\n group = 0\n ratio = 0.75\n}\n}\n\
{\n name = 'Stegosaurus (M)'\n file = 'models/stego_m.car'\n ai = 10\n callNo = 0\n packinfo{\n group = 0\n ratio = 0.25\n}\n}\n\
{\n name = 'Troodon (F)'\n file = 'models/troodon_f.car'\n ai = 13\n callNo = 0\n\
overwrite area1 time2 {\nspawngroup{\n spawnmax = 2\n}\n}\n}\n\
{\n name = 'Troodon (M)'\n file = 'models/troodon_m.car'\n ai = 13\n callNo = 0\n\
overwrite area1 time2 {\nspawngroup{\n spawnmax = 2\n}\n}\n}\n}\n";

/// A second source with one menu animal.
const OTHER: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'models/raptor.car'\n ai = 13\n callNo = 0\n}\n}\n";

/// The combined game: Genesis's characters, then the other source's.
fn combined() -> ResTxt {
    let text = GENESIS.trim_end().trim_end_matches('}').to_string()
        + "{\n name = 'Raptor'\n file = 'models/raptor.car'\n ai = 13\n callNo = 1\n}\n}\n";
    ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"))
}

fn registry(id: &str, text: &str, menu: &[&str], loose: &[&str]) -> Registry {
    let res = ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let menu: Vec<String> = menu.iter().map(|s| s.to_string()).collect();
    let loose: Vec<String> = loose.iter().map(|s| s.to_string()).collect();
    discover(&Source {
        id,
        res: &res,
        menu: &menu,
        areas: &[1, 2],
        loose_models: &loose,
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"))
}

fn setup() -> (ResTxt, Vec<Registry>, Packed) {
    let res = combined();
    let regs = vec![
        registry(
            "genesis",
            GENESIS,
            &["Stegosaurus"],
            &["models/stego_df.car"],
        ),
        registry("other", OTHER, &["Raptor"], &[]),
    ];
    let (p, notes) = pack(
        &[
            (&regs[0], Mapping::Prefix(None)),
            (&regs[1], Mapping::Prefix(None)),
        ],
        &res,
    );
    assert!(notes.is_empty(), "{notes:?}");
    (res, regs, p)
}

fn refs(regs: &[Registry]) -> Vec<&Registry> {
    regs.iter().collect()
}

fn species<'a>(p: &'a Packed, id: &str) -> &'a PackedSpecies {
    p.sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|s| s.id.0 == id)
        .unwrap_or_else(|| panic!("no species {id}: {p:#?}"))
}

fn holding<'a>(p: &'a Packed, variant: &str) -> &'a PackedSpecies {
    p.sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|s| {
            s.morphs
                .iter()
                .flat_map(|m| &m.variants)
                .any(|v| v.id.0 == variant)
        })
        .unwrap_or_else(|| panic!("no species holds {variant}"))
}

const TF: &str = "genesis:models/troodon_f.car";
const TM: &str = "genesis:models/troodon_m.car";
const SF: &str = "genesis:models/stego_f.car";
const SM: &str = "genesis:models/stego_m.car";

fn troodon_merge() -> MergeChoice {
    MergeChoice {
        id: "genesis:merge:troodon".into(),
        name: "Troodon".into(),
        species: vec![
            holding(&setup().2, TF).id.0.clone(),
            holding(&setup().2, TM).id.0.clone(),
        ],
    }
}

#[test]
fn a_merge_pairs_the_sexes_under_one_morph_and_keeps_every_character() {
    let (res, regs, mut p) = setup();
    let before = p.clone();
    let mut s = SpeciesSettings::default();
    s.set_merge(troodon_merge());
    assert!(apply(&mut p, &refs(&regs), &s).is_empty());
    let t = species(&p, "genesis:merge:troodon");
    assert_eq!(t.morphs.len(), 1, "{t:#?}");
    let m = &t.morphs[0];
    assert_eq!(m.key, "troodon");
    let got: Vec<(&str, usize, Option<Sex>)> = m
        .variants
        .iter()
        .map(|v| (v.id.0.as_str(), v.index, v.sex.or_else(|| sex_of(v))))
        .collect();
    assert_eq!(
        got,
        [(TF, 3, Some(Sex::Female)), (TM, 4, Some(Sex::Male))],
        "each sex kept, same characters"
    );
    assert_eq!(t.slot, None, "two roamers stay roaming");
    assert_eq!(
        p.sources[0].species.len(),
        before.sources[0].species.len() - 1
    );
    assert!(check(&p, &res).mismatches.is_empty());
    record_names(&mut p, &res, &["Stegosaurus".into(), "Raptor".into()]);
    assert_eq!(
        species(&p, "genesis:merge:troodon").animal.as_deref(),
        Some("Troodon")
    );
    // A merge implies no menu identity: roamers are not made selectable.
    assert!(identity_follows(&before, &s).is_empty());
}

#[test]
fn a_merge_across_sources_or_of_one_species_is_refused() {
    let (_, regs, mut p) = setup();
    let before = p.clone();
    let mut s = SpeciesSettings::default();
    s.merge.push(MergeChoice {
        id: "genesis:merge:mixed".into(),
        name: "Mixed".into(),
        species: vec![holding(&p, TF).id.0.clone(), "other:menu:raptor".into()],
    });
    let notes = apply(&mut p, &refs(&regs), &s);
    assert!(notes[0].contains("not a species of 'genesis'"), "{notes:?}");
    assert_eq!(p, before);
    // set_merge drops a merge of fewer than two species.
    let mut s = SpeciesSettings::default();
    s.set_merge(MergeChoice {
        species: vec![holding(&p, TF).id.0.clone()],
        ..troodon_merge()
    });
    assert!(s.merge.is_empty());
}

#[test]
fn a_skin_placed_in_another_sources_species_moves_and_follows_its_identity() {
    let (res, regs, mut p) = setup();
    let before = p.clone();
    let mut s = SpeciesSettings::default();
    s.set_entry(TM, Some(Entry::Species("other:menu:raptor".into())));
    // The menu identity the build gives it: the raptor's.
    let follows = identity_follows(&before, &s);
    assert_eq!(
        follows,
        [(
            VariantId(TM.into()),
            vec![SpeciesId("other:menu:raptor".into())]
        )]
    );
    assert!(apply(&mut p, &refs(&regs), &s).is_empty());
    let r = holding(&p, TM);
    assert_eq!(r.id.0, "other:menu:raptor");
    let v = r
        .morphs
        .iter()
        .flat_map(|m| &m.variants)
        .find(|v| v.id.0 == TM)
        .unwrap_or_else(|| panic!("moved"));
    assert!(v.confirmed);
    assert_eq!(v.index, 4, "the same character");
    assert!(check(&p, &res).mismatches.is_empty());
    // An earlier `[[confirm]]` keeps its original meaning: no identity
    // (D54), though the skin still moves for the record.
    let mut legacy = SpeciesSettings::default();
    legacy.confirm.push(super::super::settings::Confirm {
        candidate: TM.into(),
        species: "other:menu:raptor".into(),
    });
    assert!(identity_follows(&before, &legacy).is_empty());
    let mut q = before.clone();
    assert!(apply(&mut q, &refs(&regs), &legacy).is_empty());
    assert_eq!(holding(&q, TM).id.0, "other:menu:raptor");
    // Converted, it follows.
    legacy.convert_legacy();
    assert_eq!(identity_follows(&before, &legacy).len(), 1);
    // A skin placed in a merge follows the merge's members.
    let mut s = SpeciesSettings::default();
    s.set_merge(troodon_merge());
    s.set_entry(SM, Some(Entry::Species("genesis:merge:troodon".into())));
    let follows = identity_follows(&before, &s);
    assert_eq!(follows.len(), 1);
    assert_eq!(follows[0].1.len(), 2);
    let mut p = before.clone();
    assert!(apply(&mut p, &refs(&regs), &s).is_empty());
    assert_eq!(holding(&p, SM).id.0, "genesis:merge:troodon");
}

#[test]
fn a_model_only_skin_can_be_listed_in_another_sources_species() {
    let (_, regs, mut p) = setup();
    let mut s = SpeciesSettings::default();
    s.confirm("genesis:models/stego_df.car", "other:menu:raptor");
    assert!(apply(&mut p, &refs(&regs), &s).is_empty());
    let r = species(&p, "other:menu:raptor");
    assert_eq!(r.models.len(), 1);
    assert_eq!(
        r.models[0].file, "models/stego_df.car",
        "its own source's file"
    );
    // The build's entry copies the raptor's default.
    let picks = super::super::skins::chosen(&refs(&regs), &s);
    assert_eq!(picks.len(), 1);
    assert_eq!(picks[0].template.0, "other:menu:raptor");
    assert_eq!(picks[0].source, "genesis");
}

#[test]
fn removing_a_skin_leaves_it_on_its_own_and_its_species_keeps_a_default() {
    for entry in [Entry::Own, Entry::Pending] {
        let (res, regs, mut p) = setup();
        let mut s = SpeciesSettings::default();
        s.set_entry(SF, Some(entry.clone()));
        assert!(apply(&mut p, &refs(&regs), &s).is_empty());
        let own = holding(&p, SF);
        assert_eq!(own.id.0, "genesis:own:models/stego_f.car");
        assert!(!own.unused);
        let stego = holding(&p, SM);
        assert_eq!(stego.default.0, SM, "the default moved to what is left");
        assert!(check(&p, &res).mismatches.is_empty());
    }
    // A skin alone in its species stays where it is.
    let (_, regs, mut p) = setup();
    let before = p.clone();
    let mut s = SpeciesSettings::default();
    s.set_entry(TF, Some(Entry::Own));
    assert!(apply(&mut p, &refs(&regs), &s).is_empty());
    assert_eq!(p, before);
}

#[test]
fn an_unused_skin_is_never_spawned_named_or_listed() {
    let (res, regs, mut p) = setup();
    let mut s = SpeciesSettings::default();
    s.set_entry(SM, Some(Entry::Unused));
    assert_eq!(unused(&p, &s), [VariantId(SM.into())]);
    assert!(apply(&mut p, &refs(&regs), &s).is_empty());
    record_names(&mut p, &res, &["Stegosaurus".into(), "Raptor".into()]);
    let u = holding(&p, SM);
    assert!(u.unused && u.animal.is_none());
    let reg = cooked::cook(&p);
    assert!(!reg.characters.iter().any(|c| c.index == 2), "not recorded");
    let g = reg
        .groups
        .iter()
        .find(|g| g.kind == GroupKind::Unused)
        .unwrap_or_else(|| panic!("{reg:#?}"));
    assert_eq!(g.owner, 2);
    assert!(g.weights.is_empty() && !g.members[0].own_spawns);
    assert!(!reg
        .skin_sets
        .iter()
        .flat_map(|s| &s.skins)
        .any(|k| k.id == SM));
    // Its whole menu species left out: its menu name is hidden.
    assert!(emptied(&s).is_empty());
    s.set_entry(SF, Some(Entry::Unused));
    assert_eq!(emptied(&s), ["Stegosaurus"]);
}

const RAPTOR: &str = "other:models/raptor.car";

/// The menu entries the build's identities leave without an animal under
/// `s`, on a menu naming slots 0 and 1 `menu`.
fn emptied_on(s: &SpeciesSettings, menu: [&str; 2]) -> Vec<String> {
    let (res, regs, p) = setup();
    let menu = menu.map(str::to_string);
    let mut r = identity::resolve(&p, &refs(&regs), &[], &res, &menu, &[]);
    assert!(r.follow(&p, &identity_follows(&p, s)).is_empty());
    assert!(r.choose(&p, &s.identity).is_empty());
    r.exclude(&unused(&p, s));
    r.emptied_menu_names(&menu)
}

fn emptied(s: &SpeciesSettings) -> Vec<String> {
    emptied_on(s, ["Stegosaurus", "Raptor"])
}

fn placed(variants: &[&str], species: &str) -> SpeciesSettings {
    let mut s = SpeciesSettings::default();
    for v in variants {
        s.set_entry(v, Some(Entry::Species(species.into())));
    }
    s
}

#[test]
fn a_menu_entry_is_hidden_once_no_animal_is_picked_by_it() {
    // The registry's own changes (Troodon, never picked) hide nothing.
    assert!(emptied(&SpeciesSettings::default()).is_empty());
    let raptor_moved = placed(&[RAPTOR], "genesis:menu:stegosaurus");
    assert_eq!(emptied(&raptor_moved), ["Raptor"]);
    // One of two sexes moved: the other keeps the entry.
    let one = placed(&[SM], "other:menu:raptor");
    assert!(emptied(&one).is_empty());
    let both = placed(&[SF, SM], "other:menu:raptor");
    assert_eq!(emptied(&both), ["Stegosaurus"]);
    // Same-named entries are told apart.
    assert_eq!(
        emptied_on(&raptor_moved, ["Raptor", "Raptor"]),
        ["Raptor #2"]
    );
}

#[test]
fn an_animal_moved_into_an_entry_keeps_it_on_the_menu() {
    let mut s = placed(&[RAPTOR], "genesis:menu:stegosaurus");
    s.set_entry(SF, Some(Entry::Unused));
    s.set_entry(SM, Some(Entry::Unused));
    assert_eq!(emptied(&s), ["Raptor"]);
}

#[test]
fn an_entry_whose_animal_the_recipe_makes_roaming_is_hidden() {
    let mut s = SpeciesSettings::default();
    s.identity.push(IdentityChoice {
        variant: RAPTOR.into(),
        menu: MenuChoice::Roaming,
    });
    assert_eq!(emptied(&s), ["Raptor"]);
}

#[test]
fn a_secret_skin_is_marked_for_the_field_guide() {
    let (res, regs, mut p) = setup();
    let mut s = SpeciesSettings::default();
    s.set_secret(SM, true);
    assert!(apply(&mut p, &refs(&regs), &s).is_empty());
    record_names(&mut p, &res, &["Stegosaurus".into(), "Raptor".into()]);
    let sets = cooked::skin_sets(&p);
    let stego = sets
        .iter()
        .find(|s| s.animal == "Stegosaurus")
        .unwrap_or_else(|| panic!("{sets:?}"));
    let flags: Vec<(&str, bool)> = stego
        .skins
        .iter()
        .map(|k| (k.id.as_str(), k.secret))
        .collect();
    assert_eq!(flags, [(SF, false), (SM, true)]);
    // Secret only: nothing moves, and the recipe stays schema 1.
    assert!(!s.changes_gameplay());
}

#[test]
fn ids_do_not_depend_on_the_sources_order() {
    let res = combined();
    let regs = [
        registry("genesis", GENESIS, &["Stegosaurus"], &[]),
        registry("other", OTHER, &["Raptor"], &[]),
    ];
    let mut s = SpeciesSettings::default();
    s.set_merge(troodon_merge());
    s.set_entry(SM, Some(Entry::Species("other:menu:raptor".into())));
    let ids = |order: [usize; 2]| {
        let (mut p, _) = pack(
            &[
                (&regs[order[0]], Mapping::Prefix(None)),
                (&regs[order[1]], Mapping::Prefix(None)),
            ],
            &res,
        );
        let all: Vec<&Registry> = order.iter().map(|&i| &regs[i]).collect();
        assert!(apply(&mut p, &all, &s).is_empty());
        let mut out: Vec<(String, String, usize)> = p
            .sources
            .iter()
            .flat_map(|s| &s.species)
            .flat_map(|sp| {
                sp.morphs
                    .iter()
                    .flat_map(|m| &m.variants)
                    .map(move |v| (sp.id.0.clone(), v.id.0.clone(), v.index))
            })
            .collect();
        out.sort();
        out
    };
    assert_eq!(ids([0, 1]), ids([1, 0]));
}
