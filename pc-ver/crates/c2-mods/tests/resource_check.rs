//! Missing-resource validator: every case a combined game can lose a model
//! or an animation, on synthetic games (no private assets).
#![allow(clippy::expect_used)]

mod common;

use std::collections::HashMap;

use c2_formats::res_txt::ResTxt;
use c2_mods::resource_check::{check, Files, Finding, Kind, Severity};
use common::hunter::hunter_car;

/// A game's files by lower-cased `/` path.
struct Game(HashMap<String, Vec<u8>>);

impl Game {
    fn new(files: &[(&str, Vec<u8>)]) -> Self {
        Game(
            files
                .iter()
                .map(|(p, d)| (c2_vfs::key(p), d.clone()))
                .collect(),
        )
    }
}

impl Files for Game {
    fn exists(&self, p: &str) -> bool {
        self.0.contains_key(&c2_vfs::key(p))
    }
    fn read(&self, p: &str) -> Option<Vec<u8>> {
        self.0.get(&c2_vfs::key(p)).cloned()
    }
}

fn run(res: &str, game: &Game, areas: u32) -> Vec<Finding> {
    check(&ResTxt::parse(res).expect("parse"), game, areas)
}

const KILL: &str = " killtype {\n  hunterAnim = 1\n  hunterCarryAnim = 2\n }\n";

fn game_res(weapon_file: &str, chars: &str) -> String {
    format!(
        "weapons {{\n{{\n name = 'Pistol'\n file = '{weapon_file}'\n}}\n}}\ncharacters {{\n{}{chars}}}\n",
        common::HUNTER
    )
}

fn model() -> Vec<u8> {
    common::model()
}

fn hunter3() -> Vec<u8> {
    hunter_car(&[("a", 0), ("b", 1), ("c", 2)])
}

fn base_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("HUNTDAT/hunter.car", hunter3()),
        ("HUNTDAT/WEAPONS/pistol.car", model()),
        ("HUNTDAT/raptor.car", model()),
    ]
}

#[test]
fn a_complete_game_has_no_findings() {
    let res = game_res(
        "pistol.car",
        &common::ch("Raptor", "raptor.car", 10, &(common::spawn_link(0) + KILL)),
    );
    assert_eq!(run(&res, &Game::new(&base_files()), 2), vec![]);
}

#[test]
fn a_placed_character_without_its_model_is_required() {
    let res = game_res(
        "pistol.car",
        &common::ch("Raptor", "gone.car", 10, &common::spawn_link(0)),
    );
    let f = run(&res, &Game::new(&base_files()), 1);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].severity, Severity::Required);
    assert_eq!(f[0].kind, Kind::MissingModel);
    assert_eq!(f[0].path, "HUNTDAT/gone.car");
    assert!(f[0].owner.contains("Raptor"), "{}", f[0].owner);
    assert!(f[0].condition.is_none());
}

#[test]
fn a_model_only_a_condition_names_is_conditional_and_names_it() {
    let body = common::spawn_link(0) + " overwrite area2 {\n  file = 'MODS/x/alpine.car'\n }\n";
    let res = game_res("pistol.car", &common::ch("Raptor", "raptor.car", 10, &body));
    let f = run(&res, &Game::new(&base_files()), 2);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].severity, Severity::Conditional);
    assert_eq!(f[0].condition.as_deref(), Some("overwrite area2"));
    assert_eq!(f[0].path, "HUNTDAT/MODS/x/alpine.car");
}

#[test]
fn source_prefixes_separators_and_case_are_the_same_file() {
    let body = common::spawn_link(0) + " overwrite area1 {\n  file = 'mods\\X\\ALPINE.CAR'\n }\n";
    let res = game_res("pistol.car", &common::ch("Raptor", "RAPTOR.car", 10, &body));
    let mut files = base_files();
    files.push(("huntdat/MODS/x/alpine.car", model()));
    assert_eq!(run(&res, &Game::new(&files), 1), vec![]);
}

#[test]
fn a_weapon_without_its_view_model_is_required() {
    let res = game_res("gone.car", "");
    let f = run(&res, &Game::new(&base_files()), 1);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].path, "HUNTDAT/WEAPONS/gone.car");
    assert_eq!(f[0].severity, Severity::Required);
    assert!(f[0].owner.starts_with("weapon"), "{}", f[0].owner);
}

#[test]
fn a_character_nothing_places_is_only_optional() {
    // No spawn link and no menu slot: never placed.
    let mut b = String::from("{\n name = 'Ghost'\n file = 'gone.car'\n ai = 17\n}\n");
    b.insert_str(0, "");
    let res = game_res("pistol.car", &b);
    let f = run(&res, &Game::new(&base_files()), 1);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].severity, Severity::Optional);
}

#[test]
fn a_path_leaving_the_game_is_unverified_not_missing() {
    let res = game_res(
        "pistol.car",
        &common::ch("Raptor", "../outside.car", 10, &common::spawn_link(0)),
    );
    let f = run(&res, &Game::new(&base_files()), 1);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].severity, Severity::Unverified);
    assert_eq!(f[0].kind, Kind::UnverifiedPath);
}

#[test]
fn a_kill_past_the_hunters_animation_table_is_missing_even_if_names_match() {
    // The hunter has 2 animations; the kill asks for animation 2 (carry).
    let mut files = base_files();
    files[0] = ("HUNTDAT/hunter.car", hunter_car(&[("a", 0), ("b", 1)]));
    let res = game_res(
        "pistol.car",
        &common::ch("Raptor", "raptor.car", 10, &(common::spawn_link(0) + KILL)),
    );
    let f = run(&res, &Game::new(&files), 1);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].severity, Severity::Required);
    assert_eq!(
        f[0].kind,
        Kind::MissingAnimation {
            index: 2,
            available: 2
        }
    );
}

#[test]
fn a_maps_own_hunter_is_judged_on_that_map_only() {
    // Area 2 swaps in a short hunter; areas 1 and 3 keep the full one.
    let hunters = "{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n overwrite area2 {\n  file = 'hunter2.car'\n }\n}\n";
    let res = format!(
        "weapons {{\n{{\n name = 'Pistol'\n file = 'pistol.car'\n}}\n}}\ncharacters {{\n{hunters}{}}}\n",
        common::ch("Raptor", "raptor.car", 10, &(common::spawn_link(0) + KILL))
    );
    let mut files = base_files();
    files.push(("HUNTDAT/hunter2.car", hunter_car(&[("a", 0)])));
    let f = run(&res, &Game::new(&files), 3);
    // Both kills (hunterAnim 1, hunterCarryAnim 2), on area 2 only.
    assert_eq!(f.len(), 2, "{f:?}");
    assert!(f.iter().all(|f| f.severity == Severity::Conditional));
    assert!(f.iter().all(|f| f.path == "HUNTDAT/hunter2.car"));
    assert!(f.iter().all(|f| f.detail.contains("area 2")), "{f:?}");
}

#[test]
fn a_hunter_file_the_animal_names_is_the_one_checked() {
    // The animal names the second hunter, which lacks the animations.
    let hunters = "{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n{\n name = 'Other'\n file = 'hunter2.car'\n ai = 0\n}\n";
    let animal = common::ch(
        "Raptor",
        "raptor.car",
        10,
        &(common::spawn_link(0) + " hunterFile = 'hunter2.car'\n" + KILL),
    );
    let res = format!(
        "weapons {{\n{{\n name = 'Pistol'\n file = 'pistol.car'\n}}\n}}\ncharacters {{\n{hunters}{animal}}}\n"
    );
    let mut files = base_files();
    files.push(("HUNTDAT/hunter2.car", hunter_car(&[("a", 0)])));
    let f = run(&res, &Game::new(&files), 1);
    assert!(
        f.iter()
            .any(|f| f.path == "HUNTDAT/hunter2.car"
                && matches!(f.kind, Kind::MissingAnimation { .. })),
        "{f:?}"
    );
    assert!(f.iter().all(|f| f.path != "HUNTDAT/hunter.car"), "{f:?}");
}

#[test]
fn a_missing_hunter_model_is_reported_once_not_per_animation() {
    let mut files = base_files();
    files.remove(0);
    let res = game_res(
        "pistol.car",
        &common::ch("Raptor", "raptor.car", 10, &(common::spawn_link(0) + KILL)),
    );
    let f = run(&res, &Game::new(&files), 2);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].kind, Kind::MissingModel);
    assert_eq!(f[0].path, "HUNTDAT/hunter.car");
}

#[test]
fn findings_are_deterministic() {
    let res = game_res(
        "gone.car",
        &common::ch("Raptor", "gone2.car", 10, &common::spawn_link(0)),
    );
    let g = Game::new(&base_files());
    assert_eq!(run(&res, &g, 2), run(&res, &g, 2));
}

/// The severity of the one missing model under `headers`, outermost first,
/// of a placed character.
fn under(headers: &[&str]) -> Severity {
    let mut block = " file = 'gone.car'\n".to_string();
    for h in headers.iter().rev() {
        block = format!(" {h} {{\n{block} }}\n");
    }
    let body = common::spawn_link(0) + &block;
    let res = game_res("pistol.car", &common::ch("Raptor", "raptor.car", 10, &body));
    let f = run(&res, &Game::new(&base_files()), 2);
    // Reported whatever its severity, with the innermost header.
    assert_eq!(f.len(), 1, "{headers:?}: {f:?}");
    assert_eq!(f[0].kind, Kind::MissingModel);
    assert_eq!(f[0].path, "HUNTDAT/gone.car");
    assert_eq!(f[0].condition.as_deref(), headers.last().copied());
    f[0].severity
}

#[test]
fn a_header_some_hunt_meets_is_conditional() {
    for h in [
        "overwrite area2",
        "addition area2 time1",
        "overwrite char0",
        // One good word of a kind is enough, beside any number of inert ones.
        "overwrite area2 area_unmapped9",
        "overwrite area_unmapped9 area2",
        "overwrite area_unmapped8 area_unmapped9 area2 time0",
        "overwrite char0 char_unmapped9",
        "overwrite area2 area_unmapped9 char0 char_unmapped7",
        // The tenth area answers to the engine's `area0`.
        "overwrite area0 area_unmapped9",
        // A combined game's areas run past one digit.
        "overwrite area23 area_unmapped9",
    ] {
        assert_eq!(under(&[h]), Severity::Conditional, "{h}");
    }
}

#[test]
fn a_header_only_inert_words_can_meet_is_optional() {
    for h in [
        "overwrite area_unmapped9",
        "addition area_unmapped8 area_unmapped44",
        "overwrite char_unmapped9",
        // Every kind named must hold: a good word of one kind does not make
        // up for a kind with only inert ones.
        "overwrite area_unmapped9 time1",
        "overwrite area2 char_unmapped9",
        "overwrite area_unmapped9 char0",
    ] {
        assert_eq!(under(&[h]), Severity::Optional, "{h}");
    }
}

#[test]
fn nested_headers_must_all_be_met_at_once() {
    for (headers, want) in [
        (
            ["overwrite area2", "overwrite time1"],
            Severity::Conditional,
        ),
        (
            ["overwrite area2 area_unmapped9", "addition char0"],
            Severity::Conditional,
        ),
        (
            ["overwrite area_unmapped9", "overwrite area2"],
            Severity::Optional,
        ),
        (
            ["overwrite area2", "overwrite area_unmapped9"],
            Severity::Optional,
        ),
        // The one reachable word of the outer header is not the inner's.
        (
            ["overwrite area2 area_unmapped9", "overwrite area1"],
            Severity::Optional,
        ),
    ] {
        assert_eq!(under(&headers), want, "{headers:?}");
    }
}

#[test]
fn a_weapons_conditional_model_follows_the_same_rule() {
    let weapons = |header: &str| {
        let res = format!(
            "weapons {{\n{{\n name = 'Pistol'\n file = 'pistol.car'\n {header} {{\n  file = 'gone.car'\n }}\n}}\n}}\ncharacters {{\n{}}}\n",
            common::HUNTER
        );
        run(&res, &Game::new(&base_files()), 2)[0].severity
    };
    assert_eq!(
        weapons("overwrite area1 area_unmapped9"),
        Severity::Conditional
    );
    assert_eq!(weapons("overwrite area_unmapped9"), Severity::Optional);
}

#[test]
fn mixed_conditional_findings_keep_one_order() {
    let blocks = " overwrite area2 area_unmapped9 {\n  file = 'b.car'\n }\n \
                  overwrite area_unmapped9 {\n  file = 'a.car'\n }\n \
                  overwrite area1 {\n  file = 'c.car'\n }\n";
    let res = game_res(
        "pistol.car",
        &common::ch(
            "Raptor",
            "raptor.car",
            10,
            &(common::spawn_link(0) + blocks),
        ),
    );
    let g = Game::new(&base_files());
    let first = run(&res, &g, 2);
    let seen: Vec<(Severity, &str)> = first.iter().map(|f| (f.severity, &*f.path)).collect();
    assert_eq!(
        seen,
        [
            (Severity::Conditional, "HUNTDAT/c.car"),
            (Severity::Conditional, "HUNTDAT/b.car"),
            (Severity::Optional, "HUNTDAT/a.car"),
        ]
    );
    for _ in 0..8 {
        assert_eq!(run(&res, &g, 2), first);
    }
}
