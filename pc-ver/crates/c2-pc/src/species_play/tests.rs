//! What play reads from an active registry, on a hand-made `SPECIES.TOML`.

use super::*;

/// Genesis-like: Stegosaurus with two morphs of two sexes and a confirmed
/// model-only skin; a single-skin roamer.
const SPECIES: &str = include_str!("fixture_species.toml");

fn packed() -> Packed {
    Packed::parse(SPECIES).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn skin_sets_list_every_variant_then_model_only_skins() {
    let sets = guide_skins(&packed());
    assert_eq!(sets.len(), 1, "a single-skin species has no set");
    let s = &sets[0];
    assert_eq!(s.animal, "Stegosaurus");
    let names: Vec<(&str, &str)> = s
        .skins
        .iter()
        .map(|k| (k.name.as_str(), k.id.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("stego (F)", "genesis:models/stego_f.car"),
            ("stego (M)", "genesis:models/stego_m.car"),
            ("moj (F)", "genesis:models/stego_mojf.car"),
            ("stego_df", "genesis:models/stego_df.car"),
        ]
    );
    assert_eq!(s.skins[3].file, "models/stego_df.car");
}

#[test]
fn the_default_variant_gives_the_model_by_species_name() {
    let p = packed();
    assert_eq!(default_character(&p, "stegosaurus"), Some(1));
    assert_eq!(default_character(&p, "Utahraptor (F)"), Some(4));
    assert_eq!(default_character(&p, "Troodon"), None);
}

#[test]
fn only_an_active_registry_is_read_and_it_names_the_record() {
    let dir = std::env::temp_dir().join(format!("c2rs-species-play-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let h = dir.join("HUNTDAT");
    std::fs::create_dir_all(&h).expect("dir");
    // No newline in the pattern: a Windows checkout gives the fixture CRLF.
    std::fs::write(h.join("SPECIES.TOML"), SPECIES.replace("active = true", "")).expect("write");
    assert!(
        active_registry(&h).is_none(),
        "a shadow build's file is not read"
    );
    std::fs::write(h.join("SPECIES.TOML"), SPECIES).expect("write");
    assert!(active_registry(&h).is_some());

    let car = c2_formats::car::Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: vec![],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    };
    let mut species: Vec<c2_core::dino::Species> = (0..5)
        .map(|_| {
            c2_core::dino::Species::new(
                c2_core::dino::DinoInfo::from_def(&Default::default()),
                &car,
            )
        })
        .collect();
    // Resolved as the build's own blocks, so the record guard sees no context.
    for src in &Packed::parse(SPECIES).expect("packed").sources {
        for v in src
            .species
            .iter()
            .flat_map(|s| &s.morphs)
            .flat_map(|m| &m.variants)
        {
            species[v.index].info.name = v.name.clone();
        }
    }
    play_identity(&h, &mut species, None);
    let tag = |i: usize| {
        species[i]
            .record_as
            .as_ref()
            .map(|r| (r.animal.clone(), r.skin.clone()))
    };
    assert_eq!(tag(0), None, "the hunter is no species of the registry");
    assert_eq!(
        tag(3),
        Some(("Stegosaurus".into(), "genesis:models/stego_mojf.car".into()))
    );
    // One skin only: its name, no skin.
    assert_eq!(tag(4), Some(("Utahraptor (F)".into(), String::new())));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_menu_slot_names_its_species_default_and_record_name() {
    let p = packed();
    assert_eq!(default_for_slot(&p, 0), Some(1));
    assert_eq!(menu_animal(&p, 0), Some("Stegosaurus"));
    // A roamer has no menu slot.
    assert_eq!(default_for_slot(&p, 1), None);
    assert_eq!(menu_animal(&p, 1), None);
}

/// Shared with the 3DS cook's test (`c2-cook`), so both routes are held to
/// one expectation.
const BASE_RES: &str = include_str!("fixture_res.txt");

#[test]
fn species_toml_keeps_its_schema_and_the_base_comes_from_res_txt() {
    // Today's file reads, and writes back with no field an older reader
    // (deny_unknown_fields) would refuse: no `ai` on a variant.
    let p = packed();
    let text = p.to_toml().expect("toml");
    for table in text
        .split("[[")
        .filter(|t| t.starts_with("sources.species.morphs.variants]]"))
    {
        assert!(!table.lines().any(|l| l.starts_with("ai ")), "{table}");
    }
    assert_eq!(Packed::parse(&text).expect("again"), p);
    // The cook reads no base from it; `_RES.TXT` gives it, by index, from
    // the top-level keys (not the area-1 overwrite).
    let plain = c2_mods::species::cooked::cook(&p);
    assert!(plain.characters.iter().all(|c| c.base.is_none()));
    let dir = std::env::temp_dir().join(format!("c2rs-species-base-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let h = dir.join("HUNTDAT");
    std::fs::create_dir_all(&h).expect("dir");
    std::fs::write(h.join("_RES.TXT"), BASE_RES).expect("res");
    let bases: Vec<(usize, String, Option<i32>)> = cooked_registry(&h, &p)
        .characters
        .iter()
        .map(|c| {
            let b = c.base.clone().expect("a base");
            (c.index, b.name, b.ai)
        })
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        bases,
        [
            (1, "Stegosaurus (F)".to_string(), Some(10)),
            (2, "Stegosaurus (M)".to_string(), Some(10)),
            (3, "Troodon".to_string(), Some(13)),
            (4, "Utahraptor (F)".to_string(), Some(13)),
        ]
    );
    // No `_RES.TXT` beside it: no base, so nothing is guarded.
    let none = std::env::temp_dir().join(format!("c2rs-species-nobase-{}", std::process::id()));
    std::fs::create_dir_all(&none).expect("dir");
    assert!(cooked_registry(&none, &p)
        .characters
        .iter()
        .all(|c| c.base.is_none()));
    let _ = std::fs::remove_dir_all(&none);
}

/// The fixture with its single-skin roamer filed as ambient wildlife, in a
/// fresh game folder.
fn guide_game(name: &str) -> (std::path::PathBuf, std::path::PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("c2rs-guide-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let h = dir.join("HUNTDAT");
    std::fs::create_dir_all(&h).expect("dir");
    let mut p = packed();
    let sp = p
        .sources
        .iter_mut()
        .flat_map(|s| &mut s.species)
        .find(|sp| sp.animal.as_deref() == Some("Utahraptor (F)"))
        .expect("roamer");
    sp.wild = Some(c2_mods::species::Wild::Ambient);
    let id = sp.id.0.clone();
    std::fs::write(h.join("SPECIES.TOML"), p.to_toml().expect("toml")).expect("write");
    (dir, h, id)
}

#[test]
fn the_guide_file_classes_its_species_for_the_guide() {
    use c2_formats::guide_class::{to_text, GuideClass};
    let (dir, h, id) = guide_game("read");
    let p = active_registry(&h).expect("registry");
    // No file: the game's own classes, nothing to say.
    assert_eq!(read_guide_classes(&h, &p), Ok(Vec::new()));
    std::fs::write(h.join("_GUIDE.TXT"), to_text(&[(id, GuideClass::Aquatic)])).expect("write");
    let got = guide_classes(&h, &p);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(
        (got[0].animal.as_str(), got[0].class, &got[0].characters[..]),
        ("Utahraptor (F)", GuideClass::Aquatic, &[4][..])
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unreadable_guide_file_is_reported_and_leaves_the_registry_working() {
    let (dir, h, _) = guide_game("bad");
    let plain = cooked_registry(&h, &active_registry(&h).expect("registry"));
    let check = |what: &str| {
        let p = active_registry(&h).expect(what);
        let why = read_guide_classes(&h, &p).expect_err(what);
        assert!(why.contains("_GUIDE.TXT"), "{why}");
        assert!(guide_classes(&h, &p).is_empty(), "{what}");
        assert_eq!(cooked_registry(&h, &p), plain, "{what}");
    };
    std::fs::write(h.join("_GUIDE.TXT"), "nonsense").expect("write");
    check("not the format");
    // A file that cannot be read at all.
    std::fs::remove_file(h.join("_GUIDE.TXT")).expect("remove");
    std::fs::create_dir(h.join("_GUIDE.TXT")).expect("folder");
    check("not readable");
    let _ = std::fs::remove_dir_all(&dir);
}
