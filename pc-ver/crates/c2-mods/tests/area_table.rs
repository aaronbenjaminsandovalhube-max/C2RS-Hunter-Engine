//! C5-C: area table blocks (an area's snow, survival spot, trees) follow
//! their areas through the combine and the add-on merge. The table is read
//! by position, so every check reads the combined game with the engine's own
//! parser (`mee::Tables::read`) for the area a block was written for.
#![allow(clippy::expect_used)]

mod common;

use std::path::PathBuf;

use c2_formats::bits::Bits;
use c2_formats::mee::{Hunt, Tables};
use c2_mods::standalone::Built;
use common::*;

/// A block with trees only.
fn trees(n: u32) -> String {
    format!("{{\n tree = {n}\n}}\n")
}

/// A block with snow of `dens` flakes.
fn snow(dens: u32) -> String {
    format!("{{\n tree = 1\n snow{{\n dens = {dens}\n vSpd = 100\n }}\n}}\n")
}

/// A block with a survival spot at `x`.
fn spot(x: u32) -> String {
    format!("{{\n survivalPlayerX = {x}\n survivalPlayerY = 2\n survivalPlayerA = 0\n survivalDinoXMin = 1\n survivalDinoXMax = 2\n survivalDinoYMin = 3\n survivalDinoYMax = 4\n}}\n")
}

/// `res` with `n` areas in its prices and these area blocks (none: no table).
fn with_areas(res: &str, n: usize, blocks: &[String]) -> String {
    let mut s = res.replace("area = 10\n", &"area = 10\n".repeat(n));
    if !blocks.is_empty() {
        let table = format!("areatable {{\n{}}}\n", blocks.concat());
        let at = s.find("prices {").expect("prices");
        s.insert_str(at, &table);
    }
    s
}

/// Gives the game in `dir` `n` areas (maps too) and these area blocks.
fn give(dir: &std::path::Path, n: usize, blocks: &[String]) {
    for f in ["HUNTDAT/_RES.TXT", "HUNTDAT/_MENU.TXT"] {
        let p = dir.join(f);
        let t = std::fs::read_to_string(&p).expect("read");
        let blocks = if f.ends_with("_RES.TXT") { blocks } else { &[] };
        std::fs::write(&p, with_areas(&t, n, blocks)).expect("write");
    }
    for k in 2..=n {
        write(dir, &[(&format!("HUNTDAT/AREAS/AREA{k}.MAP"), b"map")]);
    }
}

/// An add-on: a whole copy of the base's `_RES.TXT` with these area blocks.
fn addon(w: &World, name: &str, base_areas: usize, blocks: &[String]) -> PathBuf {
    let d = w.root.join(name);
    let r = res(&base_chars(), &base_tables(false));
    write(
        &d,
        &[(
            "HUNTDAT/_RES.TXT",
            with_areas(&r, base_areas, blocks).as_bytes(),
        )],
    );
    d
}

fn at(g: &Game, area: u32) -> Tables {
    Tables::read(
        &g.res,
        &Hunt {
            area: Some(area),
            time: 1,
            picked: Bits::NONE,
        },
    )
}

/// The flakes of an area (0: none).
fn flakes(g: &Game, area: u32) -> i32 {
    at(g, area).snow.map_or(0, |s| s.dens)
}

fn survival_x(g: &Game, area: u32) -> Option<i32> {
    at(g, area).survival.map(|s| s.hunter.0)
}

fn blocks(g: &Game) -> usize {
    g.res.section("areatable").map_or(0, |s| s.blocks.len())
}

fn areas_in_menu(g: &Game) -> usize {
    let menu =
        g.pk.vfs
            .resolve("huntdat/_menu.txt")
            .map(|r| parse(&g.pk.vfs.read(&r.path.clone()).expect("menu")));
    c2_formats::menu_txt::MenuData::from_res(menu.as_ref().unwrap_or(&g.res))
        .areas
        .len()
}

/// A world whose base has 2 areas (`base`), Fallen Kings-like `kings` 3 and
/// `redux` 2; `None` leaves a game without an area table.
fn world(
    tag: &str,
    base: Option<&[String]>,
    kings: Option<&[String]>,
    redux: Option<&[String]>,
) -> World {
    let w = World::new(tag, true);
    give(&w.base, 2, base.unwrap_or_default());
    give(&w.kings, 3, kings.unwrap_or_default());
    give(&w.redux, 2, redux.unwrap_or_default());
    w
}

fn combined(w: &World, games: &[&PathBuf]) -> (Built, Game) {
    let built = w.combine(games);
    let g = over(w, &built, &[]);
    (built, g)
}

#[test]
fn a_standalones_area_blocks_follow_its_areas() {
    let kings = [trees(5), snow(111), spot(77)];
    let w = world("c5c-one", Some(&[trees(1), snow(40)]), Some(&kings), None);
    let (built, g) = combined(&w, &[&w.kings]);
    assert_eq!(built.games[0].areas.len(), 3);
    assert_eq!(areas_in_menu(&g), 5);
    // The base's blocks stay on the base's areas.
    assert_eq!((flakes(&g, 1), flakes(&g, 2)), (0, 40));
    // Its own areas 1-3 are the combined 3-5.
    assert_eq!(
        [3, 4, 5].map(|a| flakes(&g, a)),
        [0, 111, 0],
        "snow of its area 2 is on combined area 4"
    );
    assert_eq!(survival_x(&g, 5), Some(77));
    assert_eq!(survival_x(&g, 4), None);
    assert_eq!(blocks(&g), 5);
}

#[test]
fn a_base_without_a_table_keeps_its_areas_blank_and_places_a_standalones() {
    let w = world("c5c-none", None, Some(&[snow(9), snow(8), snow(7)]), None);
    let (_, g) = combined(&w, &[&w.kings]);
    assert_eq!([1, 2].map(|a| flakes(&g, a)), [0, 0]);
    assert_eq!([3, 4, 5].map(|a| flakes(&g, a)), [9, 8, 7]);
    // No game with a block, no table at all.
    let w = world("c5c-nothing", None, None, None);
    let (_, g) = combined(&w, &[&w.kings, &w.redux]);
    assert!(g.res.section("areatable").is_none());
}

#[test]
fn two_standalones_keep_their_settings_in_either_order() {
    let kings = [trees(5), snow(111), snow(222)];
    let redux = [snow(333), spot(5)];
    let w = world("c5c-two", Some(&[snow(40)]), Some(&kings), Some(&redux));
    let (_, ab) = combined(&w, &[&w.kings, &w.redux]);
    // Base 1-2, kings 3-5, redux 6-7.
    assert_eq!([2, 3, 4, 5].map(|a| flakes(&ab, a)), [0, 0, 111, 222]);
    assert_eq!(flakes(&ab, 1), 40);
    assert_eq!((flakes(&ab, 6), survival_x(&ab, 7)), (333, Some(5)));
    let (_, ba) = combined(&w, &[&w.redux, &w.kings]);
    // Base 1-2, redux 3-4, kings 5-7.
    assert_eq!((flakes(&ba, 3), survival_x(&ba, 4)), (333, Some(5)));
    assert_eq!([5, 6, 7].map(|a| flakes(&ba, a)), [0, 111, 222]);
    assert_eq!(flakes(&ba, 1), 40);
    // Its areas are what they were, order apart.
    assert_eq!(blocks(&ab), 7);
    assert_eq!(blocks(&ba), 7);
}

#[test]
fn an_area_the_game_has_no_block_for_has_none_and_the_unlisted_block_is_left_out() {
    // Three areas, two blocks.
    let w = world(
        "c5c-short",
        Some(&[snow(40), snow(41)]),
        Some(&[snow(1), snow(2)]),
        Some(&[snow(3)]),
    );
    let (_, g) = combined(&w, &[&w.kings, &w.redux]);
    assert_eq!([3, 4, 5].map(|a| flakes(&g, a)), [1, 2, 0]);
    assert_eq!([6, 7].map(|a| flakes(&g, a)), [3, 0]);
    // Its menu lists 2 areas; a third block names no map of the game.
    let w = world(
        "c5c-extra",
        Some(&[snow(40), snow(41)]),
        None,
        Some(&[snow(3), snow(4), snow(5)]),
    );
    let (built, g) = combined(&w, &[&w.redux]);
    assert_eq!(built.games[0].areas.len(), 2);
    assert_eq!(blocks(&g), 4);
    assert!(built
        .report
        .contains("area table: 2 block(s) written for areas 3–4"));
    assert!(built
        .report
        .contains("areas 3 are for maps the combined game does not have"));
}

#[test]
fn a_full_copy_add_on_changes_nothing_and_adds_no_block() {
    let base = [trees(1), snow(40)];
    let w = world(
        "c5c-copy",
        Some(&base),
        Some(&[snow(9), snow(8), snow(7)]),
        None,
    );
    let (built, plain) = combined(&w, &[&w.kings]);
    let copy = addon(&w, "copy", 2, &base);
    let g = over(&w, &built, &[&copy]);
    assert_eq!(g.res.section("areatable"), plain.res.section("areatable"));
    assert_eq!(g.pk.merged.conflicts.len(), 0);
}

#[test]
fn an_add_on_changing_one_base_area_changes_only_it_and_snow_alone_counts() {
    let base = [trees(1), trees(2)];
    let w = world(
        "c5c-edit",
        Some(&base),
        Some(&[snow(9), snow(8), snow(7)]),
        None,
    );
    let built = w.combine(&[&w.kings]);
    // Same trees as the base, snow added: nothing in its entries differs.
    let edit = addon(&w, "edit", 2, &[trees(1), snow(555)]);
    let g = over(&w, &built, &[&edit]);
    assert_eq!([1, 2].map(|a| flakes(&g, a)), [0, 555]);
    assert_eq!([3, 4, 5].map(|a| flakes(&g, a)), [9, 8, 7]);
    assert_eq!(blocks(&g), 5);
    // Two add-ons on the same area: the later wins, and it is reported.
    let late = addon(&w, "late", 2, &[trees(1), snow(666)]);
    let g = over(&w, &built, &[&edit, &late]);
    assert_eq!(flakes(&g, 2), 666);
    assert_eq!(g.pk.merged.conflicts.len(), 1);
    // On different areas both apply.
    let one = addon(&w, "one", 2, &[snow(11), trees(2)]);
    let g = over(&w, &built, &[&one, &edit]);
    assert_eq!([1, 2].map(|a| flakes(&g, a)), [11, 555]);
    assert_eq!(g.pk.merged.conflicts.len(), 0);
}

#[test]
fn an_add_ons_own_maps_are_appended_each_as_its_own_block_over_the_base_alone() {
    let w = world("c5c-own", Some(&[trees(1), trees(2)]), None, None);
    let maps = addon(
        &w,
        "maps",
        2,
        &[trees(1), trees(2), snow(10), snow(20), spot(7)],
    );
    let g = over_base(&w, &[&maps]);
    assert_eq!(blocks(&g), 5);
    assert_eq!([3, 4].map(|a| flakes(&g, a)), [10, 20]);
    assert_eq!(survival_x(&g, 5), Some(7));
    // Two add-ons adding the same next map meet there: one block, reported.
    let a = addon(&w, "a", 2, &[trees(1), trees(2), snow(10)]);
    let b = addon(&w, "b", 2, &[trees(1), trees(2), snow(30)]);
    let g = over_base(&w, &[&a, &b]);
    assert_eq!((blocks(&g), flakes(&g, 3)), (3, 30));
    assert_eq!(g.pk.merged.conflicts.len(), 1);
}

#[test]
fn an_add_ons_blocks_past_the_base_never_touch_a_standalones_areas() {
    let kings = [snow(9), snow(8), snow(7)];
    let w = world("c5c-past", Some(&[trees(1), trees(2)]), Some(&kings), None);
    let built = w.combine(&[&w.kings]);
    // Its blocks 3-5 are for its own maps 3-5: a standalone's here.
    let maps = addon(
        &w,
        "maps",
        2,
        &[snow(1), trees(2), snow(10), snow(20), spot(7)],
    );
    let g = over(&w, &built, &[&maps]);
    assert_eq!(flakes(&g, 1), 1, "its block for a base area applies");
    assert_eq!([3, 4, 5].map(|a| flakes(&g, a)), [9, 8, 7]);
    assert_eq!(survival_x(&g, 5), None);
    assert_eq!(blocks(&g), 5);
    assert!(g
        .pk
        .notes
        .iter()
        .any(|n| n.contains("area table blocks for its areas 3, 4, 5 left out")));
}

#[test]
fn area_tables_leave_groups_menus_and_conditions_alone() {
    let kings = [trees(5), snow(111), spot(77)];
    let with = world("c5c-with", Some(&[trees(1), snow(40)]), Some(&kings), None);
    let none = world("c5c-without", None, None, None);
    let (_, a) = combined(&with, &[&with.kings, &with.redux]);
    let (_, b) = combined(&none, &[&none.kings, &none.redux]);
    for (t, s) in [
        ("spawntable", "spawngroup"),
        ("packtable", "packgroup"),
        ("trophytable", "trophygroup"),
    ] {
        assert_eq!(a.groups(t, s).len(), b.groups(t, s).len(), "{t}");
    }
    assert_eq!(areas_in_menu(&a), areas_in_menu(&b));
    assert_eq!(
        a.res.section("characters").map(|s| s.blocks.clone()),
        b.res.section("characters").map(|s| s.blocks.clone())
    );
}
