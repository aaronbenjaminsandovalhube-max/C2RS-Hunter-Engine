//! A character's shadow on the ground (`renderd3d.cpp: RenderShadowClip`,
//! and the end of `RenderCharacterPost`, which decides whether and how
//! strongly it is drawn): this frame's posed model, each vertex slid along
//! the sun's direction by its height and laid on the terrain, then drawn as
//! flat dark triangles. Geometry only; each renderer draws it its own way.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

use super::{ai, pose, Character, Species};

/// An animal's shadow's opacity, of 255.
pub const ALPHA: u8 = 0x60;
/// The hunter's body's, which does not fade.
pub const HUNTER_ALPHA: u8 = 0x50;
/// Shadows end this many cells short of the view range (`ctViewR - 8`).
pub const VIEW_MARGIN_CELLS: f32 = 8.0;
/// The vertex grey (`0x222222`) that scales the shadow's colour, itself
/// the model texture's first texel (all the shadow's UVs are zero).
pub const TINT: u8 = 0x22;
/// The original writes a shadow's depth as `16.5 / z` where a model's is
/// `16 / z`: the shadow is tested as if this much nearer the eye, which
/// keeps it from fighting with the ground it lies on.
pub const DEPTH_PULL: f32 = 16.0 / 16.5;

/// `SunShadowK` (`Game.cpp`) for dawn, day and night: how far a shadow
/// moves along both +x and +z per unit of height. Negative at night, the
/// moon being on the other side.
const SUN_K: [f32; 3] = [0.7, 0.5, -0.7];

/// `SunShadowK` for the light's dawn/day/night weights
/// (`Area::time_weights`). A fixed time of day gives the original's value;
/// dynamic time (not in the original) blends them.
pub fn sun_k(weights: [f32; 3]) -> f32 {
    SUN_K.iter().zip(weights).map(|(k, w)| k * w).sum()
}

/// The shadow's opacity (of 255) for character `c`, or `None` for no
/// shadow (`RenderCharacterPost`). A dying animal's fades out over its
/// death animation and is gone at the last frame; a tranquilized one has
/// none. `hunt_tranq`: the hunt's tranquilizer option.
pub fn alpha(c: &Character, species: &Species, hunt_tranq: bool) -> Option<u8> {
    let mut alpha = i64::from(ALPHA);
    if c.health == 0 {
        let length = i64::from(species.time(c.phase).max(1));
        let at = i64::from(c.ftime);
        if c.tranquilized(hunt_tranq) || at >= length - 1 {
            return None;
        }
        alpha = alpha * (length - at.max(0)) / length;
    }
    // After the dying tests: the body goes as an animal's does, but while
    // it is there it does not fade.
    if c.ai == ai::HUNTER {
        alpha = i64::from(HUNTER_ALPHA);
    }
    u8::try_from(alpha).ok().filter(|&a| a > 0)
}

/// Whether a character at `pos` is near enough to `eye` to cast a shadow,
/// `view_range` being the view's reach in world units (`ctViewR * 256`).
pub fn in_range(eye: [f32; 3], pos: [f32; 3], view_range: f32) -> bool {
    let reach = view_range - VIEW_MARGIN_CELLS * crate::CELL;
    let d2: f32 = (0..3).map(|k| (pos[k] - eye[k]).powi(2)).sum();
    reach > 0.0 && d2 <= reach * reach
}

/// `RenderShadowClip`'s vertices: `posed` (model space, as
/// [`pose::pose_into`] gives them) turned to the character's heading, slid
/// by `sun_k` times their height along +x and +z, and laid on the ground
/// (`ground`: `Area::land_height`). World space.
pub fn flatten<'a>(
    c: &Character,
    posed: &'a [[f32; 3]],
    sun_k: f32,
    ground: impl Fn(f32, f32) -> f32 + 'a,
) -> impl ExactSizeIterator<Item = [f32; 3]> + 'a {
    // The model's own turn, `pi/2 - alpha`.
    let (sin, cos) = (pose::quarter_turns(c) * core::f32::consts::FRAC_PI_2).sin_cos();
    let [x0, _, z0] = c.pos;
    posed.iter().map(move |&[x, y, z]| {
        let px = x0 + (x * cos + z * sin) + y * sun_k;
        let pz = z0 + (z * cos - x * sin) + y * sun_k;
        [px, ground(px, pz), pz]
    })
}

/// Sides of a [`blob`]'s rim.
pub const BLOB_SIDES: usize = 8;
/// A blob's corner count: a triangle fan's [`BLOB_SIDES`] triangles.
pub const BLOB_VERTICES: usize = BLOB_SIDES * 3;

/// A basic shadow for consoles that can't afford [`flatten`]'s posed model:
/// a round patch under the character, as wide as about half its model's
/// `reach` (`dino::reach::model_reach`) at its scale, shifted along the sun's
/// slant by `sun_k` as a body's middle would be, with every corner laid on
/// the ground. The same opacity rules apply ([`alpha`], [`in_range`]).
/// Triangles, world space.
pub fn blob(
    c: &Character,
    reach: f32,
    sun_k: f32,
    ground: impl Fn(f32, f32) -> f32,
) -> [[f32; 3]; BLOB_VERTICES] {
    let r = (reach * c.scale.abs() * BLOB_RADIUS).clamp(BLOB_MIN, BLOB_MAX);
    let [x0, _, z0] = c.pos;
    // The body's middle is about a radius up.
    let (cx, cz) = (x0 + r * sun_k, z0 + r * sun_k);
    let lay = |x: f32, z: f32| [x, ground(x, z), z];
    let rim = |k: usize| {
        let a = k as f32 / BLOB_SIDES as f32 * core::f32::consts::TAU;
        lay(cx + a.cos() * r, cz + a.sin() * r)
    };
    let mid = lay(cx, cz);
    let mut out = [mid; BLOB_VERTICES];
    for k in 0..BLOB_SIDES {
        out[k * 3 + 1] = rim(k);
        out[k * 3 + 2] = rim(k + 1);
    }
    out
}

/// A blob's radius as a share of its model's reach, and its limits.
const BLOB_RADIUS: f32 = 0.45;
const BLOB_MIN: f32 = 24.0;
const BLOB_MAX: f32 = 4.0 * crate::CELL;

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::{vec, vec::Vec};
    use core::f32::consts::{FRAC_PI_2, PI};

    /// One animation, `ani_time` ms long.
    fn species(ani_time: i32) -> Species {
        let mut s = crate::dino::tests::species(ai::HUNTER + 1, 1);
        s.ani_time = vec![ani_time];
        s
    }

    fn animal(health: i32, ftime: i32) -> Character {
        Character {
            ai: ai::HUNTER + 1,
            health,
            ftime,
            ..Default::default()
        }
    }

    fn close(a: [f32; 3], b: [f32; 3]) {
        assert!((0..3).all(|k| (a[k] - b[k]).abs() < 0.01), "{a:?} != {b:?}");
    }

    #[test]
    fn the_sun_sets_the_slant_by_time_of_day() {
        assert_eq!(sun_k([1.0, 0.0, 0.0]), 0.7);
        assert_eq!(sun_k([0.0, 1.0, 0.0]), 0.5);
        assert_eq!(sun_k([0.0, 0.0, 1.0]), -0.7);
        assert!((sun_k([0.5, 0.5, 0.0]) - 0.6).abs() < 1e-6);
    }

    #[test]
    fn vertices_slide_with_height_and_land_on_the_ground() {
        // Heading pi/2 is no turn (`pi/2 - alpha` = 0).
        let c = Character {
            alpha: FRAC_PI_2,
            pos: [1000.0, 50.0, 2000.0],
            ..Default::default()
        };
        let ground = |x: f32, z: f32| x * 0.01 + z * 0.001;
        let posed = [[10.0, 0.0, 20.0], [10.0, 100.0, 20.0]];
        let flat: Vec<_> = flatten(&c, &posed, 0.5, ground).collect();
        close(flat[0], [1010.0, ground(1010.0, 2020.0), 2020.0]);
        // 100 up: 50 further along both axes, still on the ground.
        close(flat[1], [1060.0, ground(1060.0, 2070.0), 2070.0]);
        // The night's moon throws it the other way.
        let night: Vec<_> = flatten(&c, &posed, -0.7, |_, _| 7.0).collect();
        close(night[1], [940.0, 7.0, 1950.0]);
    }

    #[test]
    fn vertices_turn_with_the_character_but_the_sun_does_not() {
        // Heading 0: a quarter turn, model +z to world +x, +x to -z.
        let c = Character {
            alpha: 0.0,
            ..Default::default()
        };
        let flat: Vec<_> =
            flatten(&c, &[[0.0, 0.0, 100.0], [100.0, 0.0, 0.0]], 0.5, |_, _| 0.0).collect();
        close(flat[0], [100.0, 0.0, 0.0]);
        close(flat[1], [0.0, 0.0, -100.0]);
        // A point overhead falls the same way whatever the heading.
        for alpha in [0.0, 1.0, PI] {
            let c = Character {
                alpha,
                ..Default::default()
            };
            let top: Vec<_> = flatten(&c, &[[0.0, 100.0, 0.0]], 0.5, |_, _| 0.0).collect();
            close(top[0], [50.0, 0.0, 50.0]);
        }
    }

    #[test]
    fn a_blob_is_a_fan_on_the_ground_slid_with_the_sun() {
        let c = Character {
            pos: [1000.0, 50.0, 2000.0],
            scale: 1.0,
            ..Default::default()
        };
        let ground = |_: f32, _: f32| 7.0;
        let b = blob(&c, 200.0, 0.5, ground);
        let r = 200.0 * BLOB_RADIUS;
        // Every triangle starts at the middle, a radius up the slant.
        for t in b.chunks(3) {
            close(t[0], [1000.0 + r * 0.5, 7.0, 2000.0 + r * 0.5]);
            let d = |p: [f32; 3]| ((p[0] - t[0][0]).powi(2) + (p[2] - t[0][2]).powi(2)).sqrt();
            assert!((d(t[1]) - r).abs() < 0.01 && (d(t[2]) - r).abs() < 0.01);
            assert_eq!(t[1][1], 7.0);
        }
        // The fan closes: the last rim point is the first one.
        close(b[BLOB_VERTICES - 1], b[1]);
        // The night's moon throws it the other way; tiny models keep a patch.
        let night = blob(&c, 0.0, -0.7, ground);
        close(
            night[0],
            [1000.0 - BLOB_MIN * 0.7, 7.0, 2000.0 - BLOB_MIN * 0.7],
        );
    }

    #[test]
    fn a_living_animal_casts_at_full_strength() {
        assert_eq!(alpha(&animal(10, 999), &species(1000), false), Some(0x60));
        // The tranquilizer option alone changes nothing while it stands.
        assert_eq!(alpha(&animal(10, 0), &species(1000), true), Some(0x60));
    }

    #[test]
    fn a_dying_animals_shadow_fades_over_the_animation_and_ends() {
        let s = species(1000);
        assert_eq!(alpha(&animal(0, 0), &s, false), Some(0x60));
        assert_eq!(alpha(&animal(0, 500), &s, false), Some(0x30));
        assert_eq!(alpha(&animal(0, 750), &s, false), Some(0x18));
        // Gone at the last frame, where the body stays.
        assert_eq!(alpha(&animal(0, 999), &s, false), None);
    }

    #[test]
    fn tranquilized_bodies_cast_none() {
        let s = species(1000);
        assert_eq!(alpha(&animal(0, 0), &s, true), None);
        let darted = Character {
            darted: true,
            ..animal(0, 0)
        };
        assert_eq!(alpha(&darted, &s, false), None);
    }

    #[test]
    fn the_hunters_body_does_not_fade_but_goes_at_the_end() {
        let s = species(1000);
        let body = |ftime| Character {
            ai: ai::HUNTER,
            ..animal(0, ftime)
        };
        assert_eq!(alpha(&body(0), &s, false), Some(0x50));
        assert_eq!(alpha(&body(900), &s, false), Some(0x50));
        assert_eq!(alpha(&body(999), &s, false), None);
        assert_eq!(alpha(&body(0), &s, true), None);
    }

    #[test]
    fn shadows_stop_eight_cells_short_of_the_view_range() {
        let view = 42.0 * crate::CELL;
        let eye = [0.0; 3];
        assert!(in_range(eye, [34.0 * crate::CELL, 0.0, 0.0], view));
        assert!(!in_range(eye, [34.1 * crate::CELL, 0.0, 0.0], view));
        // The distance is in space, not over the ground.
        assert!(!in_range(
            eye,
            [30.0 * crate::CELL, 20.0 * crate::CELL, 0.0],
            view
        ));
        assert!(!in_range(eye, eye, 4.0 * crate::CELL));
    }
}
