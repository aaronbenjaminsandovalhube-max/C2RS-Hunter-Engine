//! P5 menu identity (docs/SPECIES-VARIANTS.md F5, R7): synthetic data
//! shaped like the real sources, never their files.

use c2_formats::mee::MenuIdentity;
use c2_formats::res_txt::ResTxt;

use super::super::packed::{pack, Mapping};
use super::super::{discover, Registry, Source};
use super::*;

fn parse(text: &str) -> ResTxt {
    ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"))
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn reg(id: &str, res: &ResTxt, menu: &[String]) -> Registry {
    discover(&Source {
        id,
        res,
        menu,
        areas: &[1, 2],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"))
}

const TABLES: &str = "spawntable {\nspawngroup {\n spawnmax = 3\n}\n}\n\
packtable {\npackgroup {\n packmin = 1\n packmax = 3\n spawninfo{\n spawngroup = 0\n spawnratio = 1\n }\n}\n}\n";

/// Genesis-like characters under `prefix` (`""` for the base), their
/// `callNo` `slot`: two Stegosaurus sexes and a Troodon whose `callNo` is
/// the Stegosaurus slot, spawned by its own night rule on map 1.
fn genesis_chars(prefix: &str, slot: usize, suffix: &str) -> String {
    format!(
        "{{\n name = 'Stegosaurus (F){suffix}'\n file = '{prefix}models/stego_f.car'\n ai = 10\n callNo = {slot}\n\
packinfo{{\n group = 0\n ratio = 0.75\n}}\n}}\n\
{{\n name = 'Stegosaurus (M){suffix}'\n file = '{prefix}models/stego_m.car'\n ai = 10\n callNo = {slot}\n\
packinfo{{\n group = 0\n ratio = 0.25\n}}\n}}\n\
{{\n name = 'Troodon{suffix}'\n file = '{prefix}models/troodon.car'\n ai = 13\n callNo = {slot}\n\
overwrite area1 time2 {{\npackinfo{{\n group = 0\n ratio = 1\n}}\n}}\n}}\n"
    )
}

fn genesis() -> ResTxt {
    parse(&format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}}}\n",
        genesis_chars("", 0, "")
    ))
}

fn by_name<'a>(r: &'a Resolution, name: &str) -> &'a Resolved {
    r.entries
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no {name} in {r:#?}"))
}

fn menu_slot_of(res: &ResTxt, i: usize) -> Option<&str> {
    res.section("characters")
        .and_then(|s| s.blocks.get(i))
        .and_then(|b| b.get(&["menuSlot"]))
}

#[test]
fn genesis_troodon_is_unselectable_and_stegosaurus_keeps_its_slot() {
    let mut res = genesis();
    let menu = names(&["Stegosaurus"]);
    let r = reg("base", &res, &menu);
    let (p, notes) = pack(&[(&r, Mapping::Prefix(None))], &res);
    assert!(notes.is_empty(), "{notes:?}");
    let got = resolve(&p, &[&r], &[], &res, &menu, &[]);
    for s in ["Stegosaurus (F)", "Stegosaurus (M)"] {
        let e = by_name(&got, s);
        assert_eq!(e.identity, Identity::Selectable { slot: 0 });
        assert_eq!(e.write, None, "{s}: already slot 0");
    }
    let t = by_name(&got, "Troodon");
    assert_eq!(t.today, Some(MenuIdentity::Slot(0)), "F5 today");
    assert_eq!(t.identity, Identity::Unselectable);
    assert_eq!(t.write, Some(-2));
    assert_eq!(got.counts(), [2, 0, 1, 0, 0]);
    assert!(
        got.report().contains("changed #3 'Troodon'"),
        "{}",
        got.report()
    );

    // Only Troodon's menuSlot is written; nothing else changes.
    let before = res.clone();
    assert_eq!(got.apply(&mut res), 1);
    assert_eq!(menu_slot_of(&res, 3), Some("-2"));
    let (a, b) = (
        before.section("characters").map(|s| &s.blocks),
        res.section("characters").map(|s| &s.blocks),
    );
    let (a, b) = (a.unwrap_or_else(|| panic!()), b.unwrap_or_else(|| panic!()));
    for i in 0..3 {
        assert_eq!(a[i], b[i], "character {i} unchanged");
    }
    assert_eq!(a[3].subs, b[3].subs, "Troodon's own rules kept");
    assert_eq!(b[3].get(&["callNo"]), Some("0"), "still answers its call");

    // Resolved again, nothing more changes (idempotent).
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &res);
    let again = resolve(&p, &[&r], &[], &res, &menu, &[]);
    assert_eq!(again.writes().count(), 0);
    assert_eq!(by_name(&again, "Troodon").identity, Identity::Unselectable);
}

#[test]
fn a_combined_genesis_troodon_is_unselectable_under_its_renumbered_slot() {
    // A base with two menu animals, then Genesis combined after it: the
    // combine renumbers its callNo to slot 2 and prefixes its files.
    let base_chars = "{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'raptor.car'\n ai = 10\n callNo = 0\n menuSlot = 0\n}\n\
{\n name = 'Rex'\n file = 'rex.car'\n ai = 11\n callNo = 1\n menuSlot = 1\n}\n";
    let base = parse(&format!("{TABLES}characters {{\n{base_chars}}}\n"));
    let combined = parse(&format!(
        "{TABLES}characters {{\n{base_chars}{}}}\n",
        genesis_chars("mods/genesis/", 2, " (genesis)")
    ));
    let base_menu = names(&["Raptor", "Rex"]);
    let menu = names(&["Raptor", "Rex", "Stegosaurus (genesis)"]);
    let rb = reg("base", &base, &base_menu);
    let rg = reg("genesis", &genesis(), &names(&["Stegosaurus"]));
    let (p, notes) = pack(
        &[
            (&rb, Mapping::Prefix(None)),
            (&rg, Mapping::Prefix(Some("mods/genesis"))),
        ],
        &combined,
    );
    assert!(notes.is_empty(), "{notes:?}");
    let got = resolve(&p, &[&rb, &rg], &[], &combined, &menu, &[]);
    assert_eq!(
        by_name(&got, "Raptor").identity,
        Identity::Selectable { slot: 0 }
    );
    assert_eq!(
        by_name(&got, "Stegosaurus (M) (genesis)").identity,
        Identity::Selectable { slot: 2 }
    );
    let t = by_name(&got, "Troodon (genesis)");
    assert_eq!(t.today, Some(MenuIdentity::Slot(2)));
    assert_eq!(
        (t.identity.clone(), t.write),
        (Identity::Unselectable, Some(-2))
    );
    assert_eq!(got.writes().collect::<Vec<_>>(), [(5, -2)]);
}

#[test]
fn identities_the_registry_cannot_decide_are_kept() {
    // Troodon's slot written explicitly (as the merge does by menu name):
    // not from its own callNo, so unresolved; and a huntable no registry
    // source has.
    let text = format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}\
{{\n name = 'Stranger'\n file = 'other/stranger.car'\n ai = 12\n callNo = 0\n}}\n}}\n",
        genesis_chars("", 0, "").replace(
            "ai = 13\n callNo = 0",
            "ai = 13\n callNo = 0\n menuSlot = 0"
        )
    );
    let res = parse(&text);
    let menu = names(&["Stegosaurus"]);
    let own = genesis();
    let r = reg("base", &own, &menu);
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &res);
    let got = resolve(&p, &[&r], &[], &res, &menu, &[]);
    assert_eq!(
        by_name(&got, "Troodon").identity,
        Identity::Unresolved(Unresolved::UnboundSlot { slot: 0 })
    );
    let s = by_name(&got, "Stranger");
    assert_eq!(s.identity, Identity::Unresolved(Unresolved::NoSource));
    assert_eq!(got.writes().count(), 0, "today's identities kept");

    // An original-engine source: callNo is not only a call there.
    let mut plain = genesis();
    plain
        .sections
        .retain(|s| s.name.eq_ignore_ascii_case("characters"));
    for b in plain.sections[0].blocks.iter_mut() {
        b.subs.clear();
    }
    let r = reg("base", &plain, &menu);
    assert!(!r.dialect);
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &plain);
    let got = resolve(&p, &[&r], &[], &plain, &menu, &[]);
    assert!(matches!(
        by_name(&got, "Troodon").identity,
        Identity::Unresolved(Unresolved::UnboundSlot { slot: 0 })
    ));
}

#[test]
fn hidden_and_left_out_animals_are_disabled() {
    let own = genesis();
    let menu = names(&["Stegosaurus"]);
    let r = reg("base", &own, &menu);
    // The built game lacks the male (left out by the recipe).
    let mut built = genesis();
    built.sections.iter_mut().for_each(|s| {
        if s.name.eq_ignore_ascii_case("characters") {
            s.blocks.remove(2);
        }
    });
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &built);
    let got = resolve(&p, &[&r], &[], &built, &menu, &names(&["stegosaurus"]));
    assert_eq!(
        by_name(&got, "Stegosaurus (F)").identity,
        Identity::Disabled(Disabled::Hidden { slot: 0 })
    );
    let m = by_name(&got, "Stegosaurus (M)");
    assert_eq!(m.identity, Identity::Disabled(Disabled::LeftOut));
    assert_eq!((m.index, m.today, m.write), (None, None, None));
    // Troodon still resolves (its own source binds it to no slot).
    assert_eq!(by_name(&got, "Troodon").identity, Identity::Unselectable);
    let report = got.report();
    assert!(report.contains("hidden by the instance"), "{report}");
    assert!(report.contains("not in the built game"), "{report}");
}

#[test]
fn a_game_without_reused_call_numbers_changes_nothing() {
    // Two menu species and a roamer: every identity already agrees.
    let text = format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n\
{{\n name = 'Aerosteon'\n file = 'a.car'\n ai = 10\n callNo = 0\n}}\n\
{{\n name = 'Aerosteon'\n file = 'albino/a.car'\n ai = 10\n callNo = 0\n\
overwrite char0 {{\n radar = TRUE\n}}\n}}\n\
{{\n name = 'Carnotaurus'\n file = 'c.car'\n ai = 25\n callNo = -1\n\
spawninfo{{\n spawngroup = 0\n spawnratio = 1\n}}\n}}\n}}\n"
    );
    let mut res = parse(&text);
    let menu = names(&["Aerosteon"]);
    let r = reg("base", &res, &menu);
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &res);
    let got = resolve(&p, &[&r], &[], &res, &menu, &[]);
    assert_eq!(got.counts(), [2, 1, 0, 0, 0]);
    let before = res.clone();
    assert_eq!(got.apply(&mut res), 0);
    assert_eq!(res, before);
}

#[test]
fn an_add_on_character_a_later_add_on_replaced_is_reported() {
    let own = genesis();
    let menu = names(&["Stegosaurus"]);
    let r = reg("first-addon", &own, &menu);
    let mut built = genesis();
    built.sections.iter_mut().for_each(|s| {
        if s.name.eq_ignore_ascii_case("characters") {
            s.blocks.truncate(3);
        }
    });
    let troodon = r
        .characters
        .iter()
        .find(|c| c.name == "Troodon")
        .map(|c| c.id.clone())
        .unwrap_or_else(|| panic!("no Troodon"));
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &built);
    let replaced = [(
        "first-addon".to_string(),
        troodon,
        "second-addon".to_string(),
    )];
    let got = resolve(&p, &[&r], &replaced, &built, &menu, &[]);
    let t = by_name(&got, "Troodon");
    assert_eq!(
        t.identity,
        Identity::Disabled(Disabled::Superseded {
            by: "second-addon".into()
        })
    );
    assert!(got
        .report()
        .contains("replaced by the later add-on 'second-addon'"));
}

#[test]
fn the_recipes_corrections_win_and_are_reported() {
    use super::super::settings::{IdentityChoice, MenuChoice};
    let mut res = genesis();
    let menu = names(&["Stegosaurus"]);
    let r = reg("base", &res, &menu);
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &res);
    let choice = |v: &str, menu: MenuChoice| IdentityChoice {
        variant: v.into(),
        menu,
    };
    // Troodon picked with Stegosaurus after all; the male a roamer.
    let mut got = resolve(&p, &[&r], &[], &res, &menu, &[]);
    let notes = got.choose(
        &p,
        &[
            choice(
                "base:models/troodon.car",
                MenuChoice::With("base:menu:stegosaurus".into()),
            ),
            choice("base:models/stego_m.car", MenuChoice::Roaming),
            choice("base:models/nothing.car", MenuChoice::Unselectable),
            choice(
                "base:models/stego_f.car",
                MenuChoice::With("base:menu:nothing".into()),
            ),
        ],
    );
    assert_eq!(notes.len(), 2, "{notes:?}");
    let t = by_name(&got, "Troodon");
    assert_eq!(t.identity, Identity::Selectable { slot: 0 });
    assert_eq!(t.write, None, "today's slot 0 kept: no -2 written");
    assert!(t.by_user);
    let m = by_name(&got, "Stegosaurus (M)");
    assert_eq!((m.identity.clone(), m.write), (Identity::Roaming, Some(-1)));
    let f = by_name(&got, "Stegosaurus (F)");
    assert!(!f.by_user, "an unknown species changes nothing");
    assert!(
        got.report().contains("[chosen by the recipe]"),
        "{}",
        got.report()
    );
    got.apply(&mut res);
    assert_eq!(menu_slot_of(&res, 2), Some("-1"));
    assert_eq!(menu_slot_of(&res, 3), None);
}

#[test]
fn ambient_and_aquatic_animals_never_get_a_menu_identity() {
    // A dialect game whose ambient and fish reuse Stegosaurus's call
    // number: a huntable would be made unselectable; these are left alone.
    let mut res = parse(
        "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
         {\n name = 'Stegosaurus'\n file = 'stego.car'\n ai = 10\n callNo = 0\n\
          spawninfo {\n  spawngroup = 0\n  spawnratio = 1\n }\n}\n\
         {\n name = 'Moschops'\n file = 'mosh.car'\n ai = 1\n callNo = 0\n}\n\
         {\n name = 'Fish'\n file = 'fish.car'\n ai = 31\n callNo = 0\n}\n}\n\
         spawntable {\n spawngroup {\n  spawnmax = 2\n }\n}\n",
    );
    let menu = names(&["Stegosaurus"]);
    let r = reg("base", &res, &menu);
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &res);
    let wild: Vec<_> = p.sources[0]
        .species
        .iter()
        .filter_map(|s| s.wild.map(|w| (s.id.0.clone(), w)))
        .collect();
    assert_eq!(wild.len(), 2, "{wild:?}");
    let got = resolve(&p, &[&r], &[], &res, &menu, &[]);
    assert!(got
        .entries
        .iter()
        .all(|e| e.name != "Moschops" && e.name != "Fish"));
    assert_eq!(got.apply(&mut res), 0);
    assert_eq!(menu_slot_of(&res, 2), None);
    assert_eq!(menu_slot_of(&res, 3), None);
}
