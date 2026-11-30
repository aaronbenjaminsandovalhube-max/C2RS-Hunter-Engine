//! Field Guide classes: the recipe section, and what a build writes of it.

use c2_formats::res_txt::ResTxt;

use super::super::packed::{pack, record_names, Mapping, Packed};
use super::super::settings::Entry;
use super::super::{cooked, discover, Source};
use super::*;
use crate::recipe::Recipe;

const MIN: &str = "[recipe]\nid = \"r\"\nbase = \"c2-vanilla\"\n";
const FISH: &str = "base:aquatic:fish.car";
const MOSCHOPS: &str = "base:ambient:mosh.car";

fn parse(extra: &str) -> Recipe {
    Recipe::parse(&format!("{MIN}{extra}")).unwrap_or_else(|e| panic!("{e}"))
}

fn answer(species: &str, word: &str) -> String {
    format!("[[settings.species.class]]\nspecies = \"{species}\"\nguide = \"{word}\"\n")
}

#[test]
fn the_section_round_trips_without_a_newer_schema() {
    let text = [
        answer(FISH, "aquatic"),
        answer(MOSCHOPS, "water_ambient"),
        answer("gone:ambient:x.car", "ambient"),
    ]
    .concat();
    let (r, warnings) =
        Recipe::parse_checked(&format!("{MIN}{text}")).unwrap_or_else(|e| panic!("{e}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let s = &r.settings.species;
    assert_eq!(s.class_of(FISH), Some(GuideClass::Aquatic));
    assert_eq!(s.class_of(MOSCHOPS), Some(GuideClass::WaterAmbient));
    assert_eq!(s.class_of("base:ambient:other.car"), None);
    assert_eq!(r.needed_schema(), 1, "the guide only");
    assert!(!s.changes_gameplay());
    let written = r.to_toml();
    assert!(written.contains("guide = \"water_ambient\""), "{written}");
    assert_eq!(Recipe::parse(&written).ok(), Some(r.clone()));
    // Play Vanilla keeps it with the other species settings.
    assert_eq!(
        crate::classic::classic_recipe(&r).settings.species,
        r.settings.species
    );
    assert!(crate::classic::advanced_summary(&r).is_empty());
    // An unknown word is refused, naming the three.
    let e = Recipe::parse(&format!("{MIN}{}", answer(FISH, "fish")))
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(e.contains("aquatic, water_ambient, ambient"), "{e}");
}

#[test]
fn a_change_touches_only_its_own_answer_and_keeps_the_files_text() {
    let plain = format!("# mine\n{MIN}");
    let r = Recipe::parse(&plain).unwrap_or_else(|e| panic!("{e}"));
    assert!(!r.to_toml().contains("class"));
    assert_eq!(r.to_toml_over(&plain), plain, "byte-identical without it");

    let text = format!(
        "{plain}{}{}",
        answer("gone:ambient:x.car", "ambient"),
        answer(FISH, "aquatic")
    );
    let mut r = Recipe::parse(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.to_toml_over(&text), text);
    let s = &mut r.settings.species;
    s.set_class("gone:ambient:x.car", Some(GuideClass::Aquatic));
    assert_eq!(s.class[0].species, "gone:ambient:x.car", "in its place");
    s.set_class(MOSCHOPS, Some(GuideClass::Aquatic));
    s.set_class(MOSCHOPS, None);
    s.set_class("gone:ambient:x.car", Some(GuideClass::Ambient));
    assert_eq!(r.to_toml_over(&text), text);
    r.settings.species.set_class(FISH, None);
    r.settings.species.set_class("gone:ambient:x.car", None);
    assert!(r.settings.species.is_empty());
    assert!(!r.to_toml().contains("settings.species"));
}

/// What a launcher without a table does with it, as shown on one this build
/// does not know: a warning on load, and a save drops it.
#[test]
fn a_build_without_a_species_table_warns_and_drops_it_on_save() {
    let text = format!("{MIN}[[settings.species.later]]\nspecies = \"{FISH}\"\n");
    let (r, warnings) = Recipe::parse_checked(&text).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("settings.species.later")),
        "{warnings:?}"
    );
    assert!(!r.to_toml_over(&text).contains("later"));
}

fn game() -> (ResTxt, Vec<String>, super::super::Registry) {
    let res = ResTxt::parse(
        "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
         {\n name = 'Stegosaurus'\n file = 'stego.car'\n ai = 10\n callNo = 0\n}\n\
         {\n name = 'Fish'\n file = 'fish.car'\n ai = 31\n}\n\
         {\n name = 'Moschops'\n file = 'mosh.car'\n ai = 1\n}\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let menu = vec!["Stegosaurus".to_string()];
    let reg = discover(&Source {
        id: "base",
        res: &res,
        menu: &menu,
        areas: &[1],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    (res, menu, reg)
}

fn built(choices: &[ClassChoice], active: bool) -> (Packed, Vec<String>) {
    let (res, menu, reg) = game();
    let (mut p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
    p.active = active;
    let notes = apply(&mut p, choices, active);
    record_names(&mut p, &res, &menu);
    (p, notes)
}

#[test]
fn an_answer_reaches_species_toml_and_the_cooked_registry() {
    let (plain, notes) = built(&[], true);
    assert!(notes.is_empty());
    let before = plain.to_toml().unwrap_or_else(|e| panic!("{e}"));
    assert!(!before.contains("guide"));

    let choices = parse(&answer(FISH, "ambient")).settings.species.class;
    let (p, notes) = built(&choices, true);
    assert!(notes.is_empty(), "{notes:?}");
    let after = p.to_toml().unwrap_or_else(|e| panic!("{e}"));
    // The one line more; grouping, IDs and names as without it.
    assert_eq!(after.replace("guide = \"ambient\"\n", ""), before);
    assert_ne!(after, before);
    assert_eq!(Packed::parse(&after), Ok(p.clone()));

    let reg = cooked::cook(&p);
    let mut classed: Vec<(&str, Option<GuideClass>)> = reg
        .characters
        .iter()
        .map(|c| (c.animal.as_str(), c.guide))
        .collect();
    classed.sort_by_key(|c| c.0);
    assert_eq!(
        classed,
        [
            ("Fish", Some(GuideClass::Ambient)),
            ("Moschops", None),
            ("Stegosaurus", None)
        ]
    );
    assert_eq!(
        c2_formats::species_reg::Registry::parse(&reg.to_text()),
        Ok(reg)
    );
}

#[test]
fn an_answer_that_does_nothing_is_reported_and_writes_nothing() {
    let choice = |species: &str| ClassChoice {
        species: species.into(),
        guide: GuideClass::Aquatic,
    };
    let (plain, _) = built(&[], true);
    let choices = [
        choice("gone:ambient:x.car"),
        choice("base:menu:stegosaurus"),
    ];
    let (p, notes) = built(&choices, true);
    assert_eq!(p, plain);
    assert_eq!(
        notes,
        [
            "Field Guide class of 'gone:ambient:x.car': not in the game",
            "Field Guide class of 'base:menu:stegosaurus': not an ambient or aquatic species; \
             not applied",
        ]
    );
    // A source's several stale answers are one note, like other answers.
    let (_, notes) = built(
        &[choice("gone:ambient:x.car"), choice("gone:aquatic:y.car")],
        true,
    );
    assert_eq!(
        super::super::orphans::collapse(notes),
        ["2 answers kept for gone, not in this recipe"]
    );
    // Without the active registry nothing is written.
    let (p, notes) = built(&[choice(FISH)], false);
    assert_eq!(p, built(&[], false).0);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("registry active"), "{notes:?}");
    // The first of two answers counts.
    let mut twice = [choice(FISH), choice(FISH)];
    twice[1].guide = GuideClass::Ambient;
    let (p, notes) = built(&twice, true);
    assert!(notes[0].contains("answered twice"), "{notes:?}");
    let guides: Vec<_> = p.sources[0]
        .species
        .iter()
        .filter_map(|s| s.guide)
        .collect();
    assert_eq!(guides, [GuideClass::Aquatic]);
}

#[test]
fn a_species_left_out_takes_no_class() {
    let (res, _, reg) = game();
    let (mut p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
    let mut s = SpeciesSettings::default();
    s.set_entry("base:fish.car", Some(Entry::Unused));
    super::super::placement::apply(&mut p, &[&reg], &s);
    let id = p.sources[0]
        .species
        .iter()
        .find(|sp| sp.unused)
        .map(|sp| sp.id.0.clone())
        .unwrap_or_default();
    s.set_class(&id, Some(GuideClass::Aquatic));
    let notes = apply(&mut p, &s.class, true);
    assert!(notes[0].contains("left out"), "{notes:?}");
    assert!(p.sources[0].species.iter().all(|sp| sp.guide.is_none()));
}
