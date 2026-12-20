//! `--picked` slot numbering and the placement loop, on synthetic data.

use super::*;
use c2_formats::car::{Animation, Car};

/// Slot 0's animal spawns only when slot 0 is picked; slot 10's only when
/// slot 10 is; the third always.
const RES: &str = "spawntable {\n\
spawngroup {\n spawnmin = 2\n spawnmax = 2\n}\n\
spawngroup {\n spawnmin = 2\n spawnmax = 2\n}\n\
spawngroup {\n spawnmin = 2\n spawnmax = 2\n}\n\
}\n\
characters {\n\
{\n name = 'SlotZero'\n file = 'a.car'\n ai = 10\n callNo = 0\n runAnim = 0\n walkAnim = 0\n\
overwrite char0 {\nspawninfo{\n spawngroup = 0\n spawnratio = 1\n}\n}\n}\n\
{\n name = 'SlotTen'\n file = 'b.car'\n ai = 10\n callNo = 10\n runAnim = 0\n walkAnim = 0\n\
overwrite char10 {\nspawninfo{\n spawngroup = 1\n spawnratio = 1\n}\n}\n}\n\
{\n name = 'Always'\n file = 'c.car'\n ai = 10\n callNo = 2\n runAnim = 0\n walkAnim = 0\n\
spawninfo{\n spawngroup = 2\n spawnratio = 1\n}\n}\n\
}\n";

fn stand_ins(res: &c2_formats::res_txt::ResData) -> Vec<Species> {
    let car = Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: vec![Animation {
            name_raw: [0; 32],
            kps: 10,
            frames: 2,
            data: Vec::new(),
        }],
        sounds: Vec::new(),
        anim_sounds: None,
        trailing: Vec::new(),
    };
    res.characters
        .iter()
        .map(|d| Species::new(DinoInfo::from_def(d), &car))
        .collect()
}

fn run(picked: &str) -> Column {
    let res = ResTxt::parse(RES).unwrap_or_else(|e| panic!("{e}"));
    let h = Hunt {
        area: Some(1),
        time: 1,
        picked: picked_bits(picked).unwrap_or_else(|e| panic!("{e}")),
    };
    simulate(&Area::flat(40), &res, &h, 20, stand_ins).1
}

#[test]
fn slots_are_plain_bits() {
    let b = |s: &str| picked_bits(s).unwrap_or_else(|e| panic!("{e}"));
    assert!(b("0").has(0) && !b("0").has(10));
    assert!(b("9").has(9) && !b("9").has(19));
    assert!(b("10").has(10) && !b("10").has(0));
    assert!(b("1013").has(1013));
    assert!(picked_bits("1024").is_err());
    assert!(picked_bits("x").is_err());
    assert_eq!(b("none"), Bits::NONE);
    assert_eq!(b(""), Bits::NONE);
    assert_eq!(b("0, 3"), {
        let mut x = Bits::NONE;
        x.set(0);
        x.set(3);
        x
    });
    let all = b("all");
    assert!(all.has(0) && all.has(9) && all.has(10) && all.has(511));
}

#[test]
fn picking_slot_0_spawns_slot_0s_animal_only() {
    let none = run("none");
    let zero = run("0");
    let ten = run("10");
    let all = run("all");
    // Always present; the others only when their own slot is picked.
    assert_eq!(none.present, [0, 0, 20]);
    assert_eq!(zero.present, [20, 0, 20]);
    assert_eq!(ten.present, [0, 20, 20]);
    assert_eq!(all.present, [20, 20, 20]);
}

#[test]
fn the_same_seeds_give_the_same_columns() {
    assert_eq!(run("0,10"), run("0,10"));
    assert_eq!(run("all").total, run("all").total);
}

#[test]
fn the_placement_hash_follows_the_placement() {
    assert_eq!(run("0").placement, run("0").placement);
    assert_ne!(run("none").placement, run("0").placement);
    // An unselectable mark on an animal that is not placed either way
    // leaves the placement as it was (the registry's menu identity, P5).
    let res = ResTxt::parse(&RES.replace(
        "name = 'SlotTen'\n file = 'b.car'\n ai = 10\n callNo = 10\n",
        "name = 'SlotTen'\n file = 'b.car'\n ai = 10\n callNo = 10\n menuSlot = -2\n",
    ))
    .unwrap_or_else(|e| panic!("{e}"));
    let h = Hunt {
        area: Some(1),
        time: 1,
        picked: picked_bits("0").unwrap_or_else(|e| panic!("{e}")),
    };
    let marked = simulate(&Area::flat(40), &res, &h, 20, stand_ins).1;
    assert_eq!(marked.placement, run("0").placement);
}
