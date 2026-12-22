//! Synthetic weapon models laid out as the original ones are (see
//! `VANILLA_RIG`): a hand rig's bones joined by its faces, a gun on bones
//! of its own.

use alloc::vec;
use alloc::vec::Vec;

use super::*;
use c2_formats::hands::Hands;
use c2_formats::model::{Face, Mesh, Vertex};

const ID: &str = "sha256:aa";

/// Adds bones `first..` with `counts` vertices each, as one strip of faces
/// over all of them (so faces cross bones, as a hand's do), at `x`.
fn part(m: &mut Mesh, first: i16, counts: &[usize], x: f32) -> core::ops::Range<usize> {
    let start_face = m.faces.len();
    let start = m.vertices.len();
    for (k, &n) in counts.iter().enumerate() {
        for _ in 0..n {
            let i = m.vertices.len() as f32;
            m.vertices.push(Vertex {
                x,
                y: i,
                z: i * 0.5,
                owner: first + k as i16,
                hide: 0,
            });
        }
    }
    for i in start..m.vertices.len().saturating_sub(2) {
        m.faces.push(Face {
            v: [i as i32, i as i32 + 1, i as i32 + 2],
            tu: [0; 3],
            tv: [0; 3],
            flags: 0,
            dmask: 0,
            distant: 0,
            next: 0,
            group: 0,
            reserved: [0; 12],
        });
    }
    start_face..m.faces.len()
}

fn hidden(mask: &HandMask, m: &Mesh) -> Vec<usize> {
    (0..m.faces.len()).filter(|&k| mask.hides(k)).collect()
}

/// The rifle's layout: one hand on bones 1-23, the gun on 24-27.
fn rifle() -> (Mesh, core::ops::Range<usize>, core::ops::Range<usize>) {
    let mut m = Mesh::default();
    let hand = part(&mut m, 1, &VANILLA_RIG, -20.0);
    let gun = part(&mut m, 24, &[80, 67, 12, 8], 0.0);
    (m, hand, gun)
}

#[test]
fn the_original_hand_rig_is_hidden_and_the_gun_kept() {
    let (m, hand, gun) = rifle();
    let mask = HandMask::new(&m, ID, &Hands::default());
    assert_eq!(mask.source, Source::VanillaRig(1));
    assert_eq!(mask.hands, vec![1]);
    assert_eq!(hidden(&mask, &m), hand.collect::<Vec<_>>());
    let shown = mask.apply(&m);
    assert_eq!(shown.faces.len(), gun.len());
    assert_eq!(shown.vertices, m.vertices, "poses still fit");
    assert_eq!(mask.hand_centres(&m).len(), 1);
    assert_eq!(mask.hand_centres(&m)[0][0], -20.0);
}

#[test]
fn the_pistol_has_two_hands() {
    let mut m = Mesh::default();
    let left = part(&mut m, 0, &VANILLA_RIG, -30.0);
    let gun = part(&mut m, 23, &[136, 52, 8], 0.0);
    let right = part(&mut m, 26, &VANILLA_RIG, 30.0);
    let mask = HandMask::new(&m, ID, &Hands::default());
    assert_eq!(mask.source, Source::VanillaRig(2));
    assert_eq!(mask.hands, vec![0, 26]);
    let want: Vec<usize> = left.chain(right).collect();
    assert_eq!(hidden(&mask, &m), want);
    assert_eq!(mask.apply(&m).faces.len(), gun.len());
    let c = mask.hand_centres(&m);
    assert_eq!((c[0][0], c[1][0]), (-30.0, 30.0));
}

#[test]
fn a_mod_gun_reusing_the_original_hands_is_recognised() {
    // A new gun first, on bones 0-5, the original hand after it.
    let mut m = Mesh::default();
    let gun = part(&mut m, 0, &[200, 41, 39, 8, 5, 90], 0.0);
    let hand = part(&mut m, 27, &VANILLA_RIG, -20.0);
    let mask = HandMask::new(&m, ID, &Hands::default());
    assert_eq!(mask.hands, vec![27]);
    assert_eq!(hidden(&mask, &m), hand.collect::<Vec<_>>());
    assert_eq!(mask.apply(&m).faces.len(), gun.len());
}

#[test]
fn an_unrecognised_model_keeps_everything() {
    // A gun part rigged to a hand bone: the signature breaks, so nothing
    // is assumed.
    let mut odd = VANILLA_RIG;
    odd[2] += 1;
    let mut m = Mesh::default();
    part(&mut m, 1, &odd, -20.0);
    part(&mut m, 24, &[80, 67], 0.0);
    // A gun and a hand-like piece on one bone (most mod guns).
    let mut one = Mesh::default();
    part(&mut one, 0, &[300], 0.0);
    part(&mut one, 0, &[120], -20.0);
    // No hands at all (the crossbow), and nothing at all.
    let mut bow = Mesh::default();
    part(&mut bow, 1, &[14, 14, 14, 14, 50, 16], 0.0);
    // Bones that only match part of the rig (it runs off the end).
    let mut short = Mesh::default();
    part(&mut short, 1, &VANILLA_RIG[..22], 0.0);
    for m in [m, one, bow, short, Mesh::default()] {
        let mask = HandMask::new(&m, ID, &Hands::default());
        assert_eq!(mask.source, Source::Unrecognised);
        assert_eq!(mask.hidden_faces(), 0);
        assert_eq!(mask.apply(&m), m, "the whole model");
        assert!(mask.hand_centres(&m).is_empty());
    }
}

#[test]
fn the_model_itself_is_never_changed() {
    let (m, ..) = rifle();
    let before = m.clone();
    let mask = HandMask::new(&m, ID, &Hands::default());
    let _ = mask.apply(&m);
    assert_eq!(m, before, "the first-person weapon draws the model as read");
}

#[test]
fn pieces_are_numbered_by_first_face_and_seams_join() {
    let mut m = Mesh::default();
    let a = part(&mut m, 0, &[5], 0.0);
    let b = part(&mut m, 0, &[4], 50.0);
    // A seam: a third strip whose first vertex sits exactly on one of
    // the first strip's.
    let first = m.vertices[0];
    let seam = part(&mut m, 0, &[3], 99.0);
    let at = m.vertices.len() - 3;
    m.vertices[at] = Vertex { owner: 0, ..first };
    // A broken face is a piece of its own.
    let mut broken = m.faces[0];
    broken.v = [0, 1, 999];
    m.faces.push(broken);
    let p = pieces(&m);
    assert!(a.clone().all(|k| p[k] == 0));
    assert!(b.clone().all(|k| p[k] == 1));
    assert!(seam.clone().all(|k| p[k] == 0), "joined at the seam");
    assert_eq!(p.last(), Some(&2));
    assert_eq!(pieces(&m), p, "the same every time");
}

#[test]
fn overrides_by_content_add_and_remove_parts() {
    let (m, hand, gun) = rifle();
    let parse = |t: &str| Hands::parse(t.as_bytes());
    // Keep all: the recognised hand shows again.
    let h = parse("model sha256:AA\nkeep all\n");
    let mask = HandMask::new(&m, ID, &h);
    assert_eq!((mask.source, mask.hidden_faces()), (Source::Override, 0));
    // Rules for another file (a different mod's model of the same name)
    // don't apply.
    let mask = HandMask::new(&m, "sha256:bb", &h);
    assert_eq!(mask.source, Source::VanillaRig(1));
    // Drop a gun bone on top of the hand; keep the sleeve (bone 1): faces
    // touching it show.
    let h = parse("model sha256:aa\ndrop owner 27\nkeep owner 1\n");
    let mask = HandMask::new(&m, ID, &h);
    let gun_tail = m
        .faces
        .iter()
        .enumerate()
        .filter(|(_, f)| f.v.iter().all(|&v| m.vertices[v as usize].owner == 27))
        .map(|(k, _)| k);
    let sleeve = |k: &usize| {
        m.faces[*k]
            .v
            .iter()
            .any(|&v| m.vertices[v as usize].owner == 1)
    };
    let mut want: Vec<usize> = hand.clone().filter(|k| !sleeve(k)).collect();
    want.extend(gun_tail);
    assert_eq!(hidden(&mask, &m), want);
    // Pieces: the hand strip is piece 0, the gun piece 1. Keeping a piece
    // wins over everything.
    let h = parse("model sha256:aa\nkeep all\ndrop piece 1\n");
    let mask = HandMask::new(&m, ID, &h);
    assert_eq!(hidden(&mask, &m), gun.clone().collect::<Vec<_>>());
    let h = parse("model sha256:aa\nkeep piece 0\n");
    assert_eq!(HandMask::new(&m, ID, &h).hidden_faces(), 0);
    // A one-bone mod gun, its hand piece named by number.
    let mut one = Mesh::default();
    let g = part(&mut one, 0, &[300], 0.0);
    let arm = part(&mut one, 0, &[120], -20.0);
    let h = parse("model sha256:aa\ndrop piece 1\n");
    let mask = HandMask::new(&one, ID, &h);
    assert_eq!(hidden(&mask, &one), arm.collect::<Vec<_>>());
    assert_eq!(mask.apply(&one).faces.len(), g.len());
}

#[test]
fn turning_a_piece_over_writes_the_least_rules() {
    use c2_formats::hands::{Part, Rule};
    let (m, hand, gun) = rifle();
    let piece_of = pieces(&m);
    let (hand_piece, gun_piece) = (piece_of[hand.start], piece_of[gun.start]);
    let faces_of =
        |p: u32| -> Vec<usize> { (0..m.faces.len()).filter(|&k| piece_of[k] == p).collect() };
    // The recognised hand shown again: a keep.
    let rules = toggle_piece(&m, &piece_of, &[], hand_piece);
    assert_eq!(rules, vec![Rule::Keep(Part::Piece(hand_piece))]);
    assert_eq!(HandMask::with_rules(&m, &rules).hidden_faces(), 0);
    // And hidden once more: no rule needed, back to what was recognised.
    let rules = toggle_piece(&m, &piece_of, &rules, hand_piece);
    assert!(rules.is_empty());
    // A gun part hidden: a drop, and only its faces.
    let rules = toggle_piece(&m, &piece_of, &rules, gun_piece);
    assert_eq!(rules, vec![Rule::Drop(Part::Piece(gun_piece))]);
    let mask = HandMask::with_rules(&m, &rules);
    assert!(faces_of(gun_piece).iter().all(|&k| mask.hides(k)));
    assert_eq!(
        mask.hidden_faces(),
        m.faces.len(),
        "the hand still hidden too"
    );
    // Under `keep all`, hiding the hand needs its own drop.
    let rules = toggle_piece(&m, &piece_of, &[Rule::KeepAll], hand_piece);
    assert_eq!(
        rules,
        vec![Rule::KeepAll, Rule::Drop(Part::Piece(hand_piece))]
    );
}

#[test]
fn a_partly_hidden_piece_is_hidden_whole() {
    use c2_formats::hands::{Part, Rule};
    let (m, _, gun) = rifle();
    let piece_of = pieces(&m);
    let p = piece_of[gun.start];
    // One bone of the gun's strip hidden: the piece shows in part.
    let rules = vec![Rule::KeepAll, Rule::Drop(Part::Owner(24))];
    let before = HandMask::with_rules(&m, &rules);
    assert!(gun.clone().any(|k| before.hides(k)) && !gun.clone().all(|k| before.hides(k)));
    let rules = toggle_piece(&m, &piece_of, &rules, p);
    let after = HandMask::with_rules(&m, &rules);
    assert!(gun.clone().all(|k| after.hides(k)));
    // Turned over again: all of it shows, the bone rule notwithstanding.
    let rules = toggle_piece(&m, &piece_of, &rules, p);
    assert!(rules.contains(&Rule::Keep(Part::Piece(p))));
    let shown = HandMask::with_rules(&m, &rules);
    assert!(gun.clone().all(|k| !shown.hides(k)));
}

#[test]
fn barrel_extent_ignores_unreferenced_hand_vertices_and_lateral_limbs() {
    // Rifle-like mesh: hand verts stretch far in Z, gun faces span z=[-100, 100].
    let (m, ..) = rifle();
    let mask = HandMask::new(&m, ID, &Hands::default());
    let gun_only = mask.apply(&m);
    let mut pose = vec![[0.0f32; 3]; gun_only.vertices.len()];
    // Put hand verts at extreme Z values that must be ignored.
    for (i, v) in gun_only.vertices.iter().enumerate() {
        pose[i] = if (1..=23).contains(&v.owner) {
            [0.0, 0.0, -5000.0]
        } else {
            // Gun verts: wide in X (like crossbow limbs), 140 long in Z.
            let x = if i % 2 == 0 { -250.0 } else { 250.0 };
            let z = if i % 4 < 2 { -140.0 } else { 0.0 };
            [x, 0.0, z]
        };
    }
    let extent = gun_only_barrel_extent(&gun_only, &pose).expect("barrel extent");
    assert!(
        (extent - 140.0).abs() < 1e-3,
        "expected 140.0, got {extent}"
    );
}

#[test]
fn weapon_class_normalization_ratios_match_blender_audit() {
    let h = 248.04;
    assert_eq!(weapon_class("pistol.car"), WeaponClass::Sidearm);
    assert_eq!(weapon_class("rifle.car"), WeaponClass::LongGun);
    assert_eq!(weapon_class("shotgun.car"), WeaponClass::LongGun);
    assert_eq!(weapon_class("dbsgun.car"), WeaponClass::LongGun);
    assert_eq!(weapon_class("x_bow.car"), WeaponClass::Crossbow);

    // Sidearm: 0.18 * 248.04 / 126.5 ≈ 0.3529 -> 35%.
    assert_eq!(normalized_scale_percent(126.5, h, WeaponClass::Sidearm), 35);
    // Long gun (shotgun/rifle): 0.44 * 248.04 / 456.56 ≈ 0.24 -> 24%.
    assert_eq!(
        normalized_scale_percent(456.56, h, WeaponClass::LongGun),
        24
    );
    // Crossbow: 0.32 * 248.04 / 143.54 ≈ 0.55 -> 55%.
    assert_eq!(
        normalized_scale_percent(143.54, h, WeaponClass::Crossbow),
        55
    );
}

#[test]
fn procedural_grip_anchors_modded_weapons_within_gun_only_aabb() {
    let h = 248.04;
    let cases = [
        // (label, class, min, max)
        (
            "anachronous smg",
            WeaponClass::Sidearm,
            [-14.0, -84.0, -319.5],
            [14.0, 0.0, -193.0],
        ),
        (
            "anachronous revolver",
            WeaponClass::Sidearm,
            [-69.0, -162.1, -471.2],
            [50.6, 1.8, -3.8],
        ),
        (
            "modded long gun",
            WeaponClass::LongGun,
            [-8.0, -43.5, -233.2],
            [8.5, 8.4, -4.8],
        ),
        (
            "modded crossbow",
            WeaponClass::Crossbow,
            [-96.4, -63.2, -167.2],
            [96.4, 13.8, -23.8],
        ),
    ];

    for (label, class, min, max) in cases {
        let bounds = (min, max);
        let g = procedural_grip(bounds, h, class);
        assert!(
            grip_inside_bounds(g, bounds),
            "{label}: grip {g:?} fell outside bounds {bounds:?}"
        );
        let min_fwd = -max[2];
        let dz = max[2] - min[2];
        let dy = max[1] - min[1];
        let fwd_frac = (g.forward as f32 - min_fwd) / dz;
        let up_frac = (g.up as f32 - min[1]) / dy;
        assert!(
            (0.15..=0.45).contains(&fwd_frac),
            "{label}: forward fraction {fwd_frac:.3} outside rear grip zone"
        );
        assert!(
            (0.20..=0.65).contains(&up_frac),
            "{label}: up fraction {up_frac:.3} outside lower handle zone"
        );
        assert_eq!(g.scale, normalized_scale_percent(dz, h, class));
    }

    // Vanilla pistol grip (219, -60) lies outside a shifted revolver AABB,
    // confirming why held_model must fall back to procedural_grip.
    let shifted_revolver = ([-14.0, -84.0, -471.2], [14.0, 0.0, -350.0]);
    let vg = vanilla_grip("pistol.car").expect("vanilla pistol grip");
    assert!(!grip_inside_bounds(vg, shifted_revolver));
}

#[test]
fn vanilla_grip_offsets_match_measured_blender_values() {
    assert_eq!(
        vanilla_grip("pistol.car"),
        Some(Grip {
            forward: 219,
            up: -60,
            scale: 35
        })
    );
    assert_eq!(
        vanilla_grip("dbsgun.car"),
        Some(Grip {
            forward: 110,
            up: -22,
            scale: 25
        })
    );
    assert_eq!(
        vanilla_grip("shotgun.car"),
        Some(Grip {
            forward: 180,
            up: -38,
            scale: 24
        })
    );
    assert_eq!(
        vanilla_grip("rifle.car"),
        Some(Grip {
            forward: 180,
            up: -40,
            scale: 24
        })
    );
    assert_eq!(
        vanilla_grip("x_bow.car"),
        Some(Grip {
            forward: 54,
            up: -16,
            scale: 55
        })
    );
    assert_eq!(vanilla_grip("unknown_mod.car"), None);
}

#[test]
fn anachronous_rig_is_recognised_and_stripped() {
    let mut m = Mesh::default();
    let hand = part(&mut m, 1, &ANACHRONOUS_RIG, -20.0);
    let gun = part(&mut m, 24, &[80, 67, 12, 8], 10.0);
    let mask = HandMask::new(&m, ID, &Hands::default());
    assert_eq!(mask.source, Source::VanillaRig(1));
    assert_eq!(mask.hands, vec![1]);
    assert!(hand.clone().all(|k| mask.hides(k)));
    assert!(gun.clone().all(|k| !mask.hides(k)));
    let stripped = mask.apply(&m);
    assert_eq!(stripped.faces.len(), gun.len());
}

#[test]
fn gun_only_extents_and_classification_match_measured_weapons() {
    // Verify gun_only_extents ignores unreferenced hand vertices.
    let (m, ..) = rifle();
    let mask = HandMask::new(&m, ID, &Hands::default());
    let gun_only = mask.apply(&m);
    let mut pose = vec![[0.0f32; 3]; gun_only.vertices.len()];
    for (i, v) in gun_only.vertices.iter().enumerate() {
        pose[i] = if (1..=23).contains(&v.owner) {
            [5000.0, 5000.0, -5000.0]
        } else {
            let x = if i % 2 == 0 { -25.0 } else { 25.0 };
            let y = if i % 3 == 0 { -10.0 } else { 10.0 };
            let z = if i % 4 < 2 { -140.0 } else { 0.0 };
            [x, y, z]
        };
    }
    let ext = gun_only_extents(&gun_only, &pose).expect("extents");
    assert!((ext[0] - 50.0).abs() < 1e-3);
    assert!((ext[1] - 20.0).abs() < 1e-3);
    assert!((ext[2] - 140.0).abs() < 1e-3);

    // Measured Blender [dx, dy_up, dz_barrel] proportions (vanilla + Anachronous).
    assert_eq!(
        classify_weapon_extents([0.14, 0.42, 0.6325]),
        WeaponClass::Sidearm
    ); // Pl2
    assert_eq!(
        classify_weapon_extents([0.11, 0.5994, 2.2825]),
        WeaponClass::LongGun
    ); // Rf2 / rifle2arm10
    assert_eq!(
        classify_weapon_extents([0.1637, 0.3637, 2.2825]),
        WeaponClass::LongGun
    ); // Sg5 / shotgun5
    assert_eq!(
        classify_weapon_extents([0.2037, 0.1887, 2.2006]),
        WeaponClass::LongGun
    ); // Db5 / DBSGUN3
    assert_eq!(
        classify_weapon_extents([0.9638, 0.385, 0.7175]),
        WeaponClass::Crossbow
    ); // Xb2
       // Zero barrel extent falls back safely.
    assert_eq!(
        classify_weapon_extents([0.5, 0.5, 0.0]),
        WeaponClass::LongGun
    );
}
