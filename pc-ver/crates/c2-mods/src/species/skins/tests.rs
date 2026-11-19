//! Model-only skins given entries (D44): synthetic data shaped like the
//! Saurophaganax add-on, never its files.

use c2_formats::res_txt::ResTxt;

use super::super::packed::{pack, Mapping};
use super::super::{discover, Source};
use super::*;

const ONE: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Saurophaganax'\n file = 'phaganax4.car'\n ai = 18\n callNo = 0\n health = 257\n\
overwrite area2 {\n  file = 'phaganax_snow.car'\n }\n}\n}\n";

const TWO: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Stegosaurus'\n file = 'stego.car'\n ai = 10\n callNo = 0\n}\n\
{\n name = 'Raptor'\n file = 'raptor.car'\n ai = 13\n callNo = 1\n}\n}\n";

fn setup(text: &str, menu: &[&str], loose: &[&str]) -> (ResTxt, Registry, Packed) {
    let res = ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let menu: Vec<String> = menu.iter().map(|s| s.to_string()).collect();
    let loose: Vec<String> = loose.iter().map(|s| s.to_string()).collect();
    let reg = discover(&Source {
        id: "sauro",
        res: &res,
        menu: &menu,
        areas: &[1, 2],
        loose_models: &loose,
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let (p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
    (res, reg, p)
}

const SKIN: &str = "sauro:variants/varianta/sauriantarget.car";

#[test]
fn a_single_species_sources_unused_model_is_a_skin_with_the_default_entry() {
    let (mut res, reg, mut p) = setup(
        ONE,
        &["Saurophaganax"],
        &["Variants/VariantA/SaurianTarget.car"],
    );
    let picks = chosen(&[&reg], &SpeciesSettings::default());
    assert_eq!(picks.len(), 1, "{picks:?}");
    assert!(picks[0].auto, "given by default");
    let (g, notes) = generate(&p, &picks, &mut res, |_| true);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(g[0].index, 2);
    let b = &res
        .section("characters")
        .map(|s| s.blocks.clone())
        .unwrap_or_default()[2];
    assert_eq!(b.get(&["name"]), Some("'Saurophaganax'"));
    assert_eq!(
        b.get(&["file"]),
        Some("'variants/varianta/sauriantarget.car'")
    );
    assert_eq!(b.get(&["health"]), Some("257"), "the default's stats");
    assert_eq!(b.get(&["callNo"]), Some("0"), "the default's slot");
    assert!(
        b.subs[0].block.get(&["file"]).is_none(),
        "no per-area model"
    );
    record(&mut p, &g);
    let m = &p.sources[0].species[0].models[0];
    assert_eq!((m.id.0.as_str(), m.index, m.auto), (SKIN, Some(2), true));
    // Its model missing from the game: left out, with a note.
    let (mut res, _, p) = setup(
        ONE,
        &["Saurophaganax"],
        &["Variants/VariantA/SaurianTarget.car"],
    );
    let (g, notes) = generate(&p, &picks, &mut res, |_| false);
    assert!(g.is_empty() && notes.len() == 1);
}

#[test]
fn not_a_skin_opts_out_and_other_sources_need_a_confirmation() {
    let (_, reg, _) = setup(
        ONE,
        &["Saurophaganax"],
        &["Variants/VariantA/SaurianTarget.car"],
    );
    let mut s = SpeciesSettings::default();
    s.reject(SKIN);
    assert!(chosen(&[&reg], &s).is_empty());
    // Two species: which one it belongs to is the user's call.
    let (_, reg, _) = setup(TWO, &["Stegosaurus", "Raptor"], &["stego_df.car"]);
    assert!(chosen(&[&reg], &SpeciesSettings::default()).is_empty());
    let mut s = SpeciesSettings::default();
    s.confirm("sauro:stego_df.car", "sauro:menu:stegosaurus");
    let picks = chosen(&[&reg], &s);
    assert_eq!(picks.len(), 1);
    assert!(!picks[0].auto, "confirmed, not by default");
}
