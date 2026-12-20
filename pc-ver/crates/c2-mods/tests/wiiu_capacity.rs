//! C6-F3: a Wii U hunt never needs more actor-atlas slots than there are.
//! Picking a menu class loads every character behind it, so a large game's
//! picks can need more than the atlas holds; such a hunt is refused instead
//! of reaching the console's atlas, which stops the app. The console's own
//! `install.rs` and `hunt_setup.rs` over synthetic games.
#![allow(dead_code)] // included console sources: some items are read only by the console build
#![allow(clippy::expect_used)]

extern crate alloc;

// The Wii U sources keep their own workspace's style.
#[allow(dead_code)]
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/pick_mask.rs"]
mod pick_mask;
#[path = "../../../../wiiu-ver/perf-probe/src/install.rs"]
mod install;
#[allow(dead_code)]
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/hunt_setup.rs"]
mod hunt_setup;
mod weapon_fixtures;
mod wiiu_fixtures;

use c2_vfs::{MemBackend, Vfs};
use weapon_fixtures::*;
use wiiu_fixtures::*;

use hunt_setup::{HuntChoice, Loaded, MODEL_SLOTS};

/// A game: a hunter; menu class 0 of `big` animals and class 1 of `small`;
/// `ambient` ambient animals; `guns` weapons, the first with a muzzle flash
/// when `muzzle`; and `bare` more class 0 animals without their model.
#[derive(Clone, Copy, Default)]
struct Shape {
    big: usize,
    small: usize,
    ambient: usize,
    guns: usize,
    muzzle: bool,
    bare: usize,
}

fn game(s: Shape) -> install::Install {
    let guns: Vec<String> = (0..s.guns)
        .map(|g| {
            let flash = if s.muzzle && g == 0 {
                " muzzflash = TRUE\n}\n"
            } else {
                "}\n"
            };
            let plain = weapon(&format!("gun{g}"), "gun.car", "bullet1.tga", 1);
            let open = plain.trim_end().strip_suffix('}').expect("block");
            format!("{open}{flash}")
        })
        .collect();
    // A spawn link with a ratio: an ambient animal needs one to come here.
    let link = " spawninfo {\n  spawngroup = 0\n  spawnratio = 1\n }\n";
    let animal = |name: String, file: &str, ai: u32, slot: i32| {
        format!("{{\n name = '{name}'\n file = '{file}'\n ai = {ai}\n callNo = {slot}\n{link}}}\n")
    };
    let characters: String = (0..s.big)
        .map(|n| animal(format!("big{n}"), "animal.car", 15, 0))
        .chain((0..s.small).map(|n| animal(format!("small{n}"), "animal.car", 15, 1)))
        .chain((0..s.ambient).map(|n| animal(format!("amb{n}"), "animal.car", 1, -1)))
        .chain((0..s.bare).map(|n| animal(format!("bare{n}"), "gone.car", 15, 0)))
        .collect();
    let res = format!(
        "weapons {{\n{}}}\ncharacters {{\n{HUNTER}{characters}}}\n{TABLES}{}.\n",
        guns.concat(),
        prices(100, &[10], &[1, 2], &vec![0; s.guns]),
    );
    let names: Vec<String> = (0..s.guns).map(|g| format!("gun{g}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let menu = menu(
        &[("Big", 15), ("Small", 15)],
        &names,
        &prices(100, &[10], &[1, 2], &vec![0; s.guns]),
    );
    let (map, rsc) = area();
    let mut mem = MemBackend::new();
    mem.insert("HUNTDAT/_RES.TXT", res.into_bytes());
    mem.insert("HUNTDAT/_MENU.TXT", menu.into_bytes());
    mem.insert("HUNTDAT/hunter.car", tagged(1));
    mem.insert("HUNTDAT/animal.car", tagged(2));
    mem.insert("HUNTDAT/WEAPONS/gun.car", tagged(3));
    mem.insert("HUNTDAT/MUZZ4.CAR", tagged(4));
    mem.insert("HUNTDAT/AREAS/AREA1.MAP", map);
    mem.insert("HUNTDAT/AREAS/AREA1.RSC", rsc);
    let mut vfs = Vfs::new();
    vfs.push("game", Box::new(mem));
    install::Install::open(vfs, info()).expect("rules")
}

/// The menu bit of class `name`.
fn class(inst: &install::Install, name: &str) -> u64 {
    1 << inst
        .animals
        .iter()
        .position(|a| a.name == name)
        .expect("class")
}

fn load(inst: &install::Install, animals: u64, weapons: u32) -> Result<Loaded, i32> {
    let choice = HuntChoice {
        animals: pick_mask::PickMask::from_u64(animals),
        weapons: pick_mask::PickMask::from_u64(u64::from(weapons)),
        ambient: 1,
        ..Default::default()
    };
    hunt_setup::load(Some(inst), &choice, &hunt_setup::new_save(), 7)
}

/// The slots a loaded hunt's atlas takes, as the console counts them.
fn slots(l: &Loaded) -> usize {
    l.cars.iter().filter(|c| c.is_some()).count()
        + l.weapon_cars.len()
        + usize::from(l.muzzle.is_some())
}

fn fits(inst: &install::Install, animals: u64, weapons: u32) -> usize {
    let choice = HuntChoice {
        animals: pick_mask::PickMask::from_u64(animals),
        weapons: pick_mask::PickMask::from_u64(u64::from(weapons)),
        ambient: 1,
        ..Default::default()
    };
    assert!(!hunt_setup::too_many_models(inst, &choice));
    let l = load(inst, animals, weapons).unwrap_or_else(|e| panic!("load error {e}"));
    let n = slots(&l);
    assert!(n <= MODEL_SLOTS, "{n} slots");
    n
}

fn refused(inst: &install::Install, animals: u64, weapons: u32) {
    let choice = HuntChoice {
        animals: pick_mask::PickMask::from_u64(animals),
        weapons: pick_mask::PickMask::from_u64(u64::from(weapons)),
        ambient: 1,
        ..Default::default()
    };
    // The menu's check agrees with the loader's.
    assert!(hunt_setup::too_many_models(inst, &choice));
    match load(inst, animals, weapons) {
        Err(e) => assert_eq!(e, -25),
        Ok(l) => panic!("loaded {} models into {MODEL_SLOTS} slots", slots(&l)),
    }
}

#[test]
fn a_class_that_fills_the_atlas_loads_and_one_more_animal_is_refused() {
    // The hunter, one weapon and the class.
    let inst = game(Shape {
        big: MODEL_SLOTS - 2,
        guns: 1,
        ..Default::default()
    });
    assert_eq!(fits(&inst, class(&inst, "Big"), 1), MODEL_SLOTS);
    let inst = game(Shape {
        big: MODEL_SLOTS - 1,
        guns: 1,
        ..Default::default()
    });
    refused(&inst, class(&inst, "Big"), 1);
}

#[test]
fn two_classes_that_fit_alone_are_refused_together() {
    let inst = game(Shape {
        big: 40,
        small: 30,
        guns: 1,
        ..Default::default()
    });
    let (big, small) = (class(&inst, "Big"), class(&inst, "Small"));
    assert_eq!(fits(&inst, big, 1), 42);
    assert_eq!(fits(&inst, small, 1), 32);
    refused(&inst, big | small, 1);
}

#[test]
fn weapons_and_the_muzzle_flash_take_slots_of_their_own() {
    // 56 animals and the hunter leave six slots.
    let inst = game(Shape {
        big: MODEL_SLOTS - 7,
        guns: 8,
        ..Default::default()
    });
    let big = class(&inst, "Big");
    assert_eq!(fits(&inst, big, 0b11_1111), MODEL_SLOTS);
    refused(&inst, big, 0b111_1111);
    let inst = game(Shape {
        big: MODEL_SLOTS - 7,
        guns: 8,
        muzzle: true,
        ..Default::default()
    });
    let big = class(&inst, "Big");
    assert_eq!(fits(&inst, big, 0b01_1111), MODEL_SLOTS);
    refused(&inst, big, 0b11_1111);
}

#[test]
fn ambient_animals_give_way_instead_of_refusing_the_hunt() {
    let inst = game(Shape {
        big: MODEL_SLOTS - 4,
        ambient: 10,
        guns: 1,
        ..Default::default()
    });
    assert_eq!(fits(&inst, class(&inst, "Big"), 1), MODEL_SLOTS);
}

#[test]
fn an_animal_without_its_model_takes_no_slot() {
    let inst = game(Shape {
        big: MODEL_SLOTS - 2,
        bare: 3,
        guns: 1,
        ..Default::default()
    });
    assert_eq!(fits(&inst, class(&inst, "Big"), 1), MODEL_SLOTS);
}

#[test]
fn a_survival_too_big_for_the_atlas_is_refused() {
    // A survival loads every class.
    let inst = game(Shape {
        big: 40,
        small: 30,
        guns: 3,
        ..Default::default()
    });
    let choice = HuntChoice {
        mode: hunt_setup::MODE_SURVIVAL,
        survival: 1,
        ..Default::default()
    };
    match hunt_setup::load(Some(&inst), &choice, &hunt_setup::new_save(), 7) {
        Err(e) => assert_eq!(e, -25),
        Ok(l) => panic!("loaded {} models into {MODEL_SLOTS} slots", slots(&l)),
    }
    assert!(hunt_setup::too_many_models(&inst, &choice));
    let text = hunt_setup::load_error_text(-25);
    assert!(text.contains("-25") && text.contains("fewer"), "{text}");
}
