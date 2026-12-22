//! Procedural joint angles for the shared figure's clips.
//!
//! Angles are in radians. A pitch is positive when the limb swings forward
//! (or the body leans forward); a roll is positive when a limb lifts away
//! from the body. A clip's `time` is its time into the clip as the figure
//! track gives it: loops wrap at the clip's length, and the others hold
//! their last frame.

use core::f32::consts::{PI, TAU};

use hnet_proto::figure::FigureClip;

use super::WeaponGrip;

pub(super) const BONES: usize = 13;
pub(super) const PELVIS: usize = 0;
pub(super) const CHEST: usize = 1;
pub(super) const HEAD: usize = 2;
pub(super) const THIGH_P: usize = 3;
pub(super) const SHIN_P: usize = 4;
pub(super) const FOOT_P: usize = 5;
pub(super) const THIGH_N: usize = 6;
pub(super) const SHIN_N: usize = 7;
pub(super) const FOOT_N: usize = 8;
pub(super) const ARM_P: usize = 9;
pub(super) const FOREARM_P: usize = 10;
pub(super) const ARM_N: usize = 11;
pub(super) const FOREARM_N: usize = 12;

/// One joint's turn.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Joint {
    pub pitch: f32,
    pub yaw: f32,
    pub roll: f32,
}

/// A whole pose.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    /// The body's lean about the hips (negative: onto its back).
    pub lean: f32,
    /// Vertical pelvis bob as a fraction of the mesh height.
    pub pelvis_bob: f32,
    pub joints: [Joint; BONES],
    /// Whether the lowest point rests on the ground.
    pub grounded: bool,
    /// Whether the arms hold a weapon up, so they follow where it points.
    pub armed: bool,
}

impl Pose {
    pub(super) fn new() -> Self {
        Self {
            lean: 0.0,
            pelvis_bob: 0.0,
            joints: [Joint::default(); BONES],
            grounded: true,
            armed: false,
        }
    }

    /// The hunter looks `look` radians down: the head and chest follow,
    /// and a raised weapon points along the look without folding the arms
    /// behind the torso.
    pub(super) fn look(&mut self, look: f32, head: f32, chest: f32) {
        self.joints[HEAD].pitch += look * head;
        self.joints[CHEST].pitch += look * chest;
        if self.armed {
            if look >= 0.0 {
                // Lower shoulders modestly and extend elbows so looking down
                // aims cleanly in front of the waist/feet without inverting.
                self.joints[ARM_P].pitch =
                    (self.joints[ARM_P].pitch - look * 0.22).clamp(0.08, 1.45);
                self.joints[ARM_N].pitch =
                    (self.joints[ARM_N].pitch - look * 0.22).clamp(0.16, 1.50);
                self.joints[FOREARM_P].pitch =
                    (self.joints[FOREARM_P].pitch - look * 0.65).clamp(0.30, 1.45);
                self.joints[FOREARM_N].pitch =
                    (self.joints[FOREARM_N].pitch - look * 0.50).clamp(0.20, 1.45);
            } else {
                self.joints[ARM_P].pitch =
                    (self.joints[ARM_P].pitch - look * 0.65).clamp(0.08, 1.45);
                self.joints[ARM_N].pitch =
                    (self.joints[ARM_N].pitch - look * 0.65).clamp(0.16, 1.50);
                self.joints[FOREARM_P].pitch = self.joints[FOREARM_P].pitch.clamp(0.30, 1.45);
                self.joints[FOREARM_N].pitch = self.joints[FOREARM_N].pitch.clamp(0.20, 1.45);
            }
        }
    }

    fn pitch(&mut self, bone: usize, pitch: f32) {
        self.joints[bone].pitch = pitch;
    }

    fn yaw(&mut self, bone: usize, yaw: f32) {
        self.joints[bone].yaw = yaw;
    }

    fn roll(&mut self, bone: usize, roll: f32) {
        self.joints[bone].roll = roll;
    }

    /// Both arms: shoulder pitch, elbow pitch.
    fn arms(&mut self, shoulder: f32, elbow: f32) {
        for (a, f) in [(ARM_P, FOREARM_P), (ARM_N, FOREARM_N)] {
            self.pitch(a, shoulder);
            self.pitch(f, elbow);
        }
    }

    /// Each leg: thigh and knee, `+` side then `-` side.
    fn legs(&mut self, p: (f32, f32), n: (f32, f32)) {
        self.pitch(THIGH_P, p.0);
        self.pitch(SHIN_P, p.1);
        self.pitch(THIGH_N, n.0);
        self.pitch(SHIN_N, n.1);
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The pose of `clip` at `time` ms into a clip `length` ms long.
pub(super) fn motion(clip: FigureClip, time: u16, length: u16) -> Pose {
    motion_with(clip, time, length, WeaponGrip::Unarmed, false)
}

/// [`motion`] with optional weapon-hold upper-body lock (`grip`) and
/// upright backwards-stride posture (`backward`).
pub(super) fn motion_with(
    clip: FigureClip,
    time: u16,
    length: u16,
    grip: WeaponGrip,
    backward: bool,
) -> Pose {
    use FigureClip::*;
    let t = f32::from(time);
    let len = f32::from(length);
    // Loops: where in the cycle; the others: how far through.
    let cycle = (t / len).rem_euclid(1.0);
    let done = (t / len).clamp(0.0, 1.0);
    let phase = cycle * TAU;
    let aim_grip = match grip {
        WeaponGrip::OneHanded => WeaponGrip::OneHanded,
        WeaponGrip::Unarmed | WeaponGrip::TwoHanded => WeaponGrip::TwoHanded,
    };
    let mut p = Pose::new();
    match clip {
        Idle => idle(&mut p, phase),
        Walk => stride(&mut p, phase, WALK_STRIDE, backward),
        Run => stride(&mut p, phase, RUN_STRIDE, backward),
        CrouchIdle => crouch(&mut p, 0.0, false),
        CrouchWalk => crouch(&mut p, phase, true),
        Swim => swim(&mut p, phase, 1.15),
        SwimIdle => tread(&mut p, phase),
        Dive => swim(&mut p, phase, 1.45),
        Fall => fall(&mut p, phase),
        Aim => aim(&mut p, 1.0, aim_grip),
        Shoot => {
            aim(&mut p, 1.0, aim_grip);
            let kick = (1.0 - done) * 0.18;
            p.pitch(ARM_P, 0.30 + kick);
            p.pitch(ARM_N, p.joints[ARM_N].pitch + kick);
            p.lean = -kick * 0.25;
        }
        Reload => {
            aim(&mut p, 1.0, aim_grip);
            p.pitch(ARM_N, 0.50);
            p.pitch(FOREARM_N, 1.0 + 0.25 * (phase * 2.0).sin());
            p.lean = 0.06;
        }
        Draw => aim(&mut p, smooth(done), aim_grip),
        Holster => aim(&mut p, 1.0 - smooth(done), aim_grip),
        Call => call(&mut p, phase),
        Binoculars => {
            idle(&mut p, phase);
            p.arms(1.5, 2.0);
        }
        Die => lie(&mut p, smooth(done), true),
        Dead => lie(&mut p, 1.0, false),
    }
    if grip != WeaponGrip::Unarmed
        && matches!(clip, Idle | Walk | Run | CrouchIdle | CrouchWalk | Fall)
    {
        lock_armed_upper_body(&mut p, grip);
    }
    p
}

fn idle(p: &mut Pose, phase: f32) {
    let breath = phase.sin();
    p.pitch(CHEST, 0.02 * breath);
    p.pitch(HEAD, -0.02 * breath);
    p.arms(0.03 * breath, 0.12);
    p.roll(ARM_P, 0.06);
    p.roll(ARM_N, 0.06);
}

/// Smooth 2-harmonic gait parameters retargeted from `\poacher_a.CAR`'s
/// `WALK` (81 frames) and `RUN` (61 frames).
#[derive(Clone, Copy)]
struct StrideParams {
    thigh_amp: f32,
    thigh_h2: f32,
    knee_base: f32,
    knee_s1: f32,
    knee_c2: f32,
    ankle_amp: f32,
    pelvis_bob: f32,
    torso_bob: f32,
    lean: f32,
    arm: f32,
}

const WALK_STRIDE: StrideParams = StrideParams {
    thigh_amp: 0.44,
    thigh_h2: 0.06,
    knee_base: -0.42,
    knee_s1: 0.24,
    knee_c2: -0.24,
    ankle_amp: 0.24,
    pelvis_bob: 0.008,
    torso_bob: 0.010,
    lean: 0.04,
    arm: 0.25,
};

const RUN_STRIDE: StrideParams = StrideParams {
    thigh_amp: 0.64,
    thigh_h2: 0.07,
    knee_base: -0.62,
    knee_s1: 0.26,
    knee_c2: -0.24,
    ankle_amp: 0.32,
    pelvis_bob: 0.013,
    torso_bob: 0.012,
    lean: 0.14,
    arm: 0.45,
};

/// A walk or run using smooth Poacher-retargeted curves for pelvis bob,
/// torso pitch, thigh/knee/ankle angles, and full head counter-stabilization.
fn stride(p: &mut Pose, phase: f32, s: StrideParams, backward: bool) {
    let leg = |ph: f32| {
        let thigh = s.thigh_amp * ph.sin() - s.thigh_h2 * (2.0 * ph).sin();
        let knee = (s.knee_base + s.knee_s1 * ph.cos() + s.knee_c2 * (2.0 * ph).cos()).min(-0.02);
        let ankle = -s.ankle_amp * ph.cos();
        (thigh, knee, ankle)
    };
    let lp = leg(phase);
    let ln = leg(phase + PI);
    p.legs((lp.0, lp.1), (ln.0, ln.1));
    p.pitch(FOOT_P, lp.2);
    p.pitch(FOOT_N, ln.2);
    let swing = s.arm * phase.sin();
    let lean = if backward { 0.0 } else { s.lean };
    let chest_pitch = s.torso_bob * (2.0 * phase).sin();
    let elbow = 0.25 + lean * 2.5;
    p.pitch(ARM_P, -swing);
    p.pitch(ARM_N, swing);
    p.pitch(FOREARM_P, elbow);
    p.pitch(FOREARM_N, elbow);
    p.pelvis_bob = -s.pelvis_bob * (2.0 * phase).cos();
    p.lean = lean;
    p.pitch(CHEST, chest_pitch);
    // 100% counter-stabilization keeps the head level in world space.
    p.pitch(HEAD, -(lean + chest_pitch));
}

fn crouch(p: &mut Pose, phase: f32, moving: bool) {
    let lean = if moving { 0.24 } else { 0.22 };
    let chest = 0.22;
    let (thigh_p, knee_p, thigh_n, knee_n) = if moving {
        let tp = 1.06 + 0.14 * phase.sin();
        let kp = (-1.32 + 0.10 * phase.cos()).min(-0.35);
        let tn = 1.06 - 0.14 * phase.sin();
        let kn = (-1.32 - 0.10 * phase.cos()).min(-0.35);
        (tp, kp, tn, kn)
    } else {
        (1.06, -1.32, 1.06, -1.32)
    };
    p.lean = lean;
    p.pelvis_bob = if moving {
        -0.008 * (2.0 * phase).cos()
    } else {
        0.0
    };
    p.legs((thigh_p, knee_p), (thigh_n, knee_n));
    // Counter-pitch feet so boot soles stay flat on the terrain (lean - thigh - knee - foot = 0).
    p.pitch(FOOT_P, lean - thigh_p - knee_p);
    p.pitch(FOOT_N, lean - thigh_n - knee_n);
    p.pitch(CHEST, chest);
    // 100% head counter-stabilization keeps head level in world space.
    p.pitch(HEAD, -(lean + chest));
    p.arms(0.2, 0.4);
}

/// Both hands on the weapon, `k` of the way from rest: the trigger arm
/// (`ARM_P` in canonical clip space, mirrored onto anatomical right by the
/// rig) stays tucked near the ribcage with a level forearm (`0.30 + 1.27 ≈
/// 1.57 rad`), and the support arm adducts inward to grip the fore-end for
/// two-handed long guns or gently cup/steady for sidearms.
fn aim(p: &mut Pose, k: f32, grip: WeaponGrip) {
    p.armed = k > 0.0;
    p.pitch(ARM_P, 0.30 * k);
    p.yaw(ARM_P, 0.0);
    p.roll(ARM_P, -0.12 * k);
    p.pitch(FOREARM_P, 1.27 * k);
    p.yaw(FOREARM_P, 0.0);
    p.roll(FOREARM_P, 0.0);
    match grip {
        WeaponGrip::OneHanded => {
            p.pitch(ARM_N, 0.38 * k);
            p.yaw(ARM_N, 0.32 * k);
            p.roll(ARM_N, -0.18 * k);
            p.pitch(FOREARM_N, 1.12 * k);
            p.yaw(FOREARM_N, 0.24 * k);
            p.roll(FOREARM_N, -0.14 * k);
        }
        WeaponGrip::Unarmed | WeaponGrip::TwoHanded => {
            p.pitch(ARM_N, 0.94 * k);
            p.yaw(ARM_N, 0.65 * k);
            p.roll(ARM_N, -0.15 * k);
            p.pitch(FOREARM_N, 0.28 * k);
            p.yaw(FOREARM_N, 0.28 * k);
            p.roll(FOREARM_N, -0.16 * k);
        }
    }
}

/// Locks both arms into the level weapon-hold posture without disturbing the
/// legs or torso stride, preventing arm swing or sideways splay.
pub(super) fn lock_armed_upper_body(p: &mut Pose, grip: WeaponGrip) {
    if grip != WeaponGrip::Unarmed {
        aim(p, 1.0, grip);
    }
}

fn call(p: &mut Pose, phase: f32) {
    p.arms(0.0, 0.15);
    p.pitch(ARM_P, 2.5);
    p.roll(ARM_P, 0.35);
    p.pitch(FOREARM_P, 0.7 + 0.5 * (phase * 3.0).sin());
}

/// Face down in the water, arms and legs working.
fn swim(p: &mut Pose, phase: f32, lean: f32) {
    p.grounded = false;
    p.lean = lean;
    let stroke = 1.3 * phase.sin();
    p.pitch(ARM_P, 1.4 + stroke);
    p.pitch(ARM_N, 1.4 - stroke);
    p.pitch(FOREARM_P, 0.3);
    p.pitch(FOREARM_N, 0.3);
    let kick = 0.35 * (phase * 2.0).sin();
    p.legs((kick, -0.2), (-kick, -0.2));
}

/// Upright, treading water.
fn tread(p: &mut Pose, phase: f32) {
    p.grounded = false;
    let sweep = 0.45 * phase.sin();
    p.roll(ARM_P, 0.9 + sweep);
    p.roll(ARM_N, 0.9 - sweep);
    p.pitch(FOREARM_P, 0.4);
    p.pitch(FOREARM_N, 0.4);
    let pedal = 0.5 * phase.sin();
    p.legs((pedal, -0.7), (-pedal, -0.7));
}

fn fall(p: &mut Pose, phase: f32) {
    p.grounded = false;
    let flail = 0.25 * (phase * 2.0).sin();
    p.roll(ARM_P, 1.3 + flail);
    p.roll(ARM_N, 1.3 - flail);
    p.pitch(ARM_P, 0.4);
    p.pitch(ARM_N, 0.4);
    p.legs((0.3 + flail, -0.5), (-0.2 - flail, -0.6));
}

/// Down on the back, `k` of the way (`falling`: arms flung out first).
fn lie(p: &mut Pose, k: f32, falling: bool) {
    p.lean = -1.5 * k;
    let out = if falling {
        0.9 * (1.0 - k) + 0.5 * k
    } else {
        0.5
    };
    p.roll(ARM_P, out);
    p.roll(ARM_N, out);
    p.pitch(ARM_P, 0.3 * k);
    p.pitch(ARM_N, 0.3 * k);
    p.legs((0.1 * k, -0.15 * k), (-0.05 * k, -0.1 * k));
}
