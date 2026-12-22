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
mod interp;
mod math;
mod steady;

pub use self::held::holding_weapon;
pub use self::interp::{RemoteInterpolator, RemoteSnapshot, SmoothedHunter, INTERP_DELAY_MS};
pub use self::steady::FigureSteady;

/// Where the right hand is, in the renderer's model space (as
/// [`HunterRig::pose_into`]'s vertices): the wrist, and the direction the
/// arm points (shoulder to wrist), which is where a held weapon aims.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    pub pos: [f32; 3],
    pub forward: [f32; 3],
}

/// How the hunter holds their weapon (controls support-arm adduction).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeaponGrip {
    #[default]
    Unarmed,
    /// Sidearms: support hand gently cups/steadies beside the grip.
    OneHanded,
    /// Rifles, shotguns, double barrels, crossbows: support hand reaches
    /// inward across the chest onto the fore-end/barrel centerline.
    TwoHanded,
}

/// Posed anchor transforms in the renderer's model space (`+x` forward,
/// `+y` up, `+z` right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigPose {
    /// Right hand wrist (`CarBone_10..=16` when hunter owners are present) and
    /// arm aiming direction.
    pub hand: Hand,
    /// Left/support hand wrist position in model space.
    pub support_hand: [f32; 3],
    /// Cranium / head bone (`CarBone_3` when hunter owners are present)
    /// position in model space.
    pub head: [f32; 3],
    /// Head forward unit direction in model space.
    pub head_forward: [f32; 3],
    /// Head up unit direction in model space.
    pub head_up: [f32; 3],
}

/// Orthonormal `(right, up, forward)` basis for a bone or weapon pointing
/// along `forward`.
pub fn hand_basis(forward: [f32; 3]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let f = norm_or(forward, [1.0, 0.0, 0.0]);
    let up_ref = [0.0, 1.0, 0.0];
    let dfy = dot3(f, up_ref);
    let mut up = [
        up_ref[0] - f[0] * dfy,
        up_ref[1] - f[1] * dfy,
        up_ref[2] - f[2] * dfy,
    ];
    if dot3(up, up) < 1e-6 {
        let dfx = f[0];
        up = [1.0 - f[0] * dfx, -f[1] * dfx, -f[2] * dfx];
    }
    let up = norm_or(up, [0.0, 1.0, 0.0]);
    let right = norm_or(cross3(f, up), [0.0, 0.0, 1.0]);
    (right, up, f)
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len = dot3(v, v).sqrt();
    if len <= 1e-6 || !len.is_finite() {
        fallback
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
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
/// Wider blend band for shoulder-cap vertices spanning chest to upper arm.
const SHOULDER_BLEND: f32 = 0.08;
/// Geometric thresholds for classifying `.CAR` vertex-group owners without
/// relying on hardcoded bone indices (re-exported PC/MEE/mod hunter meshes
/// reorder `.CAR` bones arbitrarily).
const ARM_GROUP_MIN_Y_SHARE: f32 = 0.38;
const ARM_GROUP_MIN_ABS_X_SHARE: f32 = 0.09;
const SHOULDER_MIN_Y_SHARE: f32 = 0.75;
const SHOULDER_MAX_ABS_X_SHARE: f32 = 0.13;
const HEAD_GROUP_MIN_Y_SHARE: f32 = 0.85;
const HAND_BAND_HEIGHT_SHARE: f32 = 0.10;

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
    /// Rest-pose mesh height (in mesh units, before the renderer's 2× scale).
    mesh_height: f32,
    /// Rest-space head anchor (`CarBone_3` centroid when hunter owners exist).
    head_anchor: [f32; 3],
    /// Rest-space right-hand wrist anchor (`CarBone_10..=16` centroid when hunter owners exist).
    hand_anchor: [f32; 3],
    /// Rest-space support-hand wrist anchor (`CarBone_22..=28` centroid when hunter owners exist).
    support_hand_anchor: [f32; 3],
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
        let layout = classify_owners(mesh, min[1], height);
        let skin = rest
            .iter()
            .zip(&layout.filters)
            .map(|(v, f)| assign(&bones, *v, height, *f))
            .collect();
        let hip = [0.0, min[1] + height * 0.42, zc];
        let (right_fore, support_fore) = if forward < 0.0 {
            (clips::FOREARM_N, clips::FOREARM_P)
        } else {
            (clips::FOREARM_P, clips::FOREARM_N)
        };
        let head_anchor = layout.head_anchor.unwrap_or(bones[clips::HEAD].seg.1);
        let (trigger_anchor, support_anchor) = if forward < 0.0 {
            (layout.neg_x_hand_anchor, layout.pos_x_hand_anchor)
        } else {
            (layout.pos_x_hand_anchor, layout.neg_x_hand_anchor)
        };
        let hand_anchor = trigger_anchor.unwrap_or(bones[right_fore].seg.1);
        let support_hand_anchor = support_anchor.unwrap_or(bones[support_fore].seg.1);
        let mut rig = Self {
            rest,
            skin,
            bones,
            forward,
            hip,
            mesh_height: height,
            head_anchor,
            hand_anchor,
            support_hand_anchor,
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

    /// Which vertices belong to the torso and legs: every vertex whose lead
    /// bone is the chest, pelvis, thigh, shin, or foot (culling only the head
    /// and arms). For a first-person body view from the hunter's own eyes.
    pub fn leg_vertices(&self) -> Vec<bool> {
        self.skin
            .iter()
            .map(|s| {
                let lead = if s.w >= 0.5 { s.bones[0] } else { s.bones[1] } as usize;
                matches!(
                    lead,
                    clips::CHEST
                        | clips::PELVIS
                        | clips::THIGH_P
                        | clips::SHIN_P
                        | clips::FOOT_P
                        | clips::THIGH_N
                        | clips::SHIN_N
                        | clips::FOOT_N
                )
            })
            .collect()
    }

    /// The model's height in the renderer's units (twice the mesh's).
    pub fn height(&self) -> f32 {
        let (min, max) = bounds(&self.rest);
        (max[1] - min[1]) * 2.0
    }

    /// The rest-pose boot-sole `min_y` in the renderer's units (twice the mesh's).
    pub fn rest_min_y(&self) -> f32 {
        bounds(&self.rest).0[1] * 2.0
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
        self.pose_rig_into(clip, time_ms, look, out).hand
    }

    /// [`Self::pose_look_into`], also returning the posed head (`CarBone_3`)
    /// anchor and orientation in the renderer's model space.
    pub fn pose_rig_into(
        &self,
        clip: FigureClip,
        time_ms: u16,
        look: f32,
        out: &mut Vec<[f32; 3]>,
    ) -> RigPose {
        self.pose_rig_armed_into(clip, time_ms, look, false, false, out)
    }

    /// [`Self::pose_rig_into`] with weapon-hold upper-body locking (`armed`)
    /// and upright backwards-walk posture (`backward`).
    pub fn pose_rig_armed_into(
        &self,
        clip: FigureClip,
        time_ms: u16,
        look: f32,
        armed: bool,
        backward: bool,
        out: &mut Vec<[f32; 3]>,
    ) -> RigPose {
        let grip = if armed {
            WeaponGrip::TwoHanded
        } else {
            WeaponGrip::Unarmed
        };
        self.pose_rig_gripped_into(clip, time_ms, look, grip, backward, out)
    }

    /// [`Self::pose_rig_into`] with explicit weapon grip posture (`grip`) and
    /// upright backwards-walk posture (`backward`).
    pub fn pose_rig_gripped_into(
        &self,
        clip: FigureClip,
        time_ms: u16,
        look: f32,
        grip: WeaponGrip,
        backward: bool,
        out: &mut Vec<[f32; 3]>,
    ) -> RigPose {
        let length = FIGURE_LENGTHS[clip as usize].max(1);
        let mut pose = clips::motion_with(clip, time_ms, length, grip, backward);
        let look = if look.is_finite() {
            look.clamp(-LOOK_LIMIT, LOOK_LIMIT)
        } else {
            0.0
        };
        if !matches!(clip, FigureClip::Die | FigureClip::Dead) {
            pose.look(look, LOOK_HEAD, LOOK_CHEST);
        }
        self.apply_rig(&pose, self.seats[clip as usize], out)
    }

    /// Anatomical right arm bones `(upper, forearm)`. On a hunter mesh facing
    /// `-z` (`forward < 0`), anatomical right is the `-x` side (`ARM_N` /
    /// `FOREARM_N`, `CarBone_10`).
    fn right_arm_bones(&self) -> (usize, usize) {
        if self.forward < 0.0 {
            (clips::ARM_N, clips::FOREARM_N)
        } else {
            (clips::ARM_P, clips::FOREARM_P)
        }
    }

    /// Anatomical left/support arm bones `(upper, forearm)`.
    fn support_arm_bones(&self) -> (usize, usize) {
        if self.forward < 0.0 {
            (clips::ARM_P, clips::FOREARM_P)
        } else {
            (clips::ARM_N, clips::FOREARM_N)
        }
    }

    /// Joint index into `pose.joints` for bone `i`. When the mesh faces `-z`,
    /// anatomical right is `-x`, so left/right arm clip angles are mirrored so
    /// the anatomical right arm always acts as the trigger arm.
    fn pose_joint_index(&self, i: usize) -> usize {
        if self.forward < 0.0 {
            match i {
                clips::ARM_P => clips::ARM_N,
                clips::FOREARM_P => clips::FOREARM_N,
                clips::ARM_N => clips::ARM_P,
                clips::FOREARM_N => clips::FOREARM_P,
                _ => i,
            }
        } else {
            i
        }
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
            let j = pose.joints[self.pose_joint_index(i)];
            let local = Affine::joint(
                self.pitch_sign(i) * j.pitch,
                -self.forward * bone.side * j.yaw,
                bone.side * j.roll,
                bone.pivot,
            );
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

    #[cfg(test)]
    fn apply(&self, pose: &Pose, seat: Option<f32>, out: &mut Vec<[f32; 3]>) -> Hand {
        self.apply_rig(pose, seat, out).hand
    }

    fn apply_rig(&self, pose: &Pose, seat: Option<f32>, out: &mut Vec<[f32; 3]>) -> RigPose {
        let world = self.skinned(pose, out);
        let (_arm_bone, fore_bone) = self.right_arm_bones();
        let (_sup_arm_bone, sup_fore_bone) = self.support_arm_bones();
        let wrist = world[fore_bone].apply(self.hand_anchor);
        let elbow = world[fore_bone].apply(self.bones[fore_bone].pivot);
        let support_wrist = world[sup_fore_bone].apply(self.support_hand_anchor);
        let head_p = world[clips::HEAD].apply(self.head_anchor);
        let head_fwd_end = world[clips::HEAD].apply([
            self.head_anchor[0],
            self.head_anchor[1],
            self.head_anchor[2] + self.forward,
        ]);
        let head_up_end = world[clips::HEAD].apply([
            self.head_anchor[0],
            self.head_anchor[1] + 1.0,
            self.head_anchor[2],
        ]);
        // Feet on the ground, whatever the pose leans or bends to (a
        // looping stride keeps one seat over its cycle).
        let mut drop = 0.0;
        if pose.grounded {
            drop = seat.unwrap_or_else(|| self.drop_of(out));
        }
        let y_shift = pose.pelvis_bob * self.mesh_height - drop;
        for p in out.iter_mut() {
            p[1] += y_shift;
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
        let wrist = render([wrist[0], wrist[1] + y_shift, wrist[2]]);
        let elbow = render([elbow[0], elbow[1] + y_shift, elbow[2]]);
        let support_hand = render([
            support_wrist[0],
            support_wrist[1] + y_shift,
            support_wrist[2],
        ]);
        let head = render([head_p[0], head_p[1] + y_shift, head_p[2]]);
        let head_f_r = render([head_fwd_end[0], head_fwd_end[1] + y_shift, head_fwd_end[2]]);
        let head_u_r = render([head_up_end[0], head_up_end[1] + y_shift, head_up_end[2]]);
        let d = [
            wrist[0] - elbow[0],
            wrist[1] - elbow[1],
            wrist[2] - elbow[2],
        ];
        let head_forward = norm_or(
            [
                head_f_r[0] - head[0],
                head_f_r[1] - head[1],
                head_f_r[2] - head[2],
            ],
            [1.0, 0.0, 0.0],
        );
        let head_up = norm_or(
            [
                head_u_r[0] - head[0],
                head_u_r[1] - head[1],
                head_u_r[2] - head[2],
            ],
            [0.0, 1.0, 0.0],
        );
        RigPose {
            hand: Hand {
                pos: wrist,
                forward: norm_or(d, [1.0, 0.0, 0.0]),
            },
            support_hand,
            head,
            head_forward,
            head_up,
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
    /// Shoulder cap: blends smoothly between chest and same-side arm bones.
    Shoulder(f32),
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
            Self::Shoulder(s) => bone == clips::CHEST || (arm && side == s),
            Self::Arm(s) => arm && side == s,
        }
    }
}

/// The owner filter applies only when at least this share of the vertices
/// are arm vertices; other models keep the plain nearest-bone skin.
const MIN_ARM_SHARE: f32 = 0.10;

/// Per-vertex skin filters and owner-derived anchors computed geometrically
/// from a `.CAR` mesh's vertex groups.
struct OwnerLayout {
    filters: Vec<BoneFilter>,
    head_anchor: Option<[f32; 3]>,
    neg_x_hand_anchor: Option<[f32; 3]>,
    pos_x_hand_anchor: Option<[f32; 3]>,
}

struct GroupStats {
    count: usize,
    sum: [f32; 3],
    min_x: f32,
    max_x: f32,
}

impl GroupStats {
    fn new(v: [f32; 3]) -> Self {
        Self {
            count: 1,
            sum: v,
            min_x: v[0],
            max_x: v[0],
        }
    }

    fn push(&mut self, v: [f32; 3]) {
        self.count += 1;
        self.sum[0] += v[0];
        self.sum[1] += v[1];
        self.sum[2] += v[2];
        self.min_x = self.min_x.min(v[0]);
        self.max_x = self.max_x.max(v[0]);
    }

    fn centroid(&self) -> [f32; 3] {
        let k = self.count as f32;
        [self.sum[0] / k, self.sum[1] / k, self.sum[2] / k]
    }
}

/// Classifies `.CAR` owner groups geometrically so re-exported hunter meshes
/// with arbitrary bone numbering (vanilla PC/APK, MEE, Anachronous, etc.)
/// all map arms, shoulders, head, and hands accurately.
fn classify_owners(mesh: &Mesh, min_y: f32, height: f32) -> OwnerLayout {
    use std::collections::BTreeMap;

    let n = mesh.vertices.len();
    let any = || OwnerLayout {
        filters: vec![BoneFilter::Any; n],
        head_anchor: None,
        neg_x_hand_anchor: None,
        pos_x_hand_anchor: None,
    };
    if n == 0 || height <= 0.0 || !height.is_finite() {
        return any();
    }

    let mut groups: BTreeMap<i16, GroupStats> = BTreeMap::new();
    for v in &mesh.vertices {
        let p = [v.x, v.y, v.z];
        groups
            .entry(v.owner)
            .and_modify(|g| g.push(p))
            .or_insert_with(|| GroupStats::new(p));
    }

    // owner -> side (+1.0 for +x, -1.0 for -x)
    let mut arm_owners: BTreeMap<i16, f32> = BTreeMap::new();
    let mut arm_vert_count = 0usize;
    let mut neg_shoulder: Option<(f32, i16)> = None;
    let mut pos_shoulder: Option<(f32, i16)> = None;
    let mut head_best: Option<(usize, [f32; 3])> = None;

    for (&owner, stats) in &groups {
        let c = stats.centroid();
        let y_share = (c[1] - min_y) / height;
        let crosses_center = stats.min_x < 0.0 && stats.max_x > 0.0;
        let abs_x_share = c[0].abs() / height;

        if !crosses_center
            && y_share >= ARM_GROUP_MIN_Y_SHARE
            && abs_x_share >= ARM_GROUP_MIN_ABS_X_SHARE
        {
            let side = if c[0] > 0.0 { 1.0 } else { -1.0 };
            arm_owners.insert(owner, side);
            arm_vert_count += stats.count;
            if y_share >= SHOULDER_MIN_Y_SHARE && abs_x_share <= SHOULDER_MAX_ABS_X_SHARE {
                let slot = if side < 0.0 {
                    &mut neg_shoulder
                } else {
                    &mut pos_shoulder
                };
                if slot.is_none_or(|(best_x, _)| abs_x_share < best_x) {
                    *slot = Some((abs_x_share, owner));
                }
            }
        } else if crosses_center
            && y_share >= HEAD_GROUP_MIN_Y_SHARE
            && head_best.is_none_or(|(best_n, _)| stats.count > best_n)
        {
            head_best = Some((stats.count, c));
        }
    }

    if (arm_vert_count as f32) < MIN_ARM_SHARE * n as f32 {
        return any();
    }

    let neg_shoulder_owner = neg_shoulder.map(|(_, o)| o);
    let pos_shoulder_owner = pos_shoulder.map(|(_, o)| o);

    let filters = mesh
        .vertices
        .iter()
        .map(|v| {
            if Some(v.owner) == neg_shoulder_owner {
                BoneFilter::Shoulder(-1.0)
            } else if Some(v.owner) == pos_shoulder_owner {
                BoneFilter::Shoulder(1.0)
            } else if let Some(&side) = arm_owners.get(&v.owner) {
                BoneFilter::Arm(side)
            } else {
                BoneFilter::Body
            }
        })
        .collect();

    let hand_anchor_for = |target_side: f32| -> Option<[f32; 3]> {
        let min_arm_y = mesh
            .vertices
            .iter()
            .filter(|v| arm_owners.get(&v.owner) == Some(&target_side))
            .map(|v| v.y)
            .fold(f32::INFINITY, f32::min);
        if !min_arm_y.is_finite() {
            return None;
        }
        let max_hand_y = min_arm_y + HAND_BAND_HEIGHT_SHARE * height;
        let mut sum = [0.0f32; 3];
        let mut count = 0u32;
        for v in mesh
            .vertices
            .iter()
            .filter(|v| arm_owners.get(&v.owner) == Some(&target_side) && v.y <= max_hand_y)
        {
            sum[0] += v.x;
            sum[1] += v.y;
            sum[2] += v.z;
            count += 1;
        }
        (count > 0).then(|| {
            let k = count as f32;
            [sum[0] / k, sum[1] / k, sum[2] / k]
        })
    };

    OwnerLayout {
        filters,
        head_anchor: head_best.map(|(_, c)| c),
        neg_x_hand_anchor: hand_anchor_for(-1.0),
        pos_x_hand_anchor: hand_anchor_for(1.0),
    }
}

/// A filter per vertex, computed geometrically from the mesh's owner groups.
#[cfg(test)]
fn owner_filters(mesh: &Mesh) -> Vec<BoneFilter> {
    let rest: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| [v.x, v.y, v.z]).collect();
    if rest.is_empty() {
        return Vec::new();
    }
    let (min, max) = bounds(&rest);
    classify_owners(mesh, min[1], max[1] - min[1]).filters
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
    // Follow the second bone only when it is nearly as close as the first;
    // shoulder caps use a wider band to avoid rigid tearing across the chest seam.
    let blend = if matches!(filter, BoneFilter::Shoulder(_)) {
        SHOULDER_BLEND
    } else {
        BLEND
    };
    let gap = (best[1].0 - best[0].0) / (blend * height);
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
