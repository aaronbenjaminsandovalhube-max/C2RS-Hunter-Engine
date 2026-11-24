//! D2: a standalone whose hunter's model changes with the hunt (a condition
//! gives it another `file`) keeps its own models, chosen by its own
//! conditions, so every kill plays the animation data its game plays on that
//! map. Judged on resolved animation data (`common::hunter::kill`), source
//! game against combined game, for every map, both orders.
#![allow(clippy::expect_used)]

mod common;

use std::path::PathBuf;

use c2_formats::bits::Bits;
use common::hunter::*;
use common::*;

/// The animal's kill: animation 1 for the hunter, 2 to carry.
const BODY: &str = " killtype {\n  hunterAnim = 1\n  hunterCarryAnim = 2\n }\n";

struct Spec<'a> {
    dir: &'a str,
    name: &'a str,
    areas: usize,
    /// The hunter block's conditions (after `ai`).
    conds: &'a str,
    /// Hunter models by file name: (file, animations).
    models: Vec<(&'a str, Vec<(&'a str, i16)>)>,
    /// The animal's body (its kill numbers).
    body: &'a str,
}

fn menu_of(name: &str, areas: usize) -> String {
    menu()
        .replace("Raptor", name)
        .replace(" area = 10\n", &" area = 10\n".repeat(areas))
}

fn game(w: &World, s: &Spec) -> PathBuf {
    let d = w.root.join(s.dir);
    let top = s.models[0].0;
    let hunter = format!(
        "{{\n name = 'Hunter'\n file = '{top}'\n{}ai = 0\n}}\n",
        s.conds
    );
    let res = res(&ch(s.name, "a.car", 10, s.body), &tables(&[31], &[], None))
        .replacen(HUNTER, &hunter, 1)
        .replace(" area = 10\n", &" area = 10\n".repeat(s.areas));
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("HUNTDAT/_RES.TXT".into(), res.into_bytes()),
        (
            "HUNTDAT/_MENU.TXT".into(),
            menu_of(s.name, s.areas).into_bytes(),
        ),
        ("HUNTDAT/a.car".into(), s.name.as_bytes().to_vec()),
    ];
    for (f, anims) in &s.models {
        files.push((format!("HUNTDAT/{f}"), hunter_car(anims)));
    }
    for n in 1..=s.areas {
        files.push((
            format!("HUNTDAT/AREAS/AREA{n}.MAP"),
            format!("{}{n}", s.dir).into_bytes(),
        ));
    }
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(p, d)| (p.as_str(), d.as_slice()))
        .collect();
    write(&d, &refs);
    d
}

/// Fallen Kings' shape: three maps, a model each, the same animation names
/// with other data (`h3` is short: no animation 2).
fn kings(w: &World) -> PathBuf {
    game(
        w,
        &Spec {
            dir: "k",
            name: "Kg",
            areas: 3,
            conds: " overwrite area2 {\n  file = 'h2.car'\n }\n overwrite area3 {\n  file = 'h3.car'\n }\n",
            models: vec![
                ("h1.car", vec![("dead", 0), ("kill", 11), ("carry", 12)]),
                ("h2.car", vec![("dead", 0), ("kill", 21), ("carry", 22)]),
                ("h3.car", vec![("dead", 0), ("grab", 31)]),
            ],
            body: BODY,
        },
    )
}

/// A game whose hunter has one model and no conditions.
fn plain(w: &World, dir: &str, name: &str, tag: i16) -> PathBuf {
    game(
        w,
        &Spec {
            dir,
            name,
            areas: 2,
            conds: "",
            models: vec![(
                "hp.car",
                vec![("dead", 0), ("kill", tag), ("carry", tag + 1)],
            )],
            body: BODY,
        },
    )
}

fn source_kill(
    w: &World,
    dir: &str,
    animal: &str,
    which: &str,
    area: u32,
    time: u8,
) -> Option<Kill> {
    let root = w.root.join(dir);
    let res = parse(&std::fs::read(root.join("HUNTDAT/_RES.TXT")).expect("read"));
    kill_on_disk(&root, &res, animal, which, &hunt(area, time, Bits::bit(0)))
}

fn built_kill(
    g: &Game,
    animal: &str,
    which: &str,
    area: u32,
    time: u8,
    slot: usize,
) -> Option<Kill> {
    kill(
        &g.res,
        &Cars::new(|p| g.pk.vfs.read(p).ok()),
        animal,
        which,
        &hunt(area, time, Bits::bit(slot)),
    )
}

/// The combined area of game `i`'s own area `k`, and the slot its animal took.
fn place(built: &c2_mods::standalone::Built, i: usize, k: u32) -> u32 {
    let stem = format!("area{k}");
    built.games[i]
        .areas
        .iter()
        .find(|(a, _)| a.eq_ignore_ascii_case(&stem))
        .expect("area")
        .1[4..]
        .parse()
        .expect("number")
}

fn slot_of(menu_names: &[&str], animal: &str) -> usize {
    menu_names.iter().position(|n| *n == animal).expect("slot")
}

/// Every map of `dir`'s game, both kills: combined equals source.
#[allow(clippy::too_many_arguments)]
fn assert_same(
    w: &World,
    built: &c2_mods::standalone::Built,
    g: &Game,
    i: usize,
    dir: &str,
    animal: &str,
    areas: u32,
    slot: usize,
) {
    for k in 1..=areas {
        for which in ["hunterAnim", "hunterCarryAnim"] {
            for time in [0u8, 1, 2] {
                let want = source_kill(w, dir, animal, which, k, time);
                let got = built_kill(g, animal, which, place(built, i, k), time, slot);
                assert!(
                    want.is_some(),
                    "the source plays a kill: {dir} {which} area {k}"
                );
                assert_eq!(
                    got.as_ref().map(|k| &k.anim),
                    want.as_ref().map(|k| &k.anim),
                    "{animal} {which} on its area {k} (time {time})"
                );
            }
        }
    }
}

#[test]
fn per_area_hunter_models_play_the_source_animations_in_either_order() {
    for order in [["k", "p"], ["p", "k"]] {
        let w = World::new(&format!("hm-{}", order[0]), false);
        let (k, p) = (kings(&w), plain(&w, "p", "Pl", 41));
        let games: Vec<&PathBuf> = order
            .iter()
            .map(|d| if *d == "k" { &k } else { &p })
            .collect();
        let built = w.combine(&games);
        let g = over(&w, &built, &[]);
        let slot_k = 1 + order.iter().position(|d| *d == "k").expect("k");
        let slot_p = 1 + order.iter().position(|d| *d == "p").expect("p");
        let ik = order.iter().position(|d| *d == "k").expect("k");
        let ip = order.iter().position(|d| *d == "p").expect("p");
        assert_same(&w, &built, &g, ik, "k", "Kg", 3, slot_k);
        assert_same(&w, &built, &g, ip, "p", "Pl", 2, slot_p);
    }
}

#[test]
fn the_models_differ_by_data_not_by_name() {
    // The fixture itself: the same animation names, other data per map.
    let w = World::new("hm-fixture", false);
    let _ = kings(&w);
    let a = |area| {
        source_kill(&w, "k", "Kg", "hunterAnim", area, 1)
            .expect("kill")
            .anim
            .expect("anim")
    };
    assert_eq!(a(1).0, a(2).0);
    assert_ne!(a(1).1, a(2).1);
}

#[test]
fn an_animation_the_map_models_lack_stays_missing_and_is_not_borrowed() {
    let w = World::new("hm-missing", false);
    let k = kings(&w);
    let built = w.combine(&[&k]);
    let g = over(&w, &built, &[]);
    // Area 3's model has no animation 2: the source plays none.
    let want = source_kill(&w, "k", "Kg", "hunterCarryAnim", 3, 1).expect("kill");
    assert_eq!(want.anim, None);
    let got = built_kill(&g, "Kg", "hunterCarryAnim", place(&built, 0, 3), 1, 1).expect("kill");
    assert_eq!(got.anim, None, "no unrelated animation takes its place");
}

#[test]
fn the_base_and_a_plain_game_keep_their_hunter_on_their_own_maps() {
    let w = World::new("hm-base", false);
    let (k, p) = (kings(&w), plain(&w, "p", "Pl", 41));
    let built = w.combine(&[&k, &p]);
    let g = over(&w, &built, &[]);
    // The base's animal on the base's map: the base hunter, untouched. The
    // fixture's base animal has no kill type; the base hunter file is as built.
    let base =
        c2_formats::car::parse(&g.pk.vfs.read("HUNTDAT/hunter.car").expect("hunter")).expect("car");
    assert_eq!(base.animations[0].name(), "stand");
    // The plain game's animal merged into the shared hunter: its kill plays
    // its source data wherever it is hunted.
    let want = source_kill(&w, "p", "Pl", "hunterAnim", 1, 1)
        .expect("kill")
        .anim;
    let got = built_kill(&g, "Pl", "hunterAnim", place(&built, 1, 1), 1, 2)
        .expect("kill")
        .anim;
    assert_eq!(got, want);
    assert!(
        !built.report.contains("Pl") || !built.report.contains("changes with the hunt"),
        "a plain hunter is not kept as its own"
    );
}

#[test]
fn the_games_conditions_are_translated_and_kept_whole() {
    let w = World::new("hm-conds", false);
    let k = kings(&w);
    let built = w.combine(&[&k]);
    let g = over(&w, &built, &[]);
    assert!(
        built.report.contains("changes with the hunt"),
        "{}",
        built.report
    );
    let hunters: Vec<_> = g
        .res
        .section("characters")
        .expect("characters")
        .blocks
        .iter()
        .filter(|b| b.get(&["ai"]).map(c2_formats::res_txt::c_atoi) == Some(0))
        .collect();
    assert_eq!(hunters.len(), 2, "the base's and the game's own");
    let own = hunters[1];
    assert_eq!(own.subs.len(), 2);
    // Its own maps' numbers in the combined game (the base has one map).
    assert_eq!(own.subs[0].name, "overwrite area3");
    assert_eq!(own.subs[1].name, "overwrite area4");
    // Every model is a file of the output.
    for f in ["h1.car", "h2.car", "h3.car"] {
        assert!(g.pk.vfs.read(&format!("HUNTDAT/MODS/k/{f}")).is_ok(), "{f}");
    }
}

#[test]
fn a_condition_the_game_has_no_map_for_never_picks_its_model() {
    let w = World::new("hm-unmapped", false);
    let d = game(
        &w,
        &Spec {
            dir: "u",
            name: "Un",
            areas: 2,
            conds: " overwrite area2 {\n  file = 'h2.car'\n }\n overwrite area9 {\n  file = 'h9.car'\n }\n",
            models: vec![
                ("h1.car", vec![("dead", 0), ("kill", 11), ("carry", 12)]),
                ("h2.car", vec![("dead", 0), ("kill", 21), ("carry", 22)]),
                ("h9.car", vec![("dead", 0), ("kill", 91), ("carry", 92)]),
            ],
            body: BODY,
        },
    );
    // A second game with eight maps, so area 9 of the combined game exists.
    let other = game(
        &w,
        &Spec {
            dir: "o",
            name: "Ot",
            areas: 8,
            conds: "",
            models: vec![("ho.car", vec![("dead", 0), ("kill", 5), ("carry", 6)])],
            body: BODY,
        },
    );
    for order in [[&d, &other], [&other, &d]] {
        let built = w.combine(&order);
        let g = over(&w, &built, &[]);
        let i = if order[0] == &d { 0 } else { 1 };
        for a in 1..=11 {
            let got = built_kill(&g, "Un", "hunterAnim", a, 1, 1 + i);
            let mine: Vec<u32> = (1..=2).map(|k| place(&built, i, k)).collect();
            let want = match mine.iter().position(|&m| m == a) {
                Some(k) => source_kill(&w, "u", "Un", "hunterAnim", k as u32 + 1, 1),
                None => source_kill(&w, "u", "Un", "hunterAnim", 1, 1),
            };
            assert_eq!(
                got.map(|k| k.anim),
                want.map(|k| k.anim),
                "combined area {a}"
            );
            assert_ne!(
                built_kill(&g, "Un", "hunterAnim", a, 1, 1 + i).map(|k| k.model),
                Some("h9.car".into()),
                "area {a}"
            );
        }
        assert!(built.report.contains("area9"), "{}", built.report);
    }
}

#[test]
fn a_time_condition_picks_the_model_for_the_time() {
    let w = World::new("hm-time", false);
    let d = game(
        &w,
        &Spec {
            dir: "t",
            name: "Tm",
            areas: 2,
            conds: " overwrite time2 {\n  file = 'hn.car'\n }\n",
            models: vec![
                ("h1.car", vec![("dead", 0), ("kill", 11), ("carry", 12)]),
                ("hn.car", vec![("dead", 0), ("kill", 71), ("carry", 72)]),
            ],
            body: BODY,
        },
    );
    let built = w.combine(&[&d]);
    let g = over(&w, &built, &[]);
    assert_same(&w, &built, &g, 0, "t", "Tm", 2, 1);
    let night = built_kill(&g, "Tm", "hunterAnim", place(&built, 0, 1), 2, 1).expect("kill");
    assert_eq!(night.anim.expect("anim").1, vec![71; 3]);
}

#[test]
fn a_model_the_game_lacks_is_reported_and_plays_nothing() {
    let w = World::new("hm-gone", false);
    let d = game(
        &w,
        &Spec {
            dir: "g",
            name: "Gn",
            areas: 2,
            conds: " overwrite area2 {\n  file = 'gone.car'\n }\n",
            models: vec![("h1.car", vec![("dead", 0), ("kill", 11), ("carry", 12)])],
            body: BODY,
        },
    );
    let built = w.combine(&[&d]);
    let g = over(&w, &built, &[]);
    assert!(built.report.contains("gone.car"), "{}", built.report);
    let want = source_kill(&w, "g", "Gn", "hunterAnim", 2, 1).expect("kill");
    let got = built_kill(&g, "Gn", "hunterAnim", place(&built, 0, 2), 1, 1).expect("kill");
    assert_eq!(want.anim, None);
    assert_eq!(got.anim, None);
    assert_eq!(got.model, "gone.car");
}

#[test]
fn characters_and_menu_entries_are_unchanged() {
    let w = World::new("hm-menu", false);
    let k = kings(&w);
    let built = w.combine(&[&k]);
    let g = over(&w, &built, &[]);
    assert_eq!(built.games[0].indices.len(), 1);
    assert_eq!(built.games[0].characters, vec![("kg".into(), "Kg".into())]);
    let menu = c2_formats::menu_txt::MenuData::from_res(&parse(
        &g.pk.vfs.read("HUNTDAT/_MENU.TXT").expect("menu"),
    ));
    let names: Vec<&str> = menu.huntables.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(slot_of(&names, "Kg"), 1);
    assert_eq!(names.len(), 2);
}
