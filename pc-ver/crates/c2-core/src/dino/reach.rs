//! How far a character's model extends from its origin, for renderers that
//! skip animals outside the view. Drawing only: nothing in the simulation or
//! the hit tests uses it.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

use c2_formats::car::Car;

use crate::CELL;

/// The radius of `car`'s model at scale 1: the farthest vertex of any
/// animation frame (a lunge, a raised neck, a body lying dead), and at least
/// twice the rest pose's. [`pose`](super::pose) only turns, bends and blends
/// those frames, none of which moves a vertex farther from the origin.
///
/// It reads every frame, so compute it once per model.
pub fn model_reach(car: &Car) -> f32 {
    // Rest vertices are doubled on loading (`PreparedModel::from_mesh`).
    let rest = car
        .mesh
        .vertices
        .iter()
        .map(|v| 16.0 * (v.x * v.x + v.y * v.y + v.z * v.z))
        .fold(0.0, f32::max);
    // Animation coordinates are in eighths.
    let animated = car
        .animations
        .iter()
        .flat_map(|a| a.data.as_chunks::<3>().0)
        .map(|v| {
            let [x, y, z] = v.map(|c| f32::from(c) / 8.0);
            x * x + y * y + z * z
        })
        .fold(0.0, f32::max);
    rest.max(animated).sqrt()
}

/// The radius about a character's position that holds everything drawn of
/// it: its [`model_reach`] at its `scale` (never shrunk), plus a cell.
pub fn draw_radius(model_reach: f32, scale: f32) -> f32 {
    model_reach * scale.abs().max(1.0) + CELL
}
