//! What play reads from an active registry, on a hand-made `SPECIES.TOML`.

use super::*;

/// Genesis-like: Stegosaurus with two morphs of two sexes and a confirmed
/// model-only skin; a single-skin roamer.
const SPECIES: &str = r#"version = 2
active = true

[[sources]]
id = "genesis"
dialect = true

[[sources.species]]
id = "genesis:menu:stegosaurus"
slot = 0
name = "Stegosaurus"
default = "genesis:models/stego_f.car"
animal = "Stegosaurus"
menu_slot = 0

[[sources.species.morphs]]
id = "genesis:menu:stegosaurus/stego"
key = "stego"
key_from = "file-pattern"

[[sources.species.morphs.variants]]
id = "genesis:models/stego_f.car"
index = 1
source_index = 1
name = "Stegosaurus (F)"
file = "models/stego_f.car"
sex = "female"
token = 1

[[sources.species.morphs.variants]]
id = "genesis:models/stego_m.car"
index = 2
source_index = 2
name = "Stegosaurus (M)"
file = "models/stego_m.car"
sex = "male"
token = 2

[[sources.species.morphs]]
id = "genesis:menu:stegosaurus/moj"
key = "moj"
key_from = "file-pattern"

[[sources.species.morphs.variants]]
id = "genesis:models/stego_mojf.car"
index = 3
source_index = 3
name = "Stegosaurus (F)"
file = "models/stego_mojf.car"
sex = "female"
token = 3

[[sources.species.models]]
id = "genesis:models/stego_df.car"
file = "models/stego_df.car"

[[sources.species]]
id = "genesis:roam:models/utah_f.car"
name = "Utahraptor (F)"
default = "genesis:models/utah_f.car"
animal = "Utahraptor (F)"

[[sources.species.morphs]]
id = "genesis:roam:models/utah_f.car/utah_f"
key = "utah_f"
key_from = "variant-id"

[[sources.species.morphs.variants]]
id = "genesis:models/utah_f.car"
index = 4
source_index = 4
name = "Utahraptor (F)"
file = "models/utah_f.car"
token = 4
"#;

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
    std::fs::write(
        h.join("SPECIES.TOML"),
        SPECIES.replace("active = true\n", ""),
    )
    .expect("write");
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
