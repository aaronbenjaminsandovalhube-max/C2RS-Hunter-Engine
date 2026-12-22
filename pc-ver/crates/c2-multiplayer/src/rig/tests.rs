//! Tests on a synthetic figure: no game data.

use c2_formats::model::{Mesh, Vertex};
use hnet_proto::figure::FigureClip;

use super::clips::{Pose, THIGH_N};
use super::HunterRig;

/// A stick figure 124 tall whose feet point along `toe` (`+1` or `-1` in z).
fn figure(toe: f32) -> Mesh {
    let mut pts: Vec<[f32; 3]> = Vec::new();
    let ring = |pts: &mut Vec<[f32; 3]>, cx: f32, y0: f32, y1: f32, r: f32, n: usize| {
        for i in 0..n {
            let y = y0 + (y1 - y0) * i as f32 / (n - 1) as f32;
            for (dx, dz) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)] {
                pts.push([cx + dx, y, dz]);
            }
        }
    };
    ring(&mut pts, 0.0, 50.0, 100.0, 9.0, 8); // torso
    ring(&mut pts, 0.0, 104.0, 122.0, 5.0, 5); // head
    for s in [1.0, -1.0] {
        ring(&mut pts, s * 8.0, 6.0, 48.0, 3.5, 8); // leg
        ring(&mut pts, s * 18.0, 50.0, 98.0, 3.0, 8); // arm
        for k in 0..4 {
            // Foot: reaches ahead of the shin, not behind it.
            pts.push([s * 8.0, 1.0, toe * (4.0 + k as f32 * 3.0)]);
        }
    }
    Mesh {
        vertices: pts
            .into_iter()
            .map(|[x, y, z]| Vertex {
                x,
                y,
                z,
                owner: 0,
                hide: 0,
            })
            .collect(),
        ..Mesh::default()
    }
}

fn posed(rig: &HunterRig, clip: FigureClip, time: u16) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    rig.pose_into(clip, time, &mut out);
    out
}

fn extent(points: &[[f32; 3]], axis: usize) -> (f32, f32) {
    let v = points.iter().map(|p| p[axis]);
    (
        v.clone().fold(f32::INFINITY, f32::min),
        v.fold(f32::NEG_INFINITY, f32::max),
    )
}

#[test]
fn a_mesh_that_is_not_a_standing_figure_is_refused() {
    assert!(HunterRig::from_mesh(&Mesh::default()).is_none());
    let mut wide = figure(1.0);
    for v in &mut wide.vertices {
        v.x *= 10.0;
    }
    assert!(HunterRig::from_mesh(&wide).is_none());
}

#[test]
fn the_figure_faces_plus_x_whichever_way_the_mesh_does() {
    for toe in [1.0, -1.0] {
        let rig = HunterRig::from_mesh(&figure(toe)).unwrap();
        let out = posed(&rig, FigureClip::Idle, 0);
        let foot = rig.rest.len() - 1;
        // The last toe point is the farthest ahead.
        assert!(out[foot][0] > 5.0, "toe {toe}: {:?}", out[foot]);
    }
}

#[test]
fn rest_height_and_ground_are_kept() {
    let rig = HunterRig::from_mesh(&figure(1.0)).unwrap();
    let out = posed(&rig, FigureClip::Idle, 0);
    assert_eq!(out.len(), rig.vertex_count());
    let (lo, hi) = extent(&out, 1);
    assert!((lo - 2.0).abs() < 0.05, "feet at the ground: {lo}");
    assert!((hi - 244.0).abs() < 6.0, "head at the top: {hi}");
}

#[test]
fn a_leg_moves_only_with_its_own_joint() {
    let rig = HunterRig::from_mesh(&figure(1.0)).unwrap();
    let mut pose = Pose::new();
    pose.joints[THIGH_N].pitch = 0.8;
    pose.grounded = false;
    let mut moved = Vec::new();
    rig.apply(&pose, None, &mut moved);
    let mut rest = Vec::new();
    rig.apply(&Pose::new(), None, &mut rest);
    let mut still = 0;
    let mut swung = 0;
    for (i, v) in rig.rest.iter().enumerate() {
        let d: f32 = (0..3).map(|k| (moved[i][k] - rest[i][k]).abs()).sum();
        if v[1] < 30.0 && v[0] > 5.0 && d < 1e-3 {
            still += 1;
        }
        if v[1] < 30.0 && v[0] < -5.0 && d > 5.0 {
            swung += 1;
        }
    }
    assert!(still > 4, "the other leg stays: {still}");
    assert!(swung > 4, "this leg swings: {swung}");
}

#[test]
fn a_stride_swings_the_legs_apart() {
    let rig = HunterRig::from_mesh(&figure(1.0)).unwrap();
    // A quarter into the walk: one leg forward, the other back.
    let out = posed(&rig, FigureClip::Walk, 183);
    let reach = |side: f32| {
        rig.rest
            .iter()
            .zip(&out)
            .filter(|(v, _)| v[1] < 10.0 && v[0] * side > 5.0)
            .map(|(_, p)| p[0])
            .fold(0.0f32, |a, b| a + b)
    };
    assert!((reach(1.0) - reach(-1.0)).abs() > 20.0);
}

#[test]
fn the_dead_lie_on_the_ground() {
    let rig = HunterRig::from_mesh(&figure(1.0)).unwrap();
    let out = posed(&rig, FigureClip::Dead, 0);
    let (lo, hi) = extent(&out, 1);
    assert!(
        (lo - 2.0).abs() < 0.05,
        "resting where the feet stand: {lo}"
    );
    assert!(hi < 80.0, "lying, not standing: {hi}");
    let (x0, x1) = extent(&out, 0);
    assert!(x1 - x0 > 150.0, "stretched along the heading: {}", x1 - x0);
}

#[test]
fn every_clip_poses_finite_vertices_at_any_time() {
    let rig = HunterRig::from_mesh(&figure(-1.0)).unwrap();
    for clip in FigureClip::ALL {
        for t in [0, 1, 150, 733, 3333, u16::MAX] {
            let out = posed(&rig, clip, t);
            assert_eq!(out.len(), rig.vertex_count());
            assert!(out.iter().flatten().all(|c| c.is_finite()), "{clip:?} {t}");
        }
    }
}

#[test]
#[ignore = "needs the game's own HUNTER1.CAR via C2_HUNTER_CAR"]
fn the_installed_hunter_model_is_accepted() {
    let path = std::env::var("C2_HUNTER_CAR").unwrap();
    let car = c2_formats::car::parse(&std::fs::read(path).unwrap()).unwrap();
    let rig = HunterRig::from_mesh(&car.mesh).expect("a hunter-shaped mesh");
    let out = posed(&rig, FigureClip::Walk, 200);
    assert!(out.iter().flatten().all(|c| c.is_finite()));
}

#[test]
fn the_aiming_hand_is_above_the_waist_and_the_arm_points_ahead() {
    let rig = HunterRig::from_mesh(&figure(1.0)).unwrap();
    let mut out = Vec::new();
    let hand = rig.pose_hand_into(FigureClip::Aim, 0, &mut out);
    let height = rig.height();
    assert!(
        hand.pos[1] > height * 0.3 && hand.pos[1] < height,
        "{hand:?}"
    );
    let len: f32 = hand.forward.iter().map(|c| c * c).sum::<f32>().sqrt();
    assert!((len - 1.0).abs() < 1e-3);
    // The figure faces +x in the renderer's space: the raised arm points
    // forward (+x) rather than down.
    assert!(hand.forward[0] > 0.3, "{hand:?}");
    // The same vertices as `pose_into`.
    let mut plain = Vec::new();
    rig.pose_into(FigureClip::Aim, 0, &mut plain);
    assert_eq!(out, plain);
}

#[test]
fn only_the_legs_and_the_low_pelvis_are_leg_vertices() {
    let rig = HunterRig::from_mesh(&figure(1.0)).unwrap();
    let legs = rig.leg_vertices();
    assert_eq!(legs.len(), rig.vertex_count());
    let (mut leg, mut torso, mut culled) = (0, 0, 0);
    for (v, is_leg) in rig.rest.iter().zip(&legs) {
        if v[1] >= 104.0 {
            assert!(!is_leg, "{v:?} is in the head");
            culled += 1;
        } else if v[0].abs() >= 15.0 && v[1] >= 50.0 {
            assert!(!is_leg, "{v:?} is in an arm");
            culled += 1;
        } else if v[1] >= 55.0 && v[1] <= 95.0 && v[0].abs() < 1.0 {
            assert!(*is_leg, "{v:?} is in the torso/chest");
            torso += 1;
        } else if v[1] <= 30.0 && v[0].abs() < 12.0 {
            assert!(*is_leg, "{v:?} is in a leg");
            leg += 1;
        }
    }
    assert!(leg > 4 && torso > 4 && culled > 4, "leg={leg} torso={torso} culled={culled}");
}

fn lead(s: &super::Skin) -> usize {
    (if s.w >= 0.5 { s.bones[0] } else { s.bones[1] }) as usize
}

#[test]
fn without_vertex_groups_the_skin_is_the_plain_nearest_bone() {
    let mesh = figure(1.0);
    let rig = HunterRig::from_mesh(&mesh).expect("a figure");
    let (min, max) = super::bounds(&rig.rest);
    let height = max[1] - min[1];
    for (v, s) in rig.rest.iter().zip(&rig.skin) {
        let plain = super::assign(&rig.bones, *v, height, super::BoneFilter::Any);
        assert_eq!((s.bones, s.w), (plain.bones, plain.w));
    }
}

#[test]
fn too_few_arm_vertices_keep_the_plain_skin() {
    let mut mesh = figure(1.0);
    mesh.vertices[0].owner = 5;
    assert!(super::owner_filters(&mesh)
        .iter()
        .all(|f| *f == super::BoneFilter::Any));
}

#[test]
fn vertex_groups_keep_arms_and_body_on_their_own_bones() {
    use super::clips::{ARM_N, ARM_P, CHEST, FOREARM_N, FOREARM_P};
    let mut mesh = figure(1.0);
    for v in &mut mesh.vertices {
        let arm = v.x.abs() >= 15.0 && v.y >= 50.0;
        let shoulder = arm && v.y >= 90.0;
        v.owner = match (arm, shoulder, v.x < 0.0) {
            (false, _, _) => 1,
            (true, true, true) => 5,
            (true, true, false) => 17,
            (true, false, true) => 6,
            (true, false, false) => 18,
        };
    }
    let rig = HunterRig::from_mesh(&mesh).expect("a figure");
    let mut arms = 0;
    for (v, s) in mesh.vertices.iter().zip(&rig.skin) {
        let on_arm = matches!(lead(s), ARM_P | FOREARM_P | ARM_N | FOREARM_N);
        for b in s.bones {
            let is_arm = matches!(b as usize, ARM_P | FOREARM_P | ARM_N | FOREARM_N);
            match v.owner {
                1 => assert!(!is_arm, "body owner 1 bone {b}"),
                5 | 17 => {
                    assert!(
                        is_arm || b as usize == CHEST,
                        "shoulder owner {} bone {b}",
                        v.owner
                    );
                    if is_arm {
                        let side = rig.bones[b as usize].side;
                        assert_eq!(side < 0.0, v.owner == 5);
                    }
                }
                6 | 18 => {
                    assert!(is_arm, "arm owner {} bone {b}", v.owner);
                    let side = rig.bones[b as usize].side;
                    assert_eq!(side < 0.0, v.owner == 6);
                }
                o => panic!("unexpected owner {o}"),
            }
        }
        arms += on_arm as usize;
    }
    assert!(arms > 0);
}

#[test]
fn negative_z_facing_hunter_uses_negative_x_as_anatomical_right_hand() {
    use super::clips::{ARM_N, FOREARM_N};
    let mut mesh = figure(-1.0);
    // Give the mesh hunter-style 1-based owner ids so owner_filters activates.
    for v in &mut mesh.vertices {
        if v.x <= -15.0 && v.y >= 50.0 {
            v.owner = if v.y < 60.0 { 10 } else { 6 };
        } else if v.x >= 15.0 && v.y >= 50.0 {
            v.owner = if v.y < 60.0 { 22 } else { 18 };
        } else if v.y >= 104.0 {
            v.owner = 3;
        } else {
            v.owner = 1;
        }
    }
    let rig = HunterRig::from_mesh(&mesh).expect("hunter rig");
    assert_eq!(rig.right_arm_bones(), (ARM_N, FOREARM_N));
    let mut out = Vec::new();
    let pose = rig.pose_rig_into(FigureClip::Aim, 0, 0.0, &mut out);
    assert!(pose.hand.forward[0] > 0.3, "aim arm points ahead: {:?}", pose.hand);
    assert!(pose.head[1] > rig.height() * 0.8, "head near top: {:?}", pose.head);
    assert!(pose.head_up[1] > 0.5, "head upright: {:?}", pose.head_up);
}

#[test]
fn shoulder_cap_filter_blends_between_chest_and_same_side_arm() {
    use super::clips::{ARM_N, ARM_P, CHEST, FOREARM_N};
    let f = super::BoneFilter::Shoulder(-1.0);
    assert!(f.allows(CHEST, 0.0));
    assert!(f.allows(ARM_N, -1.0));
    assert!(f.allows(FOREARM_N, -1.0));
    assert!(!f.allows(ARM_P, 1.0));
}

#[test]
fn armed_walk_fall_and_backward_walk_keep_arms_locked_level_ahead() {
    let rig = HunterRig::from_mesh(&figure(1.0)).expect("rig");
    let mut out = Vec::new();
    for (clip, backward) in [
        (FigureClip::Walk, false),
        (FigureClip::Walk, true),
        (FigureClip::Fall, false),
        (FigureClip::Run, true),
    ] {
        let pose = rig.pose_rig_armed_into(clip, 180, 0.0, true, backward, &mut out);
        assert!(
            pose.hand.forward[0] > 0.7,
            "{clip:?} backward={backward}: arm not pointing ahead: {:?}",
            pose.hand.forward
        );
        assert!(
            pose.hand.forward[1].abs() < 0.25,
            "{clip:?} backward={backward}: arm not level: {:?}",
            pose.hand.forward
        );
    }
}

#[test]
fn looking_straight_down_keeps_armed_hands_in_front_and_aimed_down() {
    let rig = HunterRig::from_mesh(&figure(1.0)).expect("rig");
    let mut out = Vec::new();
    for clip in [FigureClip::Aim, FigureClip::Walk] {
        let pose = rig.pose_rig_armed_into(clip, 120, 1.2, true, false, &mut out);
        assert!(
            pose.hand.pos[0] > 0.0,
            "{clip:?}: hand folded behind torso: {:?}",
            pose.hand.pos
        );
        assert!(
            pose.hand.forward[0] > 0.1,
            "{clip:?}: arm not pointing forward: {:?}",
            pose.hand.forward
        );
        assert!(
            pose.hand.forward[1] < -0.3,
            "{clip:?}: arm not aiming down: {:?}",
            pose.hand.forward
        );
    }
}

#[test]
fn poacher_walk_and_run_keep_head_level_with_gentle_bob() {
    let rig = HunterRig::from_mesh(&figure(1.0)).expect("rig");
    let mut out = Vec::new();
    for clip in [FigureClip::Walk, FigureClip::Run] {
        let len = hnet_proto::figure::FIGURE_LENGTHS[clip as usize].max(1);
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for k in 0..16 {
            let t = (u32::from(len) * k / 16) as u16;
            let pose = rig.pose_rig_armed_into(clip, t, 0.0, false, false, &mut out);
            assert!(
                pose.head_forward[1].abs() < 0.05,
                "{clip:?} phase {k}: head pitched too far: {:?}",
                pose.head_forward
            );
            min_y = min_y.min(pose.head[1]);
            max_y = max_y.max(pose.head[1]);
        }
        let bob = max_y - min_y;
        assert!(
            bob < rig.height() * 0.04,
            "{clip:?}: head bob {bob:.2} exceeds 4% of height {:.2}",
            rig.height()
        );
    }
}

#[test]
fn two_handed_grip_adducts_support_hand_toward_weapon_centerline() {
    use super::WeaponGrip;
    for toe in [1.0, -1.0] {
        let rig = HunterRig::from_mesh(&figure(toe)).expect("rig");
        let h = rig.height();
        let mut out = Vec::new();
        for (clip, t) in [(FigureClip::Aim, 0), (FigureClip::Walk, 180)] {
            let resting = rig.pose_rig_gripped_into(
                if clip == FigureClip::Aim {
                    FigureClip::Idle
                } else {
                    clip
                },
                t,
                0.0,
                WeaponGrip::Unarmed,
                false,
                &mut out,
            );
            let one_hand =
                rig.pose_rig_gripped_into(clip, t, 0.0, WeaponGrip::OneHanded, false, &mut out);
            let two_hand =
                rig.pose_rig_gripped_into(clip, t, 0.0, WeaponGrip::TwoHanded, false, &mut out);
            let lat_resting = (resting.support_hand[2] - resting.hand.pos[2]).abs();
            let lat_one = (one_hand.support_hand[2] - one_hand.hand.pos[2]).abs();
            let lat_two = (two_hand.support_hand[2] - two_hand.hand.pos[2]).abs();
            assert!(
                lat_two < h * 0.08,
                "toe={toe} {clip:?}: two-handed support hand too far laterally ({lat_two:.2}, h={h:.2})"
            );
            assert!(
                lat_two < lat_one && lat_two < lat_resting,
                "toe={toe} {clip:?}: expected 2H ({lat_two:.2}) closer than 1H ({lat_one:.2}) and resting ({lat_resting:.2})"
            );
            let height_diff = (two_hand.support_hand[1] - two_hand.hand.pos[1]).abs();
            assert!(
                height_diff < h * 0.06,
                "toe={toe} {clip:?}: two-handed support hand height gap {height_diff:.2} too large"
            );
        }
    }
}

#[test]
fn walk_and_run_keep_world_head_pitch_flat_for_both_mesh_facings() {
    use super::WeaponGrip;
    for toe in [1.0, -1.0] {
        let rig = HunterRig::from_mesh(&figure(toe)).expect("rig");
        let mut out = Vec::new();
        let head_top: Vec<usize> = rig
            .rest
            .iter()
            .enumerate()
            .filter(|(_, v)| v[1] >= 118.0)
            .map(|(i, _)| i)
            .collect();
        let head_bot: Vec<usize> = rig
            .rest
            .iter()
            .enumerate()
            .filter(|(_, v)| v[1] >= 104.0 && v[1] <= 109.0)
            .map(|(i, _)| i)
            .collect();
        assert!(!head_top.is_empty() && !head_bot.is_empty());
        let mean_y_x = |pts: &[[f32; 3]], idx: &[usize]| {
            let k = idx.len() as f32;
            let (mut sx, mut sy) = (0.0f32, 0.0f32);
            for &i in idx {
                sx += pts[i][0];
                sy += pts[i][1];
            }
            (sx / k, sy / k)
        };
        for clip in [FigureClip::Walk, FigureClip::Run] {
            let len = hnet_proto::figure::FIGURE_LENGTHS[clip as usize].max(1);
            for grip in [WeaponGrip::Unarmed, WeaponGrip::TwoHanded] {
                let mut min_pitch = f32::INFINITY;
                let mut max_pitch = f32::NEG_INFINITY;
                for k in 0..16 {
                    let t = (u32::from(len) * k / 16) as u16;
                    let pose =
                        rig.pose_rig_gripped_into(clip, t, 0.0, grip, false, &mut out);
                    assert!(
                        pose.head_forward[1].abs() < 1e-3,
                        "toe={toe} {clip:?} {grip:?} phase={k}: head_forward={:?}",
                        pose.head_forward
                    );
                    assert!(
                        pose.head_up[1] > 0.999,
                        "toe={toe} {clip:?} {grip:?} phase={k}: head_up={:?}",
                        pose.head_up
                    );
                    let (tx, ty) = mean_y_x(&out, &head_top);
                    let (bx, by) = mean_y_x(&out, &head_bot);
                    let pitch = (tx - bx).atan2(ty - by);
                    min_pitch = min_pitch.min(pitch);
                    max_pitch = max_pitch.max(pitch);
                }
                assert!(
                    max_pitch - min_pitch < 1e-3,
                    "toe={toe} {clip:?} {grip:?}: head pitch variance {} exceeds 1e-3",
                    max_pitch - min_pitch
                );
            }
        }
    }
}

#[test]
fn trigger_arm_points_straight_ahead_on_both_facings_and_reordered_owners() {
    use super::clips::HEAD;
    use super::WeaponGrip;

    let cases: &[(f32, &str, i16, i16, i16, i16, i16, i16, i16)] = &[
        // (toe, label, neg_shoulder, neg_arm, neg_hand, pos_shoulder, pos_arm, pos_hand, head)
        (1.0, "+z standard", 5, 6, 10, 17, 18, 22, 3),
        (-1.0, "-z vanilla", 5, 6, 10, 17, 18, 22, 3),
        // Matches Anachronous models/hunter.car shifted bone order where head is 27
        // and +x arm begins at 14 (overlapping vanilla's old NEG_X_HAND_OWNERS 10..=16).
        (-1.0, "-z reordered", 2, 3, 10, 14, 15, 22, 27),
    ];

    for &(toe, label, n_sh, n_arm, n_hand, p_sh, p_arm, p_hand, head_owner) in cases {
        let mut mesh = figure(toe);
        for v in &mut mesh.vertices {
            if v.x <= -15.0 && v.y >= 50.0 {
                v.owner = if v.y >= 90.0 {
                    n_sh
                } else if v.y < 60.0 {
                    n_hand
                } else {
                    n_arm
                };
            } else if v.x >= 15.0 && v.y >= 50.0 {
                v.owner = if v.y >= 90.0 {
                    p_sh
                } else if v.y < 60.0 {
                    p_hand
                } else {
                    p_arm
                };
            } else if v.y >= 104.0 {
                v.owner = head_owner;
            } else {
                v.owner = 1;
            }
        }
        let rig = HunterRig::from_mesh(&mesh).expect("rig");
        // Verify head vertices are led by HEAD (never hijacked by an arm bone).
        for (v, s) in mesh.vertices.iter().zip(&rig.skin) {
            if v.owner == head_owner {
                assert_eq!(
                    lead(s),
                    HEAD,
                    "{label}: head vertex (owner {head_owner}) led by bone {}",
                    lead(s)
                );
            }
        }
        let mut out = Vec::new();
        for grip in [WeaponGrip::OneHanded, WeaponGrip::TwoHanded] {
            for (clip, t) in [(FigureClip::Aim, 0), (FigureClip::Walk, 180)] {
                let pose = rig.pose_rig_gripped_into(clip, t, 0.0, grip, false, &mut out);
                assert!(
                    pose.hand.forward[0] > 0.90,
                    "{label} {clip:?} {grip:?}: trigger arm not straight ahead: {:?}",
                    pose.hand.forward
                );
                assert!(
                    pose.hand.forward[2].abs() < 0.15,
                    "{label} {clip:?} {grip:?}: trigger arm skewed sideways: {:?}",
                    pose.hand.forward
                );
            }
        }
        // Head stays level across Walk/Run.
        for clip in [FigureClip::Walk, FigureClip::Run] {
            let len = hnet_proto::figure::FIGURE_LENGTHS[clip as usize].max(1);
            for k in 0..16 {
                let t = (u32::from(len) * k / 16) as u16;
                let pose =
                    rig.pose_rig_gripped_into(clip, t, 0.0, WeaponGrip::TwoHanded, false, &mut out);
                assert!(
                    pose.head_forward[1].abs() < 1e-3,
                    "{label} {clip:?} phase={k}: head pitched: {:?}",
                    pose.head_forward
                );
            }
        }
    }
}

#[test]
fn crouch_keeps_lowest_foot_near_ground_level() {
    use super::WeaponGrip;

    for toe in [1.0f32, -1.0f32] {
        let rig = HunterRig::from_mesh(&figure(toe)).expect("rig");
        let h = rig.height();
        let mut out = Vec::new();
        let idle = rig.pose_rig_gripped_into(
            FigureClip::Idle,
            0,
            0.0,
            WeaponGrip::Unarmed,
            false,
            &mut out,
        );
        let rest_min_y = out.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);

        for grip in [WeaponGrip::Unarmed, WeaponGrip::TwoHanded] {
            let crouch_idle = rig.pose_rig_gripped_into(
                FigureClip::CrouchIdle,
                0,
                0.0,
                grip,
                false,
                &mut out,
            );
            let min_y = out.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
            assert!(
                (min_y - rest_min_y).abs() < 0.02 * h,
                "toe={toe} CrouchIdle {grip:?}: min_y={min_y:.3}, rest_min_y={rest_min_y:.3}"
            );
            assert!(
                crouch_idle.head[1] < idle.head[1] - 0.08 * h,
                "toe={toe} CrouchIdle {grip:?}: head did not drop (crouch={} vs idle={})",
                crouch_idle.head[1],
                idle.head[1]
            );

            let len = hnet_proto::figure::FIGURE_LENGTHS[FigureClip::CrouchWalk as usize].max(1);
            for k in 0..8 {
                let t = (u32::from(len) * k / 8) as u16;
                let crouch_walk = rig.pose_rig_gripped_into(
                    FigureClip::CrouchWalk,
                    t,
                    0.0,
                    grip,
                    false,
                    &mut out,
                );
                let min_y = out.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
                assert!(
                    (min_y - rest_min_y).abs() < 0.05 * h,
                    "toe={toe} CrouchWalk {grip:?} phase={k}: min_y={min_y:.3}, rest_min_y={rest_min_y:.3}"
                );
                assert!(
                    crouch_walk.head[1] < idle.head[1] - 0.08 * h,
                    "toe={toe} CrouchWalk {grip:?} phase={k}: head did not drop ({} vs {})",
                    crouch_walk.head[1],
                    idle.head[1]
                );
            }
        }
    }
}

#[test]
fn crouch_keeps_boot_soles_flat_with_moderate_ankle_counter_pitch() {
    use super::clips::{motion, FOOT_N, FOOT_P, SHIN_N, SHIN_P, THIGH_N, THIGH_P};
    use super::WeaponGrip;

    // Angle-level check: soles stay level (lean - thigh - knee - foot == 0)
    // and ankle dorsiflexion stays moderate (< 0.65 rad) across idle and walk.
    let idle_pose = motion(FigureClip::CrouchIdle, 0, 1000);
    for (thigh, shin, foot) in [
        (THIGH_P, SHIN_P, FOOT_P),
        (THIGH_N, SHIN_N, FOOT_N),
    ] {
        let net = idle_pose.lean
            - idle_pose.joints[thigh].pitch
            - idle_pose.joints[shin].pitch
            - idle_pose.joints[foot].pitch;
        assert!(net.abs() < 1e-5, "CrouchIdle sole not flat: net={net}");
        assert!(
            idle_pose.joints[foot].pitch.abs() < 0.65,
            "CrouchIdle ankle over-bent: {}",
            idle_pose.joints[foot].pitch
        );
    }

    let len = hnet_proto::figure::FIGURE_LENGTHS[FigureClip::CrouchWalk as usize].max(1);
    for k in 0..8 {
        let t = (u32::from(len) * k / 8) as u16;
        let walk_pose = motion(FigureClip::CrouchWalk, t, len);
        for (thigh, shin, foot) in [
            (THIGH_P, SHIN_P, FOOT_P),
            (THIGH_N, SHIN_N, FOOT_N),
        ] {
            let net = walk_pose.lean
                - walk_pose.joints[thigh].pitch
                - walk_pose.joints[shin].pitch
                - walk_pose.joints[foot].pitch;
            assert!(
                net.abs() < 1e-5,
                "CrouchWalk phase={k} sole not flat: net={net}"
            );
            assert!(
                walk_pose.joints[foot].pitch.abs() < 0.70,
                "CrouchWalk phase={k} ankle over-bent: {}",
                walk_pose.joints[foot].pitch
            );
        }
    }

    // Geometry-level check on synthetic figure: foot vertex y stays flat on CrouchIdle.
    for toe in [1.0f32, -1.0f32] {
        let rig = HunterRig::from_mesh(&figure(toe)).expect("rig");
        let mut out = Vec::new();
        rig.pose_rig_gripped_into(
            FigureClip::CrouchIdle,
            0,
            0.0,
            WeaponGrip::Unarmed,
            false,
            &mut out,
        );
        let rest_min_y = rig.rest_min_y();
        let min_y = out.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
        assert!(
            (min_y - rest_min_y).abs() < 0.02 * rig.height(),
            "toe={toe}: min_y={min_y} vs rest_min_y={rest_min_y}"
        );
    }
}
