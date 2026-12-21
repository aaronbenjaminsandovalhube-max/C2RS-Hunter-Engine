//! Tests on the installed hunter model (`HUNTER1.CAR`), read from
//! `C2_HUNTER_CAR`, or from `HUNTDAT` under `C2_ORIGINAL_DIR`. Without
//! either the tests say so and have nothing to check, unless
//! `C2_REQUIRE_GAME` is set, which makes that a failure.

use std::path::PathBuf;

use c2_formats::model::Mesh;

use super::clips::{ARM_N, ARM_P, BONES, FOREARM_N, FOREARM_P};
use super::{bounds, HunterRig};

const BONE_NAMES: [&str; BONES] = [
    "PELVIS",
    "CHEST",
    "HEAD",
    "THIGH_P",
    "SHIN_P",
    "FOOT_P",
    "THIGH_N",
    "SHIN_N",
    "FOOT_N",
    "ARM_P",
    "FOREARM_P",
    "ARM_N",
    "FOREARM_N",
];

/// The flank region of the jacket, as shares of the height: beside the
/// chest bone, between the waist and the shoulders.
const FLANK_X: (f32, f32) = (0.10, 0.16);
const FLANK_Y: (f32, f32) = (0.45, 0.80);

/// The installed hunter model's mesh, or none (the test is skipped).
fn hunter_mesh(test: &str) -> Option<Mesh> {
    let path = std::env::var_os("C2_HUNTER_CAR")
        .map(PathBuf::from)
        .or_else(|| {
            let game = PathBuf::from(std::env::var_os("C2_ORIGINAL_DIR")?);
            let find = |dir: &std::path::Path, name: &str| {
                std::fs::read_dir(dir)
                    .ok()?
                    .flatten()
                    .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
                    .map(|e| e.path())
            };
            find(&find(&game, "HUNTDAT")?, "HUNTER1.CAR")
        });
    let Some(path) = path else {
        let why = "neither C2_HUNTER_CAR nor C2_ORIGINAL_DIR names a HUNTER1.CAR";
        assert!(
            std::env::var_os("C2_REQUIRE_GAME").is_none(),
            "{test}: {why} and C2_REQUIRE_GAME is set"
        );
        eprintln!("SKIPPED {test}: {why}");
        return None;
    };
    let bytes = std::fs::read(&path).expect("HUNTER1.CAR readable");
    Some(
        c2_formats::car::parse(&bytes)
            .expect("HUNTER1.CAR parses")
            .mesh,
    )
}

/// The bone that leads each vertex's skin.
fn leads(rig: &HunterRig) -> Vec<usize> {
    rig.skin
        .iter()
        .map(|s| if s.w >= 0.5 { s.bones[0] } else { s.bones[1] } as usize)
        .collect()
}

fn is_arm(bone: usize) -> bool {
    matches!(bone, ARM_P | FOREARM_P | ARM_N | FOREARM_N)
}

/// Rest positions as shares of the height: `x` from the centre line,
/// `y` from the soles.
fn shares(rig: &HunterRig) -> Vec<[f32; 3]> {
    let (min, max) = bounds(&rig.rest);
    let h = max[1] - min[1];
    rig.rest
        .iter()
        .map(|v| [v[0] / h, (v[1] - min[1]) / h, v[2] / h])
        .collect()
}

/// The rig must not give the body to the arms. The model's own vertex
/// groups (the `.CAR` owner) say which vertices are one piece: a group the
/// rig gives mostly to body bones is the jacket, the waist or the hips
/// (those crossing the centre line span the torso width, about ±0.11 of
/// the height), and none of its vertices may follow an arm, or a raised
/// arm drags the jacket's flank out with it.
#[test]
fn the_body_is_not_skinned_to_the_arms() {
    let Some(mesh) = hunter_mesh("the_body_is_not_skinned_to_the_arms") else {
        return;
    };
    let rig = HunterRig::from_mesh(&mesh).expect("a hunter-shaped mesh");
    let lead = leads(&rig);
    let at = shares(&rig);
    let mut groups: Vec<i16> = mesh.vertices.iter().map(|v| v.owner).collect();
    groups.sort_unstable();
    groups.dedup();
    let mut wrong = Vec::new();
    for g in groups {
        let mine: Vec<usize> = (0..mesh.vertices.len())
            .filter(|&i| mesh.vertices[i].owner == g)
            .collect();
        let arm = mine.iter().filter(|&&i| is_arm(lead[i])).count();
        if arm > 0 && arm * 2 < mine.len() {
            wrong.extend(mine.iter().filter(|&&i| is_arm(lead[i])).map(|&i| {
                format!(
                    "vertex {i} (group {g}, x {:.3} h, y {:.3} h) leads {}",
                    at[i][0], at[i][1], BONE_NAMES[lead[i]]
                )
            }));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} body vertices follow an arm:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The skin of the installed model, for reading by eye:
/// `cargo test -p c2-multiplayer hunter_skin_dump -- --ignored --nocapture`.
#[test]
#[ignore = "a dump of the installed hunter model's skin, read by eye"]
fn hunter_skin_dump() {
    let Some(mesh) = hunter_mesh("hunter_skin_dump") else {
        return;
    };
    let rig = HunterRig::from_mesh(&mesh).expect("a hunter-shaped mesh");
    let (min, max) = bounds(&rig.rest);
    let h = max[1] - min[1];
    println!(
        "vertices {}, height {h:.2}, x {:.3}..{:.3} h, z {:.3}..{:.3} h, faces {}",
        rig.rest.len(),
        min[0] / h,
        max[0] / h,
        min[2] / h,
        max[2] / h,
        mesh.faces.len()
    );
    let lead = leads(&rig);
    let at = shares(&rig);
    println!("bone        leads  x range (h)        y range (h)");
    for (b, name) in BONE_NAMES.iter().enumerate() {
        let mine: Vec<&[f32; 3]> = at
            .iter()
            .zip(&lead)
            .filter(|(_, l)| **l == b)
            .map(|(v, _)| v)
            .collect();
        let range = |k: usize| {
            mine.iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |r, v| {
                    (r.0.min(v[k]), r.1.max(v[k]))
                })
        };
        let (x, y) = (range(0), range(1));
        println!(
            "{name:<10} {:>6}  {:>7.3}..{:<7.3}  {:>7.3}..{:<7.3}",
            mine.len(),
            x.0,
            x.1,
            y.0,
            y.1
        );
    }
    println!(
        "flank |x| in {FLANK_X:?} h, y in {FLANK_Y:?} h, led by an arm bone (index, bone, x, y, z in h):"
    );
    let mut by_bone = [0usize; BONES];
    for (i, (v, l)) in at.iter().zip(&lead).enumerate() {
        let flank = (FLANK_X.0..=FLANK_X.1).contains(&v[0].abs())
            && (FLANK_Y.0..=FLANK_Y.1).contains(&v[1]);
        if flank && is_arm(*l) {
            by_bone[*l] += 1;
            println!(
                "  {i:>4} {:<10} {:>7.3} {:>7.3} {:>7.3}",
                BONE_NAMES[*l], v[0], v[1], v[2]
            );
        }
    }
    for b in [ARM_P, FOREARM_P, ARM_N, FOREARM_N] {
        println!("  {:<10} {}", BONE_NAMES[b], by_bone[b]);
    }
    // Where the arms stand apart from the body: the vertices at each
    // share of |x|, in the flank's height, by whether an arm leads them.
    println!("|x| band (h)   arm-led  body-led   (y in {FLANK_Y:?} h)");
    for k in 0..12 {
        let band = (k as f32 * 0.02, (k + 1) as f32 * 0.02);
        let (mut arm, mut body) = (0, 0);
        for (v, l) in at.iter().zip(&lead) {
            if (band.0..band.1).contains(&v[0].abs()) && (FLANK_Y.0..=FLANK_Y.1).contains(&v[1]) {
                if is_arm(*l) {
                    arm += 1;
                } else {
                    body += 1;
                }
            }
        }
        println!("{:.2}..{:.2}     {arm:>7}  {body:>8}", band.0, band.1);
    }
    // The model's own vertex groups (the `.CAR` owner), against the bone
    // the rig gives them: an owner whose vertices go to an arm and to the
    // body is split by the rig.
    println!("owner  count  x range (h)        y range (h)        leads");
    let mut owners: Vec<i16> = mesh.vertices.iter().map(|v| v.owner).collect();
    owners.sort_unstable();
    owners.dedup();
    for o in owners {
        let mine: Vec<usize> = (0..mesh.vertices.len())
            .filter(|&i| mesh.vertices[i].owner == o)
            .collect();
        let range = |k: usize| {
            mine.iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |r, &i| {
                    (r.0.min(at[i][k]), r.1.max(at[i][k]))
                })
        };
        let (x, y) = (range(0), range(1));
        let mut count = [0usize; BONES];
        for &i in &mine {
            count[lead[i]] += 1;
        }
        let led: Vec<String> = (0..BONES)
            .filter(|&b| count[b] > 0)
            .map(|b| format!("{}:{}", BONE_NAMES[b], count[b]))
            .collect();
        println!(
            "{o:>5} {:>6}  {:>7.3}..{:<7.3}  {:>7.3}..{:<7.3}  {}",
            mine.len(),
            x.0,
            x.1,
            y.0,
            y.1,
            led.join(" ")
        );
    }
}

fn head_vertices(rig: &HunterRig) -> Vec<usize> {
    leads(rig)
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == super::clips::HEAD)
        .map(|(i, _)| i)
        .collect()
}

/// The head's centre, and its up axis (top fifth minus bottom fifth).
fn head_frame(rig: &HunterRig, out: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let head = head_vertices(rig);
    let mut ys: Vec<f32> = head.iter().map(|&i| rig.rest[i][1]).collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let (lo, hi) = (ys[ys.len() / 5], ys[ys.len() * 4 / 5]);
    let mean = |sel: &dyn Fn(f32) -> bool| {
        let v: Vec<_> = head.iter().filter(|&&i| sel(rig.rest[i][1])).collect();
        let k = v.len() as f32;
        v.iter().fold([0.0f32; 3], |a, &&i| {
            [
                a[0] + out[i][0] / k,
                a[1] + out[i][1] / k,
                a[2] + out[i][2] / k,
            ]
        })
    };
    let all = mean(&|_| true);
    let (a, b) = (mean(&|y| y >= hi), mean(&|y| y <= lo));
    (all, [a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

fn rig_of(test: &str) -> Option<HunterRig> {
    HunterRig::from_mesh(&hunter_mesh(test)?)
}

/// A walk or run must not tip the head backward (the lean sign was
/// inverted: a forward lean drew the body onto its heels).
#[test]
fn a_stride_does_not_tip_the_head_back() {
    use hnet_proto::figure::FigureClip as C;
    let Some(rig) = rig_of("a_stride_does_not_tip_the_head_back") else {
        return;
    };
    let mut out = Vec::new();
    rig.pose_into(C::Idle, 0, &mut out);
    let (idle_at, idle_axis) = head_frame(&rig, &out);
    for clip in [C::Walk, C::Run] {
        let mut worst = f32::INFINITY;
        for t in (0..1000).step_by(50) {
            rig.pose_into(clip, t, &mut out);
            let (at, axis) = head_frame(&rig, &out);
            worst = worst.min(at[0] - idle_at[0]);
            assert!(
                axis[0] >= idle_axis[0] - 1.0,
                "{clip:?} {t}: head axis tips back: {axis:?} vs {idle_axis:?}"
            );
        }
        assert!(worst > -1.0, "{clip:?}: the head moves back by {worst}");
    }
}

/// The head must hold its height through a walk or run cycle: no nodding.
#[test]
fn the_head_does_not_bob_through_a_stride() {
    use hnet_proto::figure::FigureClip as C;
    let Some(rig) = rig_of("the_head_does_not_bob_through_a_stride") else {
        return;
    };
    let h = rig.height();
    let mut out = Vec::new();
    for clip in [C::Walk, C::Run, C::CrouchWalk] {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for t in (0..1200).step_by(40) {
            rig.pose_into(clip, t, &mut out);
            let y = head_frame(&rig, &out).0[1];
            lo = lo.min(y);
            hi = hi.max(y);
        }
        assert!(
            hi - lo < h * 0.02,
            "{clip:?}: head height varies {}",
            hi - lo
        );
    }
}

/// The head follows the look pitch, and a level look keeps it level.
#[test]
fn the_head_follows_the_look_pitch() {
    use hnet_proto::figure::FigureClip as C;
    let Some(rig) = rig_of("the_head_follows_the_look_pitch") else {
        return;
    };
    let mut out = Vec::new();
    let mut tilt = |clip, look: f32| {
        rig.pose_look_into(clip, 0, look, &mut out);
        head_frame(&rig, &out).1
    };
    for clip in [C::Idle, C::Aim] {
        let level = tilt(clip, 0.0);
        let down = tilt(clip, 0.6);
        let up = tilt(clip, -0.6);
        assert!(down[0] > level[0] + 3.0, "{clip:?}: looking down: {down:?}");
        assert!(up[0] < level[0] - 3.0, "{clip:?}: looking up: {up:?}");
        // Never tipped straight up while the look is level.
        assert!(level[1] > level[0].abs() * 2.0, "{clip:?} {level:?}");
    }
}

/// The raised weapon arm points ahead, and the head is no higher armed
/// than idle.
#[test]
fn the_armed_pose_points_ahead_with_the_head_level() {
    use hnet_proto::figure::FigureClip as C;
    let Some(rig) = rig_of("the_armed_pose_points_ahead_with_the_head_level") else {
        return;
    };
    let mut out = Vec::new();
    let hand = rig.pose_hand_into(C::Aim, 0, &mut out);
    assert!(hand.forward[0] > 0.3, "{hand:?}");
    let (_, armed) = head_frame(&rig, &out);
    rig.pose_into(C::Idle, 0, &mut out);
    let (_, idle) = head_frame(&rig, &out);
    assert!((armed[0] - idle[0]).abs() < 4.0, "{armed:?} vs {idle:?}");
    assert!(armed[1] > 0.0);
}
