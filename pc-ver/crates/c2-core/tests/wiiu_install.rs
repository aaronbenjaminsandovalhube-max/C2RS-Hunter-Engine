#![cfg(feature = "portable-load")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![allow(dead_code)] // included console sources: some items are read only by the console build
#![allow(clippy::chunks_exact_to_as_chunks)]
//! The Wii U's installs (`c2-cook --target wiiu`), opened and hunted on the
//! host as the console does: with C2_WIIU_INSTALLS set to install folders
//! (separated by `:`), each one's menu lists, a hunt with every animal and
//! weapon on each area, a restart, a survival and the trophy room.
extern crate alloc;
#[allow(dead_code)]
// The Wii U sources keep their own workspace's style.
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

mod wiiu_common;
use c2_vfs::{Backend, Vfs, VfsError};
use std::path::PathBuf;

/// The install folder by its index (`FILES.TXT`) and upper-case names, as
/// the console reads it (`SdBackend` in lib.rs).
struct Indexed {
    root: PathBuf,
    files: Vec<String>,
}

impl Backend for Indexed {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }
    fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        std::fs::read(self.root.join(path.to_ascii_uppercase()))
            .map_err(|_| VfsError::NotFound { path: path.into() })
    }
}

fn open(dir: &str) -> install::Install {
    let root = PathBuf::from(dir);
    let index = std::fs::read_to_string(root.join("FILES.TXT")).expect("FILES.TXT");
    let files = index.lines().map(String::from).collect();
    let mut vfs = Vfs::new();
    vfs.push(
        "install",
        Box::new(Indexed {
            root: root.clone(),
            files,
        }),
    );
    let info =
        install::Info::parse(&std::fs::read_to_string(root.join("INFO.TXT")).expect("INFO.TXT"));
    install::Install::open(vfs, info).expect("rules")
}

#[test]
fn installs_open_and_hunt() {
    let Ok(dirs) = std::env::var("C2_WIIU_INSTALLS") else {
        eprintln!("C2_WIIU_INSTALLS not set: skipped");
        return;
    };
    for dir in dirs.split(':').filter(|d| !d.is_empty()) {
        let inst = open(dir);
        let names: Vec<&str> = inst.animals.iter().map(|a| a.name.as_str()).collect();
        println!(
            "{dir}: areas {:?}, animals {names:?}, weapons {:?}, trophy room {}",
            inst.areas
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            inst.weapons,
            inst.trophy_room
        );
        assert!(!inst.areas.is_empty() && !inst.animals.is_empty() && !inst.weapons.is_empty());
        let all = pick_mask::PickMask::first(inst.animals.len());
        for area in 0..inst.areas.len() as u32 {
            let mut choice = hunt_setup::HuntChoice {
                area,
                animals: all,
                weapons: pick_mask::PickMask::first(inst.weapons.len()),
                ..Default::default()
            };
            // A large game's every animal needs more models than a hunt
            // holds: refused, so hunt the most that fit, in menu order.
            if hunt_setup::too_many_models(&inst, &choice) {
                let refused =
                    hunt_setup::load(Some(&inst), &choice, &hunt_setup::new_save(), 7).err();
                assert_eq!(refused, Some(hunt_setup::TOO_MANY_MODELS), "{dir}");
                choice.animals =
                    (0..inst.animals.len().min(64)).fold(pick_mask::PickMask::NONE, |picked, i| {
                        let more = hunt_setup::HuntChoice {
                            animals: {
                                let mut m = picked;
                                m.set(i, true);
                                m
                            },
                            ..choice
                        };
                        if hunt_setup::too_many_models(&inst, &more) {
                            picked
                        } else {
                            more.animals
                        }
                    });
                println!(
                    "  {}: every animal is too many; hunting {} of {}",
                    inst.areas[area as usize].file,
                    choice.animals.count(),
                    inst.animals.len()
                );
                assert!(!choice.animals.is_empty(), "{dir}: no animal fits");
            }
            let l = hunt_setup::load(Some(&inst), &choice, &hunt_setup::new_save(), 7)
                .unwrap_or_else(|e| {
                    panic!("{dir} {}: load error {e}", inst.areas[area as usize].file)
                });
            let models = l.cars.iter().filter(|c| c.is_some()).count() + l.weapon_cars.len();
            let placed = l.hunt.herd.chars.len();
            let targets = l
                .hunt
                .herd
                .chars
                .iter()
                .filter(|c| l.hunt.is_target(c))
                .count();
            println!(
                "  {}: {placed} placed ({targets} targets), {models} models, {} weapons, {} calls, fx {}",
                inst.areas[area as usize].file,
                l.weapon_cars.len(),
                l.calls.len(),
                l.fx.iter().filter(|f| !f.is_empty()).count()
            );
            assert!(models <= hunt_setup::MODEL_SLOTS);
            assert!(targets > 0, "no targets placed");
            assert_eq!(l.weapon_cars.len(), inst.weapons.len());
            assert!(!l.calls.is_empty());
            // Every placed animal has its model.
            for c in &l.hunt.herd.chars {
                assert!(
                    l.cars.get(c.ctype).is_some_and(Option::is_some),
                    "ctype {} has no model",
                    c.ctype
                );
            }
            if area == 0 {
                let again = hunt_setup::restart(
                    &l.area,
                    &l.hunt,
                    &choice,
                    l.tables.as_ref(),
                    l.targets,
                    &l.roamers,
                    &hunt_setup::new_save(),
                    8,
                )
                .expect("restart");
                assert!(again.herd.chars.iter().any(|c| again.is_target(c)));
                let survival = hunt_setup::HuntChoice {
                    mode: hunt_setup::MODE_SURVIVAL,
                    ..choice
                };
                let s = hunt_setup::load(Some(&inst), &survival, &hunt_setup::new_save(), 9);
                if hunt_setup::too_many_models(&inst, &survival) {
                    assert_eq!(s.err(), Some(hunt_setup::TOO_MANY_MODELS), "{dir}");
                    println!("  survival: too many animals for one hunt");
                } else {
                    assert!(s.expect("survival").hunt.survival.is_some());
                }
            }
        }
        // A roaming add-on not picked still comes on its own maps.
        for a in &inst.animals {
            let install::Pick::Roamer(r) = a.pick else {
                continue;
            };
            let on = inst.info.roam.get(&r.char).cloned().unwrap_or_default();
            let Some(area) = inst
                .areas
                .iter()
                .position(|x| on.iter().any(|n| n.eq_ignore_ascii_case(&x.file)))
            else {
                continue;
            };
            let choice = hunt_setup::HuntChoice {
                area: area as u32,
                animals: pick_mask::PickMask::from_u64(1),
                ..Default::default()
            };
            let l =
                hunt_setup::load(Some(&inst), &choice, &hunt_setup::new_save(), 3).expect("hunt");
            println!("  {} roams {}, not picked", a.name, inst.areas[area].file);
            assert!(
                l.cars.get(r.char).is_some_and(Option::is_some),
                "{} not loaded",
                a.name
            );
        }
        if inst.trophy_room {
            let choice = hunt_setup::HuntChoice {
                mode: hunt_setup::MODE_TROPHY,
                ..Default::default()
            };
            let l = hunt_setup::load(Some(&inst), &choice, &hunt_setup::new_save(), 1)
                .expect("trophy room");
            assert!(l.hunt.opts.trophy);
        }
    }
}

/// A pack whose `_RULES.TXT` locks the survival budget below the cheapest
/// attacker (a Wii U install failed with -24): the survival starts with the
/// automatic budget, and a failed load names its reason for the title.
#[test]
fn a_locked_survival_budget_below_the_cheapest_attacker_still_starts() {
    let Some((_, mut inst)) = wiiu_common::original() else {
        eprintln!("C2_ORIGINAL_HUNTDAT not set: skipped");
        return;
    };
    inst.inst = c2_formats::rules::Rules::parse(b"lock survival_budget 20\n");
    for kind in 0..2 {
        let choice = hunt_setup::HuntChoice {
            mode: hunt_setup::MODE_SURVIVAL,
            survival: kind,
            weapons: pick_mask::PickMask::from_u64(1),
            ..Default::default()
        };
        let l = hunt_setup::load(Some(&inst), &choice, &hunt_setup::new_save(), 9)
            .expect("survival with a low locked budget");
        let opts = &l.hunt.survival.as_ref().expect("survival").opts;
        let cheapest = opts.roster.iter().map(|(_, c)| *c).min().expect("roster");
        assert!(
            cheapest > 20,
            "the lock must be below the cheapest attacker"
        );
        assert_eq!(opts.initial_budget(), (cheapest * 2).max(10));
        assert!(opts.budget_ready());
    }
    let text = hunt_setup::load_error_text(-24);
    assert!(text.contains("survival") && text.contains("-24"), "{text}");
}
