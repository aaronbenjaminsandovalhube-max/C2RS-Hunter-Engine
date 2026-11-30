//! The Field Guide's finds: unlisted species found by a kill, a death or a
//! binocular scan, and the skins of a species found the same way.

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use super::super::guide::{Guide, Skin, SkinSet, Unlisted};
use super::super::specimen::Specimen;
use super::super::terminal::*;
use super::super::*;
use super::catalog;
use super::specimens::{db, open_manual, text};
use crate::record::{Deploy, Kill, Record, Scan};

fn unlisted(name: &str, areas: &[usize]) -> Unlisted {
    Unlisted {
        name: name.into(),
        areas: areas.to_vec(),
        ..Default::default()
    }
}

fn skin(id: &str, name: &str) -> Skin {
    Skin {
        id: id.into(),
        aliases: Vec::new(),
        name: name.into(),
        file: alloc::format!("DINO/{id}.CAR"),
        secret: false,
        menu: None,
    }
}

fn rex_skins() -> SkinSet {
    SkinSet {
        animal: "Tyrannosaurus".into(),
        skins: vec![
            skin("classic", "Tyrannosaurus"),
            skin("striped", "Tyrannosaurus"),
            skin("albino", "Albino Rex"),
            skin("golden", "Golden Rex"),
        ],
    }
}

pub(super) fn scan(animal: &str, skin: &str) -> Scan {
    Scan {
        animal: animal.into(),
        skin: skin.into(),
        ..Scan::default()
    }
}

/// A hunter who killed a Ghost Raptor, died to a Mire Croc, scanned the
/// striped and albino Rex, and killed a classic one.
fn record() -> Record {
    Record {
        kills: vec![
            Kill {
                animal: "Ghost Raptor".into(),
                ..Kill::default()
            },
            Kill {
                animal: "Tyrannosaurus".into(),
                skin: "classic".into(),
                score: 30,
                ..Kill::default()
            },
        ],
        deploys: vec![Deploy {
            map: "AREA1".into(),
            died: true,
            killer: "Mire Croc".into(),
            ..Deploy::default()
        }],
        scans: vec![
            scan("Tyrannosaurus", "striped"),
            scan("Tyrannosaurus", "albino"),
        ],
        ..Record::default()
    }
}

fn candidates() -> Vec<Unlisted> {
    vec![
        unlisted("Ghost Raptor", &[1]),
        unlisted("Velociraptor", &[0, 1]),
        unlisted("Shadow Stalker", &[0]),
        unlisted("Mire Croc", &[0]),
        unlisted("ghost raptor ", &[0]),
    ]
}

#[test]
fn only_species_and_skins_found_are_on_the_guide() {
    let rec = record();
    let g = Guide::of(&catalog(), &candidates(), &[rex_skins()], Some(&rec));
    let names: Vec<&str> = g.found.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["Ghost Raptor", "Mire Croc"],
        "listed and unfound left out"
    );
    assert_eq!(g.found[0].areas, [1, 0], "a name met twice joins its areas");
    let skins: Vec<&str> = g
        .skins_of("TYRANNOSAURUS")
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(
        skins,
        [
            "Tyrannosaurus (classic)",
            "Tyrannosaurus (striped)",
            "Albino Rex"
        ],
        "a shared name is told apart by its id; the golden is not found"
    );
    assert!(g.skins_of("Velociraptor").is_empty());
    // No hunter signed in: nothing found, every reported secret unknown.
    let none = Guide::of(&catalog(), &candidates(), &[rex_skins()], None);
    let unknown: Vec<&str> = none.unknown.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(unknown, ["Ghost Raptor", "Shadow Stalker", "Mire Croc"]);
    assert_eq!(
        Guide {
            unknown: Vec::new(),
            listed_found: Vec::new(),
            ..none
        },
        Guide::default()
    );
}

#[test]
fn unfound_secret_and_aquatic_dinosaurs_are_unknown_until_found() {
    use super::super::guide::Find;
    let kind = |name: &str, areas: &[usize], kind: Find| Unlisted {
        kind,
        ..unlisted(name, areas)
    };
    let cands = vec![
        unlisted("Ghost Raptor", &[1]),
        unlisted("Shadow Stalker", &[0]),
        unlisted("Shadow Stalker", &[1]),
        // Reported nowhere: off the guide until found.
        unlisted("Lost Rex", &[]),
        // The catalog lists it: never unknown.
        unlisted("Velociraptor", &[0]),
        kind("Mosasaurus", &[1], Find::Aquatic),
        kind("Fish", &[1], Find::AquaticAmbient),
        kind("Moschops", &[0], Find::Ambient),
    ];
    let rec = record();
    let g = Guide::of(&catalog(), &cands, &[], Some(&rec));
    let unknown: Vec<(&str, &[usize])> = g
        .unknown
        .iter()
        .map(|u| (u.name.as_str(), &u.areas[..]))
        .collect();
    assert_eq!(
        unknown,
        [("Shadow Stalker", &[0, 1][..]), ("Mosasaurus", &[1][..])],
        "found, listed, unreported and ambient species are not unknown"
    );
    // Found: it leaves the unknown for the found.
    let mut rec = rec;
    rec.scans.push(scan("Mosasaurus", ""));
    let g = Guide::of(&catalog(), &cands, &[], Some(&rec));
    assert!(g.unknown.iter().all(|u| u.name != "Mosasaurus"));
    assert!(g.found.iter().any(|f| f.name == "Mosasaurus"));
}

#[test]
fn an_unknown_species_is_question_marks_with_only_its_areas_as_links() {
    use super::super::specimen::unknown_lines;
    let mut t = guided();
    let n = t.cat.animals.len();
    // Ghost Raptor and Mire Croc found; the Shadow Stalker (reported
    // on Fern Valley) is unknown, last in the list.
    let at = n + 2;
    assert_eq!(t.guide_len(Tab::Targets), n + 3);
    assert_eq!(
        t.guide_item(Tab::Targets, at).map(|i| i.name),
        Some("???".into())
    );
    assert!(!t.guide_unlisted(at) && t.guide_find(at).is_none());
    assert_eq!(
        t.guide_unknown(at).map(|u| u.name.as_str()),
        Some("Shadow Stalker")
    );
    assert!(t.guide_unknown(n + 1).is_none() && t.guide_unknown(at + 1).is_none());
    open_manual(&mut t);
    t.act(Action::Pick(at));
    let log = t.retrieve_log().join(" ");
    assert!(!log.to_uppercase().contains("SHADOW"), "{log}");
    t.act(Action::Skip);
    assert!(t.file_skins().is_empty() && t.file_slots().is_empty());
    assert_eq!(t.links(), vec![Link::File(Tab::Area, 0)]);
    let areas: Vec<String> = t.cat.areas.iter().map(|a| a.name.to_uppercase()).collect();
    let lines = text(&unknown_lines(&areas, &[0]));
    assert!(
        lines.iter().any(|l| l.contains("UNIDENTIFIED")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l == &alloc::format!("0> {}", areas[0])),
        "{lines:?}"
    );
    // Its link opens the area's survey.
    t.act(Action::Down);
    t.act(Action::Confirm);
    t.act(Action::Skip);
    assert_eq!((t.file_kind(), t.file()), (Tab::Area, 0));
}

#[test]
fn a_skin_kept_under_a_rebound_id_is_found() {
    // The golden Rex's model moved: its record id is now "golden2", with
    // the old "golden" as an alias.
    let mut sets = rex_skins();
    sets.skins[3].id = "golden2".into();
    let mut rec = record();
    rec.scans.push(scan("Tyrannosaurus", "golden"));
    let g = Guide::of(&catalog(), &[], &[sets.clone()], Some(&rec));
    assert!(!g
        .skins_of("Tyrannosaurus")
        .iter()
        .any(|s| s.id == "golden2"));
    sets.skins[3].aliases = vec!["golden".into()];
    let g = Guide::of(&catalog(), &[], &[sets], Some(&rec));
    assert!(g
        .skins_of("Tyrannosaurus")
        .iter()
        .any(|s| s.id == "golden2"));
    assert_eq!(g.slots_of("Tyrannosaurus")[3], Some(3));
}

#[test]
fn a_secret_skin_has_no_place_until_found() {
    // The golden Rex is secret and not found; the albino is secret and
    // found (scanned).
    let mut sets = rex_skins();
    sets.skins[2].secret = true;
    sets.skins[3].secret = true;
    let g = Guide::of(&catalog(), &[], &[sets.clone()], Some(&record()));
    // classic (found), striped (found), albino (found): no golden place.
    assert_eq!(g.slots_of("Tyrannosaurus"), &[Some(0), Some(1), Some(2)]);
    assert!(!g.skins_of("Tyrannosaurus").iter().any(|s| s.id == "golden"));
    // Found, it takes its place.
    let mut rec = record();
    rec.scans.push(scan("Tyrannosaurus", "golden"));
    let g = Guide::of(&catalog(), &[], &[sets], Some(&rec));
    assert_eq!(g.slots_of("Tyrannosaurus").len(), 4);
    assert_eq!(g.slots_of("Tyrannosaurus")[3], Some(3));
}

pub(super) fn guided() -> Terminal {
    let mut t = db();
    t.guide = Guide::of(&t.cat, &candidates(), &[rex_skins()], Some(&record()));
    t
}

#[test]
fn found_species_follow_the_catalogs_animals_in_the_index_and_browsing() {
    let mut t = guided();
    let n = t.cat.animals.len();
    assert_eq!(t.guide_len(Tab::Targets), n + 3, "two found, one unknown");
    assert_eq!(t.guide_len(Tab::Arms), t.cat.weapons.len());
    assert_eq!(
        t.guide_item(Tab::Targets, n + 1).map(|i| i.name),
        Some("Mire Croc".into())
    );
    assert!(t.guide_unlisted(n) && !t.guide_unlisted(0) && !t.guide_unlisted(n + 2));
    open_manual(&mut t);
    t.act(Action::Pick(n));
    assert!(t.retrieve_log().iter().any(|l| l.contains("GHOST RAPTOR")));
    t.act(Action::Skip);
    t.act(Action::Right);
    assert_eq!(t.file(), n + 1);
    t.act(Action::Right);
    assert_eq!(t.file(), n + 2, "then the unknown");
    t.act(Action::Right);
    assert_eq!(t.file(), 0, "wraps through the found and unknown species");
    // From the setup a file browses the setup's list only.
    t.act(Action::Back);
    t.act(Action::Back);
    t.act(Action::Pick(0));
    t.act(Action::Tab(Tab::Targets));
    t.rows[Tab::Targets.index()] = n - 1;
    t.act(Action::Inspect);
    t.act(Action::Skip);
    t.act(Action::Right);
    assert_eq!(t.file(), 0);
    // The setup never lists them.
    assert_eq!(t.cat.animals.len(), n);
}

#[test]
fn a_survey_lists_the_species_identified_there_as_links_in_order() {
    let mut t = guided();
    // Ravan restricts its animals and weapons: Velociraptor, then the
    // Ghost Raptor identified there, then the Shotgun.
    open_manual(&mut t);
    t.act(Action::Tab(Tab::Area));
    t.act(Action::Pick(1));
    t.act(Action::Skip);
    let n = t.cat.animals.len();
    assert_eq!(
        t.links(),
        vec![
            Link::File(Tab::Targets, 1),
            Link::File(Tab::Targets, n),
            Link::File(Tab::Arms, 1)
        ]
    );
    let lines = survey::lines(
        &t.cat,
        &t.rules,
        1,
        0,
        (0, 0),
        &["Ghost Raptor".into()],
        None,
    );
    let at = |s: &str| text(&lines).iter().position(|l| l == s);
    assert!(at("0> VELOCIRAPTOR") < at("1> GHOST RAPTOR"));
    assert!(at("1> GHOST RAPTOR") < at("2> SHOTGUN"));
    t.act(Action::Down);
    t.act(Action::Down);
    t.act(Action::Confirm);
    t.act(Action::Skip);
    assert_eq!((t.file_kind(), t.file()), (Tab::Targets, n));
    // Found species are known: only the Shadow Stalker is still unknown.
    let appear: Vec<String> = vec!["Ghost Raptor".into(), "Shadow Stalker".into()];
    assert_eq!(t.unknown(&appear), 1);
    assert_eq!(survey::unknown(&t.cat, &appear), 2);
}

#[test]
fn an_animals_skins_found_are_links_that_switch_its_model() {
    let mut t = guided();
    open_manual(&mut t);
    t.act(Action::Pick(2));
    t.act(Action::Skip);
    assert_eq!(t.links(), vec![Link::Skin(0), Link::Skin(1), Link::Skin(2)]);
    assert_eq!(t.file_skin(), None);
    t.act(Action::Down);
    t.act(Action::Down);
    t.act(Action::Confirm);
    assert_eq!((t.screen, t.file_skin()), (Screen::Specimen, Some(1)));
    assert_eq!(t.file_skins()[1].file, "DINO/striped.CAR");
    t.act(Action::Pick(1));
    assert_eq!(t.file_skin(), None, "picked again: its own model");
    t.act(Action::Pick(2));
    t.act(Action::Right);
    t.act(Action::Left);
    assert_eq!(
        t.file_skin(),
        None,
        "browsing shows the next file's own model"
    );
}

#[test]
fn a_file_lists_each_skin_found_with_its_figures_and_an_unlisted_permit() {
    let rec = record();
    let g = Guide::of(&catalog(), &candidates(), &[rex_skins()], Some(&rec));
    let rex = Specimen {
        name: "Tyrannosaurus".into(),
        permit: 300,
        skins: g.skins_of("Tyrannosaurus").to_vec(),
        skin_shown: Some(2),
        ..Specimen::default()
    };
    let t = text(&rex.lines(&[], None, Some(&rec), false));
    for want in [
        "SKINS FOUND",
        "0> TYRANNOSAURUS (CLASSIC)",
        "1> TYRANNOSAURUS (STRIPED)",
        "2> ALBINO REX  (SHOWN)",
        "SIGHTED 1 HUNTS",
        "  NO KILLS ON FILE",
        "TOP SCORE 30 PTS",
        "SIGHTED 2 HUNTS",
        "PERMIT 300 PTS",
    ] {
        assert!(t.iter().any(|l| l == want), "{want} missing from {t:?}");
    }
    let croc = Specimen {
        name: "Mire Croc".into(),
        unlisted: true,
        ..Specimen::default()
    };
    let t = text(&croc.lines(&[], None, Some(&rec), false));
    for want in [
        "PERMIT NOT ISSUED",
        "FATALITIES 1 HUNTERS",
        "NO KILLS ON FILE",
    ] {
        assert!(t.iter().any(|l| l == want), "{want} missing from {t:?}");
    }
    assert!(!t.iter().any(|l| l == "SKINS FOUND"));
}

#[test]
fn the_skin_box_lists_every_place_and_shows_only_skins_found() {
    let mut t = guided();
    assert_eq!(t.guide.slots_of("tyrannosaurus").len(), 4);
    open_manual(&mut t);
    t.act(Action::Pick(2));
    t.act(Action::Skip);
    assert_eq!(t.file_slots(), &[Some(0), Some(1), Some(2), None]);
    assert_eq!(t.skin_picker(), None);
    // Opens on the first found skin, and takes the arrows.
    t.act(Action::Inspect);
    assert_eq!(t.skin_picker(), Some(0));
    t.act(Action::Right);
    t.act(Action::Right);
    t.act(Action::Right);
    t.act(Action::Right);
    assert_eq!(t.skin_picker(), Some(3), "stops at the last place");
    // A place never found shows nothing.
    t.act(Action::Confirm);
    assert_eq!(t.file_skin(), None);
    t.act(Action::Up);
    t.act(Action::Left);
    assert_eq!(t.skin_picker(), Some(2));
    // A pick (a tap) shows the skin and picked again restores the model.
    t.act(Action::Pick(1));
    assert_eq!((t.skin_picker(), t.file_skin()), (Some(1), Some(1)));
    t.act(Action::Confirm);
    assert_eq!(t.file_skin(), None);
    // The box closes first; the file stays.
    t.act(Action::Pick(2));
    t.act(Action::Back);
    assert_eq!((t.skin_picker(), t.screen), (None, Screen::Specimen));
    assert_eq!(t.file_skin(), Some(2), "the skin stays after the box");
    t.act(Action::Back);
    assert_eq!(t.screen, Screen::Specimens);
    // Browsing or reopening a file forgets the skin.
    t.act(Action::Pick(2));
    t.act(Action::Skip);
    assert_eq!((t.file_skin(), t.skin_picker()), (None, None));
}

#[test]
fn an_animal_with_one_skin_has_no_skin_box() {
    let mut t = guided();
    open_manual(&mut t);
    t.act(Action::Pick(0));
    t.act(Action::Skip);
    assert!(t.file_slots().is_empty());
    t.act(Action::Inspect);
    assert_eq!(t.skin_picker(), None);
}

#[test]
fn aquatics_and_ambients_join_the_guide_by_their_kind() {
    use super::super::guide::Find;
    use super::super::survey::aquatic_line;
    let kind = |name: &str, areas: &[usize], kind: Find| Unlisted {
        kind,
        ..unlisted(name, areas)
    };
    let cands = vec![
        kind("Mosasaurus", &[1], Find::Aquatic),
        kind("Plesiosaur", &[1, 2], Find::Aquatic),
        kind("Fish", &[1], Find::AquaticAmbient),
        kind("Moschops", &[], Find::Ambient),
        kind("Dimorphodon", &[2], Find::Ambient),
    ];
    let mut rec = Record::default();
    rec.scans.push(scan("Plesiosaur", ""));
    rec.kills.push(Kill {
        animal: "Moschops".into(),
        ..Kill::default()
    });
    let g = Guide::of(&catalog(), &cands, &[], Some(&rec));
    let names: Vec<&str> = g.found.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Plesiosaur", "Fish", "Moschops", "Dimorphodon"]);
    assert_eq!(g.found[1].kind, Find::AquaticAmbient);
    // Map 1: two aquatic dinosaurs, one found; the ambients don't count.
    assert_eq!(g.aquatic_on(1), (1, 2));
    assert_eq!(g.aquatic_on(2), (1, 1));
    assert_eq!(g.aquatic_on(0), (0, 0));
    assert_eq!(
        aquatic_line(g.aquatic_on(1)).as_deref(),
        Some("AQUATIC DINOS DISCOVERED: 1 OF 2")
    );
    assert_eq!(aquatic_line((0, 0)), None);
    // No hunter signed in: every ambient still listed, land and water.
    let none = Guide::of(&catalog(), &cands, &[], None);
    let names: Vec<&str> = none.found.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Fish", "Moschops", "Dimorphodon"]);
    // Aquatics and ambients are not unknown dinosaurs.
    assert_eq!(
        (
            Find::of_wild(31, 25.0),
            Find::of_wild(31, 0.0),
            Find::of_wild(3, 0.0),
            Find::of_wild(12, 5.0)
        ),
        (
            Some(Find::Aquatic),
            Some(Find::AquaticAmbient),
            Some(Find::Ambient),
            None
        )
    );
}

#[test]
fn a_games_wildlife_is_listed_with_its_kind_and_maps() {
    use super::super::guide::Find;
    let res = c2_formats::res_txt::ResTxt::parse(
        "spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n\
         characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
         {\n name = 'Moschops'\n file = 'mosh.car'\n ai = 1\n}\n\
         {\n name = 'Mosasaurus'\n file = 'mosa.car'\n ai = 32\n basescore = 40\n\
          overwrite area2 {\n  spawninfo {\n   spawngroup = 0\n   spawnratio = 1\n  }\n }\n}\n\
         {\n name = 'Fish'\n file = 'fish.car'\n ai = 31\n}\n\
         {\n name = 'Raptor'\n file = 'r.car'\n ai = 13\n}\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let w = super::super::wild::wildlife(&res, &[Some(1), Some(2)]);
    let got: Vec<(&str, Find, &[usize])> = w
        .iter()
        .map(|u| (u.name.as_str(), u.kind, &u.areas[..]))
        .collect();
    assert_eq!(
        got,
        [
            ("Moschops", Find::Ambient, &[0, 1][..]),
            ("Mosasaurus", Find::Aquatic, &[1][..]),
            ("Fish", Find::AquaticAmbient, &[0, 1][..]),
        ]
    );
}

#[test]
fn the_console_book_lists_files_surveys_and_skins_with_2d_pictures() {
    use super::super::book::{line_text, Book, Sources};
    use c2_formats::species_reg::{Registry, Skin as RSkin, SkinSet as RSet};
    let raw = c2_formats::res_txt::ResTxt::parse(
        "spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n\
         characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
         {\n name = 'Velociraptor'\n file = 'velo.car'\n ai = 13\n callNo = 1\n basescore = 8\n}\n\
         {\n name = 'Velociraptor'\n file = 'velo_alb.car'\n ai = 13\n callNo = 1\n}\n\
         {\n name = 'Mosasaurus'\n file = 'mosa.car'\n ai = 32\n basescore = 40\n\
          overwrite area2 {\n  spawninfo {\n   spawngroup = 0\n   spawnratio = 1\n  }\n }\n}\n\
         {\n name = 'Fish'\n file = 'fish.car'\n ai = 31\n}\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let res = raw.to_data();
    let reg = Registry {
        skin_sets: vec![RSet {
            animal: "Velociraptor".into(),
            skins: vec![
                RSkin {
                    id: "base:velo.car".into(),
                    file: "velo.car".into(),
                    name: "velo".into(),
                    ..Default::default()
                },
                RSkin {
                    id: "base:velo_alb.car".into(),
                    file: "velo_alb.car".into(),
                    name: "albino".into(),
                    ..Default::default()
                },
            ],
        }],
        ..Default::default()
    };
    let cat = catalog();
    let book = Book::build(&Sources {
        cat: &cat,
        res: &res,
        raw: Some(&raw),
        areas: &[Some(1), Some(2)],
        secrets: &[vec![], vec!["Ghost Raptor #2".into()]],
        registry: Some(&reg),
        diet: &|_, _| None,
    });
    let mut rec = Record::default();
    rec.kills.push(Kill {
        animal: "Velociraptor".into(),
        skin: "base:velo_alb.car".into(),
        ..Kill::default()
    });
    let g = book.guide(&cat, Some(&rec));
    // The catalog's animals, then the fish (listed from the start), then
    // the unfound Ghost Raptor and Mosasaurus as `???` with no entry.
    let animals = book.animals(&cat, &g);
    let names: Vec<(String, Option<&str>)> =
        animals.iter().map(|(n, l, _)| (n.clone(), *l)).collect();
    assert_eq!(names.len(), 6, "{names:?}");
    assert_eq!(names[3], ("Fish".to_string(), Some("AMBIENT WILDLIFE")));
    assert_eq!(
        &names[4..],
        [("???".to_string(), None), ("???".to_string(), None)]
    );
    assert!(animals[4..].iter().all(|(_, _, e)| e.is_none()));
    let mosa: Vec<String> = book
        .animal_lines(&cat, &super::rules(), &g, 5, Some(&rec), false)
        .iter()
        .map(|l| line_text(l).0)
        .collect();
    assert!(mosa.iter().any(|t| t == "STATUS  UNIDENTIFIED"), "{mosa:?}");
    assert!(mosa.iter().any(|t| t == "  RAVAN"), "{mosa:?}");
    assert!(
        !mosa.iter().any(|t| t.to_uppercase().contains("MOSA")),
        "{mosa:?}"
    );
    // The Velociraptor's 2D picture is its model's; its skins.
    let velo = &book.entries[1];
    assert_eq!(velo.model.as_deref(), Some("VELO"));
    assert_eq!(velo.file.as_deref(), Some("velo.car"));
    // Its skins: the one not found is only a place; the albino has the
    // model its 2D picture is drawn from.
    let skins = book.skins(&g, "Velociraptor");
    assert_eq!(
        skins,
        [
            None,
            Some(super::super::book::SkinTile {
                name: "albino".into(),
                model: "VELO_ALB".into(),
                file: "velo_alb.car".into(),
                menu: None,
            })
        ]
    );
    // The default skin carries the menu picture drawn for its model; a
    // modder's own picture for the model comes first.
    assert_eq!(
        super::super::book::picture_files("velo.car", Some(1)),
        [
            "HUNTDAT/MENU/PICS/SKINS/VELO.TGA".to_string(),
            "HUNTDAT/MENU/PICS/DINO2.TGA".to_string()
        ]
    );
    let text: Vec<String> = book
        .animal_lines(&cat, &super::rules(), &g, 3, Some(&rec), false)
        .iter()
        .map(|l| line_text(l).0)
        .collect();
    assert!(
        text.iter().any(|t| t == "CLASS  AMBIENT WILDLIFE"),
        "{text:?}"
    );
    // Ravan: one secret unknown, one aquatic dinosaur not found yet.
    let ravan: Vec<String> = book
        .area_lines(&cat, &super::rules(), &g, 1, Some(&rec))
        .iter()
        .map(|l| line_text(l).0)
        .collect();
    assert!(
        ravan.iter().any(|t| t == "  TOTAL DINOSAURS UNKNOWN: 1"),
        "{ravan:?}"
    );
    assert!(
        ravan
            .iter()
            .any(|t| t == "  AQUATIC DINOS DISCOVERED: 0 OF 1"),
        "{ravan:?}"
    );
}

#[test]
fn the_console_list_filters_by_kind_status_and_map_without_naming_unknowns() {
    use super::super::book::{Book, Sources};
    use super::super::filter::{Filter, Kind, Status};
    let raw = c2_formats::res_txt::ResTxt::parse(
        "spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n\
         characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
         {\n name = 'Velociraptor'\n file = 'velo.car'\n ai = 13\n callNo = 1\n}\n\
         {\n name = 'Mosasaurus'\n file = 'mosa.car'\n ai = 32\n basescore = 40\n\
          overwrite area2 {\n  spawninfo {\n   spawngroup = 0\n   spawnratio = 1\n  }\n }\n}\n\
         {\n name = 'Fish'\n file = 'fish.car'\n ai = 31\n}\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let res = raw.to_data();
    let cat = catalog();
    let book = Book::build(&Sources {
        cat: &cat,
        res: &res,
        raw: Some(&raw),
        areas: &[Some(1), Some(2)],
        secrets: &[vec![], vec!["Ghost Raptor".into()]],
        registry: None,
        diet: &|_, _| None,
    });
    let mut rec = Record::default();
    rec.kills.push(Kill {
        animal: "Velociraptor".into(),
        ..Kill::default()
    });
    let g = book.guide(&cat, Some(&rec));
    let rules = super::rules();
    let items = |f: &Filter| -> Vec<usize> {
        book.rows(&cat, &rules, &g, f)
            .iter()
            .map(|r| r.item)
            .collect()
    };
    // Everything: the catalog, the fish, two unidentified species.
    let all = book.rows(&cat, &rules, &g, &Filter::default());
    assert_eq!(all.len(), 6, "{all:?}");
    for r in &all[4..] {
        assert_eq!((r.name.as_str(), r.entry, r.label), ("???", None, None));
    }
    assert!(all[3].found, "ambient wildlife counts as found");
    assert_eq!(all[3].label, Some("AMBIENT WILDLIFE"));
    let kind = |k| Filter {
        kind: k,
        ..Filter::default()
    };
    // The fish (an aquatic ambient) is aquatic; the unidentified
    // Mosasaurus counts as a dinosaur, so the filter does not give it away.
    assert_eq!(items(&kind(Kind::Aquatic)), [3]);
    assert_eq!(items(&kind(Kind::Ambient)), Vec::<usize>::new());
    assert_eq!(items(&kind(Kind::Dinosaurs)), [0, 1, 2, 4, 5]);
    let status = |s| Filter {
        status: s,
        ..Filter::default()
    };
    assert_eq!(items(&status(Status::Found)), [1, 3]);
    assert_eq!(items(&status(Status::NotFound)), [0, 2, 4, 5]);
    // Ravan issues only the Velociraptor; both unknowns are reported there.
    let ravan = Filter {
        map: Some(1),
        ..Filter::default()
    };
    let on = items(&ravan);
    assert!(
        on.contains(&1) && on.contains(&4) && on.contains(&5),
        "{on:?}"
    );
    assert!(!on.contains(&0) && !on.contains(&2), "{on:?}");
}
