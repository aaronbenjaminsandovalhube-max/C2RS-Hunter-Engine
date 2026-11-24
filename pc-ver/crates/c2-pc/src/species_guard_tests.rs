//! P4 (docs/DECISIONS.md D59): the record guard through the real combine.
//! The cooked base is the written game's top-level name and AI, after the
//! combiner's renames and before any conditional block; the hunt's resolved
//! animal is compared with it.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_core::dino::{registry, DinoInfo, Species};
use c2_formats::bits::Bits;
use c2_formats::mee::{resolve, Hunt};
use c2_formats::res_txt::{CharacterDef, ResTxt};
use c2_mods::species::cooked::cook;
use c2_mods::species::packed::{infer_prefix, pack, Mapping};
use c2_mods::species::{discover, Registry, Source};
use c2_mods::standalone::{build, Ambients, Options};

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, d).expect("write");
    }
}

fn model() -> Vec<u8> {
    use c2_formats::car::{self, Animation, Car};
    use c2_formats::model::{Mesh, Vertex};
    let mut name_raw = [0u8; 32];
    name_raw[..5].copy_from_slice(b"stand");
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![Vertex {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                owner: 0,
                hide: 0,
            }],
            faces: vec![],
            texture: vec![],
        },
        animations: vec![Animation {
            name_raw,
            kps: 2,
            frames: 1,
            data: vec![0; 3],
        }],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

const TAIL: &str = "spawntable {\n spawngroup {\n  spawnmax = 3\n }\n}\n\
prices {\n start = 100\n area = 10\n dino = 20\n}\n.\n";
const LINK: &str = " spawninfo {\n  spawngroup = 0\n }\n";

fn res(body: &str) -> String {
    format!(
        "characters {{\n{{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}}\n{body}}}\n{TAIL}"
    )
}

fn registry_of(id: &str, res: &ResTxt, menu: &[&str], combined: Vec<(usize, usize)>) -> Registry {
    let menu: Vec<String> = menu.iter().map(|s| s.to_string()).collect();
    let mut r = discover(&Source {
        id,
        res,
        menu: &menu,
        areas: &[1],
        loose_models: &[],
        model: None,
    })
    .expect("discover");
    r.combined = Some(combined);
    r
}

fn read(dir: &Path) -> ResTxt {
    let t = std::fs::read_to_string(dir.join("HUNTDAT/_RES.TXT")).expect("_RES.TXT");
    ResTxt::parse(&t).expect("parse")
}

/// The species a hunt in `hunt`'s context loads from the written game:
/// every block resolved (conditionals merged), as the game does.
fn species_in(combined: &ResTxt, hunt: &Hunt) -> Vec<Species> {
    let car = c2_formats::car::Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: Vec::new(),
        sounds: Vec::new(),
        anim_sounds: None,
        trailing: Vec::new(),
    };
    combined
        .section("characters")
        .map_or(&[][..], |s| &s.blocks)
        .iter()
        .map(|b| {
            let def = CharacterDef::from_block(&resolve(b, hunt));
            Species::new(DinoInfo::from_def(&def), &car)
        })
        .collect()
}

struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Base: a menu Raptor that is a different animal (name and AI class) on
/// area 1. Standalone "Game A": a Raptor of the same name (the combine
/// renames it) whose area-1 context only changes its model.
#[test]
fn the_cooked_base_is_the_written_top_level_identity_not_a_context_or_a_rename() {
    let root = std::env::temp_dir().join(format!("c2-guard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let fx = Fixture { root: root.clone() };
    let (base, game, out) = (root.join("base"), root.join("game-a"), root.join("out"));
    write(
        &base,
        &[
            (
                "HUNTDAT/_RES.TXT",
                res(&format!(
                    "{{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n{LINK}\
                     overwrite area1 {{\n  name = 'Juvi Raptor'\n  ai = 1\n }}\n}}\n"
                ))
                .as_bytes(),
            ),
            (
                "HUNTDAT/_MENU.TXT",
                format!("characters {{\n{{\n name = 'Raptor'\n ai = 15\n}}\n}}\n{TAIL}").as_bytes(),
            ),
            ("HUNTDAT/hunter.car", &model()),
            ("HUNTDAT/velo.car", b"base raptor"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
            ("HUNTDAT/MENU/DINO1.TGA", b"pic"),
        ],
    );
    write(
        &game,
        &[
            (
                "HUNTDAT/_RES.TXT",
                res(&format!(
                    "{{\n name = 'Raptor'\n file = 'raptor_a.car'\n ai = 15\n callNo = 0\n{LINK}\
                     overwrite area1 {{\n  file = 'raptor_a2.car'\n }}\n}}\n"
                ))
                .as_bytes(),
            ),
            ("HUNTDAT/raptor_a.car", b"a"),
            ("HUNTDAT/raptor_a2.car", b"a2"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"a map"),
            ("HUNTDAT/MENU/DINO1.TGA", b"pic"),
        ],
    );
    let built = build(
        std::slice::from_ref(&base),
        std::slice::from_ref(&game),
        &out,
        &Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default()],
            unlisted: Vec::new(),
        },
    )
    .expect("build");
    let combined = read(&out);
    let regs = [
        registry_of(
            c2_mods::variants::BASE,
            &read(&base),
            &["Raptor"],
            built.base.indices.clone(),
        ),
        registry_of(
            "Game A",
            &read(&game),
            &["Raptor"],
            built.games[0].indices.clone(),
        ),
    ];
    let prefixes: Vec<Option<String>> = regs
        .iter()
        .map(|r| {
            (r.source != c2_mods::variants::BASE)
                .then(|| infer_prefix(r, &combined))
                .flatten()
        })
        .collect();
    let sources: Vec<(&Registry, Mapping<'_>)> = regs
        .iter()
        .zip(&prefixes)
        .map(|(r, p)| {
            (
                r,
                Mapping::Combined {
                    prefix: p.as_deref(),
                    indices: r.combined.as_deref().expect("provenance"),
                },
            )
        })
        .collect();
    let (mut packed, notes) = pack(&sources, &combined);
    assert!(notes.is_empty(), "{notes:?}");
    // A build's identity step names each species (here by its own name).
    for sp in packed.sources.iter_mut().flat_map(|s| &mut s.species) {
        sp.animal = Some(sp.name.clone());
    }
    let mut reg = cook(&packed);
    assert!(
        reg.characters.iter().all(|c| c.base.is_none()),
        "cook reads no base"
    );
    reg.set_bases(&combined);

    // The cooked base is each written block's own top-level name and AI.
    let blocks = &combined.section("characters").expect("characters").blocks;
    let top = |i: usize| {
        let def = CharacterDef::from_block(&blocks[i]);
        (def.name.unwrap_or_default(), def.ai.unwrap_or(0))
    };
    assert_eq!(reg.characters.len(), 2);
    for c in &reg.characters {
        let b = c.base.as_ref().expect("a base is cooked");
        assert_eq!((b.name.clone(), b.ai.expect("an ai")), top(c.index));
    }
    // The combine renamed the standalone's Raptor: the base is the written
    // (renamed) name, neither the source's nor a context's.
    let renamed = reg
        .characters
        .iter()
        .find(|c| c.index != reg.characters[0].index)
        .expect("the standalone's raptor");
    let renamed_name = renamed.base.as_ref().expect("base").name.clone();
    assert_ne!(renamed_name, "Raptor", "the combine renamed it");
    let host = reg.characters[0].base.as_ref().expect("base");
    assert_eq!((host.name.as_str(), host.ai), ("Raptor", Some(15)));

    // Hunts: no context, then area 1.
    let run = |area: u32| {
        let hunt = Hunt {
            area: Some(area),
            time: 1,
            picked: Bits::NONE,
        };
        let mut sp = species_in(&combined, &hunt);
        let a = registry::apply(&mut sp, &reg, Some(area));
        (sp, a)
    };
    // Area 0 matches no `area` condition: every animal is its base. The
    // rename must not read as a context change.
    let (sp, a) = run(0);
    assert_eq!(a.guarded, 0, "no context, no guard");
    assert!(sp.iter().all(|s| !s.record_guarded));
    // Area 1: only the base Raptor became another animal (name and class).
    // The renamed standalone Raptor changed its model only.
    let (sp, a) = run(1);
    assert_eq!(a.guarded, 1);
    let at = |name: &str| {
        reg.characters
            .iter()
            .find(|c| c.base.as_ref().is_some_and(|b| b.name == name))
            .map(|c| c.index)
            .expect("character")
    };
    let (host_i, renamed_i) = (at("Raptor"), at(&renamed_name));
    assert!(sp[host_i].record_guarded && sp[host_i].record_as.is_none());
    assert_eq!(sp[host_i].info.name, "Juvi Raptor");
    assert!(!sp[renamed_i].record_guarded && sp[renamed_i].record_as.is_some());

    // An add-on that replaces the host's block (a rename) is the written
    // file's top-level identity too: the base follows it at the same index,
    // and the new name in context is no change.
    let mut with_addon = combined.clone();
    let blocks = &mut with_addon
        .sections
        .iter_mut()
        .find(|s| s.name == "characters")
        .expect("characters")
        .blocks;
    for e in blocks[host_i]
        .entries
        .iter_mut()
        .filter(|e| e.key == "name")
    {
        e.value = "'Raptor Plus'".into();
    }
    let mut after = reg.clone();
    after.set_bases(&with_addon);
    let name_of = |r: &c2_formats::species_reg::Registry, i: usize| {
        r.characters
            .iter()
            .find(|c| c.index == i)
            .and_then(|c| c.base.as_ref())
            .map(|b| b.name.clone())
    };
    assert_eq!(name_of(&after, host_i).as_deref(), Some("Raptor Plus"));
    assert_eq!(name_of(&after, renamed_i), Some(renamed_name.clone()));
    // Missing metadata: no `_RES.TXT` block for an index, no base, no guard.
    let mut short = reg.clone();
    short.set_bases(&ResTxt::default());
    assert!(short.characters.iter().all(|c| c.base.is_none()));
    let mut sp = species_in(
        &combined,
        &Hunt {
            area: Some(1),
            time: 1,
            picked: Bits::NONE,
        },
    );
    assert_eq!(registry::apply(&mut sp, &short, Some(1)).guarded, 0);
    drop(fx);
}
