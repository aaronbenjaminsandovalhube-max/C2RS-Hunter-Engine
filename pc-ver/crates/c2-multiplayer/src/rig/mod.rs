//! A runtime skeleton for the hunter model, for drawing remote hunters.
//!
//! The mesh is the game's own hunter model, read from the player's install
//! when the hunt loads; nothing of it is stored here. The skeleton is a
//! fixed set of humanoid joints placed from the mesh's own proportions, and
//! the skin (which joints move a vertex, and by how much) is computed from
//! the mesh at load: each vertex follows the nearest bones, blended near a
//! joint. Clips are procedural joint angles ([`clips`]), keyed by the shared
//! figure's clip and time, so every player sees the same pose.
//!
//! [`HunterRig::pose_into`] writes the posed vertices in the renderer's
//! model space, facing `+x` like the characters, ready for `set_pose`.

mod clips;
mod held;
mod math;
mod steady;

pub use self::held::holding_weapon;
pub use self::steady::FigureSteady;

/// Where the right hand is, in the renderer's model space (as
/// [`HunterRig::pose_into`]'s vertices): the wrist, and the direction the
/// arm points (shoulder to wrist), which is where a held weapon aims.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    pub pos: [f32; 3],
    pub forward: [f32; 3],
}

use c2_formats::model::Mesh;
use hnet_proto::figure::{FigureClip, FIGURE_LENGTHS};

use self::clips::{Pose, BONES};
use self::math::Affine;

/// A mesh needs at least this many vertices to be taken for a hunter.
const MIN_VERTICES: usize = 100;
/// A standing figure is at least this many times taller than it is wide.
const MIN_ASPECT: f32 = 1.5;
/// Distance (in model units, as a share of the height) over which a vertex
/// between two bones follows both.
const BLEND: f32 = 0.025;
/// Pelvis vertices up to this share of the height count as legs (the hip is
/// at 0.42).
const LEG_PELVIS_TOP: f32 = 0.44;

/// A bone: where it turns, what it hangs from, and the segment that
/// vertices are assigned to (`a` to `b`, in the rest pose).
struct Bone {
    parent: Option<usize>,
    pivot: [f32; 3],
    seg: ([f32; 3], [f32; 3]),
    /// `+1` on the `+x` side, `-1` on the other, `0` on the centre line.
    side: f32,
}

/// One vertex's skin: its two nearest bones and the first one's weight.
#[derive(Clone, Copy)]
struct Skin {
    bones: [u8; 2],
    w: f32,
}

/// A skinned hunter mesh.
pub struct HunterRig {
    rest: Vec<[f32; 3]>,
    skin: Vec<Skin>,
    bones: Vec<Bone>,
    /// Which way the model faces along `z` in the mesh (`+1` or `-1`).
    forward: f32,
    /// Hip centre, where the whole body leans from.
    hip: [f32; 3],
    /// Per looping clip, the drop that seats its lowest foot on the ground
    /// over the whole cycle, so the body does not bob with the legs.
    seats: [Option<f32>; FigureClip::ALL.len()],
}

/// The head follows the look pitch (positive looks down) by this much, the
/// chest by `LOOK_CHEST`, up to `LOOK_LIMIT` radians of the look.
const LOOK_HEAD: f32 = 0.6;
const LOOK_CHEST: f32 = 0.2;
const LOOK_LIMIT: f32 = 1.2;
/// Clips whose seat is fixed over the cycle, and how many phases are
/// sampled to find it.
const SEATED: [FigureClip; 3] = [FigureClip::Walk, FigureClip::Run, FigureClip::CrouchWalk];
const SEAT_SAMPLES: u16 = 16;

impl HunterRig {
    /// Builds a rig around `mesh`, or `None` when the mesh is not shaped
    /// like a standing person (the caller then keeps its fallback marker).
    pub fn from_mesh(mesh: &Mesh) -> Option<Self> {
        let rest: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| [v.x, v.y, v.z]).collect();
        if rest.len() < MIN_VERTICES || rest.iter().flatten().any(|c| !c.is_finite()) {
            return None;
        }
        let (min, max) = bounds(&rest);
        let height = max[1] - min[1];
        let width = (max[0] - min[0]).max(max[2] - min[2]);
        if height <= 0.0 || height < width * MIN_ASPECT {
            return None;
        }
        let zc = body_centre_z(&rest, min[1], height);
        let forward = facing(&rest, min[1], height, zc);
        let bones = build_bones(min[1], height, zc);
        let filters = owner_filters(mesh);
        let skin = rest
            .iter()
            .zip(&filters)
            .map(|(v, f)| assign(&bones, *v, height, *f))
            .collect();
        let hip = [0.0, min[1] + height * 0.42, zc];
        let mut rig = Self {
            rest,
            skin,
            bones,
            forward,
            hip,
            seats: [None; FigureClip::ALL.len()],
        };
        for clip in SEATED {
            let length = FIGURE_LENGTHS[clip as usize].max(1);
            let mut out = Vec::new();
            let lowest = (0..SEAT_SAMPLES)
                .map(|k| {
                    let pose = clips::motion(clip, length / SEAT_SAMPLES * k, length);
                    rig.skinned(&pose, &mut out);
                    rig.drop_of(&out)
                })
                .fold(f32::INFINITY, f32::min);
            rig.seats[clip as usize] = Some(lowest);
        }
        Some(rig)
    }

    /// Number of vertices (the pose has as many).
    pub fn vertex_count(&self) -> usize {
        self.rest.len()
    }

    /// Which vertices belong to the legs: the thigh, shin and foot bones
    /// (the bone that leads the vertex's skin), and the low pelvis down to
    /// the hip, so the legs meet the body without a gap. For a legs-only
    /// view from the hunter's own eyes.
    pub fn leg_vertices(&self) -> Vec<bool> {
        let (min, max) = bounds(&self.rest);
        let hip_top = min[1] + (max[1] - min[1]) * LEG_PELVIS_TOP;
        self.rest
            .iter()
            .zip(&self.skin)
            .map(|(v, s)| {
                let lead = if s.w >= 0.5 { s.bones[0] } else { s.bones[1] } as usize;
                matches!(
                    lead,
                    clips::THIGH_P
                        | clips::SHIN_P
                        | clips::FOOT_P
                        | clips::THIGH_N
                        | clips::SHIN_N
                        | clips::FOOT_N
                ) || (lead == clips::PELVIS && v[1] <= hip_top)
            })
            .collect()
    }

    /// The model's height in the renderer's units (twice the mesh's).
    pub fn height(&self) -> f32 {
        let (min, max) = bounds(&self.rest);
        (max[1] - min[1]) * 2.0
    }

    /// Writes the vertices for `clip` at `time_ms` into `out`, in the
    /// renderer's model space with the figure facing `+x`.
    pub fn pose_into(&self, clip: FigureClip, time_ms: u16, out: &mut Vec<[f32; 3]>) {
        self.pose_hand_into(clip, time_ms, out);
    }

    /// [`Self::pose_into`], and where the hand (the `+x` side's wrist) is.
    pub fn pose_hand_into(&self, clip: FigureClip, time_ms: u16, out: &mut Vec<[f32; 3]>) -> Hand {
        self.pose_look_into(clip, time_ms, 0.0, out)
    }

    /// [`Self::pose_hand_into`] with the hunter looking `look` radians
    /// (positive: down) from level: the head, and a little the chest,
    /// follow it, and a raised weapon follows it too.
    pub fn pose_look_into(
        &self,
        clip: FigureClip,
        time_ms: u16,
        look: f32,
        out: &mut Vec<[f32; 3]>,
    ) -> Hand {
        let length = FIGURE_LENGTHS[clip as usize].max(1);
        let mut pose = clips::motion(clip, time_ms, length);
        let look = if look.is_finite() {
            look.clamp(-LOOK_LIMIT, LOOK_LIMIT)
        } else {
            0.0
        };
        if !matches!(clip, FigureClip::Die | FigureClip::Dead) {
            pose.look(look, LOOK_HEAD, LOOK_CHEST);
        }
        self.apply(&pose, self.seats[clip as usize], out)
    }

    /// Joint transforms turn a limb that hangs down forward for a positive
    /// pitch, and so turn the upright spine, neck and head backward: the
    /// spine's pitch is mirrored so that a positive pitch or lean is
    /// forward for every bone.
    fn pitch_sign(&self, bone: usize) -> f32 {
        match bone {
            clips::PELVIS | clips::CHEST | clips::HEAD => self.forward,
            _ => -self.forward,
        }
    }

    /// Writes the skinned vertices (not yet seated or rendered) into `out`.
    fn skinned(&self, pose: &Pose, out: &mut Vec<[f32; 3]>) -> Vec<Affine> {
        let root = Affine::turn_about_x(self.forward * pose.lean, self.hip);
        let mut world: Vec<Affine> = Vec::with_capacity(BONES);
        for (i, bone) in self.bones.iter().enumerate() {
            let j = pose.joints[i];
            let local = Affine::joint(self.pitch_sign(i) * j.pitch, bone.side * j.roll, bone.pivot);
            let parent = bone.parent.map_or(root, |p| world[p]);
            world.push(parent.then(&local));
        }
        out.clear();
        out.extend(self.rest.iter().zip(&self.skin).map(|(v, s)| {
            let a = world[s.bones[0] as usize].apply(*v);
            let b = world[s.bones[1] as usize].apply(*v);
            let w = s.w;
            [
                a[0] * w + b[0] * (1.0 - w),
                a[1] * w + b[1] * (1.0 - w),
                a[2] * w + b[2] * (1.0 - w),
            ]
        }));
        world
    }

    /// How far the lowest vertex of `out` is above the rest pose's.
    fn drop_of(&self, out: &[[f32; 3]]) -> f32 {
        let low = out.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let rest_low = self.rest.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        low - rest_low
    }

    fn apply(&self, pose: &Pose, seat: Option<f32>, out: &mut Vec<[f32; 3]>) -> Hand {
        let world = self.skinned(pose, out);
        let wrist = world[clips::FOREARM_P].apply(self.bones[clips::FOREARM_P].seg.1);
        let shoulder = world[clips::ARM_P].apply(self.bones[clips::ARM_P].pivot);
        // Feet on the ground, whatever the pose leans or bends to (a
        // looping stride keeps one seat over its cycle).
        let mut drop = 0.0;
        if pose.grounded {
            drop = seat.unwrap_or_else(|| self.drop_of(out));
            for p in out.iter_mut() {
                p[1] -= drop;
            }
        }
        // To the renderer: scaled, z negated, then turned so the figure
        // faces +x like the characters (which the instance's heading assumes).
        let prepared_forward = -self.forward;
        let render = |p: [f32; 3]| {
            let (x, y, z) = (p[0] * 2.0, p[1] * 2.0, -p[2] * 2.0);
            [prepared_forward * z, y, -prepared_forward * x]
        };
        for p in out.iter_mut() {
            *p = render(*p);
        }
        let wrist = render([wrist[0], wrist[1] - drop, wrist[2]]);
        let shoulder = render([shoulder[0], shoulder[1] - drop, shoulder[2]]);
        let d = [
            wrist[0] - shoulder[0],
            wrist[1] - shoulder[1],
            wrist[2] - shoulder[2],
        ];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        Hand {
            pos: wrist,
            forward: [d[0] / len, d[1] / len, d[2] / len],
        }
    }
}

fn bounds(points: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for p in points {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    (min, max)
}

/// The `z` the body is centred on: the mean over the torso and legs, which
/// stay clear of the head's and the feet's forward bulge.
fn body_centre_z(rest: &[[f32; 3]], base: f32, height: f32) -> f32 {
    let (sum, n) = rest
        .iter()
        .filter(|v| (0.15..=0.80).contains(&((v[1] - base) / height)))
        .fold((0.0, 0u32), |(s, n), v| (s + v[2], n + 1));
    if n == 0 {
        0.0
    } else {
        sum / n as f32
    }
}

/// Which way along `z` the model faces: the feet stretch further forward
/// than back of the shin, which is the surest sign in a stiff rest pose.
fn facing(rest: &[[f32; 3]], base: f32, height: f32, zc: f32) -> f32 {
    let share = |v: &[f32; 3]| (v[1] - base) / height;
    let shin: Vec<f32> = rest
        .iter()
        .filter(|v| (0.12..0.32).contains(&share(v)))
        .map(|v| v[2])
        .collect();
    let mid = if shin.is_empty() {
        zc
    } else {
        shin.iter().sum::<f32>() / shin.len() as f32
    };
    let (mut front, mut back) = (0.0f32, 0.0f32);
    for v in rest.iter().filter(|v| share(v) < 0.08) {
        front = front.max(v[2] - mid);
        back = back.max(mid - v[2]);
    }
    if back > front {
        -1.0
    } else {
        1.0
    }
}

/// The humanoid skeleton, placed by shares of the mesh's height.
fn build_bones(base: f32, h: f32, zc: f32) -> Vec<Bone> {
    use clips::*;
    let at = |x: f32, y: f32| [x * h, base + y * h, zc];
    let mut bones: Vec<Option<Bone>> = (0..BONES).map(|_| None).collect();
    let mut put = |i: usize, parent: Option<usize>, side: f32, a: [f32; 3], b: [f32; 3]| {
        bones[i] = Some(Bone {
            parent,
            pivot: a,
            seg: (a, b),
            side,
        });
    };
    put(PELVIS, None, 0.0, at(0.0, 0.36), at(0.0, 0.50));
    put(CHEST, Some(PELVIS), 0.0, at(0.0, 0.50), at(0.0, 0.82));
    put(HEAD, Some(CHEST), 0.0, at(0.0, 0.83), at(0.0, 0.97));
    for (side, thigh, shin, foot, arm, fore) in [
        (1.0, THIGH_P, SHIN_P, FOOT_P, ARM_P, FOREARM_P),
        (-1.0, THIGH_N, SHIN_N, FOOT_N, ARM_N, FOREARM_N),
    ] {
        put(
            thigh,
            Some(PELVIS),
            side,
            at(side * 0.065, 0.39),
            at(side * 0.065, 0.20),
        );
        put(
            shin,
            Some(thigh),
            side,
            at(side * 0.065, 0.20),
            at(side * 0.065, 0.05),
        );
        put(
            foot,
            Some(shin),
            side,
            at(side * 0.065, 0.05),
            at(side * 0.065, 0.0),
        );
        put(
            arm,
            Some(CHEST),
            side,
            at(side * 0.14, 0.80),
            at(side * 0.15, 0.62),
        );
        put(
            fore,
            Some(arm),
            side,
            at(side * 0.15, 0.62),
            at(side * 0.15, 0.42),
        );
    }
    bones.into_iter().flatten().collect()
}

/// Which bones a vertex may follow, from the model's vertex groups.
#[derive(Clone, Copy, PartialEq, Debug)]
enum BoneFilter {
    /// Any bone (no usable vertex groups).
    Any,
    /// Every bone but the arms.
    Body,
    /// The arm and forearm on one side (`+1` or `-1`, as `Bone::side`).
    Arm(f32),
}

impl BoneFilter {
    fn allows(self, bone: usize, side: f32) -> bool {
        let arm = matches!(
            bone,
            clips::ARM_P | clips::FOREARM_P | clips::ARM_N | clips::FOREARM_N
        );
        match self {
            Self::Any => true,
            Self::Body => !arm,
            Self::Arm(s) => arm && side == s,
        }
    }
}

/// `.CAR` owner ids of the hunter model's arm-only vertex groups.
const ARM_OWNERS: std::ops::RangeInclusive<i16> = 5..=28;
/// Owners 5..=16 are the arm on the `-x` side, 17..=28 the `+x` side.
const NEG_X_ARM_OWNERS: std::ops::RangeInclusive<i16> = 5..=16;
/// The owner filter applies only when at least this share of the vertices
/// are arm vertices; other models keep the plain nearest-bone skin.
const MIN_ARM_SHARE: f32 = 0.10;

/// A filter per vertex: the owner only decides arm or not, and which side.
fn owner_filters(mesh: &Mesh) -> Vec<BoneFilter> {
    let n = mesh.vertices.len();
    let arms = mesh
        .vertices
        .iter()
        .filter(|v| ARM_OWNERS.contains(&v.owner))
        .count();
    if (arms as f32) < MIN_ARM_SHARE * n as f32 {
        return vec![BoneFilter::Any; n];
    }
    mesh.vertices
        .iter()
        .map(|v| {
            if !ARM_OWNERS.contains(&v.owner) {
                BoneFilter::Body
            } else if NEG_X_ARM_OWNERS.contains(&v.owner) {
                BoneFilter::Arm(-1.0)
            } else {
                BoneFilter::Arm(1.0)
            }
        })
        .collect()
}

/// The two bones nearest `v` and how much the first one leads.
fn assign(bones: &[Bone], v: [f32; 3], height: f32, filter: BoneFilter) -> Skin {
    let mut best = [(f32::INFINITY, 0usize); 2];
    for (i, b) in bones.iter().enumerate() {
        if !filter.allows(i, b.side) {
            continue;
        }
        let d = segment_distance(v, b.seg.0, b.seg.1);
        if d < best[0].0 {
            best[1] = best[0];
            best[0] = (d, i);
        } else if d < best[1].0 {
            best[1] = (d, i);
        }
    }
    // Follow the second bone only when it is nearly as close as the first.
    let gap = (best[1].0 - best[0].0) / (BLEND * height);
    let w = if gap >= 1.0 {
        1.0
    } else {
        0.5 + 0.5 * gap.clamp(0.0, 1.0)
    };
    Skin {
        bones: [best[0].1 as u8, best[1].1 as u8],
        w,
    }
}

fn segment_distance(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if len2 <= f32::EPSILON {
        0.0
    } else {
        ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / len2).clamp(0.0, 1.0)
    };
    let q = [ap[0] - ab[0] * t, ap[1] - ab[1] * t, ap[2] - ab[2] * t];
    (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt()
}

#[cfg(test)]
mod hunter_model_tests;
#[cfg(test)]
mod tests;
