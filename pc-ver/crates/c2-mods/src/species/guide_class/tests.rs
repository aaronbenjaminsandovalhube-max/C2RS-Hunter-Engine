//! Field Guide classes: the recipe section, and what a build writes of it.

use c2_formats::res_txt::ResTxt;

use c2_formats::species_reg::Registry as Cooked;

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

type Built = (Packed, Vec<(String, GuideClass)>, Vec<String>);

fn built(choices: &[ClassChoice], active: bool) -> Built {
    let (res, menu, reg) = game();
    let (mut p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
    p.active = active;
    record_names(&mut p, &res, &menu);
    let (classes, notes) = select(&p, choices, active);
    (p, classes, notes)
}

/// The cooked characters' classes, by name.
fn cooked_classes(reg: &Cooked) -> Vec<(&str, Option<GuideClass>)> {
    let mut out: Vec<_> = reg
        .characters
        .iter()
        .map(|c| (c.animal.as_str(), c.guide))
        .collect();
    out.sort_by_key(|c| c.0);
    out
}

/// The keys of a species in `SPECIES.TOML` as the build before classes wrote
/// it (commit cb6d763). Its reader refuses any other
/// (`deny_unknown_fields`) and then plays without the registry.
const EARLIER_SPECIES_KEYS: [&str; 13] = [
    "animal",
    "category",
    "default",
    "id",
    "menu_slot",
    "models",
    "morphs",
    "name",
    "named",
    "rarity",
    "slot",
    "unused",
    "wild",
];

#[test]
fn species_toml_keeps_its_earlier_shape_with_an_answer() {
    let (plain, classes, notes) = built(&[], true);
    assert!(classes.is_empty() && notes.is_empty());
    let before = plain.to_toml().unwrap_or_else(|e| panic!("{e}"));

    let choices = parse(&answer(FISH, "ambient")).settings.species.class;
    let (p, classes, notes) = built(&choices, true);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(classes, [(FISH.to_string(), GuideClass::Ambient)]);
    let after = p.to_toml().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(after, before, "byte-identical with an answer");
    // The keys of each species table, read from the text (a fingerprint
    // is past what `toml::Table` holds).
    let mut species = 0;
    let mut table = "";
    for line in after.lines() {
        if line.starts_with('[') {
            table = line;
            species += usize::from(line == "[[sources.species]]");
        } else if let Some((key, _)) = line.split_once(" = ") {
            if table == "[[sources.species]]" {
                assert!(EARLIER_SPECIES_KEYS.contains(&key), "{key}");
            }
        }
    }
    assert_eq!(species, 3);
}

#[test]
fn the_games_file_classes_the_cooked_registry() {
    let choices = parse(&answer(FISH, "ambient")).settings.species.class;
    let (p, classes, _) = built(&choices, true);
    let text = c2_formats::guide_class::to_text(&classes);
    let plain = cooked::cook(&p);
    let mut reg = plain.clone();
    assert_eq!(cook_in(&mut reg, &p, text.as_bytes()), Ok(()));
    assert_eq!(
        cooked_classes(&reg),
        [
            ("Fish", Some(GuideClass::Ambient)),
            ("Moschops", None),
            ("Stegosaurus", None)
        ]
    );
    assert_eq!(Cooked::parse(&reg.to_text()), Ok(reg));
    // An answer for a huntable or a species not there is ignored.
    let other = c2_formats::guide_class::to_text(&[
        ("base:menu:stegosaurus".into(), GuideClass::Aquatic),
        ("gone:ambient:x.car".into(), GuideClass::Aquatic),
    ]);
    let mut reg = plain.clone();
    assert_eq!(cook_in(&mut reg, &p, other.as_bytes()), Ok(()));
    assert_eq!(reg, plain);
    // An unreadable file changes nothing, and says so.
    for bad in [&b"version\t1\nclass\tfish\tx:y\n"[..], b"\xff\xfe"] {
        let mut reg = plain.clone();
        let e = cook_in(&mut reg, &p, bad).err().unwrap_or_default();
        assert!(e.contains(PATH), "{e}");
        assert_eq!(reg, plain);
    }
}

#[test]
fn the_file_is_written_only_with_answers_and_removed_without() {
    let dir = std::env::temp_dir().join(format!("c2rs-guide-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // No folder and nothing to write: nothing to do.
    assert!(write(&dir, &[]).is_ok());
    assert!(!dir.exists());
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    let file = dir.join("_GUIDE.TXT");
    let one = [(FISH.to_string(), GuideClass::Aquatic)];
    write(&dir, &one).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    assert_eq!(c2_formats::guide_class::parse(&text), Ok(one.to_vec()));
    write(&dir, &[]).unwrap_or_else(|e| panic!("{e}"));
    assert!(!file.exists());
    // Another case of the name goes too.
    std::fs::write(dir.join("_guide.txt"), "old").unwrap_or_else(|e| panic!("{e}"));
    write(&dir, &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(std::fs::read_dir(&dir).map(Iterator::count).ok(), Some(0));
    // A link into a source is replaced, not written through.
    #[cfg(unix)]
    {
        let source = dir.join("source.txt");
        std::fs::write(&source, "theirs").unwrap_or_else(|e| panic!("{e}"));
        std::os::unix::fs::symlink(&source, &file).unwrap_or_else(|e| panic!("{e}"));
        write(&dir, &one).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            std::fs::read_to_string(&source).ok().as_deref(),
            Some("theirs")
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_answer_that_does_nothing_is_reported_and_not_carried() {
    let choice = |species: &str| ClassChoice {
        species: species.into(),
        guide: GuideClass::Aquatic,
    };
    let choices = [
        choice("gone:ambient:x.car"),
        choice("base:menu:stegosaurus"),
    ];
    let (_, classes, notes) = built(&choices, true);
    assert!(classes.is_empty());
    assert_eq!(
        notes,
        [
            "Field Guide class of 'gone:ambient:x.car': not in the game",
            "Field Guide class of 'base:menu:stegosaurus': not an ambient or aquatic species; \
             not applied",
        ]
    );
    // A source's several stale answers are one note, like other answers.
    let (_, _, notes) = built(
        &[choice("gone:ambient:x.car"), choice("gone:aquatic:y.car")],
        true,
    );
    assert_eq!(
        super::super::orphans::collapse(notes),
        ["2 answers kept for gone, not in this recipe"]
    );
    // Without the active registry nothing is carried.
    let (_, classes, notes) = built(&[choice(FISH)], false);
    assert!(classes.is_empty());
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("registry active"), "{notes:?}");
    // The first of two answers counts.
    let mut twice = [choice(FISH), choice(FISH)];
    twice[1].guide = GuideClass::Ambient;
    let (_, classes, notes) = built(&twice, true);
    assert!(notes[0].contains("answered twice"), "{notes:?}");
    assert_eq!(classes, [(FISH.to_string(), GuideClass::Aquatic)]);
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
    let (classes, notes) = select(&p, &s.class, true);
    assert!(classes.is_empty());
    assert!(notes[0].contains("left out"), "{notes:?}");
}
