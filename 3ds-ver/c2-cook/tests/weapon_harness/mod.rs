//! Reading cooked packs as the 3DS does, for the weapon model tests: its own
//! `rules.rs` and `pack_info.rs`, `c2-core`'s loader, and a reference pack in
//! which each source file is some weapon's only model.
//!
//! The test declares `mod pack_info;`, `mod rules;` and `mod weapon_fixtures;`.
//! `C2_COOK_BIN` runs another cooker binary.
#![allow(clippy::expect_used, dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

use c2_core::area::TimeOfDay;
use c2_core::game::WeaponAnims;
use c2_formats::bits::Bits;
use c2_formats::cooked::parse_pack;
use c2_vfs::{PackBackend, Vfs};

use crate::pack_info::{self, PackInfo, WeaponModel};
use crate::rules::Rules;
use crate::weapon_fixtures::*;

pub const TIMES: [TimeOfDay; 3] = [TimeOfDay::Dusk, TimeOfDay::Day, TimeOfDay::Night];

pub fn cooker() -> PathBuf {
    std::env::var_os("C2_COOK_BIN")
        .map_or_else(|| env!("CARGO_BIN_EXE_c2-cook").into(), PathBuf::from)
}

pub fn run(args: &[&std::ffi::OsStr]) -> (bool, String) {
    run_with(&cooker(), args)
}

pub fn run_with(bin: &Path, args: &[&std::ffi::OsStr]) -> (bool, String) {
    let out = Command::new(bin).args(args).output().expect("c2-cook");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text += &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

/// Cooks `game` (with `extra` arguments) to `out`; what the cooker said.
pub fn cook(game: &Path, extra: &[&std::ffi::OsStr], out: &Path) -> String {
    cook_for("o3ds", game, extra, out)
}

pub fn cook_for(target: &str, game: &Path, extra: &[&std::ffi::OsStr], out: &Path) -> String {
    cook_with(&cooker(), target, game, extra, out)
}

pub fn cook_with(
    bin: &Path,
    target: &str,
    game: &Path,
    extra: &[&std::ffi::OsStr],
    out: &Path,
) -> String {
    let mut args: Vec<&std::ffi::OsStr> = vec![
        "--game".as_ref(),
        game.as_os_str(),
        "--target".as_ref(),
        target.as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ];
    args.extend_from_slice(extra);
    let (ok, text) = run_with(bin, &args);
    assert!(ok, "cook failed:\n{text}");
    text
}

pub struct Pack {
    pub vfs: Vfs,
    pub info: PackInfo,
    pub rules: Rules,
    /// Every entry: its offset in the file and bytes.
    pub entries: BTreeMap<String, (u32, Vec<u8>)>,
}

pub fn open(path: &Path) -> Pack {
    let bytes = std::fs::read(path).expect("pack");
    let entries = parse_pack(&bytes)
        .expect("parses")
        .into_iter()
        .map(|(e, d)| (e.name, (e.offset, d.to_vec())))
        .collect();
    let mut vfs = Vfs::new();
    vfs.push("pack", Box::new(PackBackend::open(path).expect("open")));
    let info = PackInfo::parse(&String::from_utf8_lossy(
        &vfs.read("C2RS/INFO.TXT").expect("INFO"),
    ));
    let rules = Rules::load(&vfs).expect("rules");
    Pack {
        vfs,
        info,
        rules,
        entries,
    }
}

/// A model as the pack holds it.
#[derive(Debug, PartialEq)]
pub struct Held {
    pub car: Vec<u8>,
    pub texture: Vec<u8>,
    pub sounds: Vec<Option<Vec<u8>>>,
}

fn held_sounds(p: &Pack, m: &WeaponModel, count: usize) -> Vec<Option<Vec<u8>>> {
    (0..count).map(|k| p.vfs.read(&m.sound(k)).ok()).collect()
}

pub fn held(p: &Pack, m: &WeaponModel) -> Option<Held> {
    let car = p.vfs.read(&m.car).ok()?;
    let sounds = c2_formats::car::parse(&car).expect("car").sounds.len();
    Some(Held {
        texture: p.vfs.read(&m.texture).ok()?,
        sounds: held_sounds(p, m, sounds),
        car,
    })
}

/// What cooking each distinct model of `dirs` (later folders win) gives, by
/// weapon key: a pack in which each is a weapon's only model.
pub fn reference(
    target: &str,
    scratch: &Path,
    dirs: &[&Path],
    files: &BTreeSet<String>,
) -> BTreeMap<String, Held> {
    let source = |file: &str| {
        dirs.iter().rev().find_map(|d| {
            let file = file.replace('\\', "/");
            let p = c2_mods::pack::find_path(d, &format!("HUNTDAT/WEAPONS/{file}"))?;
            std::fs::read(p).ok()
        })
    };
    let there: Vec<(&String, Vec<u8>)> =
        files.iter().filter_map(|f| Some((f, source(f)?))).collect();
    const NONE: &[(&str, &str)] = &[];
    let names: Vec<String> = (0..there.len()).map(|i| format!("r{i}.car")).collect();
    let guns: Vec<Gun> = names
        .iter()
        .map(|n| gun("Reference", n.clone().leak(), NONE))
        .collect();
    let dir = game(scratch, "reference", 1, &guns, guns.len(), &[]);
    for (name, (_, data)) in names.iter().zip(&there) {
        write(&dir, &format!("HUNTDAT/WEAPONS/{name}"), data);
    }
    let out = scratch.join("reference.c2pk");
    cook_for(target, &dir, &[], &out);
    let pack = open(&out);
    there
        .iter()
        .enumerate()
        .map(|(i, (file, _))| {
            let m = WeaponModel::own(i, &names[i]);
            let h = held(&pack, &m).expect("reference model");
            (pack_info::weapon_key(file), h)
        })
        .collect()
}

/// One weapon in one hunt: the file its rules name, and the model the 3DS
/// loads for it.
pub struct Context {
    pub area: String,
    pub time: TimeOfDay,
    pub picked: Bits,
    /// The weapon's number.
    pub index: usize,
    pub weapon: String,
    pub file: String,
    pub model: Option<Rc<Held>>,
    pub anims: WeaponAnims,
}

/// Every weapon of every hunt of `p`, looked up and loaded as `Game::load`
/// does.
pub fn contexts(p: &Pack) -> Vec<Context> {
    let mut out = Vec::new();
    // Each packed model read once, however many hunts take it.
    let mut seen: BTreeMap<(String, String), Rc<Held>> = BTreeMap::new();
    for area in p.info.areas.iter().filter(|a| a.starts_with("AREA")) {
        for time in TIMES {
            for picked in [Bits::NONE, Bits::bit(10), Bits::ALL] {
                let hunt = p.rules.hunt_with(area, time, picked, &[]);
                let models: Vec<Option<WeaponModel>> = hunt
                    .res
                    .weapons
                    .iter()
                    .enumerate()
                    .map(|(i, d)| p.info.weapon_model(i, d.file.as_deref().unwrap_or("")))
                    .collect();
                let loaded = c2_core::load::weapons_from(&p.vfs, &hunt.res, &|i, _| {
                    Some(models[i].as_ref()?.car.clone())
                });
                for (i, w) in loaded.into_iter().enumerate() {
                    let model = w.car.as_ref().and_then(|_| {
                        let m = models[i].as_ref().expect("model");
                        let key = (m.car.clone(), m.texture.clone());
                        if !seen.contains_key(&key) {
                            seen.insert(key.clone(), Rc::new(held(p, m)?));
                        }
                        let held = &seen[&key];
                        // Sounds go by the weapon's own prefix: two weapons
                        // can share a car and texture and not them.
                        Some(if held_sounds(p, m, held.sounds.len()) == held.sounds {
                            held.clone()
                        } else {
                            Rc::new(self::held(p, m)?)
                        })
                    });
                    out.push(Context {
                        area: area.clone(),
                        time,
                        picked,
                        index: i,
                        weapon: w.info.name.clone(),
                        file: w.info.file,
                        model,
                        anims: w.anims,
                    });
                }
            }
        }
    }
    out
}

/// How context `c`'s model differs from the reference pack's for its file,
/// if it does.
pub fn difference(c: &Context, want: &BTreeMap<String, Held>) -> Option<&'static str> {
    let expected = want.get(&pack_info::weapon_key(&c.file));
    if c.model.as_deref() == expected {
        return None;
    }
    Some(match (c.model.as_deref(), expected) {
        (None, _) => "no model",
        (_, None) => "a model in place of a missing one",
        _ => "another model",
    })
}
