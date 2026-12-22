//! A body shared by variant skins is charged once: the helper's figures and
//! the plan's.
//!
//! Each skin here has 32 KiB of texture, a body of 200 KiB of sounds and 500
//! KiB of main memory, and 24 KiB a drawn animal (so 2 KiB of indices and 48
//! KiB of world mesh): 34 linear and 48 main beyond the body.

use super::*;
use crate::budget::{plan, Request};
use crate::rules::{HuntRules, Role};
use c2_formats::bits::Bits;
use c2_formats::res_txt::{CharacterDef, ResData};

/// Skins `S0`.. of one body, after a hunter `H`. `body_lines`: as the cooker
/// writes them since bodies are shared; else as an older pack.
fn pack(skins: usize, body_lines: bool) -> PackInfo {
    let mut t = String::from(
        "pack = 5\nlinear_kb = 100000\nheap_kb = 100000\ncost.hunt = 100\ncost.AREA1 = 200\n\
         heap.AREA1 = 1000\nheapbase.AREA1 = 900\nambients.AREA1 =\n\
         cost.m:H = 150\nheap.m:H = 400\ninst.m:H = 24\n",
    );
    for k in 0..skins {
        t += &format!("cost.m:S{k} = 232\nheap.m:S{k} = 500\ninst.m:S{k} = 24\n");
        if body_lines {
            t += &format!("skin.m:S{k} = S0\n");
        }
    }
    if body_lines {
        t += "body.m:S0 = 500,200\n";
    }
    PackInfo::parse(&t)
}

/// The hunter, then the skins as one menu slot's characters.
fn rules(skins: usize) -> HuntRules {
    let keys: Vec<String> = std::iter::once("H".to_string())
        .chain((0..skins).map(|k| format!("S{k}")))
        .collect();
    let mut roles = vec![Role::Slot(0); keys.len()];
    roles[0] = Role::Hunter;
    HuntRules {
        res: ResData {
            characters: vec![CharacterDef::default(); keys.len()],
            ..Default::default()
        },
        tables: None,
        roles,
        keys,
    }
}

/// The models of `skins` skins, one after the other.
fn loaded(info: &PackInfo, skins: usize) -> Kb {
    let keys: Vec<String> = (0..skins).map(|k| format!("S{k}")).collect();
    let mut seen: Vec<&str> = Vec::new();
    let mut sum = Kb::default();
    for k in &keys {
        let kb = added(info, k, &seen, &seen);
        sum.linear += kb.linear;
        sum.heap += kb.heap;
        seen.push(k);
    }
    sum
}

fn kb(linear: usize, heap: usize) -> Kb {
    Kb { linear, heap }
}

#[test]
fn one_skin_costs_what_it_did() {
    assert_eq!(loaded(&pack(1, true), 1), kb(232, 500));
    assert_eq!(loaded(&pack(1, false), 1), kb(232, 500));
}

#[test]
fn a_second_skin_adds_only_its_own_share() {
    assert_eq!(loaded(&pack(2, true), 2), kb(232 + 34, 500 + 48));
}

#[test]
fn sixteen_skins_charge_the_body_once() {
    let all = loaded(&pack(16, true), 16);
    assert_eq!(all, kb(232 + 15 * 34, 500 + 15 * 48));
    assert_eq!(all, kb(742, 1220));
    assert!(all.linear < 16 * 232 && all.heap < 16 * 500);
}

#[test]
fn an_older_pack_charges_every_model() {
    let info = pack(16, false);
    assert_eq!(loaded(&info, 16), kb(16 * 232, 16 * 500));
    // Skin lines without the body's figures share nothing either.
    let info = PackInfo::parse("cost.m:A = 9\nskin.m:A = A\nskin.m:B = A\nbody.m:A = x\n");
    assert_eq!(added(&info, "B", &["A"], &["A"]), model_kb(&info, "B"));
}

/// The plan's figures for a slot of `skins` skins with memory to spare:
/// every skin loaded, and as many animals as a plan allows (256).
fn planned(skins: usize, body_lines: bool) -> Kb {
    let request = Request {
        area: "AREA1".into(),
        hunting: true,
        targets: Bits::bit(10),
        huntable_want: 1,
        ..Default::default()
    };
    let p = plan(&pack(skins, body_lines), &rules(skins), &request);
    assert!(p.fits);
    assert_eq!(p.huntables.len(), skins);
    p.used
}

#[test]
fn the_plan_charges_a_shared_body_once() {
    let (linear, heap) = (100 + 200 + 150 + 256 * 24, 900 + 256 * 4);
    assert_eq!(planned(1, true), kb(linear + 232, heap + 500));
    assert_eq!(planned(2, true), kb(linear + 266, heap + 548));
    assert_eq!(planned(16, true), kb(linear + 742, heap + 1220));
    assert_eq!(planned(2, false), kb(linear + 464, heap + 1000));
    assert_eq!(planned(16, false), kb(linear + 16 * 232, heap + 16 * 500));
}

#[test]
fn a_hunt_without_a_plan_charges_a_shared_body_once() {
    let request = Request {
        area: "AREA1".into(),
        targets: Bits::bit(10),
        ..Default::default()
    };
    let used = |body_lines| plan(&pack(2, body_lines), &rules(2), &request).used;
    assert_eq!(used(true), kb(450 + 266, 1000 + 548));
    assert_eq!(used(false), kb(450 + 464, 1000 + 1000));
}

#[test]
fn a_hunter_of_the_same_body_shares_its_sounds() {
    let info = PackInfo::parse(
        "cost.m:H = 232\nheap.m:H = 500\ninst.m:H = 24\n\
         cost.m:A = 232\nheap.m:A = 500\ninst.m:A = 24\n\
         skin.m:H = H\nskin.m:A = H\nbody.m:H = 500,200\n",
    );
    // Sounds once; the animal's main memory is still charged in full, as a
    // hunter's is never counted.
    assert_eq!(added(&info, "A", &["H"], &[]), kb(34, 500));
    assert_eq!(added(&info, "H", &["A"], &[]), kb(34, 500));
}

#[test]
fn the_trophy_room_charges_a_shared_body_once() {
    let keys = rules(3).keys;
    let costs = |body_lines| room(&pack(3, body_lines), &keys, [0], &[1, 2, 3, 9]);
    let (hunter, shown) = costs(true);
    assert_eq!(hunter, 150);
    assert_eq!(
        shown,
        [
            (1, Some(kb(232, 500))),
            (2, Some(kb(34, 48))),
            (3, Some(kb(34, 48))),
            (9, None)
        ]
    );
    let (_, old) = costs(false);
    assert_eq!(old[1], (2, Some(kb(232, 500))));
}
