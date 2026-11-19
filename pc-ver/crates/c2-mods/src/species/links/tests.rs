//! Cross-mod links (P9) on synthetic data: never real files.

use std::collections::BTreeMap;

use super::super::packed::{pack, Mapping};
use super::super::{discover, Registry, Source};
use super::*;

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
{\n name = 'Carno Rex'\n file = 'rex_alb.car'\n ai = 18\n callNo = 0\n}\n}\n";
const COMBINED: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Carnotaurus'\n file = 'carno.car'\n ai = 17\n callNo = 0\n}\n\
{\n name = 'Carno Rex'\n file = 'mods/b/rex.car'\n ai = 18\n callNo = 1\n}\n\
{\n name = 'Carno Rex'\n file = 'mods/b/rex_alb.car'\n ai = 18\n callNo = 1\n}\n}\n";

fn setup() -> (ResTxt, Packed) {
    let a = reg("base", BASE, &["Carnotaurus"]);
    let b = reg("b", OTHER, &["Carno Rex"]);
    let res = ResTxt::parse(COMBINED).unwrap_or_else(|e| panic!("{e}"));
    let (p, notes) = pack(
        &[
            (&a, Mapping::Prefix(None)),
            (&b, Mapping::Prefix(Some("mods/b"))),
        ],
        &res,
    );
    assert!(notes.is_empty(), "{notes:?}");
    (res, p)
}

fn link(weights: &[(&str, f64)]) -> LinkChoice {
    LinkChoice {
        id: "link:carnos".into(),
        owner: "base:menu:carnotaurus".into(),
        members: vec!["b:menu:carno rex".into()],
        weights: weights
            .iter()
            .map(|(k, v)| (k.to_string(), *v))
            .collect::<BTreeMap<_, _>>(),
        maps: Vec::new(),
        trophies: Default::default(),
    }
}

#[test]
fn a_seeded_link_gives_each_species_an_equal_share_and_unlists_the_member() {
    let (res, mut p) = setup();
    assert!(check(&[link(&[])]).is_empty());
    assert!(apply(&mut p, &[link(&[])]).is_empty());
    let l = &p.links[0];
    assert!(l.seeded);
    let w: Vec<(usize, f64)> = l.weights.iter().map(|w| (w.index, w.weight)).collect();
    assert_eq!(w, [(1, 50.0), (2, 25.0), (3, 25.0)]);
    let menu = ["Carnotaurus".to_string(), "Carno Rex".to_string()];
    let (hide, notes) = hidden_names(&p, &[link(&[])], &res, &menu);
    assert_eq!(hide, ["Carno Rex"]);
    assert!(notes.is_empty());
}

#[test]
fn given_weights_are_mapped_and_bad_links_are_named() {
    let (_, mut p) = setup();
    let given = link(&[
        ("base:carno.car", 80.0),
        ("b:rex.car", 10.0),
        ("b:rex_alb.car", 10.0),
    ]);
    assert!(apply(&mut p, &[given]).is_empty());
    assert!(!p.links[0].seeded);
    // A map with its own weights, on a seeded link; a wrong map total is
    // named.
    let (_, mut p) = setup();
    let mut on_map = link(&[]);
    on_map.maps.push(crate::species::settings::MapWeights {
        area: 3,
        weights: [("b:rex.car".to_string(), 100.0)].into(),
    });
    assert!(check(std::slice::from_ref(&on_map)).is_empty());
    assert!(apply(&mut p, std::slice::from_ref(&on_map)).is_empty());
    assert!(p.links[0].seeded);
    assert_eq!(p.links[0].maps.len(), 1);
    assert_eq!(p.links[0].maps[0].area, 3);
    assert_eq!(p.links[0].maps[0].weights.len(), 1);
    on_map.maps[0].weights.insert("base:carno.car".into(), 5.0);
    let e = check(&[on_map]);
    assert!(e.len() == 1 && e[0].contains("map 3"), "{e:?}");
    // A skin no linked species has: left out, the game keeps today's.
    let (_, mut p) = setup();
    assert_eq!(apply(&mut p, &[link(&[("x:y.car", 100.0)])]).len(), 1);
    assert!(p.links.is_empty());
    // Wrong total, owner among members, a species in two links, bad ID.
    let mut bad = link(&[("base:carno.car", 50.0)]);
    bad.members.push(bad.owner.clone());
    let mut twice = link(&[]);
    twice.id = "carnos".into();
    let e = check(&[bad, twice]);
    assert!(e.len() >= 4, "{e:?}");
}
