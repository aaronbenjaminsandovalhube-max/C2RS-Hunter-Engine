//! "Show shadows" (setting): each animal's posed model laid flat on the
//! ground along the sun's slant, as the PC draws it (`c2_core::dino::shadow`),
//! drawn blended after everything else the actors pass holds. The faces
//! are the animal's own; their corners read one black texel of the actor
//! atlas and the shader's blended mode (cutout 2, 0x70 of 255; the PC's
//! is 0x60) gives the translucence.

use alloc::vec::Vec;
use c2_core::dino::{shadow, Character};
use c2_core::model::PreparedModel;
use c2_core::CELL;

use crate::Simulation;

/// The black texel's place in the actor atlas, beside the blood texel.
pub const TEXEL: (usize, usize) = (1802, 1800);
/// How far above the ground a shadow lies, against the terrain's own depth.
const LIFT: f32 = 3.0;
/// The shader's cutout value for a blended face.
pub const BLENDED: f32 = 2.0;

/// Where the shadows begin in the last mode 0 `c2_actor_vertices`: the
/// vertex count when there are none.
static START: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

pub fn set_start(n: usize) {
    START.store(n as u32, core::sync::atomic::Ordering::Relaxed);
}

#[no_mangle]
pub extern "C" fn c2_shadow_start() -> u32 {
    START.load(core::sync::atomic::Ordering::Relaxed)
}

/// Adds `ch`'s shadow triangles (world space) to `out`, when it casts one:
/// within the view range less a margin, not a tranquilized or finished body.
/// `posed` is the pose the animal is drawn in.
pub fn collect(
    out: &mut Vec<[f32; 3]>,
    sim: &Simulation,
    ch: &Character,
    model: &PreparedModel,
    posed: &[[f32; 3]],
    eye: [f32; 3],
    sun_k: f32,
) {
    let view = sim.hunt.opts.view_r as f32 * CELL;
    let Some(species) = sim.hunt.herd.species.get(ch.ctype) else {
        return;
    };
    if !shadow::in_range(eye, ch.pos, view)
        || shadow::alpha(ch, species, sim.hunt.opts.tranq).is_none()
    {
        return;
    }
    let flat: Vec<[f32; 3]> =
        shadow::flatten(ch, posed, sun_k, |x, z| sim.area.land_height(x, z) + LIFT).collect();
    for face in &model.faces {
        let corners = face.v.map(|v| flat.get(v as usize).copied());
        if let [Some(a), Some(b), Some(c)] = corners {
            out.extend([a, b, c]);
        }
    }
}
