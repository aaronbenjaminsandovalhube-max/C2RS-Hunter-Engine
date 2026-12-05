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
    // Two answers could not apply. The roaming answer departs from the
    // slot the source declares for the male: no note here, the entry
    // keeps the declared slot (reported once by the registry).
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_eq!(
        got.overrides(),
        [("base:models/stego_m.car".to_string(), 0)],
        "only the answer against the source's slot"
    );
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

/// A category menu (Fallen Kings shape): the menu names a class no
/// character is called, animals join it through `overwrite charN {
/// radar = TRUE }` with `callNo = -5`.
#[test]
fn category_menu_entries_are_source_declared_identity_only() {
    let animal = |name: &str, mark: &str| {
        format!("{{\n name = '{name}'\n file = 'a/{name}.car'\n ai = 12\n callNo = -5\n{mark}}}\n")
    };
    let text = format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}{}{}}}\n",
        animal("Alpha", "overwrite char0 {\n radar = TRUE\n}\n"),
        animal("Beta", "overwrite char1 {\n radar = TRUE\n}\n"),
        animal("Gamma", ""),
    );
    let res = parse(&text);
    let menu = names(&["Large Carnivores", "Small Herbivores"]);
    let r = reg("base", &res, &menu);
    // No menu species binds by name, and no animal is grouped with another.
    assert!(r
        .species
        .iter()
        .all(|s| matches!(s.kind, crate::species::Kind::Roaming)));
    assert_eq!(
        r.species.iter().filter(|s| s.category == Some(0)).count(),
        1
    );
    assert_eq!(
        r.species.iter().filter(|s| s.category == Some(1)).count(),
        1
    );
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &res);
    let got = resolve(&p, &[&r], &[], &res, &menu, &[]);
    assert_eq!(
        by_name(&got, "Alpha").identity,
        Identity::Selectable { slot: 0 }
    );
    assert_eq!(
        by_name(&got, "Beta").identity,
        Identity::Selectable { slot: 1 }
    );
    // Gamma is marked by no slot: it roams.
    assert_eq!(by_name(&got, "Gamma").identity, Identity::Roaming);
    assert_eq!(got.writes().count(), 0, "the source's binding is kept");
    // The registry agrees with the engine's reading for every character.
    let blocks = &res.section("characters").unwrap().blocks;
    for e in &got.entries {
        if let (Identity::Selectable { slot }, Some(i)) = (&e.identity, e.index) {
            let engine = c2_formats::mee::menu_slot(Some(&blocks[i]), &blocks[i]);
            assert_eq!(engine, Some(*slot));
        }
    }
}

/// The other way into a category: only a `charN` condition names the slot
/// (no radar mark, `menuSlot` or `callNo`).
#[test]
fn a_condition_only_category_animal_agrees_with_the_engines_reading() {
    let animal = |name: &str, n: usize| {
        format!(
            "{{\n name = '{name}'\n file = 'a/{name}.car'\n ai = 12\n\
             overwrite char{n} {{\n health = 5\n}}\n}}\n"
        )
    };
    let text = format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}{}}}\n",
        animal("Alpha", 0),
        animal("Beta", 1),
    );
    let res = parse(&text);
    let menu = names(&["Large Carnivores", "Small Herbivores"]);
    let r = reg("base", &res, &menu);
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &res);
    let got = resolve(&p, &[&r], &[], &res, &menu, &[]);
    let blocks = &res.section("characters").unwrap().blocks;
    for (name, slot) in [("Alpha", 0), ("Beta", 1)] {
        let e = by_name(&got, name);
        assert_eq!(e.identity, Identity::Selectable { slot }, "{name}");
        let i = e.index.unwrap();
        let engine = c2_formats::mee::menu_slot(Some(&blocks[i]), &blocks[i]);
        assert_eq!(engine, Some(slot), "{name}");
    }
}

// --- Category identity across combined builds (VM-CATEGORY-MERGE) --------

/// A category source for the combine tests: its own menu, and for each
/// animal the category slot its `radar` mark names in the source (`src`)
/// and in the combined game (`comb`, after the combine renumbered it).
struct Cat {
    id: &'static str,
    menu: Vec<String>,
    src: Vec<(&'static str, Option<usize>)>,
    comb: Vec<(&'static str, Option<usize>)>,
}

fn cat_animals(prefix: &str, suffix: &str, marks: &[(&str, Option<usize>)]) -> String {
    marks
        .iter()
        .map(|(name, mark)| {
            let overwrite = mark.map_or(String::new(), |k| {
                format!("overwrite char{k} {{\n radar = TRUE\n}}\n")
            });
            format!(
                "{{\n name = '{name}{suffix}'\n file = '{prefix}a/{name}.car'\n ai = 12\n \
                 callNo = -5\n{overwrite}}}\n"
            )
        })
        .collect()
}

const BASE_CHARS: &str = "{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'raptor.car'\n ai = 10\n callNo = 0\n menuSlot = 0\n}\n\
{\n name = 'Rex'\n file = 'rex.car'\n ai = 11\n callNo = 1\n menuSlot = 1\n}\n";

/// The packed registry and resolution of the base game plus `cats` as
/// standalones, in that order.
struct Combined {
    base: Registry,
    cats: Vec<Registry>,
    packed: super::super::packed::Packed,
    res: ResTxt,
    menu: Vec<String>,
    got: Resolution,
}

fn combine(cats: &[Cat]) -> Combined {
    let base = parse(&format!("{TABLES}characters {{\n{BASE_CHARS}}}\n"));
    let base_menu = names(&["Raptor", "Rex"]);
    let mut regs = vec![reg("base", &base, &base_menu)];
    let mut text = BASE_CHARS.to_string();
    let mut menu = base_menu;
    for c in cats {
        let own = parse(&format!(
            "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}}}\n",
            cat_animals("", "", &c.src)
        ));
        regs.push(reg(c.id, &own, &c.menu));
        let prefix = format!("mods/{}/", c.id);
        text.push_str(&cat_animals(&prefix, &format!(" ({})", c.id), &c.comb));
        menu.extend(c.menu.iter().cloned());
    }
    let res = parse(&format!("{TABLES}characters {{\n{text}}}\n"));
    let prefixes: Vec<String> = cats.iter().map(|c| format!("mods/{}", c.id)).collect();
    let mut sources = vec![(&regs[0], Mapping::Prefix(None))];
    for (r, p) in regs[1..].iter().zip(&prefixes) {
        sources.push((r, Mapping::Prefix(Some(p))));
    }
    let (p, notes) = pack(&sources, &res);
    assert!(notes.is_empty(), "{notes:?}");
    let all: Vec<&Registry> = regs.iter().collect();
    let got = resolve(&p, &all, &[], &res, &menu, &[]);
    let cats = regs.split_off(1);
    Combined {
        base: regs.remove(0),
        cats,
        packed: p,
        res,
        menu,
        got,
    }
}

impl Combined {
    /// Resolved again against `menu` (the combined hunt menu as written).
    fn resolve_against(&self, menu: &[String]) -> Resolution {
        let mut all: Vec<&Registry> = vec![&self.base];
        all.extend(self.cats.iter());
        resolve(&self.packed, &all, &[], &self.res, menu, &[])
    }
}

fn fk(src: &[(&'static str, Option<usize>)], comb: &[(&'static str, Option<usize>)]) -> Cat {
    Cat {
        id: "fk",
        menu: names(&["Large Carnivores", "Small Herbivores"]),
        src: src.to_vec(),
        comb: comb.to_vec(),
    }
}

/// The menu entry's name `e` is selected by, if any.
fn picked_by<'a>(c: &'a Combined, name: &str) -> Option<&'a str> {
    match by_name(&c.got, name).identity {
        Identity::Selectable { slot } => c.menu.get(slot).map(String::as_str),
        _ => None,
    }
}

#[test]
fn category_a_standalone_bindings_resolve() {
    let marks = [
        ("Alpha", Some(0)),
        ("Delta", Some(0)),
        ("Beta", Some(1)),
        ("Gamma", None),
    ];
    let res = parse(&format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}}}\n",
        cat_animals("", "", &marks)
    ));
    let menu = names(&["Large Carnivores", "Small Herbivores"]);
    let r = reg("fk", &res, &menu);
    let (p, _) = pack(&[(&r, Mapping::Prefix(None))], &res);
    let got = resolve(&p, &[&r], &[], &res, &menu, &[]);
    for (n, k) in [("Alpha", 0), ("Delta", 0), ("Beta", 1)] {
        assert_eq!(by_name(&got, n).identity, Identity::Selectable { slot: k });
    }
    assert_eq!(by_name(&got, "Gamma").identity, Identity::Roaming);
    assert_eq!(got.writes().count(), 0);
    // Distinct animals stay distinct species.
    assert_eq!(r.species.len(), 4);
}

#[test]
fn category_b_base_plus_a_category_mod_keeps_bindings() {
    let marks = [("Alpha", Some(0)), ("Beta", Some(1)), ("Gamma", None)];
    // The base takes slots 0-1: the mod's marks move to 2 and 3.
    let c = combine(&[fk(
        &marks,
        &[("Alpha", Some(2)), ("Beta", Some(3)), ("Gamma", None)],
    )]);
    assert_eq!(picked_by(&c, "Alpha (fk)"), Some("Large Carnivores"));
    assert_eq!(picked_by(&c, "Beta (fk)"), Some("Small Herbivores"));
    assert_eq!(by_name(&c.got, "Gamma (fk)").identity, Identity::Roaming);
    assert_eq!(c.got.writes().count(), 0, "nothing is rewritten");
    assert!(!c
        .got
        .entries
        .iter()
        .any(|e| matches!(e.identity, Identity::Unresolved(_))));
    // The source's own reading is unchanged by being combined.
    assert!(c.cats[0].species.iter().any(|s| s.category == Some(0)));
}

#[test]
fn category_c_two_sources_with_overlapping_source_slots() {
    let a_src = [("Alpha", Some(0)), ("Beta", Some(2))];
    let a = Cat {
        id: "aaa",
        menu: names(&["Large Carnivores", "Skipped", "Small Herbivores"]),
        src: a_src.to_vec(),
        // Reordered: this mod comes first, and its middle menu entry
        // exists in the combined menu (slot 3) but nothing marks it.
        comb: vec![("Alpha", Some(2)), ("Beta", Some(4))],
    };
    let b = Cat {
        id: "bbb",
        menu: names(&["Aquatic", "Giants"]),
        src: vec![("Alpha", Some(0)), ("Beta", Some(1))],
        comb: vec![("Alpha", Some(5)), ("Beta", Some(6))],
    };
    let c = combine(&[a, b]);
    // Both mods name an `Alpha` marked with their source slot 0.
    assert_eq!(picked_by(&c, "Alpha (aaa)"), Some("Large Carnivores"));
    assert_eq!(picked_by(&c, "Beta (aaa)"), Some("Small Herbivores"));
    assert_eq!(picked_by(&c, "Alpha (bbb)"), Some("Aquatic"));
    assert_eq!(picked_by(&c, "Beta (bbb)"), Some("Giants"));
    assert_eq!(c.got.writes().count(), 0);
    assert!(!c
        .got
        .entries
        .iter()
        .any(|e| matches!(e.identity, Identity::Unresolved(_))));
}

#[test]
fn category_d_overrides_are_compared_with_the_merged_binding() {
    use super::super::settings::{IdentityChoice, MenuChoice};
    let marks = [("Alpha", Some(0)), ("Beta", Some(1))];
    let c = combine(&[fk(&marks, &[("Alpha", Some(2)), ("Beta", Some(3))])]);
    let packed_of = |c: &Combined| {
        let mut regs: Vec<&Registry> = Vec::new();
        let base = parse(&format!("{TABLES}characters {{\n{BASE_CHARS}}}\n"));
        let rb = reg("base", &base, &names(&["Raptor", "Rex"]));
        regs.push(&rb);
        for r in &c.cats {
            regs.push(r);
        }
        let mut sources = vec![(regs[0], Mapping::Prefix(None))];
        sources.push((regs[1], Mapping::Prefix(Some("mods/fk"))));
        pack(&sources, &c.res).0
    };
    let p = packed_of(&c);
    let id = by_name(&c.got, "Alpha (fk)").variant.clone().unwrap().0;
    // No answer: no override is reported.
    assert!(c.got.overrides().is_empty());
    // A roaming answer departs from the declared category slot: kept as
    // answered, and the declared slot reported is the combined one (2).
    let mut got = c.got.clone();
    let notes = got.choose(
        &p,
        &[IdentityChoice {
            variant: id.clone(),
            menu: MenuChoice::Roaming,
        }],
    );
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(got.overrides(), [(id, 2)]);
    assert_eq!(by_name(&got, "Alpha (fk)").identity, Identity::Roaming);
    // The other animal keeps its source-declared binding, unreported.
    assert_eq!(
        by_name(&got, "Beta (fk)").identity,
        Identity::Selectable { slot: 3 }
    );
}

#[test]
fn category_e_species_menus_and_combined_genesis_are_unchanged() {
    // Genesis (species menu) combined beside a category mod: the species
    // keep their own consensus slot, the category animals theirs.
    let base_chars = BASE_CHARS;
    let marks = [("Alpha", Some(0))];
    let own = parse(&format!(
        "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}}}\n",
        cat_animals("", "", &marks)
    ));
    let combined = parse(&format!(
        "{TABLES}characters {{\n{base_chars}{}{}}}\n",
        genesis_chars("mods/genesis/", 2, " (genesis)"),
        cat_animals("mods/fk/", " (fk)", &[("Alpha", Some(3))]),
    ));
    let base = parse(&format!("{TABLES}characters {{\n{base_chars}}}\n"));
    let menu = names(&["Raptor", "Rex", "Stegosaurus (genesis)", "Large Carnivores"]);
    let rb = reg("base", &base, &names(&["Raptor", "Rex"]));
    let rg = reg("genesis", &genesis(), &names(&["Stegosaurus"]));
    let rf = reg("fk", &own, &names(&["Large Carnivores"]));
    let (p, notes) = pack(
        &[
            (&rb, Mapping::Prefix(None)),
            (&rg, Mapping::Prefix(Some("mods/genesis"))),
            (&rf, Mapping::Prefix(Some("mods/fk"))),
        ],
        &combined,
    );
    assert!(notes.is_empty(), "{notes:?}");
    let got = resolve(&p, &[&rb, &rg, &rf], &[], &combined, &menu, &[]);
    assert_eq!(
        by_name(&got, "Stegosaurus (M) (genesis)").identity,
        Identity::Selectable { slot: 2 }
    );
    assert_eq!(
        by_name(&got, "Troodon (genesis)").identity,
        Identity::Unselectable
    );
    assert_eq!(
        by_name(&got, "Alpha (fk)").identity,
        Identity::Selectable { slot: 3 }
    );
    // Source eligibility describes the mod as authored: the same whether
    // it is read alone or combined (its picked cells use its own slot).
    let alone = reg("fk", &own, &names(&["Large Carnivores"]));
    assert_eq!(
        alone.species.iter().map(|s| &s.morphs).collect::<Vec<_>>(),
        rf.species.iter().map(|s| &s.morphs).collect::<Vec<_>>()
    );
}

#[test]
fn category_f_resolving_never_changes_its_inputs() {
    let marks = [("Alpha", Some(0)), ("Beta", Some(1))];
    let c = combine(&[fk(&marks, &[("Alpha", Some(2)), ("Beta", Some(3))])]);
    let before = c.res.clone();
    let mut working = c.res.clone();
    assert_eq!(c.got.apply(&mut working), 0);
    assert_eq!(working, before, "no write when nothing differs");
    assert_eq!(c.res, before);
}

// --- Safeguards: unanimity, one destination, same menu name --------------

fn unresolved(c: &Combined, name: &str) -> bool {
    matches!(
        by_name(&c.got, name).identity,
        Identity::Unresolved(Unresolved::UnboundSlot { .. })
    )
}

#[test]
fn category_safeguard_member_that_disagrees_leaves_the_whole_slot_unresolved() {
    // Alpha and Delta both declare source slot 0, but Delta reads slot 3
    // in the combined game: no member can be trusted.
    let c = combine(&[fk(
        &[("Alpha", Some(0)), ("Delta", Some(0))],
        &[("Alpha", Some(2)), ("Delta", Some(3))],
    )]);
    assert!(unresolved(&c, "Alpha (fk)") && unresolved(&c, "Delta (fk)"));
    assert_eq!(c.got.writes().count(), 0, "today's identity is kept");
}

#[test]
fn category_safeguard_tie_and_a_single_wrong_member_are_not_decided_by_votes() {
    let tie = combine(&[fk(
        &[
            ("A1", Some(0)),
            ("A2", Some(0)),
            ("A3", Some(0)),
            ("A4", Some(0)),
        ],
        &[
            ("A1", Some(2)),
            ("A2", Some(2)),
            ("A3", Some(3)),
            ("A4", Some(3)),
        ],
    )]);
    for n in ["A1", "A2", "A3", "A4"] {
        assert!(unresolved(&tie, &format!("{n} (fk)")), "{n}");
    }
    // Three agree, one reads another slot: the majority no longer wins.
    let odd = combine(&[fk(
        &[
            ("A1", Some(0)),
            ("A2", Some(0)),
            ("A3", Some(0)),
            ("A4", Some(0)),
        ],
        &[
            ("A1", Some(2)),
            ("A2", Some(2)),
            ("A3", Some(2)),
            ("A4", Some(3)),
        ],
    )]);
    for n in ["A1", "A2", "A3", "A4"] {
        assert!(unresolved(&odd, &format!("{n} (fk)")), "{n}");
    }
}

#[test]
fn category_safeguard_two_source_slots_at_one_combined_slot_are_both_unresolved() {
    let c = combine(&[fk(
        &[("Alpha", Some(0)), ("Beta", Some(1))],
        &[("Alpha", Some(2)), ("Beta", Some(2))],
    )]);
    assert!(unresolved(&c, "Alpha (fk)") && unresolved(&c, "Beta (fk)"));
}

#[test]
fn category_safeguard_different_menu_name_at_the_destination_leaves_it_unresolved() {
    let marks = [("Alpha", Some(0)), ("Beta", Some(1))];
    let c = combine(&[fk(&marks, &[("Alpha", Some(2)), ("Beta", Some(3))])]);
    assert!(!unresolved(&c, "Alpha (fk)"));
    // The combine renamed the entry (a clash with a character name).
    let renamed = names(&["Raptor", "Rex", "Large Carnivores (fk)", "Small Herbivores"]);
    let got = c.resolve_against(&renamed);
    assert!(matches!(
        by_name(&got, "Alpha (fk)").identity,
        Identity::Unresolved(Unresolved::UnboundSlot { slot: 2 })
    ));
    assert_eq!(
        by_name(&got, "Beta (fk)").identity,
        Identity::Selectable { slot: 3 },
        "the other entry is unaffected"
    );
    // A menu too short to have the entry.
    let short = c.resolve_against(&names(&["Raptor", "Rex"]));
    assert!(matches!(
        by_name(&short, "Alpha (fk)").identity,
        Identity::Unresolved(_)
    ));
    // Names compare as the registry canonicalises them.
    let spaced = names(&["Raptor", "Rex", "  'LARGE carnivores' ", "Small Herbivores"]);
    assert_eq!(
        by_name(&c.resolve_against(&spaced), "Alpha (fk)").identity,
        Identity::Selectable { slot: 2 }
    );
}

#[test]
fn category_safeguard_placement_into_a_category_species_takes_the_merged_slot() {
    let marks = [("Alpha", Some(0)), ("Beta", Some(1)), ("Gamma", None)];
    let c = combine(&[fk(
        &marks,
        &[("Alpha", Some(2)), ("Beta", Some(3)), ("Gamma", None)],
    )]);
    let species = |name: &str| {
        c.packed
            .sources
            .iter()
            .flat_map(|s| &s.species)
            .find(|s| s.name.starts_with(name))
            .map(|s| s.id.clone())
            .unwrap_or_else(|| panic!("no species {name}"))
    };
    let gamma = by_name(&c.got, "Gamma (fk)").variant.clone().unwrap();
    let mut got = c.got.clone();
    let notes = got.follow(&c.packed, &[(gamma, vec![species("Alpha")])]);
    assert!(notes.is_empty(), "{notes:?}");
    let g = by_name(&got, "Gamma (fk)");
    assert_eq!(
        g.identity,
        Identity::Selectable { slot: 2 },
        "not the source's 0"
    );
    assert_eq!(g.write, Some(2));
    // Into a species that stayed unresolved: its own identity is kept.
    let bad = combine(&[fk(
        &[("Alpha", Some(0)), ("Delta", Some(0)), ("Gamma", None)],
        &[("Alpha", Some(2)), ("Delta", Some(3)), ("Gamma", None)],
    )]);
    let gamma = by_name(&bad.got, "Gamma (fk)").variant.clone().unwrap();
    let target = bad
        .packed
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|s| s.name.starts_with("Alpha"))
        .map(|s| s.id.clone())
        .unwrap();
    let mut got = bad.got.clone();
    let notes = got.follow(&bad.packed, &[(gamma, vec![target])]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(by_name(&got, "Gamma (fk)").identity, Identity::Roaming);
}

#[test]
fn category_safeguard_source_eligibility_and_picked_score_are_source_faithful_when_combined() {
    let marks = [("Alpha", Some(0)), ("Beta", Some(1))];
    let src = fk(&marks, &[("Alpha", Some(2)), ("Beta", Some(3))]);
    let alone = {
        let res = parse(&format!(
            "{TABLES}characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}}}\n",
            cat_animals("", "", &src.src)
        ));
        reg("fk", &res, &src.menu)
    };
    let c = combine(&[src]);
    // The registry reads the source, never the combined game: identical.
    let cells = |r: &Registry| -> Vec<_> {
        r.species
            .iter()
            .map(|s| {
                (
                    s.category,
                    s.morphs.iter().map(|m| m.subvariants.len()).sum::<usize>(),
                )
            })
            .collect()
    };
    assert_eq!(cells(&alone), cells(&c.cats[0]));
    assert_eq!(
        alone.species.iter().map(|s| s.category).collect::<Vec<_>>(),
        [Some(0), Some(1)],
        "source numbering, not the combined 2 and 3"
    );
    for (a, b) in alone.species.iter().zip(&c.cats[0].species) {
        let (va, vb) = (
            &a.morphs[0].subvariants[0].id,
            &b.morphs[0].subvariants[0].id,
        );
        assert_eq!(va.0.rsplit(':').next(), vb.0.rsplit(':').next());
    }
}
