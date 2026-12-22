//! The report's skin lines on a made-up pack: a hunter and one species with
//! two skins, both placed by the map.

use super::*;
use c2_formats::mee::{Character, SpawnLink, Tables};
use c2_formats::res_txt::{CharacterDef, ResData};

/// (key, name, role, AI).
const CAST: [(&str, &str, Role, i32); 3] = [
    ("HUNTER1", "Hunter", Role::Hunter, 0),
    ("REXA", "Rex", Role::Slot(0), 18),
    ("REXB", "Rex", Role::Slot(0), 18),
];

fn rules() -> HuntRules {
    let character = || Character {
        spawn: vec![SpawnLink {
            group: 0,
            ratio: 1.0,
        }],
        ..Default::default()
    };
    HuntRules {
        res: ResData {
            characters: CAST
                .iter()
                .map(|c| CharacterDef {
                    name: Some(c.1.into()),
                    ai: Some(c.3),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
        tables: Some(Tables {
            characters: CAST.iter().map(|_| character()).collect(),
            ..Default::default()
        }),
        roles: CAST.iter().map(|c| c.2).collect(),
        keys: CAST.iter().map(|c| c.0.to_string()).collect(),
    }
}

/// The skin lines of a hunt for the species with `linear` KiB to spend.
fn lines(linear: usize) -> Vec<String> {
    let mut text = format!(
        "pack = 5\nlinear_kb = {linear}\nheap_kb = 30000\ncost.hunt = 1000\n\
         cost.AREA1 = 3000\nheapbase.AREA1 = 20000\nambients.AREA1 = NONE\n"
    );
    for (key, ..) in CAST {
        text += &format!("cost.m:{key} = 1000\nheap.m:{key} = 100\ninst.m:{key} = 50\n");
    }
    let info = PackInfo::parse(&text);
    let targets = Bits::bit(10);
    let req = Request {
        area: "AREA1".into(),
        hunting: true,
        targets,
        huntable_want: 4,
        ..Default::default()
    };
    let hr = rules();
    let p = plan(&info, &hr, &req);
    skin_lines(&hr, &p, targets)
}

#[test]
fn both_skins_load_where_there_is_room() {
    assert_eq!(lines(60000), ["      skins      Rex: 2 of 2 loaded"]);
}

#[test]
fn a_skin_without_room_is_named_as_dropped() {
    // The area, the hunter and one skin with its animals.
    assert_eq!(
        lines(1000 + 3000 + 1000 + 1000 + 4 * 50),
        ["      skins      Rex: 1 of 2 loaded, dropped REXB"]
    );
}

#[test]
fn a_refused_hunt_has_no_skin_lines() {
    assert!(lines(4000).is_empty());
}

#[test]
fn a_species_is_listed_once_however_its_skins_sort() {
    let mut hr = rules();
    hr.roles = vec![Role::Slot(1), Role::Slot(0), Role::Slot(1)];
    let info = PackInfo::parse("cost.m:HUNTER1 = 3\ncost.m:REXA = 2\ncost.m:REXB = 1\n");
    assert_eq!(slots_by_cost(&info, &hr), [1, 0]);
}
