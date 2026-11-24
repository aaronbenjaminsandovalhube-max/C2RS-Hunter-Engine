//! C5-B / C5-D: trophy tables of standalones are carried by the combine, in
//! source order, and what a character resolves is what the engine's parser
//! (`mee::Tables::read`) binds to it, not what the merge's own view says.
#![allow(clippy::expect_used)]

mod common;

use std::path::PathBuf;

use c2_mods::table_merge::Class;
use common::*;

/// A standalone with these characters (`name`, `file`, body) and trophy
/// groups (each a list of `tropPos`), made in `w`'s folder.
fn game(w: &World, dir: &str, chars: &[(&str, &str, &str)], groups: &[&[i32]]) -> PathBuf {
    let d = w.root.join(dir);
    let body: String = chars.iter().map(|(n, f, b)| ch(n, f, 10, b)).collect();
    let mut t = String::from("trophytable {\n");
    for g in groups {
        t += " trophygroup {\n";
        for p in *g {
            t += &format!("  tropinfo {{\n   tropPos = {p}\n  }}\n");
        }
        t += " }\n";
    }
    t += "}\n";
    let tables = tables(&[31, 32], &[(41, 0)], None) + &t;
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("HUNTDAT/_RES.TXT".into(), res(&body, &tables).into_bytes()),
        (
            "HUNTDAT/_MENU.TXT".into(),
            menu().replace("Raptor", chars[0].0).into_bytes(),
        ),
        ("HUNTDAT/hunter.car".into(), model()),
        ("HUNTDAT/AREAS/AREA1.MAP".into(), dir.as_bytes().to_vec()),
    ];
    for (_, f, _) in chars {
        files.push((format!("HUNTDAT/{f}"), f.as_bytes().to_vec()));
    }
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(p, d)| (p.as_str(), d.as_slice()))
        .collect();
    write(&d, &files);
    d
}

fn combined(w: &World, games: &[&PathBuf]) -> Game {
    let built = w.combine(games);
    over(w, &built, &[])
}

/// Every spot of the engine's trophy room: `tropPos`, in its order.
fn positions(g: &Game) -> Vec<usize> {
    g.engine().trophies.iter().map(|t| t.pos).collect()
}

fn trophy_pos_of_groups(g: &Game) -> Vec<String> {
    g.groups("trophytable", "trophygroup")
        .iter()
        .map(|b| {
            b.subs
                .iter()
                .map(|s| s.block.get(&["tropPos"]).unwrap_or_default().to_string())
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect()
}

fn tropgroups(b: &c2_formats::res_txt::Block) -> Vec<String> {
    b.all("tropgroup").map(|v| v.trim().to_string()).collect()
}

/// The old combine carried no trophy table: a standalone's `tropgroup = 0`
/// bound to nothing (or to another source's group 0).
#[test]
fn a_standalones_trophy_group_reaches_its_animal() {
    let w = World::new("t-one", false);
    let g = combined(&w, &[&w.kings]);
    assert_eq!(g.engine_spots("Hadro"), [51]);
    assert_eq!(g.groups("trophytable", "trophygroup").len(), 1);
    assert!(
        g.section_at("trophytable").expect("table") < g.section_at("characters").expect("chars")
    );
    assert_eq!(
        g.res
            .sections
            .iter()
            .filter(|s| s.name == "trophytable")
            .count(),
        1
    );
}

#[test]
fn two_standalones_follow_the_base_in_source_order_either_way() {
    let w = World::new("t-two", true);
    for (games, want) in [
        ([&w.kings, &w.redux], ["5", "51", "81"]),
        ([&w.redux, &w.kings], ["5", "81", "51"]),
    ] {
        let g = combined(&w, &games);
        assert_eq!(trophy_pos_of_groups(&g), want, "base, then each in order");
        assert_eq!(g.engine_spots("Raptor"), [5]);
        assert_eq!(g.engine_spots("Hadro"), [51]);
        assert_eq!(g.engine_spots("Iguana"), [81]);
        // No empty group holds a place (the C5-A reservation is gone).
        assert!(g
            .groups("trophytable", "trophygroup")
            .iter()
            .all(|b| !b.subs.is_empty()));
        // Spawn and pack groups are as before.
        let order = if games[0] == &w.kings {
            ["3", "4", "31", "32", "61", "62"]
        } else {
            ["3", "4", "61", "62", "31", "32"]
        };
        assert_eq!(g.spawn_marks(), order);
        assert_eq!(g.groups("packtable", "packgroup").len(), 3);
    }
}

#[test]
fn a_trophy_add_on_comes_after_the_standalones() {
    for trophy in [false, true] {
        let w = World::new(&format!("t-addon-{trophy}"), trophy);
        let built = w.combine(&[&w.kings, &w.redux]);
        let groups: &[i32] = if trophy { &[5, 72] } else { &[72] };
        let at = usize::from(trophy);
        let a = w.addon(
            "a",
            &ch("Alpha", "newbie.car", 15, &format!(" tropgroup = {at}\n")),
            &tables(&[3, 4], &[(3, 1)], Some(groups)),
        );
        let g = over(&w, &built, &[&a]);
        assert_eq!(g.engine_spots("Alpha"), [72]);
        assert_eq!(g.engine_spots("Hadro"), [51]);
        assert_eq!(g.engine_spots("Iguana"), [81]);
        let want = if trophy {
            vec!["5", "51", "81", "72"]
        } else {
            vec!["51", "81", "72"]
        };
        assert_eq!(trophy_pos_of_groups(&g), want);
        assert_eq!(g.findings("a", Class::CrossSource), 0);
        assert_eq!(g.findings("a", Class::Dangling), 0);
    }
}

#[test]
fn two_addons_and_a_standalone_keep_three_group_zeros_apart() {
    let w = World::new("t-zero", false);
    let built = w.combine(&[&w.kings]);
    let mk = |n: &str, c: &str, spot: i32| {
        w.addon(
            n,
            &ch(c, "newbie.car", 15, " tropgroup = 0\n"),
            &tables(&[3, 4], &[(3, 1)], Some(&[spot][..])),
        )
    };
    let (a, b) = (mk("a", "Alpha", 71), mk("b", "Beta", 72));
    for order in [[&a, &b], [&b, &a]] {
        let g = over(&w, &built, &order);
        assert_eq!(g.engine_spots("Hadro"), [51]);
        assert_eq!(g.engine_spots("Alpha"), [71]);
        assert_eq!(g.engine_spots("Beta"), [72]);
    }
}

#[test]
fn conditional_and_inline_trophies_follow_their_group() {
    let w = World::new("t-cond", false);
    let cond = game(
        &w,
        "cond",
        &[(
            "Condo",
            "condo.car",
            " tropgroup = 0\n overwrite area1 {\n  tropgroup = 1\n }\n tropinfo {\n  tropPos = 33\n }\n",
        )],
        &[&[91], &[92]],
    );
    for games in [[&w.kings, &cond], [&cond, &w.kings]] {
        let g = combined(&w, &games);
        let first = if games[0] == &w.kings { 1 } else { 0 };
        let b = g.character("Condo");
        // Its own group 0 and 1, moved past what came before.
        assert_eq!(tropgroups(b), [first.to_string()]);
        let o = b
            .subs
            .iter()
            .find(|s| s.name.starts_with("overwrite"))
            .expect("condition");
        assert_eq!(tropgroups(&o.block), [(first + 1).to_string()]);
        assert_eq!(g.trophies(&o.block), [Some("92".into())]);
        // The inline spot is still its own, and the group binds.
        assert_eq!(g.engine_spots("Condo"), [91, 33]);
        assert_eq!(g.engine_spots("Hadro"), [51]);
    }
}

#[test]
fn identical_groups_of_different_sources_stay_two_groups() {
    let w = World::new("t-same", false);
    let a = game(&w, "a", &[("Aa", "aa.car", " tropgroup = 0\n")], &[&[9]]);
    let b = game(&w, "b", &[("Bb", "bb.car", " tropgroup = 0\n")], &[&[9]]);
    let g = combined(&w, &[&a, &b]);
    assert_eq!(trophy_pos_of_groups(&g), ["9", "9"]);
    assert_eq!(tropgroups(g.character("Aa")), ["0"]);
    assert_eq!(tropgroups(g.character("Bb")), ["1"]);
    let t = g.engine();
    assert_eq!(t.trophies.len(), 2);
    assert_ne!(t.trophies[0].chars, t.trophies[1].chars);
    assert_eq!(positions(&g), [9, 9]);
}

#[test]
fn a_link_to_a_group_the_game_lacks_is_left_out_not_moved_onto_the_next() {
    let w = World::new("t-missing", false);
    let lost = game(
        &w,
        "lost",
        &[("Lost", "lost.car", " tropgroup = 7\n")],
        &[&[9]],
    );
    let built = w.combine(&[&lost, &w.kings]);
    assert!(
        built.report.contains("trophy group the game does not have"),
        "{}",
        built.report
    );
    let g = over(&w, &built, &[]);
    assert!(tropgroups(g.character("Lost")).is_empty());
    assert!(g.engine_spots("Lost").is_empty());
    assert_eq!(g.engine_spots("Hadro"), [51]);
    // The animal is otherwise as it was.
    assert_eq!(
        g.character("Lost").get(&["file"]),
        Some("'MODS/lost/lost.car'")
    );
}

#[test]
fn a_context_only_character_in_an_addon_follows_its_group() {
    let w = World::new("t-ctx", false);
    let built = w.combine(&[&w.kings]);
    let a = w.addon(
        "a",
        &(ch("Ctx", "other.car", 0, " tropgroup = 0\n")
            + &ch("Alpha", "newbie.car", 15, " tropgroup = 0\n")),
        &tables(&[3, 4], &[(3, 1)], Some(&[71][..])),
    );
    let g = over(&w, &built, &[&a]);
    assert_eq!(g.engine_spots("Alpha"), [71]);
    assert_eq!(g.engine_spots("Hadro"), [51]);
    assert_eq!(g.engine_spots("Ctx"), [71]);
}
