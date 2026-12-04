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
        same_color: false,
    }
}

fn same_color(id: &str) -> RadarChoice {
    RadarChoice {
        same_color: true,
        ..choice(id, None, false)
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

#[test]
fn same_colour_points_every_other_skin_at_the_default_skin() {
    let (mut res, p) = setup();
    let (w, notes) = apply(&p, &[same_color(SPECIES)], &mut res);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].id, ALBINO);
    // The albino takes character 1's colour; its own mark stays, and the
    // default skin itself is untouched.
    assert_eq!(key(&res, 2, "radarColorOf").as_deref(), Some("1"));
    assert_eq!(key(&res, 2, "radR").as_deref(), Some("240"));
    assert_eq!(key(&res, 2, "radar").as_deref(), Some("TRUE"));
    assert_eq!(key(&res, 1, "radarColorOf"), None);
    // Applied twice (a rebuild over a built game): one key, not two.
    apply(&p, &[same_color(SPECIES)], &mut res);
    let n = res.section("characters").map_or(0, |s| {
        s.blocks[2]
            .entries
            .iter()
            .filter(|e| e.key == "radarColorOf")
            .count()
    });
    assert_eq!(n, 1);
}

#[test]
fn same_colour_beside_a_skin_colour_notes_the_ignored_colour() {
    let (mut res, p) = setup();
    let c = [
        same_color(SPECIES),
        choice(ALBINO, Some(Dot::Color([9, 9, 9])), false),
    ];
    let (_, notes) = apply(&p, &c, &mut res);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains(ALBINO), "{notes:?}");
    // Both keys are written; the hunt draws the species' colour.
    assert_eq!(key(&res, 2, "radarColorOf").as_deref(), Some("1"));
    assert_eq!(key(&res, 2, "radarDotR").as_deref(), Some("9"));
}

#[test]
fn same_colour_on_a_skin_is_noted_not_applied() {
    let (mut res, p) = setup();
    let before = res.clone();
    let (w, notes) = apply(&p, &[same_color(ALBINO)], &mut res);
    assert!(w.is_empty());
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("not a dinosaur"), "{notes:?}");
    assert_eq!(res, before);
}

#[test]
fn same_colour_round_trips_and_defaults_off() {
    let mut s = SpeciesSettings::default();
    assert!(!s.radar_same_color_of(SPECIES));
    s.set_radar_same_color(SPECIES, true);
    let text = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains("same_color = true"), "{text}");
    let back: SpeciesSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, s);
    assert!(back.radar_same_color_of(SPECIES));
    // Beside "always" on the same species, one entry holds both.
    s.set_radar_always(SPECIES, true);
    assert_eq!(s.radar.len(), 1);
    s.set_radar_same_color(SPECIES, false);
    assert!(s.radar_always_of(SPECIES) && !s.radar_same_color_of(SPECIES));
    s.set_radar_always(SPECIES, false);
    assert!(s.is_empty());
    // An entry written before the option loads with it off.
    let old: SpeciesSettings =
        toml::from_str(&format!("[[radar]]\nid = '{SPECIES}'\nalways = true\n"))
            .unwrap_or_else(|e| panic!("{e}"));
    assert!(old.radar_always_of(SPECIES) && !old.radar_same_color_of(SPECIES));
}

#[test]
fn a_recipe_with_same_colour_loads_without_warnings_and_stays_schema_1() {
    use crate::recipe::Recipe;
    let text = format!(
        "[recipe]\nid = \"r\"\n[[settings.species.radar]]\nid = \"{SPECIES}\"\nsame_color = true\n"
    );
    let (r, warnings) = Recipe::parse_checked(&text).unwrap_or_else(|e| panic!("{e}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(r.settings.species.radar_same_color_of(SPECIES));
    // Presentation only, like the other radar answers.
    assert_eq!(r.needed_schema(), 1);
    let saved = r.to_toml();
    assert!(saved.contains("same_color = true"), "{saved}");
    assert_eq!(Recipe::parse(&saved).unwrap_or_else(|e| panic!("{e}")), r);
}
