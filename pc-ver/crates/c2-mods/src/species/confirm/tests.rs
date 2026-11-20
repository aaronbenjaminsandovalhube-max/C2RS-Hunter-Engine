//! Candidates and confirmations (docs/SPECIES-VARIANTS.md D36), on
//! synthetic data shaped like Genesis: never the real files.

use c2_formats::res_txt::ResTxt;

use super::super::packed::{check, pack, record_names, Mapping};
use super::super::settings::SpeciesSettings;
use super::super::{discover, Source};
use super::*;

/// Stegosaurus's sexes on slot 0; two Troodon sexes, each with a spawn
/// group of its own (no S1-S3: a probable pair); an unused model.
const RES: &str = "spawntable {\nspawngroup {\n spawnmax = 3\n}\nspawngroup {\n spawnmax = 3\n}\n}\n\
packtable {\npackgroup {\n packmin = 1\n packmax = 3\n spawninfo{\n spawngroup = 0\n spawnratio = 1\n }\n}\n}\n\
characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Stegosaurus (F)'\n file = 'models/stego_f.car'\n ai = 10\n callNo = 0\n packinfo{\n group = 0\n ratio = 0.75\n}\n}\n\
{\n name = 'Stegosaurus (M)'\n file = 'models/stego_m.car'\n ai = 10\n callNo = 0\n packinfo{\n group = 0\n ratio = 0.25\n}\n}\n\
{\n name = 'Troodon (F)'\n file = 'models/troodon_f.car'\n ai = 13\n callNo = 0\n\
overwrite area1 time2 {\nspawngroup{\n spawnmax = 2\n}\n}\n}\n\
{\n name = 'Troodon (M)'\n file = 'models/troodon_m.car'\n ai = 13\n callNo = 0\n\
overwrite area1 time2 {\nspawngroup{\n spawnmax = 2\n}\n}\n}\n}\n";

fn setup() -> (ResTxt, Registry) {
    let res = ResTxt::parse(RES).unwrap_or_else(|e| panic!("{e}"));
    let menu = ["Stegosaurus".to_string()];
    let loose = ["models/stego_df.car".to_string()];
    let reg = discover(&Source {
        id: "genesis",
        res: &res,
        menu: &menu,
        areas: &[1, 2],
        loose_models: &loose,
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    (res, reg)
}

fn species_of<'a>(p: &'a Packed, variant: &str) -> &'a super::super::packed::PackedSpecies {
    p.sources[0]
        .species
        .iter()
        .find(|s| {
            s.morphs
                .iter()
                .flat_map(|m| &m.variants)
                .any(|v| v.id.0 == variant)
        })
        .unwrap_or_else(|| panic!("no species with {variant}"))
}

#[test]
fn candidates_have_ids_the_settings_can_keep() {
    let (_, reg) = setup();
    let c = candidates(&reg);
    let ids: Vec<(&str, Kind)> = c.iter().map(|v| (v.id.as_str(), v.kind)).collect();
    assert!(
        ids.contains(&("genesis:models/troodon_m.car", Kind::Probable)),
        "{ids:?}"
    );
    assert!(
        ids.contains(&("genesis:models/stego_df.car", Kind::ModelOnly)),
        "{ids:?}"
    );
    let troodon = c
        .iter()
        .find(|v| v.id == "genesis:models/troodon_m.car")
        .unwrap_or_else(|| panic!("troodon"));
    assert_eq!(troodon.label, "Troodon (M)");
    assert_eq!(
        troodon.suggested.as_ref().map(|s| s.0.as_str()),
        Some("genesis:roam:models/troodon_f.car")
    );
}

#[test]
fn a_confirmed_probable_joins_its_species_and_a_model_only_skin_is_listed() {
    let (res, reg) = setup();
    let (mut p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
    let before = p.clone();
    let mut s = SpeciesSettings::default();
    s.confirm(
        "genesis:models/troodon_m.car",
        "genesis:roam:models/troodon_f.car",
    );
    s.confirm("genesis:models/stego_df.car", "genesis:menu:stegosaurus");
    // Rejections and unknown answers change nothing.
    s.reject("genesis:models/nothing.car");
    s.confirm("other:models/x.car", "genesis:menu:stegosaurus");
    let notes = apply(&mut p, &[&reg], &s);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("not in the game"), "{notes:?}");

    let t = species_of(&p, "genesis:models/troodon_m.car");
    assert_eq!(t.id.0, "genesis:roam:models/troodon_f.car");
    let moved = t
        .morphs
        .iter()
        .flat_map(|m| &m.variants)
        .find(|v| v.id.0 == "genesis:models/troodon_m.car")
        .unwrap_or_else(|| panic!("moved"));
    assert!(moved.confirmed);
    assert_eq!(moved.index, 4, "still the same character");
    assert_eq!(
        p.sources[0].species.len(),
        before.sources[0].species.len() - 1,
        "Troodon (M)'s own species is gone"
    );
    let stego = p.sources[0]
        .species
        .iter()
        .find(|s| s.id.0 == "genesis:menu:stegosaurus")
        .unwrap_or_else(|| panic!("stego"));
    assert_eq!(stego.models.len(), 1);
    assert_eq!(stego.models[0].file, "models/stego_df.car");
    // The load check still matches the game (confirmed variants keep their
    // own menu identity).
    assert!(
        check(&p, &res).mismatches.is_empty(),
        "{:?}",
        check(&p, &res)
    );
    // Applying again changes nothing more.
    let once = p.clone();
    apply(&mut p, &[&reg], &s);
    assert_eq!(p, once);
}

#[test]
fn record_names_follow_the_menu_and_roamers_their_default() {
    let (res, reg) = setup();
    let (mut p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
    let mut s = SpeciesSettings::default();
    s.confirm(
        "genesis:models/troodon_m.car",
        "genesis:roam:models/troodon_f.car",
    );
    apply(&mut p, &[&reg], &s);
    record_names(&mut p, &res, &["Stegosaurus".to_string()]);
    let animal = |v: &str| species_of(&p, v).animal.clone();
    assert_eq!(
        animal("genesis:models/stego_m.car").as_deref(),
        Some("Stegosaurus")
    );
    assert_eq!(
        animal("genesis:models/troodon_m.car").as_deref(),
        Some("Troodon (F)")
    );
}

#[test]
fn a_model_only_skin_of_a_combined_source_is_under_its_prefix() {
    let (res, reg) = setup();
    let (mut p, _) = pack(&[(&reg, Mapping::Prefix(None))], &res);
    p.sources[0].prefix = Some("mods/genesis".into());
    let mut s = SpeciesSettings::default();
    s.confirm("genesis:models/stego_df.car", "genesis:menu:stegosaurus");
    assert!(apply(&mut p, &[&reg], &s).is_empty());
    let stego = &p.sources[0].species[0];
    assert_eq!(stego.models[0].file, "mods/genesis/models/stego_df.car");
}

#[test]
fn record_names_are_unique_across_sources() {
    // The same game twice: the second combined after the first, its files
    // under `mods/g2/` and its slot 1. Both menus say "Stegosaurus".
    let (res1, r1) = setup();
    let chars = |res: &ResTxt| res.section("characters").map(|s| s.blocks.clone());
    let second = RES
        .replace("file = 'models/", "file = 'mods/g2/models/")
        .replace("callNo = 0", "callNo = 1");
    let res2 = ResTxt::parse(&second).unwrap_or_else(|e| panic!("{e}"));
    let mut combined = res1.clone();
    if let (Some(s), Some(more)) = (
        combined
            .sections
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case("characters")),
        chars(&res2),
    ) {
        s.blocks.extend(more.into_iter().skip(1));
    }
    let r2 = discover(&Source {
        id: "g2",
        res: &ResTxt::parse(RES).unwrap_or_else(|e| panic!("{e}")),
        menu: &["Stegosaurus".to_string()],
        areas: &[1, 2],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let (mut p, notes) = pack(
        &[
            (&r1, Mapping::Prefix(None)),
            (&r2, Mapping::Prefix(Some("mods/g2"))),
        ],
        &combined,
    );
    assert!(notes.is_empty(), "{notes:?}");
    record_names(
        &mut p,
        &combined,
        &["Stegosaurus".to_string(), "Stegosaurus".to_string()],
    );
    let named = |src: usize, id: &str| {
        p.sources[src]
            .species
            .iter()
            .find(|s| s.id.0 == id)
            .map(|s| (s.animal.clone(), s.menu_slot))
    };
    assert_eq!(
        named(0, "genesis:menu:stegosaurus"),
        Some((Some("Stegosaurus".into()), Some(0)))
    );
    assert_eq!(
        named(1, "g2:menu:stegosaurus"),
        Some((Some("Stegosaurus (g2)".into()), Some(1)))
    );
    // Roamers too: the second Troodon (F) is told apart.
    assert_eq!(
        named(1, "g2:roam:models/troodon_f.car").and_then(|x| x.0),
        Some("Troodon (F) (g2)".into())
    );
    // A third of the same name in the same source gets a number.
    let mut again = p.clone();
    let extra = again.sources[1].species[0].clone();
    again.sources[1].species.push(extra);
    record_names(
        &mut again,
        &combined,
        &["Stegosaurus".to_string(), "Stegosaurus".to_string()],
    );
    let last = again.sources[1]
        .species
        .last()
        .and_then(|s| s.animal.clone());
    assert_eq!(last.as_deref(), Some("Stegosaurus (g2 2)"));
}

/// The same game after a mod update moved Stegosaurus (M)'s model.
fn moved() -> (ResTxt, Registry) {
    let text = RES.replace("models/stego_m.car", "models/sexes/stego_m.car");
    let res = ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"));
    let menu = ["Stegosaurus".to_string()];
    let reg = discover(&Source {
        id: "genesis",
        res: &res,
        menu: &menu,
        areas: &[1, 2],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    (res, reg)
}

#[test]
fn a_lost_id_is_kept_until_answered_and_a_rebind_makes_it_an_alias() {
    use super::super::rebind::{known, lost};
    let (_, before) = setup();
    let (res, after) = moved();
    let (old, new) = (
        "genesis:models/stego_m.car",
        "genesis:models/sexes/stego_m.car",
    );
    // The build after the update: lost, with the moved model proposed.
    let first = lost(&known(&before), &[], &after, |_| false);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].old.id.0, old);
    assert_eq!(first[0].proposals, [VariantId(new.into())]);
    // The next build no longer knows the old ID; the question is kept.
    let second = lost(&known(&after), &first, &after, |_| false);
    assert_eq!(second, first);
    // Answered (rebound or dismissed): no longer kept.
    let mut s = SpeciesSettings::default();
    s.rebind(old, new);
    assert!(lost(&known(&after), &second, &after, |id| s.answered_lost(id)).is_empty());

    // The rebind gives the new variant the old ID as an alias.
    let (mut p, _) = pack(&[(&after, Mapping::Prefix(None))], &res);
    assert!(apply(&mut p, &[&after], &s).is_empty());
    let v = p.sources[0]
        .species
        .iter()
        .flat_map(|sp| &sp.morphs)
        .flat_map(|m| &m.variants)
        .find(|v| v.id.0 == new)
        .unwrap_or_else(|| panic!("no {new}"));
    assert_eq!(v.aliases, [VariantId(old.into())]);
    let back = Packed::parse(&p.to_toml().unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, p);

    // Refused: the old ID still in the game, another source, an unknown ID.
    for (o, n) in [
        ("genesis:models/stego_f.car", new),
        ("other:models/stego_m.car", new),
        (old, "genesis:models/nothing.car"),
    ] {
        let mut s = SpeciesSettings::default();
        s.rebind(o, n);
        let (mut p, _) = pack(&[(&after, Mapping::Prefix(None))], &res);
        assert_eq!(apply(&mut p, &[&after], &s).len(), 1, "{o} -> {n}");
    }
}

#[test]
fn a_menu_picture_stays_with_the_model_it_was_drawn_for() {
    // Two games' Stegosaurus, slots 0 and 1; the second's female is placed
    // as a skin of the first (D53, D56).
    let (res1, r1) = setup();
    let second = RES
        .replace("file = 'models/", "file = 'mods/g2/models/")
        .replace("callNo = 0", "callNo = 1");
    let res2 = ResTxt::parse(&second).unwrap_or_else(|e| panic!("{e}"));
    let mut combined = res1.clone();
    if let (Some(s), Some(more)) = (
        combined
            .sections
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case("characters")),
        res2.section("characters").map(|s| s.blocks.clone()),
    ) {
        s.blocks.extend(more.into_iter().skip(1));
    }
    let r2 = discover(&Source {
        id: "g2",
        res: &ResTxt::parse(RES).unwrap_or_else(|e| panic!("{e}")),
        menu: &["Stegosaurus".to_string()],
        areas: &[1, 2],
        loose_models: &[],
        model: None,
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let (mut p, _) = pack(
        &[
            (&r1, Mapping::Prefix(None)),
            (&r2, Mapping::Prefix(Some("mods/g2"))),
        ],
        &combined,
    );
    super::super::packed::menu_pictures(&mut p, &combined);
    let menu_of = |p: &Packed, id: &str| {
        p.sources
            .iter()
            .flat_map(|s| &s.species)
            .flat_map(|sp| &sp.morphs)
            .flat_map(|m| &m.variants)
            .find(|v| v.id.0 == id)
            .map(|v| v.menu)
    };
    let defaults: Vec<String> = p
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .filter(|sp| sp.slot.is_some())
        .map(|sp| sp.default.0.clone())
        .collect();
    assert_eq!(defaults.len(), 2, "{defaults:?}");
    assert_eq!(menu_of(&p, &defaults[0]), Some(Some(0)));
    assert_eq!(menu_of(&p, &defaults[1]), Some(Some(1)));
    // The entry's other skin has no menu picture of its own.
    let other = if defaults[0].ends_with("stego_f.car") {
        "genesis:models/stego_m.car"
    } else {
        "genesis:models/stego_f.car"
    };
    assert_eq!(menu_of(&p, other), Some(None));
    // Placed in the first game's Stegosaurus, the second's default keeps
    // its own picture.
    let mut s = SpeciesSettings::default();
    s.confirm(&defaults[1], "genesis:menu:stegosaurus");
    apply(&mut p, &[&r1, &r2], &s);
    assert_eq!(
        species_of(&p, &defaults[1]).id.0,
        "genesis:menu:stegosaurus"
    );
    assert_eq!(menu_of(&p, &defaults[1]), Some(Some(1)));
}
