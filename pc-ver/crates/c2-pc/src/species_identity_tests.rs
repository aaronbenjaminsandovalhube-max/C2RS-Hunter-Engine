//! The species registry gate on recipe builds (docs/SPECIES-VARIANTS.md P5,
//! F5, R7): off and shadow builds keep today's menu identities; an active
//! build stops a Genesis-like Troodon from being picked with Stegosaurus.
//! Synthetic data only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::Hunt;
use c2_formats::res_txt::ResTxt;

use crate::mods_cli::{build_recipe, SpeciesMode};

/// Genesis-like: Stegosaurus's two sexes on slot 0, and a Troodon whose
/// `callNo` is that slot, spawned by its own night rule on map 1.
pub(crate) const RES: &str = "weapons {\r\n{\r\n name = 'Pistol'\r\n power = 1\r\n}\r\n}\r\n\
spawntable {\r\n spawngroup {\r\n  spawnmin = 1\r\n  spawnmax = 2\r\n }\r\n}\r\n\
characters {\r\n{\r\n name = 'Hunter'\r\n ai = 0\r\n file = 'hunter.car'\r\n}\r\n\
{\r\n name = 'Stegosaurus (F)'\r\n file = 'stego_f.car'\r\n ai = 10\r\n callNo = 0\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 0.75\r\n }\r\n}\r\n\
{\r\n name = 'Stegosaurus (M)'\r\n file = 'stego_m.car'\r\n ai = 10\r\n callNo = 0\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 0.25\r\n }\r\n}\r\n\
{\r\n name = 'Troodon'\r\n file = 'troodon.car'\r\n ai = 13\r\n callNo = 0\r\n\
 overwrite area1 time2 {\r\n  spawninfo {\r\n   spawngroup = 0\r\n   spawnratio = 1\r\n  }\r\n }\r\n}\r\n}\r\n\
prices {\r\n start = 100\r\n area = 0\r\n area = 0\r\n}\r\n.\r\n";
pub(crate) const MENU: &str =
    "characters {\r\n{\r\n name = 'Stegosaurus'\r\n ai = 10\r\n}\r\n}\r\n\
prices {\r\n start = 100\r\n area = 0\r\n area = 0\r\n dino = 0\r\n}\r\n.\r\n";

pub(crate) fn fixture(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("c2rs-species-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let h = dir.join("game/HUNTDAT");
    std::fs::create_dir_all(&h).expect("game");
    std::fs::write(h.join("_RES.TXT"), RES).expect("res");
    std::fs::write(h.join("_MENU.TXT"), MENU).expect("menu");
    for m in ["stego_f.car", "stego_m.car", "troodon.car", "hunter.car"] {
        std::fs::write(h.join(m), b"model").expect("car");
    }
    let recipe = dir.join("genesis.toml");
    std::fs::write(&recipe, "[recipe]\nid = \"genesis-like\"\n").expect("recipe");
    (dir.clone(), recipe, dir.join("game"))
}

pub(crate) fn build(
    recipe: &Path,
    game: &Path,
    out: &Path,
    mode: SpeciesMode,
) -> BTreeMap<String, Vec<u8>> {
    build_recipe(
        recipe,
        &[game.to_path_buf()],
        &[],
        None,
        out,
        true,
        &[],
        false,
        Some(mode),
    )
    .unwrap_or_else(|e| panic!("building {}: {e:#}", out.display()));
    let mut files = BTreeMap::new();
    for p in [
        "HUNTDAT/_RES.TXT",
        "HUNTDAT/SPECIES.TOML",
        "HUNTDAT/_MENU.TXT",
    ] {
        if let Ok(b) = std::fs::read(out.join(p)) {
            files.insert(p.to_string(), b);
        }
    }
    files
}

fn res(files: &BTreeMap<String, Vec<u8>>) -> ResTxt {
    let text = String::from_utf8_lossy(&files["HUNTDAT/_RES.TXT"]).into_owned();
    ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"))
}

/// Whether Troodon (character 3) is placed on `area` at `time` with
/// `picked`, as a hunt reads the built game.
fn troodon_spawns(res: &ResTxt, area: u32, time: u8, picked: Bits) -> bool {
    let h = Hunt {
        area: Some(area),
        time,
        picked,
    };
    c2_core::mee::read_picked_anywhere(res, &h, &[])
        .tables
        .characters[3]
        .spawns()
}

#[test]
fn only_an_active_build_changes_menu_identity() {
    let (dir, recipe, game) = fixture("gate");
    let off = build(&recipe, &game, &dir.join("off"), SpeciesMode::Off);
    let shadow = build(&recipe, &game, &dir.join("shadow"), SpeciesMode::Shadow);
    let active = build(&recipe, &game, &dir.join("active"), SpeciesMode::Active);

    // Off and shadow: today's game; shadow only adds SPECIES.TOML.
    assert!(!off.contains_key("HUNTDAT/SPECIES.TOML"));
    assert_eq!(off["HUNTDAT/_RES.TXT"], shadow["HUNTDAT/_RES.TXT"]);
    assert!(shadow.contains_key("HUNTDAT/SPECIES.TOML"));
    // Active: the same registry, and only Troodon's identity written.
    // The same registry; the active build's says it acts on it.
    let text = |f: &BTreeMap<String, Vec<u8>>| {
        String::from_utf8_lossy(&f["HUNTDAT/SPECIES.TOML"]).into_owned()
    };
    assert!(!text(&shadow).contains("active = true"));
    // The active build also records what the registry changed (`before`,
    // for the launcher's review).
    let acting: String = text(&active)
        .replace("active = true\n", "")
        .lines()
        .filter(|l| !l.starts_with("before = "))
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(text(&active).contains("before = 0"));
    assert_eq!(text(&shadow), acting);
    assert_eq!(off["HUNTDAT/_MENU.TXT"], active["HUNTDAT/_MENU.TXT"]);
    let (before, after) = (res(&off), res(&active));
    let chars = |r: &ResTxt| r.section("characters").map(|s| s.blocks.clone());
    let (a, b) = (
        chars(&before).unwrap_or_default(),
        chars(&after).unwrap_or_default(),
    );
    assert_eq!(a.len(), b.len(), "character order and count kept");
    for i in 0..3 {
        assert_eq!(a[i], b[i], "character {i} unchanged");
    }
    assert_eq!(b[3].get(&["menuSlot"]), Some("-2"));
    assert_eq!(b[3].get(&["callNo"]), Some("0"), "still answers its call");
    assert_eq!(a[3].subs, b[3].subs, "its own spawn rule kept");

    // R7 / F5: picking Stegosaurus brings Troodon to map 2 by day today,
    // not with the registry active.
    assert!(troodon_spawns(&before, 2, 1, Bits::bit(0)), "baseline");
    assert!(!troodon_spawns(&after, 2, 1, Bits::bit(0)));
    // Its own rule holds either way: map 1 at night, picked or not; never
    // by day.
    for picked in [Bits::NONE, Bits::bit(0)] {
        assert!(troodon_spawns(&after, 1, 2, picked));
        assert!(!troodon_spawns(&after, 1, 1, picked));
    }
    // Not offered as a roaming animal on the hunt menu.
    assert!(c2_core::mee::roamers(&after, 1).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Builds the fixture with `recipe` (TOML after `[recipe]`), the command
/// line's gate `mode` (None: the recipe's), Play Vanilla or not.
fn build_with(
    name: &str,
    recipe: &str,
    mode: Option<SpeciesMode>,
    classic: bool,
) -> (PathBuf, PathBuf) {
    let (dir, path, game) = fixture(name);
    std::fs::create_dir_all(game.join("HUNTDAT/MODELS")).expect("models");
    std::fs::write(game.join("HUNTDAT/MODELS/stego_df.car"), b"model").expect("car");
    std::fs::write(&path, format!("[recipe]\nid = \"genesis-like\"\n{recipe}")).expect("recipe");
    let out = dir.join("out");
    build_recipe(&path, &[game], &[], None, &out, true, &[], classic, mode)
        .unwrap_or_else(|e| panic!("building {}: {e:#}", out.display()));
    (dir, out.join("HUNTDAT"))
}

#[test]
fn the_instance_setting_turns_the_registry_on_and_a_kill_unlocks_its_skin() {
    let settings = "[settings.species]\nregistry = \"active\"\n\
         [[settings.species.confirm]]\ncandidate = \"base:models/stego_df.car\"\n\
         species = \"base:menu:stegosaurus\"\n";
    let (dir, huntdat) = build_with("instance", settings, None, false);
    let p = crate::species_play::active_registry(&huntdat).expect("an active registry");
    // Menu identity as with the flag: Troodon unselectable.
    let res = ResTxt::parse(&std::fs::read_to_string(huntdat.join("_RES.TXT")).expect("res"))
        .expect("parse");
    let chars = res
        .section("characters")
        .map(|s| s.blocks.clone())
        .unwrap_or_default();
    assert_eq!(chars[3].get(&["menuSlot"]), Some("-2"));

    // The Field Guide: Stegosaurus's two sexes and the confirmed model.
    let sets = crate::species_play::guide_skins(&p);
    let stego = sets
        .iter()
        .find(|s| s.animal == "Stegosaurus")
        .unwrap_or_else(|| panic!("{sets:?}"));
    let ids: Vec<&str> = stego.skins.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "base:stego_f.car",
            "base:stego_m.car",
            "base:models/stego_df.car"
        ]
    );
    // The record: a kill of the male is kept under the menu's name with
    // its variant ID, and unlocks that skin only.
    let car = c2_formats::car::Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: vec![],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    };
    let mut species: Vec<c2_core::dino::Species> = (0..4)
        .map(|_| {
            c2_core::dino::Species::new(
                c2_core::dino::DinoInfo::from_def(&Default::default()),
                &car,
            )
        })
        .collect();
    // Resolved from the built game's own blocks: no context in play.
    for (sp, b) in species.iter_mut().zip(&chars) {
        let def = c2_formats::res_txt::CharacterDef::from_block(b);
        sp.info.name = def.name.unwrap_or_default();
        sp.info.ai = def.ai.unwrap_or(0);
    }
    crate::species_play::play_identity(&huntdat, &mut species, None);
    let tag = species[2].record_as.clone().expect("the male is named");
    // Its trophies carry its variant's token (§3.9); the hunter has none.
    let token =
        c2_mods::species::trophy_token(&c2_mods::species::VariantId("base:stego_m.car".into()));
    assert_eq!(species[2].trophy_id.as_ref().map(|t| t.token), Some(token));
    assert!(species[0].trophy_id.is_none());
    let rec = c2_core::record::Record {
        kills: vec![c2_core::record::Kill {
            animal: tag.animal.clone(),
            skin: tag.skin.clone(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found: Vec<bool> = stego
        .skins
        .iter()
        .map(|s| rec.figures(&stego.animal, Some(&s.id)).found())
        .collect();
    assert_eq!(
        found,
        [false, true, false],
        "only the male; the model-only stays ???"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whether the build in `huntdat` acts on the registry: an active
/// `SPECIES.TOML` and Troodon written unselectable.
fn acts(huntdat: &Path) -> bool {
    let res = std::fs::read_to_string(huntdat.join("_RES.TXT")).expect("res");
    let active = crate::species_play::active_registry(huntdat).is_some();
    assert_eq!(
        active,
        res.contains("menuSlot = -2"),
        "{}",
        huntdat.display()
    );
    active
}

#[test]
fn the_registry_is_active_by_default_and_the_recipe_or_command_line_turns_it_off() {
    // D40: no key, Play Vanilla or not, is active.
    for (name, classic) in [("default", false), ("default-classic", true)] {
        let (dir, huntdat) = build_with(name, "", None, classic);
        assert!(acts(&huntdat), "{name}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    // The recipe's "off": no registry at all.
    let off = "[settings.species]\nregistry = \"off\"\n";
    let (dir, huntdat) = build_with("recipe-off", off, None, false);
    assert!(!acts(&huntdat));
    assert!(!huntdat.join("SPECIES.TOML").exists());
    let _ = std::fs::remove_dir_all(&dir);
    // The command line wins either way (console rebuilds pass
    // --no-species-registry).
    let (dir, huntdat) = build_with("cli-off", "", Some(SpeciesMode::Off), false);
    assert!(!acts(&huntdat));
    let _ = std::fs::remove_dir_all(&dir);
    let (dir, huntdat) = build_with("cli-on", off, Some(SpeciesMode::Active), false);
    assert!(acts(&huntdat));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_active_build_writes_the_recipes_species_score() {
    let score = "[[settings.species.score]]\nspecies = \"base:menu:stegosaurus\"\ntarget = 30\n";
    let basescore = |huntdat: &Path, i: usize| {
        let res = ResTxt::parse(&std::fs::read_to_string(huntdat.join("_RES.TXT")).expect("res"))
            .expect("parse");
        res.section("characters")
            .and_then(|s| s.blocks.get(i))
            .and_then(|b| b.get(&["basescore"]))
            .map(str::to_string)
    };
    // The fixture's skins have no score (S_d = 0): fixed difference, both
    // get the target; Troodon is another species and keeps none.
    let (dir, huntdat) = build_with("score", score, None, false);
    assert_eq!(basescore(&huntdat, 1).as_deref(), Some("30"));
    assert_eq!(basescore(&huntdat, 2).as_deref(), Some("30"));
    assert_eq!(basescore(&huntdat, 3), None);
    let _ = std::fs::remove_dir_all(&dir);
    // Without the registry it is not applied.
    let off = format!("{score}[settings.species]\nregistry = \"off\"\n");
    let (dir, huntdat) = build_with("score-off", &off, None, false);
    assert_eq!(basescore(&huntdat, 1), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_confirmed_model_only_skin_gets_the_default_entry_and_joins_its_spawns() {
    let settings = "[[settings.species.confirm]]\ncandidate = \"base:models/stego_df.car\"\n\
         species = \"base:menu:stegosaurus\"\n";
    let (dir, huntdat) = build_with("skin-entry", settings, None, false);
    let res = ResTxt::parse(&std::fs::read_to_string(huntdat.join("_RES.TXT")).expect("res"))
        .expect("parse");
    let chars = res
        .section("characters")
        .map(|s| s.blocks.clone())
        .unwrap_or_default();
    assert_eq!(chars.len(), 5, "one entry appended");
    assert_eq!(chars[4].get(&["file"]), Some("'models/stego_df.car'"));
    assert_eq!(
        chars[4].get(&["name"]),
        chars[1].get(&["name"]),
        "the default's"
    );
    let p = crate::species_play::active_registry(&huntdat).expect("registry");
    let m = p
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .flat_map(|s| &s.models)
        .next()
        .expect("the skin");
    assert_eq!((m.index, m.auto), (Some(4), false));
    // At hunt load: one skin group, the default and the copy, equal shares.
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
    crate::species_play::play_identity(&huntdat, &mut species, None);
    let owner = species[1]
        .variant
        .clone()
        .expect("the default owns the group");
    assert!(owner.registry);
    assert_eq!(owner.choices, [(1, 0.5), (4, 0.5)]);
    let copy = species[4].variant.clone().expect("the copy is a member");
    assert_eq!(
        (copy.owner, copy.skin.as_str()),
        (1, "base:models/stego_df.car")
    );
    assert_eq!(
        species[4].record_as.as_ref().map(|r| r.animal.as_str()),
        Some("Stegosaurus")
    );
    assert!(
        species[2].variant.is_none(),
        "the male keeps its own spawns"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custom_rarity_redraws_every_spawn_by_map_and_wrong_totals_refuse_the_build() {
    let f = "base:stego_f.car";
    let m = "base:stego_m.car";
    let settings = format!(
        "[[settings.species.rarity]]\nspecies = \"base:menu:stegosaurus\"\n\
         weights = {{ \"{f}\" = 25, \"{m}\" = 75 }}\n\
         [[settings.species.rarity.maps]]\narea = 1\nweights = {{ \"{f}\" = 100 }}\n"
    );
    let (dir, huntdat) = build_with("rarity", &settings, None, false);
    let car = c2_formats::car::Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: vec![],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    };
    let load = |area: Option<u32>| {
        let mut species: Vec<c2_core::dino::Species> = (0..4)
            .map(|_| {
                c2_core::dino::Species::new(
                    c2_core::dino::DinoInfo::from_def(&Default::default()),
                    &car,
                )
            })
            .collect();
        crate::species_play::play_identity(&huntdat, &mut species, area);
        species
    };
    let sp = load(Some(2));
    let owner = sp[1].variant.clone().expect("the default owns the group");
    assert_eq!(owner.choices, [(1, 0.25), (2, 0.75)]);
    let male = sp[2].variant.clone().expect("a member");
    assert!(
        male.own_spawns && male.registry,
        "its own spawn rules stay active"
    );
    assert!(sp[3].variant.is_none(), "Troodon is another species");
    assert_eq!(
        load(Some(1))[1].variant.clone().map(|v| v.choices),
        Some(vec![(1, 1.0)])
    );
    // By morph (D1): the two sexes share the morph's weight as the mod
    // splits them (spawn ratios 0.75 and 0.25).
    let morph = crate::species_play::active_registry(&huntdat)
        .and_then(|p| {
            let sp = p
                .sources
                .iter()
                .flat_map(|s| &s.species)
                .find(|s| s.id.0 == "base:menu:stegosaurus")?;
            Some(sp.morphs.first()?.id.0.clone())
        })
        .expect("Stegosaurus's morph");
    let _ = std::fs::remove_dir_all(&dir);
    let settings = format!(
        "[[settings.species.rarity]]\nspecies = \"base:menu:stegosaurus\"\n\
         weights = {{ \"{morph}\" = 100 }}\n"
    );
    let (dir, huntdat) = build_with("rarity-morph", &settings, None, false);
    let mut species: Vec<c2_core::dino::Species> = (0..4)
        .map(|_| {
            c2_core::dino::Species::new(
                c2_core::dino::DinoInfo::from_def(&Default::default()),
                &car,
            )
        })
        .collect();
    crate::species_play::play_identity(&huntdat, &mut species, None);
    assert_eq!(
        species[1].variant.clone().map(|v| v.choices),
        Some(vec![(1, 0.75), (2, 0.25)])
    );
    let _ = std::fs::remove_dir_all(&dir);

    // R13: a distribution not totalling 100 refuses the build, naming it.
    let wrong = format!(
        "[[settings.species.rarity]]\nspecies = \"base:menu:stegosaurus\"\n\
         weights = {{ \"{f}\" = 25 }}\n"
    );
    let (dir, path, game) = fixture("rarity-wrong");
    std::fs::write(&path, format!("[recipe]\nid = \"genesis-like\"\n{wrong}")).expect("recipe");
    let e = build_recipe(
        &path,
        &[game],
        &[],
        None,
        &dir.join("out"),
        true,
        &[],
        false,
        None,
    )
    .err()
    .map(|e| format!("{e:#}"))
    .unwrap_or_default();
    assert!(e.contains("must total 100"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cross_mod_link_draws_every_linked_skin_from_the_owners_spawns() {
    let settings = "[[settings.species.link]]\nid = \"link:stego-troodon\"\n\
         owner = \"base:menu:stegosaurus\"\nmembers = [\"base:roam:troodon.car\"]\n";
    let (dir, huntdat) = build_with("link", settings, None, false);
    let p = crate::species_play::active_registry(&huntdat).expect("registry");
    assert_eq!(p.links.len(), 1, "{:?}", p.links);
    assert!(p.links[0].seeded);
    // The consoles' cooked form (P11) reads back as written.
    let reg = c2_mods::species::cooked::cook(&p);
    assert_eq!(
        c2_formats::species_reg::Registry::parse(&reg.to_text()),
        Ok(reg.clone())
    );
    assert_eq!(
        reg.groups.iter().map(|g| g.kind).collect::<Vec<_>>(),
        [c2_formats::species_reg::GroupKind::Link]
    );
    let car = c2_formats::car::Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: vec![],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    };
    let mut species: Vec<c2_core::dino::Species> = (0..4)
        .map(|_| {
            c2_core::dino::Species::new(
                c2_core::dino::DinoInfo::from_def(&Default::default()),
                &car,
            )
        })
        .collect();
    species[1].tuning.menu_slot = Some(0);
    crate::species_play::play_identity(&huntdat, &mut species, None);
    // Seeded: each species half; Stegosaurus's two sexes a quarter each.
    let owner = species[1].variant.clone().expect("owner");
    assert_eq!(owner.choices, [(1, 0.25), (2, 0.25), (3, 0.5)]);
    let troodon = species[3].variant.clone().expect("member");
    assert!(!troodon.own_spawns, "its own spawn rules stop");
    assert_eq!(species[3].tuning.menu_slot, Some(0), "targets as the owner");
    assert!(species[2].variant.as_ref().is_some_and(|v| v.own_spawns));
    let _ = std::fs::remove_dir_all(&dir);
    // A bad link refuses the build.
    let bad = "[[settings.species.link]]\nid = \"stego\"\nowner = \"base:menu:stegosaurus\"\nmembers = []\n";
    let (dir, path, game) = fixture("link-bad");
    std::fs::write(&path, format!("[recipe]\nid = \"genesis-like\"\n{bad}")).expect("recipe");
    assert!(build_recipe(
        &path,
        &[game],
        &[],
        None,
        &dir.join("out"),
        true,
        &[],
        false,
        None
    )
    .is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The built game's `_RES.TXT`, as [`res`] reads it.
fn files(huntdat: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut f = BTreeMap::new();
    f.insert(
        "HUNTDAT/_RES.TXT".to_string(),
        std::fs::read(huntdat.join("_RES.TXT")).expect("res"),
    );
    f
}

/// The built `_RES.TXT`'s characters.
fn built_chars(huntdat: &Path) -> Vec<c2_formats::res_txt::Block> {
    let res = ResTxt::parse(&std::fs::read_to_string(huntdat.join("_RES.TXT")).expect("res"))
        .expect("parse");
    res.section("characters")
        .map(|s| s.blocks.clone())
        .unwrap_or_default()
}

#[test]
fn a_skin_placed_in_a_menu_species_is_picked_with_it_and_keeps_its_own_rules() {
    // D53: Troodon placed in Stegosaurus.
    let placed = "[[settings.species.skin]]\nid = \"base:troodon.car\"\n\
                  entry = \"base:menu:stegosaurus\"\n";
    let (dir, huntdat) = build_with("placed", placed, None, false);
    let (base_dir, base) = build_with("placed-base", "", None, false);
    let (chars, before) = (built_chars(&huntdat), built_chars(&base));
    // Its callNo already names slot 0: the registry's -2 is not written.
    assert_eq!(chars[3].get(&["menuSlot"]), None, "picked with slot 0");
    assert_eq!(chars[3].get(&["callNo"]), Some("0"));
    assert_eq!(
        before[3].get(&["menuSlot"]),
        Some("-2"),
        "without the placement"
    );
    assert_eq!(chars[3].subs, before[3].subs, "its own spawn rule kept");
    for i in 0..3 {
        assert_eq!(chars[i], before[i], "character {i} unchanged");
    }
    assert!(troodon_spawns(&res(&files(&huntdat)), 2, 1, Bits::bit(0)));
    // Listed with Stegosaurus in the Field Guide and the record.
    let p = crate::species_play::active_registry(&huntdat).expect("registry");
    let sets = crate::species_play::guide_skins(&p);
    let stego = sets
        .iter()
        .find(|s| s.animal == "Stegosaurus")
        .unwrap_or_else(|| panic!("{sets:?}"));
    assert!(stego.skins.iter().any(|s| s.id == "base:troodon.car"));
    // The launcher's 0.8.0 review: the registry's own change is recorded
    // with what it was; the recipe's answer is not a change to review.
    let before = |h: &Path| {
        c2_mods::species::review::read(h)
            .expect("read")
            .expect("registry")
            .sources
            .iter()
            .flat_map(|s| &s.species)
            .flat_map(|sp| &sp.variants)
            .find(|v| v.id == "base:troodon.car")
            .map(|v| v.before)
    };
    assert_eq!(
        before(&base),
        Some(Some(c2_formats::mee::MenuIdentity::Slot(0)))
    );
    assert_eq!(before(&huntdat), Some(None));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&base_dir);
    // The recipe's own identity correction wins over the placement's.
    let corrected = format!(
        "{placed}[[settings.species.identity]]\nvariant = \"base:troodon.car\"\nmenu = \"roaming\"\n"
    );
    let (dir, huntdat) = build_with("placed-corrected", &corrected, None, false);
    assert_eq!(built_chars(&huntdat)[3].get(&["menuSlot"]), Some("-1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_skin_left_out_never_spawns_and_its_menu_entry_goes_with_the_last_one() {
    let one = "[[settings.species.skin]]\nid = \"base:stego_m.car\"\nentry = \"unused\"\n";
    let (dir, huntdat) = build_with("unused", one, None, false);
    let chars = built_chars(&huntdat);
    assert_eq!(chars.len(), 4, "its block stays: indices unchanged");
    assert_eq!(chars[2].get(&["menuSlot"]), Some("-2"), "never picked");
    let p = crate::species_play::active_registry(&huntdat).expect("registry");
    let reg = c2_mods::species::cooked::cook(&p);
    assert!(reg
        .groups
        .iter()
        .any(|g| g.kind == c2_formats::species_reg::GroupKind::Unused && g.owner == 2));
    assert!(!reg.characters.iter().any(|c| c.index == 2), "not recorded");
    let rules = std::fs::read_to_string(huntdat.join("_RULES.TXT")).unwrap_or_default();
    assert!(
        !rules.contains("Stegosaurus"),
        "the female still uses the entry"
    );
    let _ = std::fs::remove_dir_all(&dir);
    // Both sexes left out: the hunt menu entry is hidden too.
    let both =
        format!("{one}[[settings.species.skin]]\nid = \"base:stego_f.car\"\nentry = \"unused\"\n");
    let (dir, huntdat) = build_with("unused-both", &both, None, false);
    let rules = std::fs::read_to_string(huntdat.join("_RULES.TXT")).unwrap_or_default();
    assert!(rules.contains("Stegosaurus"), "{rules}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_secret_skin_reaches_the_field_guide_and_changes_nothing_else() {
    let secret = "[[settings.species.skin]]\nid = \"base:stego_m.car\"\nsecret = true\n";
    let (dir, huntdat) = build_with("secret", secret, None, false);
    let (base_dir, base) = build_with("secret-base", "", None, false);
    assert_eq!(built_chars(&huntdat), built_chars(&base));
    let p = crate::species_play::active_registry(&huntdat).expect("registry");
    let sets = crate::species_play::guide_skins(&p);
    let flags: Vec<(String, bool)> = sets
        .iter()
        .flat_map(|s| &s.skins)
        .map(|k| (k.id.clone(), k.secret))
        .collect();
    assert!(
        flags.contains(&("base:stego_m.car".into(), true)),
        "{flags:?}"
    );
    assert!(
        flags.contains(&("base:stego_f.car".into(), false)),
        "{flags:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&base_dir);
}

/// The fixture with a swimmer and a land ambient.
fn wild_fixture(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let (dir, path, game) = fixture(name);
    let wild = "{\r\n name = 'Fish'\r\n file = 'fish.car'\r\n ai = 31\r\n}\r\n\
{\r\n name = 'Moschops'\r\n file = 'mosh.car'\r\n ai = 1\r\n}\r\n}\r\nprices {";
    let res = RES.replacen("}\r\nprices {", wild, 1);
    std::fs::write(game.join("HUNTDAT/_RES.TXT"), res).expect("res");
    for m in ["fish.car", "mosh.car"] {
        std::fs::write(game.join("HUNTDAT").join(m), b"model").expect("car");
    }
    (dir, path, game)
}

/// Builds `recipe` (TOML after `[recipe]`) from `game` into `dir`'s `out`.
fn build_in(dir: &Path, path: &Path, game: &Path, recipe: &str, classic: bool) -> PathBuf {
    std::fs::write(path, format!("[recipe]\nid = \"genesis-like\"\n{recipe}")).expect("recipe");
    let out = dir.join("out");
    build_recipe(
        path,
        &[game.to_path_buf()],
        &[],
        None,
        &out,
        true,
        &[],
        classic,
        None,
    )
    .unwrap_or_else(|e| panic!("building {}: {e:#}", out.display()));
    out.join("HUNTDAT")
}

fn class_answers(answers: &[(&str, &str)]) -> String {
    answers
        .iter()
        .map(|(s, g)| format!("[[settings.species.class]]\nspecies = \"{s}\"\nguide = \"{g}\"\n"))
        .collect()
}

#[test]
fn a_field_guide_class_is_written_beside_the_game_and_changes_nothing_else() {
    use c2_formats::guide_class::GuideClass;
    // One answer applies; a stale one and one on a huntable do nothing.
    let answers = class_answers(&[
        ("base:aquatic:fish.car", "ambient"),
        ("base:menu:stegosaurus", "aquatic"),
        ("gone:ambient:x.car", "aquatic"),
    ]);
    let text = |h: &Path, f: &str| std::fs::read_to_string(h.join(f)).expect(f);
    let (base_dir, path, game) = wild_fixture("class-base");
    let base = build_in(&base_dir, &path, &game, "", false);
    assert!(!base.join("_GUIDE.TXT").exists());
    // Play and Play Vanilla alike.
    for (name, classic) in [("class", false), ("class-classic", true)] {
        let (dir, path, game) = wild_fixture(name);
        let huntdat = build_in(&dir, &path, &game, &answers, classic);
        for f in ["_RES.TXT", "_MENU.TXT", "SPECIES.TOML"] {
            assert_eq!(text(&huntdat, f), text(&base, f), "{f}");
        }
        assert_eq!(
            c2_formats::guide_class::parse(&text(&huntdat, "_GUIDE.TXT")),
            Ok(vec![(
                "base:aquatic:fish.car".to_string(),
                GuideClass::Ambient
            )])
        );
        let p = crate::species_play::active_registry(&huntdat).expect("registry");
        let classes = crate::species_play::guide_classes(&huntdat, &p);
        let got: Vec<(&str, GuideClass)> = classes
            .iter()
            .map(|c| (c.animal.as_str(), c.class))
            .collect();
        assert_eq!(got, [("Fish", GuideClass::Ambient)]);
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = std::fs::remove_dir_all(&base_dir);
}

#[test]
fn a_rebuild_without_an_answer_leaves_no_guide_file() {
    let (dir, path, game) = wild_fixture("class-stale");
    let answers = class_answers(&[("base:aquatic:fish.car", "aquatic")]);
    let off = "[settings.species]\nregistry = \"off\"\n";
    // Into the same folder each time: answers cleared, no longer applying,
    // or the registry off.
    for without in [
        String::new(),
        class_answers(&[("gone:ambient:x.car", "aquatic")]),
        format!("{off}{answers}"),
    ] {
        let huntdat = build_in(&dir, &path, &game, &answers, false);
        assert!(huntdat.join("_GUIDE.TXT").exists());
        // The same inputs again keep the folder, and the file.
        build_in(&dir, &path, &game, &answers, false);
        assert!(huntdat.join("_GUIDE.TXT").exists());
        build_in(&dir, &path, &game, &without, false);
        assert!(!huntdat.join("_GUIDE.TXT").exists(), "{without}");
    }
    // Nor does a source's own file reach a build with no answer.
    std::fs::write(
        game.join("HUNTDAT/_GUIDE.TXT"),
        "version\t1\nclass\taquatic\tbase:aquatic:fish.car\n",
    )
    .expect("source file");
    for _ in 0..2 {
        let huntdat = build_in(&dir, &path, &game, "", false);
        assert!(!huntdat.join("_GUIDE.TXT").exists());
        assert!(game.join("HUNTDAT/_GUIDE.TXT").exists(), "the source's own");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_preview_is_the_registry_a_build_makes_and_writes_no_game() {
    // D54: the same recipe previewed and built.
    let settings = "[[settings.species.skin]]\nid = \"base:troodon.car\"\n\
                    entry = \"base:menu:stegosaurus\"\n\
                    [[settings.species.skin]]\nid = \"base:stego_m.car\"\nsecret = true\n";
    let (dir, huntdat) = build_with("preview", settings, None, false);
    let recipe = dir.join("genesis.toml");
    let game = dir.join("game");
    let out = dir.join("preview");
    crate::preview_cli::run(
        &recipe,
        &recipe,
        std::slice::from_ref(&game),
        &[],
        &[],
        &out,
    )
    .expect("preview");
    let (status, review) = c2_mods::species::preview::read(&out).expect("read");
    assert!(status.complete, "{status:?}");
    assert!(review.is_some());
    for f in ["SPECIES.TOML", "_RES.TXT"] {
        assert_eq!(
            std::fs::read(huntdat.join(f)).expect("built"),
            std::fs::read(out.join("HUNTDAT").join(f)).expect("previewed"),
            "{f}"
        );
    }
    // Only the registry: no game files, no combine left behind.
    let mut names: Vec<String> = std::fs::read_dir(out.join("HUNTDAT"))
        .expect("dir")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["SPECIES.TOML", "_RES.TXT"]);
    assert!(!out.join("games").exists());
    // A mod the recipe needs and the folders lack: incomplete, said so.
    let missing = dir.join("missing.toml");
    std::fs::write(
        &missing,
        "[recipe]\nid = \"genesis-like\"\n[[mods]]\nid = \"raptors\"\n\
         files = { \"HUNTDAT/R.CAR\" = \"sha256:00\" }\n",
    )
    .expect("recipe");
    let out2 = dir.join("preview-missing");
    assert!(crate::preview_cli::run(&missing, &missing, &[game], &[], &[], &out2).is_err());
    let (status, review) = c2_mods::species::preview::read(&out2).expect("read");
    assert!(!status.complete);
    assert!(
        status.problems[0].contains("'raptors' not found"),
        "{status:?}"
    );
    assert!(review.is_none(), "no registry shown as resolved");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_earlier_confirm_keeps_its_original_meaning_until_converted() {
    // D54: the pre-0.8 key names Troodon as a Stegosaurus skin only.
    let legacy = "[[settings.species.confirm]]\ncandidate = \"base:troodon.car\"\n\
                  species = \"base:menu:stegosaurus\"\n";
    let (dir, huntdat) = build_with("legacy-confirm", legacy, None, false);
    let (base_dir, base) = build_with("legacy-base", "", None, false);
    assert_eq!(
        built_chars(&huntdat),
        built_chars(&base),
        "menu identity and spawning as without it"
    );
    assert_eq!(built_chars(&huntdat)[3].get(&["menuSlot"]), Some("-2"));
    // The record and the Field Guide still list it with Stegosaurus.
    let p = crate::species_play::active_registry(&huntdat).expect("registry");
    let sets = crate::species_play::guide_skins(&p);
    assert!(sets
        .iter()
        .any(|s| s.animal == "Stegosaurus" && s.skins.iter().any(|k| k.id == "base:troodon.car")));
    // The recipe file is not rewritten by a build.
    let text = std::fs::read_to_string(dir.join("genesis.toml")).expect("recipe");
    assert!(text.contains("[[settings.species.confirm]]"));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&base_dir);
}

#[test]
fn an_identity_answer_against_the_sources_binding_shows_in_the_preview_and_the_manager() {
    use c2_mods::species::cautions::{existing, Caution};
    // Stegosaurus (M) roams against the slot its source declares; the
    // female is answered with the slot it already has.
    let settings = "[[settings.species.identity]]\nvariant = \"base:stego_m.car\"\n\
                    menu = \"roaming\"\n\
                    [[settings.species.identity]]\nvariant = \"base:stego_f.car\"\n\
                    menu = { with = \"base:menu:stegosaurus\" }\n";
    let (dir, _) = build_with("identity-differs", settings, None, false);
    let recipe = dir.join("genesis.toml");
    let game = dir.join("game");
    let out = dir.join("preview");
    let snapshot = |dir: &Path| -> BTreeMap<String, Vec<u8>> {
        let mut all = BTreeMap::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).expect("dir").flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    all.insert(p.display().to_string(), std::fs::read(&p).expect("file"));
                }
            }
        }
        all
    };
    let (recipe_before, game_before) = (std::fs::read(&recipe).expect("recipe"), snapshot(&game));
    crate::preview_cli::run(
        &recipe,
        &recipe,
        std::slice::from_ref(&game),
        &[],
        &[],
        &out,
    )
    .expect("preview");
    // The preview changes neither the recipe nor the source files.
    assert_eq!(std::fs::read(&recipe).expect("recipe"), recipe_before);
    assert_eq!(snapshot(&game), game_before);

    let (status, review) = c2_mods::species::preview::read(&out).expect("read");
    assert!(
        status.warnings.iter().any(|w| w.contains("Stegosaurus (M)")
            && w.contains("differs from its source's")
            && w.contains("Stegosaurus")),
        "{:?}",
        status.warnings
    );
    let review = review.expect("registry");
    let declared = |name: &str| {
        review
            .sources
            .iter()
            .flat_map(|s| &s.species)
            .flat_map(|sp| &sp.variants)
            .find(|v| v.name == name)
            .map(|v| v.declared)
    };
    assert_eq!(declared("Stegosaurus (M)"), Some(Some(0)));
    assert_eq!(
        declared("Stegosaurus (F)"),
        Some(None),
        "a matching answer is quiet"
    );
    // The manager's list names the animal and both menu entries.
    let settings = c2_mods::recipe::Recipe::load(&recipe)
        .expect("recipe")
        .settings
        .species;
    let found = existing(&review, &settings);
    let texts: Vec<String> = found
        .iter()
        .filter(|(_, c)| matches!(c, Caution::IdentityDiffers { .. }))
        .map(|(_, c)| c.text(&|s| s.to_string()))
        .collect();
    assert_eq!(texts.len(), 1, "{found:?}");
    assert!(
        texts[0].contains("Stegosaurus (M)")
            && texts[0].contains("declares it with Stegosaurus")
            && texts[0].contains("roaming"),
        "{}",
        texts[0]
    );
    assert!(!texts[0].contains("base:"), "no raw IDs: {}", texts[0]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Fallen Kings-style category menu: one hunt-menu entry named for a
/// class, two distinct animals that join it through `radar` marks.
const CATEGORY_RES: &str = "weapons {\r\n{\r\n name = 'Pistol'\r\n power = 1\r\n}\r\n}\r\n\
spawntable {\r\n spawngroup {\r\n  spawnmin = 1\r\n  spawnmax = 2\r\n }\r\n}\r\n\
characters {\r\n{\r\n name = 'Hunter'\r\n ai = 0\r\n file = 'hunter.car'\r\n}\r\n\
{\r\n name = 'Alpha'\r\n file = 'alpha.car'\r\n ai = 12\r\n callNo = -5\r\n\
 overwrite char0 {\r\n  radar = TRUE\r\n }\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 1\r\n }\r\n}\r\n\
{\r\n name = 'Beta'\r\n file = 'beta.car'\r\n ai = 12\r\n callNo = -5\r\n\
 overwrite char0 {\r\n  radar = TRUE\r\n }\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 1\r\n }\r\n}\r\n}\r\n\
prices {\r\n start = 100\r\n area = 0\r\n area = 0\r\n}\r\n.\r\n";
const CATEGORY_MENU: &str =
    "characters {\r\n{\r\n name = 'Large Carnivores'\r\n ai = 12\r\n}\r\n}\r\n\
prices {\r\n start = 100\r\n area = 0\r\n area = 0\r\n dino = 0\r\n}\r\n.\r\n";

#[test]
fn a_category_override_warns_for_that_animal_only() {
    use c2_formats::mee::MenuIdentity;
    use c2_mods::species::cautions::{existing, Caution};
    let dir = std::env::temp_dir().join(format!("c2rs-species-category-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let h = dir.join("game/HUNTDAT");
    std::fs::create_dir_all(&h).expect("game");
    std::fs::write(h.join("_RES.TXT"), CATEGORY_RES).expect("res");
    std::fs::write(h.join("_MENU.TXT"), CATEGORY_MENU).expect("menu");
    for m in ["alpha.car", "beta.car", "hunter.car"] {
        std::fs::write(h.join(m), b"model").expect("car");
    }
    // Beta roams against the category its source declares; Alpha has no
    // answer.
    let recipe = dir.join("category.toml");
    std::fs::write(
        &recipe,
        "[recipe]\nid = \"category\"\n[[settings.species.identity]]\n\
         variant = \"base:beta.car\"\nmenu = \"roaming\"\n",
    )
    .expect("recipe");
    let game = dir.join("game");
    let out = dir.join("preview");
    let (recipe_before, res_before) = (
        std::fs::read(&recipe).expect("recipe"),
        std::fs::read(h.join("_RES.TXT")).expect("res"),
    );
    crate::preview_cli::run(
        &recipe,
        &recipe,
        std::slice::from_ref(&game),
        &[],
        &[],
        &out,
    )
    .expect("preview");
    assert_eq!(std::fs::read(&recipe).expect("recipe"), recipe_before);
    assert_eq!(std::fs::read(h.join("_RES.TXT")).expect("res"), res_before);

    let (status, review) = c2_mods::species::preview::read(&out).expect("read");
    let said: Vec<&String> = status
        .warnings
        .iter()
        .filter(|w| w.contains("differs from its source's"))
        .collect();
    assert_eq!(said.len(), 1, "one warning, once: {:?}", status.warnings);
    assert!(
        said[0].starts_with("Beta:") && said[0].contains("Large Carnivores"),
        "{said:?}"
    );
    let review = review.expect("registry");
    let all: Vec<_> = review.sources.iter().flat_map(|s| &s.species).collect();
    let species_of = |name: &str| {
        all.iter()
            .find(|sp| sp.variants.iter().any(|v| v.name == name))
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let (alpha, beta) = (species_of("Alpha"), species_of("Beta"));
    assert_ne!(alpha.id, beta.id, "a category is not a species");
    let (va, vb) = (&alpha.variants[0], &beta.variants[0]);
    assert_eq!((va.identity, va.declared), (MenuIdentity::Slot(0), None));
    assert_eq!((vb.identity, vb.declared), (MenuIdentity::Roaming, Some(0)));
    // The manager lists Beta alone, with the category's name.
    let settings = c2_mods::recipe::Recipe::load(&recipe)
        .expect("recipe")
        .settings
        .species;
    let found: Vec<_> = existing(&review, &settings)
        .into_iter()
        .filter(|(_, c)| matches!(c, Caution::IdentityDiffers { .. }))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, vb.id);
    assert!(found[0].1.text(&|s| s.into()).contains("Large Carnivores"));
    let _ = std::fs::remove_dir_all(&dir);
}
