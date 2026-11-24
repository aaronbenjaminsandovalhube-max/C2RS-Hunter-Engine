//! C5-A: an add-on's spawn, pack and trophy groups over a combined game,
//! through the real combine (`standalone::build`) and add-on merge
//! (`add_on_sources`, `pack::build`), with synthetic games. Every check
//! reads the *contents* of the group a link resolves to: a link in range is
//! not a correct link.
#![allow(clippy::expect_used)]

mod common;

use c2_mods::table_merge::{Class, Link};
use common::*;

/// An add-on with a new spawn group (77), a new pack group (9, holding the
/// new spawn group) and an animal using them, the base's group 0, a
/// conditional link to the new spawn group, and a link to a group its game
/// does not have.
fn newbie_tables() -> String {
    tables(&[3, 4, 77], &[(3, 1), (9, 2)], Some(&[5][..]))
}

fn newbie() -> String {
    ch(
        "Newbie",
        "newbie.car",
        15,
        &format!(
            "{}{}{} tropgroup = 0\n overwrite area2 {{\n{}}}\n",
            spawn_link(0),
            pack_link(1),
            "",
            spawn_link(2)
        ),
    )
}

#[test]
fn base_only_addon_with_a_new_pack_group_keeps_it() {
    let w = World::new("base-only", true);
    let a = w.addon("a", &newbie(), &newbie_tables());
    let g = over_base(&w, &[&a]);
    let n = g.character("Newbie");
    // Its pack group is appended (the base had one) with its own spawn group.
    assert_eq!(g.groups("packtable", "packgroup").len(), 2);
    assert_eq!(g.packs(n), vec![("9".into(), vec!["77".into()])]);
    // The base group it also uses is the base's, unchanged.
    assert_eq!(g.spawn_marks(), ["3", "4", "77"]);
    assert_eq!(g.spawns(n), ["3", "77"], "base group 0, then the new one");
    assert_eq!(g.trophies(n), [Some("5".into())]);
    // The base's own animal is untouched.
    let r = g.character("Raptor");
    assert_eq!(g.packs(r), vec![("3".into(), vec!["4".into()])]);
    assert_eq!(g.pk.tables.count(Class::Dangling), 0);
    assert_eq!(g.pk.tables.count(Class::CrossSource), 0);
}

#[test]
fn a_full_copy_with_unchanged_groups_changes_nothing() {
    let w = World::new("copy", true);
    let built = w.combine(&[&w.kings, &w.redux]);
    let a = w.addon("a", "", &base_tables(true));
    let g = over(&w, &built, &[&a]);
    // Base, Kings, Redux: six spawn groups, three pack groups, as combined.
    assert_eq!(
        g.spawn_marks(),
        ["3", "4", "31", "32", "61", "62"],
        "no group added, none replaced"
    );
    assert_eq!(g.groups("packtable", "packgroup").len(), 3);
    // The base's trophy group and each standalone's.
    assert_eq!(g.groups("trophytable", "trophygroup").len(), 3);
    assert!(g.pk.merged.conflicts.is_empty());
    let r = g.character("Raptor");
    assert_eq!(g.packs(r), vec![("3".into(), vec!["4".into()])]);
}

#[test]
fn an_appended_character_never_lands_on_a_standalones_group() {
    let w = World::new("appended", true);
    // Both orders of the two standalones: the combined numbers differ, the
    // groups Newbie reaches do not.
    for games in [[&w.kings, &w.redux], [&w.redux, &w.kings]] {
        let built = w.combine(&games);
        let a = w.addon("a", &newbie(), &newbie_tables());
        let g = over(&w, &built, &[&a]);
        let n = g.character("Newbie");
        // New spawn group after the six, new pack group after the three.
        assert_eq!(g.spawn_marks().len(), 7);
        assert_eq!(g.spawn_marks()[6], "77");
        assert_eq!(g.groups("packtable", "packgroup").len(), 4);
        // Unchanged base group 0, then (conditional) the appended group.
        assert_eq!(g.spawns(n), ["3", "77"]);
        // Its pack group: the appended one, holding the appended spawn group
        // (the nested link is translated too).
        assert_eq!(g.packs(n), vec![("9".into(), vec!["77".into()])]);
        // The conditional header is untouched.
        let cond = n
            .subs
            .iter()
            .find(|s| s.name.starts_with("overwrite"))
            .expect("condition");
        assert_eq!(cond.name, "overwrite area2");
        assert_eq!(g.findings("a", Class::CrossSource), 0);
        assert_eq!(g.findings("a", Class::Dangling), 0);
        assert!(g.pk.tables.count(Class::Valid) >= 6);
    }
}

#[test]
fn standalones_keep_their_own_groups_after_an_addon_appends() {
    let w = World::new("standalones", true);
    let built = w.combine(&[&w.kings, &w.redux]);
    let a = w.addon("a", &newbie(), &newbie_tables());
    let g = over(&w, &built, &[&a]);
    // Each standalone's animal still reaches its own groups.
    let h = g.character("Hadro");
    assert_eq!(g.spawns(h), ["32"]);
    assert_eq!(g.packs(h), vec![("41".into(), vec!["31".into()])]);
    let i = g.character("Iguana");
    assert_eq!(g.spawns(i), ["62"]);
    assert_eq!(g.packs(i), vec![("71".into(), vec!["62".into()])]);
    // Their `tropgroup 0` is their own group (C5-B): the base's is the first
    // group, each standalone's follows it, the add-on's come after.
    assert_eq!(g.trophies(h), [Some("51".into())]);
    assert_eq!(g.trophies(i), [Some("81".into())]);
    assert_eq!(g.trophies(g.character("Raptor")), [Some("5".into())]);
    assert_eq!(g.engine_spots("Hadro"), [51]);
    assert_eq!(g.engine_spots("Iguana"), [81]);
    assert!(g.trophies(g.character("Newbie"))[0].is_some());
}

#[test]
fn an_addon_changing_a_base_spawn_group_replaces_it_for_everyone() {
    let w = World::new("modify", true);
    let built = w.combine(&[&w.kings]);
    // The base's spawn group 1 becomes 44 in this add-on.
    let a = w.addon(
        "a",
        &ch("Newbie", "newbie.car", 15, &spawn_link(1)),
        &tables(&[3, 44], &[(3, 1)], Some(&[5][..])),
    );
    let g = over(&w, &built, &[&a]);
    assert_eq!(
        g.spawn_marks(),
        ["3", "44", "31", "32"],
        "replaced in place"
    );
    assert_eq!(g.spawns(g.character("Newbie")), ["44"]);
    // The base's Raptor and its pack group (group 1) follow the change.
    assert_eq!(
        g.packs(g.character("Raptor")),
        vec![("3".into(), vec!["44".into()])]
    );
    // The standalone's own groups did not move.
    assert_eq!(g.spawns(g.character("Hadro")), ["32"]);
    assert!(g.pk.merged.conflicts.is_empty());
    // Said in the build notes: who, which kind of group, where.
    assert!(
        g.pk.notes.iter().any(|n| n.contains(
            "`a` replaces the base game's spawngroup 1 (source index 1, destination index 1)"
        )),
        "{:?}",
        g.pk.notes
    );
}

#[test]
fn two_addons_changing_one_group_conflict_and_the_later_wins() {
    let w = World::new("conflict", true);
    let built = w.combine(&[&w.kings]);
    let mk = |n: &str, v: i32| {
        w.addon(
            n,
            &ch("Newbie", "newbie.car", 15, &spawn_link(0)),
            &tables(&[v, 4], &[(3, 1)], Some(&[5][..])),
        )
    };
    let (a, b) = (mk("a", 11), mk("b", 22));
    let g = over(&w, &built, &[&a, &b]);
    assert_eq!(g.spawn_marks()[0], "22");
    let c =
        g.pk.merged
            .conflicts
            .iter()
            .find(|c| c.section == "spawntable")
            .expect("conflict");
    assert_eq!((c.what.as_str(), c.mods.len()), ("#0", 2));
    // The other order: the other wins.
    let g = over(&w, &built, &[&b, &a]);
    assert_eq!(g.spawn_marks()[0], "11");
    // Two add-ons making the same change do not conflict.
    let (a2, a3) = (mk("a2", 11), mk("a3", 11));
    let g = over(&w, &built, &[&a2, &a3]);
    assert!(g
        .pk
        .merged
        .conflicts
        .iter()
        .all(|c| c.section != "spawntable"));
}

#[test]
fn two_addons_introducing_different_group_zero_stay_apart() {
    // A base with no trophy table: each add-on's trophy group 0 is its own.
    let w = World::new("group-zero", false);
    let built = w.combine(&[&w.kings]);
    let mk = |n: &str, ch_name: &str, spot: i32| {
        w.addon(
            n,
            &ch(ch_name, "newbie.car", 15, " tropgroup = 0\n"),
            &tables(&[3, 4], &[(3, 1)], Some(&[spot][..])),
        )
    };
    let (a, b) = (mk("a", "Alpha", 71), mk("b", "Beta", 72));
    let g = over(&w, &built, &[&a, &b]);
    assert_eq!(g.trophies(g.character("Alpha")), [Some("71".into())]);
    assert_eq!(g.trophies(g.character("Beta")), [Some("72".into())]);
    // Neither is group 0, which is the standalone's own (C5-B).
    let alpha = g
        .character("Alpha")
        .get(&["tropgroup"])
        .expect("link")
        .trim()
        .to_string();
    assert_ne!(alpha, "0");
    assert_eq!(g.trophies(g.character("Hadro")), [Some("51".into())]);
    assert_eq!(g.engine_spots("Hadro"), [51]);
    assert_eq!(g.engine_spots("Alpha"), [71]);
    assert_eq!(g.engine_spots("Beta"), [72]);
    assert_eq!(g.findings("a", Class::CrossSource), 0);
    assert_eq!(g.findings("b", Class::CrossSource), 0);
    // The same add-ons the other way round.
    let g = over(&w, &built, &[&b, &a]);
    assert_eq!(g.trophies(g.character("Alpha")), [Some("71".into())]);
    assert_eq!(g.trophies(g.character("Beta")), [Some("72".into())]);
}

#[test]
fn a_context_only_character_and_its_conditions_follow_the_new_groups() {
    let w = World::new("context", true);
    let built = w.combine(&[&w.kings]);
    // AI 0 at the top, an animal only under a condition (VM-BASILO-78).
    let body = format!(
        "overwrite area3 {{\n ai = 15\n{}{}}}\n",
        spawn_link(2),
        pack_link(1)
    );
    let a = w.addon("a", &ch("Ghost", "other.car", 0, &body), &newbie_tables());
    let g = over(&w, &built, &[&a]);
    let gh = g.character("Ghost");
    assert_eq!(gh.get(&["ai"]), Some("0"));
    assert_eq!(g.spawns(gh), ["77"]);
    assert_eq!(g.packs(gh), vec![("9".into(), vec!["77".into()])]);
    assert_eq!(g.findings("a", Class::CrossSource), 0);
}

#[test]
fn a_link_to_a_group_its_game_lacks_is_omitted_not_aliased() {
    let w = World::new("dangling", true);
    let built = w.combine(&[&w.kings, &w.redux]);
    // Its game has two spawn groups; combined number 4 is Redux's.
    let a = w.addon(
        "a",
        &ch(
            "Newbie",
            "newbie.car",
            15,
            &format!("{}{}", spawn_link(0), spawn_link(4)),
        ),
        &base_tables(true),
    );
    let g = over(&w, &built, &[&a]);
    let n = g.character("Newbie");
    assert_eq!(
        g.spawns(n),
        ["3"],
        "the missing link is gone, not Redux's group"
    );
    assert_eq!(g.findings("a", Class::Dangling), 1);
    assert!(g
        .pk
        .notes
        .iter()
        .any(|n| n.contains("`a`") && n.contains("point at no group")));
    // And never a cross-source finding for it.
    assert_eq!(g.findings("a", Class::CrossSource), 0);
}

#[test]
fn an_addon_without_tables_reads_its_numbers_as_the_bases() {
    let w = World::new("ambiguous", true);
    let built = w.combine(&[&w.kings]);
    // An add-on whose `_RES.TXT` has no tables: its numbers are the base's.
    let d = w.root.join("loose");
    write(
        &d,
        &[(
            "HUNTDAT/_RES.TXT",
            res(&ch("Odd", "other.car", 15, &spawn_link(0)), "").as_bytes(),
        )],
    );
    let g = over(&w, &built, &[&d]);
    // Its own game has no spawn table, so number 0 is the base's: valid.
    assert_eq!(g.spawns(g.character("Odd")), ["3"]);
    assert_eq!(g.findings("loose", Class::CrossSource), 0);
}

#[test]
fn the_link_kinds_are_the_three_group_links() {
    assert_eq!(Link::Spawn.word(), "spawninfo spawngroup");
    assert_eq!(Link::Pack.word(), "packinfo group");
    assert_eq!(Link::Trophy.word(), "tropgroup");
}

#[test]
fn a_new_trophy_table_is_written_before_the_characters_that_name_it() {
    // The base has no trophy table: the add-on's makes one. The engine binds
    // `tropgroup` to the groups read so far, so it must precede the
    // characters (C5-D).
    let w = World::new("trophy-order", false);
    let a = w.addon(
        "a",
        &ch("Alpha", "newbie.car", 15, " tropgroup = 0\n"),
        &tables(&[3, 4], &[(3, 1)], Some(&[71][..])),
    );
    let g = over_base(&w, &[&a]);
    let t = g.section_at("trophytable").expect("trophy table");
    assert!(t < g.section_at("characters").expect("characters"));
    assert_eq!(
        g.res
            .sections
            .iter()
            .filter(|s| s.name == "trophytable")
            .count(),
        1
    );
    assert_eq!(g.engine_spots("Alpha"), [71]);
}

#[test]
fn a_base_with_a_trophy_table_keeps_it_in_place_and_appends() {
    let w = World::new("trophy-existing", true);
    let order = |g: &Game| {
        g.res
            .sections
            .iter()
            .map(|s| s.name.to_ascii_lowercase())
            .collect::<Vec<_>>()
    };
    let a = w.addon(
        "a",
        &ch("Alpha", "newbie.car", 15, " tropgroup = 1\n"),
        &tables(&[3, 4], &[(3, 1)], Some(&[5, 72][..])),
    );
    let g = over_base(&w, &[&a]);
    let base_order = order(&finish(
        c2_mods::build(std::slice::from_ref(&w.base), Vec::new()).expect("base"),
    ));
    assert_eq!(order(&g), base_order, "no section is added or moved");
    assert_eq!(g.engine_spots("Alpha"), [72]);
    assert_eq!(g.engine_spots("Raptor"), [5]);
}
