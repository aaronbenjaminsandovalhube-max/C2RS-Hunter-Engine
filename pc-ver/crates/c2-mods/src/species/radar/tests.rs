//! Radar dot choices on a built game: synthetic data shaped like
//! Anachronous's Aerosteon (an alt skin that the data marks purple).

use c2_formats::res_txt::ResTxt;

use super::super::packed::{pack, Mapping};
use super::super::{discover, Source};
use super::*;

const RES: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Aerosteon'\n file = 'aerosteon.car'\n ai = 10\n callNo = 0\n}\n\
{\n name = 'Aerosteon'\n file = 'albino/aerosteonalb.car'\n ai = 10\n callNo = 0\n radar = TRUE\n radR = 240\n radG = 100\n radB = 240\n}\n}\n";

const NORMAL: &str = "base:aerosteon.car";
const ALBINO: &str = "base:albino/aerosteonalb.car";
const SPECIES: &str = "base:menu:aerosteon";

fn setup() -> (ResTxt, Packed) {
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
    (res, p)
}

fn key(res: &ResTxt, i: usize, k: &str) -> Option<String> {
    res.section("characters")
        .and_then(|s| s.blocks[i].get(&[k]))
        .map(str::to_string)
}

fn choice(id: &str, dot: Option<Dot>, always: bool) -> RadarChoice {
    RadarChoice {
        id: id.into(),
        dot,
        always,
    }
}

#[test]
fn a_skins_dot_colour_is_written_beside_the_authored_mark() {
    let (mut res, p) = setup();
    let (w, notes) = apply(
        &p,
        &[choice(ALBINO, Some(Dot::Color([0, 128, 255])), false)],
        &mut res,
    );
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(w.len(), 1);
    assert_eq!(key(&res, 2, "radarDotR").as_deref(), Some("0"));
    assert_eq!(key(&res, 2, "radarDotG").as_deref(), Some("128"));
    assert_eq!(key(&res, 2, "radarDotB").as_deref(), Some("255"));
    // The authored mark and colour stay, and the other skin is untouched.
    assert_eq!(key(&res, 2, "radR").as_deref(), Some("240"));
    assert_eq!(key(&res, 2, "radar").as_deref(), Some("TRUE"));
    assert_eq!(key(&res, 1, "radarDotR"), None);
}

#[test]
fn no_dot_hides_the_skin_and_drops_an_earlier_colour() {
    let (mut res, p) = setup();
    let both = [
        choice(ALBINO, Some(Dot::Color([1, 2, 3])), false),
        choice(ALBINO, Some(Dot::None), true),
    ];
    apply(&p, &both, &mut res);
    assert_eq!(key(&res, 2, "radarHide").as_deref(), Some("TRUE"));
    assert_eq!(key(&res, 2, "radarDotR"), None);
    // "Always" means nothing on a skin with no dot at all, but is kept.
    assert_eq!(key(&res, 2, "radarAlways").as_deref(), Some("TRUE"));
}

#[test]
fn always_on_a_species_marks_every_skin_and_a_skin_dot_keeps_it() {
    let (mut res, p) = setup();
    let c = [
        choice(SPECIES, None, true),
        choice(ALBINO, Some(Dot::Color([9, 9, 9])), false),
    ];
    let (w, notes) = apply(&p, &c, &mut res);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(w.len(), 3);
    for i in [1, 2] {
        assert_eq!(key(&res, i, "radarAlways").as_deref(), Some("TRUE"));
    }
    assert_eq!(key(&res, 2, "radarDotR").as_deref(), Some("9"));
    assert_eq!(key(&res, 1, "radarDotR"), None);
    let _ = NORMAL;
}

#[test]
fn an_answer_for_nothing_in_the_game_is_noted_not_applied() {
    let (mut res, p) = setup();
    let before = res.clone();
    let (w, notes) = apply(
        &p,
        &[choice("base:gone.car", Some(Dot::None), false)],
        &mut res,
    );
    assert!(w.is_empty());
    assert_eq!(notes.len(), 1);
    assert_eq!(res, before);
}

#[test]
fn an_empty_answer_changes_nothing() {
    let (mut res, p) = setup();
    let before = res.clone();
    apply(&p, &[choice(ALBINO, None, false)], &mut res);
    assert_eq!(res, before);
}

#[test]
fn settings_round_trip_and_an_unset_answer_leaves_no_table() {
    let mut s = SpeciesSettings::default();
    s.set_radar_dot(ALBINO, Some(Dot::Color([240, 100, 240])));
    s.set_radar_always(SPECIES, true);
    let text = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains("dot = \"#f064f0\""), "{text}");
    let back: SpeciesSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, s);
    assert!(toml::from_str::<SpeciesSettings>("[[radar]]\nid = 'x'\ndot = 'blue'\n").is_err());
    s.set_radar_dot(ALBINO, None);
    s.set_radar_always(SPECIES, false);
    assert!(s.is_empty());
}
