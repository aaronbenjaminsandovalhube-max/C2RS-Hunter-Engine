//! Converting a recipe card into a link, on synthetic data.

use c2_formats::res_txt::ResTxt;

use super::super::packed::{pack, Mapping};
use super::super::{discover, Registry, Source};
use super::*;
use crate::variants::{Group, MapWeight, Member, PackedGroup, PackedMember};

fn reg(id: &str, text: &str, menu: &[&str]) -> Registry {
    let res = ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let menu: Vec<String> = menu.iter().map(|s| s.to_string()).collect();
    discover(&Source {
        id,
        res: &res,
        menu: &menu,
        areas: &[1],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"))
}

const BASE: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Carnotaurus'\n file = 'carno.car'\n ai = 17\n callNo = 0\n}\n}\n";
const OTHER: &str =
    "characters {\n{\n name = 'Carno Rex'\n file = 'rex.car'\n ai = 18\n callNo = 0\n}\n\
{\n name = 'Carno Rex'\n file = 'rex_alb.car'\n ai = 18\n callNo = 0\n}\n\
{\n name = 'Rex Prime'\n file = 'prime.car'\n ai = 19\n callNo = 1\n}\n}\n";
const COMBINED: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Carnotaurus'\n file = 'carno.car'\n ai = 17\n callNo = 0\n}\n\
{\n name = 'Carno Rex'\n file = 'mods/b/rex.car'\n ai = 18\n callNo = 1\n}\n\
{\n name = 'Carno Rex'\n file = 'mods/b/rex_alb.car'\n ai = 18\n callNo = 1\n}\n}\n";

fn packed() -> Packed {
    let a = reg("base", BASE, &["Carnotaurus"]);
    let b = reg("b", OTHER, &["Carno Rex", "Rex Prime"]);
    let res = ResTxt::parse(COMBINED).unwrap_or_else(|e| panic!("{e}"));
    pack(
        &[
            (&a, Mapping::Prefix(None)),
            (&b, Mapping::Prefix(Some("mods/b"))),
        ],
        &res,
    )
    .0
}

fn member(id: &str, source: &str, character: &str, weight: f64) -> Member {
    Member {
        id: id.into(),
        source: source.into(),
        child: None,
        character: character.into(),
        weight,
        maps: None,
        map_weights: Vec::new(),
    }
}

/// The card as the last build packed it (maps already the game's stems).
fn card(members: Vec<(Member, usize, u64)>) -> variants::Packed {
    let rule = Group {
        id: "carnos".into(),
        menu_owner: members[0].0.id.clone(),
        members: members.iter().map(|m| m.0.clone()).collect(),
    };
    variants::Packed {
        version: 1,
        groups: vec![PackedGroup {
            owner: members[0].1,
            slot: 0,
            members: members
                .iter()
                .map(|(m, index, token)| PackedMember {
                    index: *index,
                    name: m.character.clone(),
                    file: String::new(),
                    token: *token,
                })
                .collect(),
            rule,
        }],
    }
}

#[test]
fn a_card_becomes_a_link_with_its_weights_maps_and_trophies() {
    let p = packed();
    let mut rex = member("rex", "b", "Carno Rex", 30.0);
    let area3 = AreaId {
        source: "base".into(),
        area: "area3".into(),
    };
    rex.map_weights.push(MapWeight {
        map: area3.clone(),
        weight: 100.0,
    });
    let mut carno = member("carno", "base", "Carnotaurus", 70.0);
    carno.map_weights.push(MapWeight {
        map: area3,
        weight: 0.0,
    });
    let legacy = card(vec![(carno, 1, 111), (rex, 2, 222)]);
    let c = convert("carnos", &legacy, &p, &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.link.id, "link:carnos");
    assert_eq!(c.link.owner, "base:menu:carnotaurus");
    assert_eq!(c.link.members, ["b:menu:carno rex"]);
    let w: Vec<(&str, f64)> = c
        .link
        .weights
        .iter()
        .map(|(k, v)| (k.as_str(), *v))
        .collect();
    assert_eq!(w, [("b:rex.car", 30.0), ("base:carno.car", 70.0)]);
    assert_eq!(c.link.maps.len(), 1);
    assert_eq!(c.link.maps[0].area, 3);
    assert_eq!(c.link.maps[0].weights.get("b:rex.car"), Some(&100.0));
    assert_eq!(c.link.trophies.get("b:rex.car"), Some(&222));
    assert!(super::super::links::check(std::slice::from_ref(&c.link)).is_empty());
    let all = c.differences.join("\n");
    assert!(all.contains("skin stream"), "{all}");
    assert!(
        all.contains("rex_alb") || all.contains("Carno Rex's other skins"),
        "{all}"
    );
}

#[test]
fn a_missing_or_one_species_card_is_refused() {
    let p = packed();
    let legacy = card(vec![
        (member("rex", "b", "Carno Rex", 50.0), 2, 1),
        (member("alb", "b", "Carno Rex", 50.0), 3, 2),
    ]);
    let e = convert("carnos", &legacy, &p, &[])
        .err()
        .unwrap_or_default();
    assert!(e.contains("custom rarity"), "{e}");
    assert!(convert("other", &legacy, &p, &[]).is_err());
}

#[test]
fn a_member_the_card_moved_away_is_named_by_its_sources_characters() {
    // The card's build moved Rex Prime's files, so the registry doesn't
    // see it in the game (index 9 is nothing of the registry's).
    let p = packed();
    let legacy = card(vec![
        (member("carno", "base", "Carnotaurus", 50.0), 1, 1),
        (member("prime", "b", "Rex Prime", 50.0), 9, 2),
    ]);
    let c = convert("carnos", &legacy, &p, &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.link.members, ["b:menu:rex prime"]);
    assert_eq!(c.link.trophies.get("b:prime.car"), Some(&2));
}
