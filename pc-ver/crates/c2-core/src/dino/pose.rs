//! `CreateChMorphedModel`: a character's vertices for this frame. Blends
//! the current and previous animation (for `PMORPHTIME` ms after a change),
//! then applies slope tilt (`beta`, `gamma`), body bend and scale.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use c2_formats::car::Car;

use super::{anim, Character, PMORPH_TIME};
use crate::model::car_anim_duration_ms;

/// Where the head and tail ends of a body bend fully, in model units along
/// the body axis.
const HEAD_Z: f32 = 240.0;
const TAIL_Z: f32 = 380.0;

/// The two keyframes an animation is between, and their weights.
struct Frames<'a> {
    a: &'a [[i16; 3]],
    b: &'a [[i16; 3]],
    k1: f32,
    k2: f32,
}

impl Frames<'_> {
    /// A vertex, from its position in each keyframe.
    #[inline(always)]
    fn sample(&self, a: &[i16; 3], b: &[i16; 3]) -> [f32; 3] {
        let m = |k: usize| f32::from(a[k]) * self.k1 + f32::from(b[k]) * self.k2;
        [m(0), m(1), -m(2)]
    }
}

fn frame(car: &Car, phase: usize, ftime: i32) -> Option<Frames<'_>> {
    let a = car.animations.get(phase)?;
    let vc = car.mesh.vertices.len();
    if a.frames == 0 || a.data.len() < a.frames * vc * 3 {
        return None;
    }
    let t = car_anim_duration_ms(a).max(1) as i64;
    let cur = (a.frames as i64 - 1) * i64::from(ftime.max(0)) * 256 / t;
    let f0 = ((cur >> 8) as usize).min(a.frames - 1);
    let f1 = (f0 + 1).min(a.frames - 1);
    let k2 = (cur & 0xff) as f32 / 256.0;
    let keyframe = |f: usize| a.data[f * vc * 3..(f + 1) * vc * 3].as_chunks::<3>().0;
    Some(Frames {
        a: keyframe(f0),
        b: keyframe(f1),
        k1: (1.0 - k2) / 8.0,
        k2: k2 / 8.0,
    })
}

/// The character's tilt, bend and scale, applied to each vertex.
struct Shape {
    sg: f32,
    cg: f32,
    sb: f32,
    cb: f32,
    scale: f32,
    bend: f32,
    /// Sine and cosine of the full bend at the head and tail ends.
    head: (f32, f32),
    tail: (f32, f32),
}

impl Shape {
    fn new(c: &Character, rig: Rig<'_>) -> Self {
        let scale = c.scale;
        let bend = if rig.dont_bend { 0.0 } else { c.bend };
        let (sg, cg) = c.gamma.sin_cos();
        let (head, tail) = if bend == 0.0 {
            Default::default()
        } else {
            (bend.sin_cos(), (-bend).sin_cos())
        };
        Self {
            sg,
            cg,
            sb: c.beta.sin() * scale,
            cb: c.beta.cos() * scale,
            scale,
            bend,
            head,
            tail,
        }
    }

    #[inline(always)]
    fn apply(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        // Roll (gamma) around the body axis.
        let xx = self.cg * x - self.sg * y;
        let yy = self.cg * y + self.sg * x;
        // Bend: the head end (z > 0) and tail end bend in proportion.
        let (bs, bc) = if self.bend == 0.0 {
            // The sine of a zero angle is that zero, signed as `z * bend`.
            (z * self.bend, 1.0)
        } else if z >= HEAD_Z {
            self.head
        } else if z <= -TAIL_Z {
            self.tail
        } else if z > 0.0 {
            (z / HEAD_Z * self.bend).sin_cos()
        } else {
            (z / TAIL_Z * self.bend).sin_cos()
        };
        let bx = bc * xx - bs * z;
        let bz = bc * z + bs * xx;
        // Pitch (beta) and scale.
        [
            bx * self.scale,
            self.cb * yy - self.sb * bz,
            self.cb * bz + self.sb * yy,
        ]
    }
}

/// What posing takes from the species (`Species::rig`). The default is an
/// original-engine animal.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rig<'a> {
    /// Maps phases to the model's animations (`Species::anims`).
    pub anims: &'a [usize],
    /// The body stays straight through turns (the dialect's `dontBend`;
    /// MEE `Characters.cpp: CreateChMorphedModel`).
    pub dont_bend: bool,
}

/// Model-space vertices (before the `pi/2 - alpha` turn and translation).
pub fn pose(c: &Character, car: &Car, rig: Rig<'_>) -> Option<Vec<[f32; 3]>> {
    let mut out = Vec::new();
    pose_into(c, car, rig, &mut out)?;
    Some(out)
}

/// Writes a character pose into reusable storage, retaining its capacity.
/// Invalid clips return `None` and leave `out` empty. The returned slice
/// borrows `out`, so it must be consumed before the next pose overwrites it.
pub fn pose_into<'a>(
    c: &Character,
    car: &Car,
    rig: Rig<'_>,
    out: &'a mut Vec<[f32; 3]>,
) -> Option<&'a [[f32; 3]]> {
    out.clear();
    let cur = frame(car, anim(rig.anims, c.phase), c.ftime)?;
    let prev = if c.phase != c.prev_phase && c.pp_morph_time < PMORPH_TIME {
        frame(car, anim(rig.anims, c.prev_phase), c.prev_pf_time)
    } else {
        None
    };
    let shape = Shape::new(c, rig);
    let pairs = cur.a.iter().zip(cur.b);
    match prev {
        None => out.extend(pairs.map(|(a, b)| shape.apply(cur.sample(a, b)))),
        Some(prev) => {
            let k1 = c.pp_morph_time as f32 / PMORPH_TIME as f32;
            let k2 = 1.0 - k1;
            let blended = pairs.zip(prev.a.iter().zip(prev.b));
            out.extend(blended.map(|((a, b), (pa, pb))| {
                let [x, y, z] = cur.sample(a, b);
                let [px, py, pz] = prev.sample(pa, pb);
                shape.apply([x * k1 + px * k2, y * k1 + py * k2, z * k1 + pz * k2])
            }));
        }
    }
    Some(out)
}

/// Rotation for the renderer, in quarter turns (`-alpha + pi/2`).
pub fn quarter_turns(c: &Character) -> f32 {
    1.0 - c.alpha * 2.0 / core::f32::consts::PI
}
