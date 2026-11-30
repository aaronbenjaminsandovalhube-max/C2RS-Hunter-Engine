//! Field Guide classes set by hand (`dhc::wild_class`), on synthetic data.

use alloc::vec::Vec;

use c2_formats::res_txt::ResTxt;
use c2_formats::species_reg::{Character, Group, GroupKind, GuideClass, Member, Registry};

use super::super::book::{original_wild, Book, Row, Sources};
use super::super::filter::{Filter, Kind};
use super::super::guide::{Find, Guide, Unlisted, UNKNOWN_NAME};
use super::super::wild::wildlife;
use super::super::wild_class::{classes, listing, Classed};
use super::super::Catalog;
use super::catalog;
use super::guide::scan;
use crate::record::Record;

/// A wader worth points (map 2 only), a scoreless swimmer under two names
/// (maps 1 and 2) and a land ambient.
fn dialect() -> ResTxt {
    ResTxt::parse(
        "spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n\
         characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
         {\n name = 'Brachiosaurus'\n file = 'brach.car'\n ai = 30\n basescore = 40\n\
          overwrite area2 {\n  spawninfo {\n   spawngroup = 0\n   spawnratio = 1\n  }\n }\n}\n\
         {\n name = 'Fish'\n file = 'fish.car'\n ai = 31\n\
          overwrite area1 {\n  spawninfo {\n   spawngroup = 0\n   spawnratio = 1\n  }\n }\n}\n\
         {\n name = 'Red Fish'\n file = 'fish_r.car'\n ai = 31\n\
          overwrite area2 {\n  spawninfo {\n   spawngroup = 0\n   spawnratio = 1\n  }\n }\n}\n\
         {\n name = 'Moschops'\n file = 'mosh.car'\n ai = 1\n}\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

const MAPS: [Option<u32>; 2] = [Some(1), Some(2)];

fn classed(animal: &str, class: GuideClass, characters: &[usize]) -> Classed {
    Classed {
        animal: animal.into(),
        class,
        characters: characters.to_vec(),
    }
}

fn shape(list: &[Unlisted]) -> Vec<(&str, Find, &[usize])> {
    list.iter()
        .map(|u| (u.name.as_str(), u.kind, &u.areas[..]))
        .collect()
}

#[test]
fn without_an_answer_the_list_is_the_automatic_one() {
    let raw = dialect();
    let res = raw.to_data();
    assert_eq!(listing(Some(&raw), &res, &MAPS, &[]), wildlife(&raw, &MAPS));
    assert_eq!(listing(None, &res, &MAPS, &[]), original_wild(&res, 2));
}

#[test]
fn each_class_sets_the_kind_and_keeps_the_areas() {
    let raw = dialect();
    let res = raw.to_data();
    let list = listing(
        Some(&raw),
        &res,
        &MAPS,
        &[
            classed("Brachiosaurus", GuideClass::Ambient, &[1]),
            classed("Fish", GuideClass::Aquatic, &[2, 3]),
            classed("Moschops", GuideClass::WaterAmbient, &[4]),
        ],
    );
    // The swimmer's second name is the same species: one entry, both maps.
    assert_eq!(
        shape(&list),
        [
            ("Brachiosaurus", Find::Ambient, &[1][..]),
            ("Fish", Find::Aquatic, &[0, 1][..]),
            ("Moschops", Find::AquaticAmbient, &[0, 1][..]),
        ]
    );
    // An original game's list the same way.
    let list = listing(
        None,
        &res,
        &MAPS,
        &[classed("Moschops", GuideClass::Aquatic, &[4])],
    );
    assert!(shape(&list).contains(&("Moschops", Find::Aquatic, &[0, 1][..])));
}

#[test]
fn another_species_of_the_same_name_stays_apart() {
    let raw = dialect();
    let res = raw.to_data();
    // The registry calls the second swimmer's species "Fish (mod)"; the
    // first one's block is another species named "Fish".
    let list = listing(
        Some(&raw),
        &res,
        &MAPS,
        &[classed("Fish (mod)", GuideClass::Ambient, &[3])],
    );
    assert!(shape(&list).contains(&("Fish", Find::AquaticAmbient, &[0][..])));
    assert!(shape(&list).contains(&("Fish (mod)", Find::Ambient, &[1][..])));
    // Classing the first: the other species' block adds nothing to it.
    let list = listing(
        Some(&raw),
        &res,
        &MAPS,
        &[classed("Moschops", GuideClass::Aquatic, &[2])],
    );
    assert_eq!(
        shape(&list)
            .iter()
            .filter(|u| u.0 == "Moschops")
            .collect::<Vec<_>>(),
        [&("Moschops", Find::Aquatic, &[0][..])]
    );
    // A classed species with no character listed: no area, its class kept.
    let list = listing(
        Some(&raw),
        &res,
        &MAPS,
        &[classed("Ichthyornis", GuideClass::Ambient, &[9])],
    );
    assert!(shape(&list).contains(&("Ichthyornis", Find::Ambient, &[][..])));
}

fn registry(guide: [Option<GuideClass>; 3]) -> Registry {
    let c = |index, animal: &str, guide| Character {
        index,
        animal: animal.into(),
        guide,
        ..Default::default()
    };
    Registry {
        characters: alloc::vec![
            c(1, "Brachiosaurus", guide[0]),
            c(2, "Fish", guide[1]),
            c(3, "Fish", guide[1]),
            c(4, "Moschops", guide[2]),
        ],
        ..Default::default()
    }
}

fn book(cat: &Catalog, reg: &Registry) -> Book {
    let raw = dialect();
    Book::build(&Sources {
        cat,
        res: &raw.to_data(),
        raw: Some(&raw),
        areas: &MAPS,
        secrets: &[],
        registry: Some(reg),
        diet: &|_, _| None,
    })
}

/// The wildlife rows of the list through `kind`: `(name, heading, found)`.
fn rows(
    book: &Book,
    cat: &Catalog,
    g: &Guide,
    kind: Kind,
) -> Vec<(alloc::string::String, Option<&'static str>, bool)> {
    let filter = Filter {
        kind,
        ..Filter::default()
    };
    book.rows(cat, &Default::default(), g, &filter)
        .into_iter()
        .map(
            |Row {
                 name, label, found, ..
             }| (name, label, found),
        )
        .collect()
}

#[test]
fn the_guide_files_filters_and_counts_a_classed_species() {
    let cat = catalog();
    let reg = registry([
        Some(GuideClass::WaterAmbient),
        Some(GuideClass::Aquatic),
        Some(GuideClass::Ambient),
    ]);
    assert_eq!(
        classes(&reg),
        [
            classed("Brachiosaurus", GuideClass::WaterAmbient, &[1]),
            classed("Fish", GuideClass::Aquatic, &[2, 3]),
            classed("Moschops", GuideClass::Ambient, &[4]),
        ]
    );
    let book = book(&cat, &reg);
    let none = Record::default();
    let g = book.guide(&cat, Some(&none));
    let listed: Vec<&str> = g.found.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(listed, ["Brachiosaurus", "Moschops"]);
    // The aquatic one waits for a find and counts on both its maps; the
    // wader the game scores no longer does.
    let unknown: Vec<&str> = g.unknown.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(unknown, ["Fish"]);
    assert_eq!((g.aquatic_on(0), g.aquatic_on(1)), ((0, 1), (0, 1)));
    let water = rows(&book, &cat, &g, Kind::Aquatic);
    assert_eq!(
        water,
        [("Brachiosaurus".into(), Some("AMBIENT WILDLIFE"), true)]
    );
    let land = rows(&book, &cat, &g, Kind::Ambient);
    assert_eq!(land, [("Moschops".into(), Some("AMBIENT WILDLIFE"), true)]);
    assert!(rows(&book, &cat, &g, Kind::All)
        .iter()
        .any(|r| r.0 == UNKNOWN_NAME));

    // Found under the species' record name.
    let mut rec = Record::default();
    rec.scans.push(scan("Fish", ""));
    let g = book.guide(&cat, Some(&rec));
    assert_eq!((g.aquatic_on(0), g.aquatic_on(1)), ((1, 1), (1, 1)));
    assert!(g.unknown.is_empty());
    assert!(rows(&book, &cat, &g, Kind::Aquatic).contains(&("Fish".into(), Some("AQUATIC"), true)));
}

#[test]
fn a_find_outlasts_a_change_of_class_either_way() {
    let cat = catalog();
    let mut rec = Record::default();
    rec.scans.push(scan("Moschops", ""));
    let before = rec.clone();
    for class in [None, Some(GuideClass::Aquatic), Some(GuideClass::Ambient)] {
        let book = book(&cat, &registry([None, None, class]));
        let g = book.guide(&cat, Some(&rec));
        assert!(g.found.iter().any(|f| f.name == "Moschops"), "{class:?}");
        // Its file opens whichever way it is classed.
        let item = rows(&book, &cat, &g, Kind::All)
            .iter()
            .position(|r| r.0 == "Moschops");
        let item = item.unwrap_or_else(|| panic!("{class:?}"));
        let lines = book.animal_lines(&cat, &Default::default(), &g, item, Some(&rec), false);
        assert!(!lines.is_empty());
    }
    assert_eq!(rec, before, "the record is only read");
    // Never found: listed while ambient, unknown once aquatic.
    let none = Record::default();
    let book = book(&cat, &registry([None, None, Some(GuideClass::Aquatic)]));
    let g = book.guide(&cat, Some(&none));
    assert!(g.found.iter().all(|f| f.name != "Moschops"));
    assert!(g.unknown.iter().any(|f| f.name == "Moschops"));
}

#[test]
fn a_generated_skin_entry_follows_its_species_class() {
    let mut reg = registry([None, None, Some(GuideClass::Aquatic)]);
    reg.groups.push(Group {
        kind: GroupKind::Skins,
        owner: 4,
        label: "base:ambient:mosh.car".into(),
        animal: "Moschops".into(),
        members: alloc::vec![Member {
            index: 7,
            identity: true,
            ..Default::default()
        }],
        weights: Vec::new(),
        maps: Vec::new(),
    });
    assert_eq!(
        classes(&reg),
        [classed("Moschops", GuideClass::Aquatic, &[4, 7])]
    );
}
