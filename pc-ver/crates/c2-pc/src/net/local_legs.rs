//! The local hunter's own legs, seen in first person when looking down.
//!
//! The legs are the leg faces of the same hunter model remote hunters use
//! (see [`super::hunter_figures`]), posed from the local player's stance and
//! speed through the shared clip table, so they walk, run and crouch as other
//! players see them.

use c2_core::model::{PreparedFace, PreparedModel};
use c2_core::player::Player;
use c2_multiplayer::hnet_proto::figure::{
    select, FigureClip, FigureInput, FigurePose, FIGURE_LENGTHS,
};
use c2_multiplayer::hnet_proto::types::{Gear, HunterFlags, Life, Stance, WeaponState};

/// Pitch (`beta`, radians, positive looks down) at which the legs start to
/// fade in, and where they are solid.
const FADE_FROM: f32 = 0.35;
const SOLID_AT: f32 = 0.5;
/// How far behind the camera the figure stands without Overhauled graphics'
/// look, at any pitch (world units).
pub const PLAIN_BACK_NUDGE: f32 = 16.0;
/// With it: how far behind the camera the figure stands at the start of the fade-in
/// and at steep downward pitch, so the camera sits just in front of the
/// chest/collarbone looking naturally down the front of the body (world units).
pub const BACK_NUDGE: f32 = 28.0;
pub const MAX_BACK_NUDGE: f32 = 50.0;
const MAX_NUDGE_PITCH: f32 = 1.46;
/// Speed (units a second) above which the legs run.
const RUN_FLAG_SPEED: f32 = 350.0;

/// Backward camera-to-body offset (world units) for pitch `beta` (radians,
/// positive looking down), scaling smoothly from [`BACK_NUDGE`] to
/// [`MAX_BACK_NUDGE`] as the player looks steeper down.
pub fn back_nudge(beta: f32) -> f32 {
    if !beta.is_finite() {
        return BACK_NUDGE;
    }
    let t = ((beta - FADE_FROM) / (MAX_NUDGE_PITCH - FADE_FROM)).clamp(0.0, 1.0);
    BACK_NUDGE + (MAX_BACK_NUDGE - BACK_NUDGE) * t
}

/// Computes the vertical offset for the local leg mesh so boot soles sit at
/// the exact ground plane below the camera eye height, compensating for the
/// mesh's rest `boot_min_y`.
pub fn legs_feet_y(eye_y: f32, eye_above_ground: f32, boot_min_y: f32) -> f32 {
    let sole = if boot_min_y.is_finite() {
        boot_min_y
    } else {
        0.0
    };
    eye_y - eye_above_ground - sole
}

/// Where the leg mesh stands for a hunter whose feet are at `feet`, heading
/// `alpha` and looking down by `beta`. Overhauled graphics' look
/// (`rt::Look::on`) plants the soles and steps the body back with the pitch;
/// otherwise the mesh stands at the feet, [`PLAIN_BACK_NUDGE`] back.
pub fn legs_offset(
    feet: [f32; 3],
    alpha: f32,
    beta: f32,
    boot_min_y: f32,
    overhauled: bool,
) -> [f32; 3] {
    let [x, y, z] = feet;
    let (y, nudge) = if overhauled {
        (legs_feet_y(y, 0.0, boot_min_y), back_nudge(beta))
    } else {
        (y, PLAIN_BACK_NUDGE)
    };
    // Back along the heading (forward is `(sin a, -cos a)`).
    let (sa, ca) = alpha.sin_cos();
    [x - sa * nudge, y, z + ca * nudge]
}

/// Computes the signed volume sum `dot(p0, cross(p1, p2))` over `faces`.
/// Negative values indicate inward-pointing (CW) winding in right-handed space.
fn signed_volume(positions: &[[f32; 3]], faces: &[PreparedFace]) -> f32 {
    let mut vol = 0.0f32;
    for f in faces {
        let (Some(&p0), Some(&p1), Some(&p2)) = (
            positions.get(f.v[0] as usize),
            positions.get(f.v[1] as usize),
            positions.get(f.v[2] as usize),
        ) else {
            continue;
        };
        let cx = p1[1] * p2[2] - p1[2] * p2[1];
        let cy = p1[2] * p2[0] - p1[0] * p2[2];
        let cz = p1[0] * p2[1] - p1[1] * p2[0];
        vol += p0[0] * cx + p0[1] * cy + p0[2] * cz;
    }
    vol
}

/// The model reduced to the faces whose three vertices are in `keep`, wound
/// as the model has them. `None` when none remain. The vertices stay, so the
/// full pose applies.
pub fn plain_legs_model(whole: &PreparedModel, keep: &[bool]) -> Option<PreparedModel> {
    let faces: Vec<_> = whole
        .faces
        .iter()
        .filter(|f| {
            f.v.iter()
                .all(|&i| keep.get(i as usize).copied().unwrap_or(false))
        })
        .copied()
        .collect();
    (!faces.is_empty()).then(|| PreparedModel {
        positions: whole.positions.clone(),
        faces,
        texture_rgba: whole.texture_rgba.clone(),
    })
}

/// [`plain_legs_model`] with outward-CCW winding normalized from `whole`'s
/// signed volume so backface culling never drops exterior faces.
pub fn legs_model(whole: &PreparedModel, keep: &[bool]) -> Option<PreparedModel> {
    let mut legs = plain_legs_model(whole, keep)?;
    if signed_volume(&whole.positions, &whole.faces) < 0.0 {
        for f in &mut legs.faces {
            f.v.swap(1, 2);
            f.uv.swap(1, 2);
        }
    }
    Some(legs)
}

/// The screen-door fade (`Instance::dither`: 0 solid, 1 gone) for a pitch;
/// `None` when the legs are not shown.
pub fn dither(beta: f32) -> Option<f32> {
    (beta > FADE_FROM).then(|| (1.0 - (beta - FADE_FROM) / (SOLID_AT - FADE_FROM)).clamp(0.0, 1.0))
}

/// Which clip the legs play and since when.
#[derive(Default)]
pub struct LegClock {
    clip: Option<(FigureClip, u32)>,
}

impl LegClock {
    /// The legs' clip for the local player at `now_ms`. Only the stance and
    /// the speed decide it: the arms are not drawn.
    pub fn pose(&mut self, p: &Player, stance: Stance, now_ms: u32) -> FigurePose {
        let speed = p.vspeed.hypot(p.sspeed) * 1000.0;
        let mut flags = HunterFlags::default();
        if speed > RUN_FLAG_SPEED {
            flags.0 |= HunterFlags::RUNNING;
        }
        let input = FigureInput {
            flags,
            life: Life::Alive,
            stance,
            speed: speed as u32,
            weapon_state: WeaponState::None,
            gear: Gear::default(),
            last_shot: None,
        };
        let clip = select(&input, now_ms).unwrap_or(FigureClip::Idle);
        let started = match self.clip {
            Some((c, t)) if c == clip => t,
            _ => {
                self.clip = Some((clip, now_ms));
                now_ms
            }
        };
        let length = u32::from(FIGURE_LENGTHS[clip as usize].max(1));
        let elapsed = now_ms.wrapping_sub(started);
        let time = if clip.holds() {
            elapsed.min(length)
        } else {
            elapsed % length
        };
        FigurePose {
            clip,
            time: time as u16,
        }
    }
}

#[cfg(test)]
mod tests {
    use c2_core::model::PreparedFace;

    use super::*;

    fn model() -> PreparedModel {
        let face = |v| PreparedFace {
            v,
            uv: [[0.0; 2]; 3],
            flags: 0,
        };
        PreparedModel {
            positions: vec![[0.0; 3]; 5],
            faces: vec![face([0, 1, 2]), face([1, 2, 3]), face([2, 3, 9])],
            texture_rgba: vec![0; 4],
        }
    }

    #[test]
    fn only_faces_wholly_in_the_legs_stay() {
        let keep = [true, true, true, false, false];
        let m = legs_model(&model(), &keep).unwrap();
        assert_eq!(m.faces.len(), 1);
        assert_eq!(m.faces[0].v, [0, 1, 2]);
        assert_eq!(m.positions.len(), 5);
        assert!(legs_model(&model(), &[false; 5]).is_none());
    }

    #[test]
    fn the_legs_fade_in_as_the_view_tips_down() {
        assert_eq!(dither(0.0), None);
        assert_eq!(dither(FADE_FROM), None);
        let mid = dither((FADE_FROM + SOLID_AT) / 2.0).unwrap();
        assert!(mid > 0.4 && mid < 0.6);
        assert_eq!(dither(1.2), Some(0.0));
    }

    // Without Overhauled graphics' look the legs stand, and are wound, as
    // before the placement and culling fixes.
    #[test]
    fn the_legs_are_placed_and_wound_plainly_without_the_look() {
        let feet = [100.0, 50.0, 200.0];
        for beta in [0.4, 1.46] {
            for boot_min_y in [-4.0, 2.0] {
                assert_eq!(
                    legs_offset(feet, 0.0, beta, boot_min_y, false),
                    [100.0, 50.0, 216.0]
                );
                let on = legs_offset(feet, 0.0, beta, boot_min_y, true);
                assert_eq!(on, [100.0, 50.0 - boot_min_y, 200.0 + back_nudge(beta)]);
            }
        }
        // A tetrahedron wound inward: only the look's legs are turned out.
        let face = |v| PreparedFace {
            v,
            uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            flags: 0,
        };
        let m = PreparedModel {
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            faces: vec![
                face([0, 1, 2]),
                face([0, 3, 1]),
                face([0, 2, 3]),
                face([1, 3, 2]),
            ],
            texture_rgba: vec![0; 4],
        };
        assert!(signed_volume(&m.positions, &m.faces) < 0.0);
        let order = |m: &PreparedModel| m.faces.iter().map(|f| (f.v, f.uv)).collect::<Vec<_>>();
        let keep = [true; 4];
        let plain = plain_legs_model(&m, &keep).unwrap();
        assert_eq!(order(&plain), order(&m));
        assert_ne!(order(&legs_model(&m, &keep).unwrap()), order(&m));
    }

    #[test]
    fn back_nudge_scales_smoothly_with_downward_pitch() {
        assert!((24.0..=36.0).contains(&BACK_NUDGE));
        assert!((44.0..=56.0).contains(&MAX_BACK_NUDGE));
        const { assert!(MAX_BACK_NUDGE > BACK_NUDGE) };
        assert_eq!(back_nudge(0.0), BACK_NUDGE);
        assert_eq!(back_nudge(FADE_FROM), BACK_NUDGE);
        assert_eq!(back_nudge(1.46), MAX_BACK_NUDGE);
        assert_eq!(back_nudge(1.6), MAX_BACK_NUDGE);
        let mid = back_nudge(0.9);
        assert!(mid > BACK_NUDGE && mid < MAX_BACK_NUDGE, "mid={mid}");
        assert_eq!(back_nudge(f32::NAN), BACK_NUDGE);
    }

    #[test]
    fn chest_clears_frustum_while_boots_stay_visible_at_max_downward_pitch() {
        let eye_y = c2_core::player::HEAD_STAND;
        let beta = 1.46f32;
        let tan_half_fov = 0.6f32;
        let near = 16.0f32;
        let nudge = back_nudge(beta);
        let in_frustum = |x_model: f32, y_model: f32| {
            let x_rel = x_model - nudge;
            let y_rel = y_model - eye_y;
            let depth = x_rel * beta.cos() - y_rel * beta.sin();
            let cam_y = x_rel * beta.sin() + y_rel * beta.cos();
            depth >= near && cam_y >= -tan_half_fov * depth && cam_y <= tan_half_fov * depth
        };
        for (x, y) in [(12.0, 140.0), (14.0, 160.0), (16.0, 180.0), (12.0, 200.0)] {
            assert!(
                !in_frustum(x, y),
                "chest/collar vertex ({x}, {y}) clipped into frustum at nudge={nudge}"
            );
        }
        for (x, y) in [(8.0, 50.0), (0.0, 0.0), (31.1, 0.0)] {
            assert!(
                in_frustum(x, y),
                "leg/boot vertex ({x}, {y}) fell out of view at nudge={nudge}"
            );
        }
    }

    #[test]
    fn torso_and_legs_stay_while_head_and_arms_are_culled() {
        let face = |v| PreparedFace {
            v,
            uv: [[0.0; 2]; 3],
            flags: 0,
        };
        let positions = vec![
            [0.0, 0.0, 0.0],   // 0: boot sole
            [0.0, 14.0, 0.0],  // 1: shin
            [0.0, 28.0, 0.0],  // 2: knee
            [0.0, 42.0, 0.0],  // 3: upper thigh
            [0.0, 52.0, 0.0],  // 4: pelvis/waist (kept)
            [0.0, 76.0, 0.0],  // 5: chest/vest (kept)
            [0.0, 100.0, 0.0], // 6: head (culled)
            [18.0, 70.0, 0.0], // 7: arm (culled)
        ];
        let m = PreparedModel {
            positions,
            faces: vec![
                face([0, 1, 2]), // boot/shin/knee -> keep
                face([1, 2, 3]), // knee/thigh -> keep
                face([2, 3, 4]), // thigh/pelvis -> keep
                face([3, 4, 5]), // pelvis/chest -> keep
                face([4, 5, 6]), // straddles head -> cull
                face([4, 5, 7]), // straddles arm -> cull
            ],
            texture_rgba: vec![0; 4],
        };
        let keep = [true, true, true, true, true, true, false, false];
        let out = legs_model(&m, &keep).unwrap();
        assert_eq!(out.faces.len(), 4);
        assert_eq!(out.faces[0].v, [0, 1, 2]);
        assert_eq!(out.faces[1].v, [1, 2, 3]);
        assert_eq!(out.faces[2].v, [2, 3, 4]);
        assert_eq!(out.faces[3].v, [3, 4, 5]);
    }

    #[test]
    fn cw_wound_mesh_is_normalized_to_outward_ccw() {
        let face = |v| PreparedFace {
            v,
            uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            flags: 0,
        };
        // Closed cube whose triangles are wound inward (negative signed volume).
        let positions = vec![
            [-1.0, 0.0, -1.0],
            [1.0, 0.0, -1.0],
            [1.0, 0.0, 1.0],
            [-1.0, 0.0, 1.0],
            [-1.0, 2.0, -1.0],
            [1.0, 2.0, -1.0],
            [1.0, 2.0, 1.0],
            [-1.0, 2.0, 1.0],
        ];
        let mut faces = vec![
            // Bottom (-Y)
            face([0, 1, 2]),
            face([0, 2, 3]),
            // Top (+Y)
            face([4, 6, 5]),
            face([4, 7, 6]),
            // Sides
            face([0, 4, 5]),
            face([0, 5, 1]),
            face([1, 5, 6]),
            face([1, 6, 2]),
            face([2, 6, 7]),
            face([2, 7, 3]),
            face([3, 7, 4]),
            face([3, 4, 0]),
        ];
        // Flip to CW (negative signed volume) if constructed CCW.
        if signed_volume(&positions, &faces) > 0.0 {
            for f in &mut faces {
                f.v.swap(1, 2);
                f.uv.swap(1, 2);
            }
        }
        assert!(signed_volume(&positions, &faces) < 0.0);
        let m = PreparedModel {
            positions,
            faces,
            texture_rgba: vec![0; 4],
        };
        let keep = vec![true; 8];
        let out = legs_model(&m, &keep).unwrap();
        assert!(signed_volume(&out.positions, &out.faces) > 0.0);
    }

    #[test]
    fn open_rim_is_not_capped() {
        let face = |v| PreparedFace {
            v,
            uv: [[0.25, 0.5]; 3],
            flags: 0,
        };
        // Open square tube from y=0 to y=40 (with a head vertex establishing height=100).
        let positions = vec![
            [-5.0, 0.0, -5.0],
            [5.0, 0.0, -5.0],
            [5.0, 0.0, 5.0],
            [-5.0, 0.0, 5.0],
            [-5.0, 40.0, -5.0],
            [5.0, 40.0, -5.0],
            [5.0, 40.0, 5.0],
            [-5.0, 40.0, 5.0],
            [0.0, 100.0, 0.0],
        ];
        let mut faces = Vec::new();
        for k in 0..4u32 {
            let n = (k + 1) % 4;
            faces.push(face([k, n, n + 4]));
            faces.push(face([k, n + 4, k + 4]));
        }
        let m = PreparedModel {
            positions,
            faces,
            texture_rgba: vec![0; 4],
        };
        let keep = [true, true, true, true, true, true, true, true, false];
        let out = legs_model(&m, &keep).unwrap();
        // Exactly the 8 tube side triangles; no synthetic cap triangles are added.
        assert_eq!(out.faces.len(), 8);
    }

    #[test]
    fn legs_feet_y_compensates_for_boot_min_y() {
        assert!((legs_feet_y(320.0, 220.0, 2.0) - 98.0).abs() < 1e-4);
        assert!((legs_feet_y(320.0, 220.0, -4.0) - 104.0).abs() < 1e-4);
        assert!((legs_feet_y(320.0, 220.0, f32::NAN) - 100.0).abs() < 1e-4);
    }
}
