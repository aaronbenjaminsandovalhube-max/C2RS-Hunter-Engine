//! P6 score scaling in builds (R23-R26 on a built game): synthetic data
//! shaped like Anachronous's Aerosteon, never the real files.

use c2_formats::res_txt::ResTxt;

use super::super::packed::{pack, Mapping};
use super::super::score::Policy;
use super::super::{discover, Source};
use super::*;

/// The normal skin (14, 20 while picked) and the albino (50), both bound
/// to menu slot 0; a stat the scaling must never touch.
const RES: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Aerosteon'\n file = 'aerosteon.car'\n ai = 10\n callNo = 0\n health = 26\n basescore = 14\n\
overwrite char0 {\n  basescore = 20\n }\n}\n\
{\n name = 'Aerosteon'\n file = 'albino/aerosteonalb.car'\n ai = 10\n callNo = 0\n health = 25\n basescore = 50\n}\n}\n";

const NORMAL: &str = "base:aerosteon.car";
const ALBINO: &str = "base:albino/aerosteonalb.car";

fn setup() -> (ResTxt, Registry, Packed) {
    let res = ResTxt::parse(RES).unwrap_or_else(|e| panic!("{e}"));
    let menu = ["Aerosteon".to_string()];
    let reg = discover(&Source {
        id: "base",
        res: &res,
        menu: &menu,
        areas: &[1],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let (p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
    (res, reg, p)
}

fn block(res: &ResTxt, i: usize) -> &Block {
    res.section("characters")
        .map(|s| &s.blocks[i])
        .unwrap_or_else(|| panic!("no {i}"))
}

fn choice(target: f64, policy: Policy) -> ScoreChoice {
    ScoreChoice {
        species: "base:menu:aerosteon".into(),
        target: Some(target),
        policy,
        pins: Default::default(),
    }
}

#[test]
fn a_species_score_keeps_the_authors_ratios_and_never_touches_stats() {
    let (mut res, reg, p) = setup();
    let (w, notes) = apply(
        &p,
        &[&reg],
        &[choice(28.0, Policy::Multiplicative)],
        &mut res,
    );
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(w.len(), 2);
    // ×2: 14 -> 28 (its picked 20 -> 40), the albino 50 -> 100.
    assert_eq!(block(&res, 1).get(&["basescore"]), Some("28"));
    assert_eq!(block(&res, 1).subs[0].block.get(&["basescore"]), Some("40"));
    assert_eq!(block(&res, 2).get(&["basescore"]), Some("100"));
    assert_eq!(block(&res, 1).get(&["health"]), Some("26"));
    assert_eq!(block(&res, 2).get(&["health"]), Some("25"));
    // Applied again to the result: computed from the source, no drift.
    let (_, _) = apply(
        &p,
        &[&reg],
        &[choice(28.0, Policy::Multiplicative)],
        &mut res,
    );
    assert_eq!(block(&res, 2).get(&["basescore"]), Some("100"));
}

#[test]
fn fixed_difference_and_a_pin() {
    let (mut res, reg, p) = setup();
    let mut c = choice(100.0, Policy::FixedDifference);
    c.pins.insert(ALBINO.into(), 300.0);
    c.pins.insert("base:nothing.car".into(), 1.0);
    let (w, notes) = apply(&p, &[&reg], &[c], &mut res);
    assert_eq!(notes.len(), 1, "the unknown pin: {notes:?}");
    // 100; its picked score follows it by its own factor (20 x 100/14,
    // §3.7); the albino pinned at 300.
    assert_eq!(block(&res, 1).get(&["basescore"]), Some("100"));
    assert_eq!(
        block(&res, 1).subs[0].block.get(&["basescore"]),
        Some("143")
    );
    assert_eq!(block(&res, 2).get(&["basescore"]), Some("300"));
    let albino = w.iter().find(|x| x.variant.0 == ALBINO).map(|x| x.origin);
    assert_eq!(albino, Some(Origin::Pinned));
    assert!(w.iter().any(|x| x.variant.0 == NORMAL && x.before == 14.0));
}

#[test]
fn an_unknown_species_or_an_empty_choice_writes_nothing() {
    let (mut res, reg, p) = setup();
    let before = res.write();
    let mut unknown = choice(10.0, Policy::Multiplicative);
    unknown.species = "base:menu:nothing".into();
    let empty = ScoreChoice {
        species: "base:menu:aerosteon".into(),
        ..Default::default()
    };
    let (w, notes) = apply(&p, &[&reg], &[unknown, empty], &mut res);
    assert!(w.is_empty());
    assert_eq!(notes.len(), 1);
    assert_eq!(res.write(), before);
}
