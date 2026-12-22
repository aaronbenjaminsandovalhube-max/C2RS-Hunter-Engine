//! Variant skins through the cooker binary: models that differ by skin alone
//! share one stored body (`.CAR` and sounds) and keep their own textures.
//! Synthetic game.
//!
//! `C2_COOK_BIN` runs another cooker binary.
#![allow(clippy::expect_used)]

#[path = "../../c2-3ds/src/bodies.rs"]
#[allow(dead_code)]
mod bodies;
#[path = "../../c2-3ds/src/pack_info.rs"]
#[allow(dead_code)]
mod pack_info;
#[path = "../../c2-3ds/src/rules.rs"]
#[allow(dead_code)]
mod rules;
mod weapon_fixtures;
mod weapon_harness;

use std::rc::Rc;

use c2_core::area::TimeOfDay;
use c2_formats::bits::Bits;
use c2_formats::car;
use weapon_fixtures::*;
use weapon_harness::*;

/// `body` 5 in `skin`, changed by `edit`.
fn variant(skin: u8, edit: impl FnOnce(&mut car::Car)) -> Vec<u8> {
    let mut c = car::parse(&model(skin, 5)).expect("car");
    edit(&mut c);
    car::write(&c)
}

#[test]
fn skins_of_one_body_store_it_once() {
    let scratch = Scratch::new("bodies");
    let dir = game(
        &scratch.0,
        "skins",
        1,
        &[gun("Pistol", "pistol.car", &[])],
        1,
        &[("pistol.car", 2, 2)],
    );
    let animals = [
        ("alpha", variant(2, |_| {})),
        ("beta", variant(3, |_| {})),
        ("mesh", variant(2, |c| c.mesh.vertices[0].x += 1.0)),
        ("anim", variant(2, |c| c.animations[0].data[0] += 1)),
        ("voice", variant(2, |c| c.sounds[0].pcm[1] ^= 0x40)),
    ];
    let mut characters = String::new();
    for (name, data) in &animals {
        write(&dir, &format!("HUNTDAT/{name}.car"), data);
        characters += &format!("{{\n name = '{name}'\n file = '{name}.car'\n ai = 10\n}}\n");
    }
    let res = dir.join("HUNTDAT/_RES.TXT");
    let text = std::fs::read_to_string(&res).expect("_RES.TXT");
    assert!(text.contains("ai = 0\n}\n}\n"), "{text}");
    let text = text.replace("ai = 0\n}\n}\n", &format!("ai = 0\n}}\n{characters}}}\n"));
    write(&dir, "HUNTDAT/_RES.TXT", text.as_bytes());

    let out = scratch.0.join("skins.c2pk");
    cook(&dir, &[], &out);
    let pack = open(&out);
    let info = String::from_utf8_lossy(&pack.vfs.read("C2RS/INFO.TXT").expect("INFO")).into_owned();
    let line = |start: &str| info.lines().find(|l| l.starts_with(start));

    // One body line per body, named after its first model; a skin line per
    // model.
    assert!(line("body.m:ALPHA = ").is_some(), "{info}");
    assert!(line("body.m:BETA = ").is_none(), "{info}");
    assert_eq!(line("skin.m:ALPHA "), Some("skin.m:ALPHA = ALPHA"));
    assert_eq!(line("skin.m:BETA "), Some("skin.m:BETA = ALPHA"));
    for key in ["MESH", "ANIM", "VOICE", "HUNTER"] {
        assert_eq!(
            line(&format!("skin.m:{key} ")),
            Some(format!("skin.m:{key} = {key}").as_str()),
            "{info}"
        );
        assert!(line(&format!("body.m:{key} = ")).is_some(), "{info}");
    }
    // The older figures stay, for each skin.
    for key in ["ALPHA", "BETA"] {
        assert!(line(&format!("cost.m:{key} = ")).is_some(), "{info}");
        assert!(line(&format!("heap.m:{key} = ")).is_some(), "{info}");
        assert!(line(&format!("inst.m:{key} = ")).is_some(), "{info}");
    }

    // The app loads the two skins' body once.
    let parsed = pack_info::PackInfo::parse(&info);
    let hunt = rules::Rules::load(&pack.vfs).expect("rules").hunt_with(
        "AREA1",
        TimeOfDay::Day,
        Bits::default(),
        &[],
    );
    let (_, cars) = bodies::species(&pack.vfs, &hunt.res, &parsed, &hunt.keys, &|_| true);
    let car = |key: &str| {
        let i = hunt.keys.iter().position(|k| k == key).expect("key");
        cars[i].clone().expect("car")
    };
    assert!(Rc::ptr_eq(&car("ALPHA"), &car("BETA")));
    assert!(!Rc::ptr_eq(&car("ALPHA"), &car("MESH")));

    let at = |name: &str| {
        pack.entries
            .get(name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    // The body is stored once, the textures each.
    assert_eq!(at("HUNTDAT/alpha.car"), at("HUNTDAT/beta.car"));
    assert_eq!(at("C2RS/SND/M/ALPHA/0.PCM"), at("C2RS/SND/M/BETA/0.PCM"));
    assert_ne!(at("C2RS/M/ALPHA.TX").0, at("C2RS/M/BETA.TX").0);
    assert_ne!(at("C2RS/M/ALPHA.TX").1, at("C2RS/M/BETA.TX").1);
    for other in ["mesh", "anim"] {
        assert_ne!(
            at("HUNTDAT/alpha.car").0,
            at(&format!("HUNTDAT/{other}.car")).0
        );
    }
    assert_ne!(
        at("C2RS/SND/M/ALPHA/0.PCM").0,
        at("C2RS/SND/M/VOICE/0.PCM").0
    );
}
