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
    let (mut leg, mut upper) = (0, 0);
    for (v, is_leg) in rig.rest.iter().zip(&legs) {
        // The torso, head and arms start at 50 (the hip is about 52).
        if v[1] >= 56.0 {
            assert!(!is_leg, "{v:?} is above the hip");
            upper += 1;
        }
        if v[1] <= 30.0 && v[0].abs() < 12.0 {
            assert!(is_leg, "{v:?} is in a leg");
            leg += 1;
        }
    }
    assert!(leg > 8 && upper > 8);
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
    use super::clips::{ARM_N, ARM_P, FOREARM_N, FOREARM_P};
    let mut mesh = figure(1.0);
    for v in &mut mesh.vertices {
        let arm = v.x.abs() >= 15.0 && v.y >= 50.0;
        v.owner = match (arm, v.x < 0.0) {
            (false, _) => 1,
            (true, true) => 5,
            (true, false) => 17,
        };
    }
    let rig = HunterRig::from_mesh(&mesh).expect("a figure");
    let mut arms = 0;
    for (v, s) in mesh.vertices.iter().zip(&rig.skin) {
        let on_arm = matches!(lead(s), ARM_P | FOREARM_P | ARM_N | FOREARM_N);
        for b in s.bones {
            let is_arm = matches!(b as usize, ARM_P | FOREARM_P | ARM_N | FOREARM_N);
            assert_eq!(is_arm, v.owner != 1, "owner {} bone {b}", v.owner);
            if is_arm {
                let side = rig.bones[b as usize].side;
                assert_eq!(side < 0.0, v.owner == 5);
            }
        }
        arms += on_arm as usize;
    }
    assert!(arms > 0);
}
