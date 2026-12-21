//! Procedural joint angles for the shared figure's clips.
//!
//! Angles are in radians. A pitch is positive when the limb swings forward
//! (or the body leans forward); a roll is positive when a limb lifts away
//! from the body. A clip's `time` is its time into the clip as the figure
//! track gives it: loops wrap at the clip's length, and the others hold
//! their last frame.

use core::f32::consts::{PI, TAU};

use hnet_proto::figure::FigureClip;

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
    pub roll: f32,
}

/// A whole pose.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    /// The body's lean about the hips (negative: onto its back).
    pub lean: f32,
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
            joints: [Joint::default(); BONES],
            grounded: true,
            armed: false,
        }
    }

    /// The hunter looks `look` radians down: the head and chest follow,
    /// and a raised weapon points along the look.
    pub(super) fn look(&mut self, look: f32, head: f32, chest: f32) {
        self.joints[HEAD].pitch += look * head;
        self.joints[CHEST].pitch += look * chest;
        if self.armed {
            for arm in [ARM_P, ARM_N] {
                self.joints[arm].pitch -= look * 0.8;
            }
        }
    }

    fn pitch(&mut self, bone: usize, pitch: f32) {
        self.joints[bone].pitch = pitch;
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
    use FigureClip::*;
    let t = f32::from(time);
    let len = f32::from(length);
    // Loops: where in the cycle; the others: how far through.
    let cycle = (t / len).rem_euclid(1.0);
    let done = (t / len).clamp(0.0, 1.0);
    let phase = cycle * TAU;
    let mut p = Pose::new();
    match clip {
        Idle => idle(&mut p, phase),
        Walk => stride(&mut p, phase, 0.45, 0.9, 0.35, 0.05),
        Run => stride(&mut p, phase, 0.85, 1.5, 0.7, 0.22),
        CrouchIdle => crouch(&mut p, 0.0),
        CrouchWalk => crouch(&mut p, phase),
        Swim => swim(&mut p, phase, 1.15),
        SwimIdle => tread(&mut p, phase),
        Dive => swim(&mut p, phase, 1.45),
        Fall => fall(&mut p, phase),
        Aim => aim(&mut p, 1.0),
        Shoot => {
            aim(&mut p, 1.0);
            let kick = (1.0 - done) * 0.18;
            p.pitch(ARM_P, 1.15 + kick);
            p.pitch(ARM_N, 1.0 + kick);
            p.lean = -kick * 0.3;
        }
        Reload => {
            aim(&mut p, 1.0);
            p.pitch(ARM_N, 0.95);
            p.pitch(FOREARM_N, 1.0 + 0.25 * (phase * 2.0).sin());
            p.lean = 0.08;
        }
        Draw => aim(&mut p, smooth(done)),
        Holster => aim(&mut p, 1.0 - smooth(done)),
        Call => call(&mut p, phase),
        Binoculars => {
            idle(&mut p, phase);
            p.arms(1.5, 2.0);
        }
        Die => lie(&mut p, smooth(done), true),
        Dead => lie(&mut p, 1.0, false),
    }
    p
}

fn idle(p: &mut Pose, phase: f32) {
    let breath = phase.sin();
    p.pitch(CHEST, 0.02 * breath);
    p.arms(0.03 * breath, 0.12);
    p.roll(ARM_P, 0.06);
    p.roll(ARM_N, 0.06);
}

/// A walk or run: legs and arms swing against each other.
fn stride(p: &mut Pose, phase: f32, thigh: f32, knee: f32, arm: f32, lean: f32) {
    let leg = |ph: f32| (thigh * ph.sin(), -knee * ph.cos().max(0.0) - 0.1);
    p.legs(leg(phase), leg(phase + PI));
    let swing = arm * phase.sin();
    let elbow = 0.25 + lean * 3.0;
    p.pitch(ARM_P, -swing);
    p.pitch(ARM_N, swing);
    p.pitch(FOREARM_P, elbow);
    p.pitch(FOREARM_N, elbow);
    p.lean = lean;
    p.pitch(HEAD, -lean * 0.8);
}

fn crouch(p: &mut Pose, phase: f32) {
    let step = 0.3 * phase.sin();
    p.legs((1.0 + step, -1.9), (1.0 - step, -1.9));
    p.pitch(CHEST, 0.35);
    p.pitch(HEAD, -0.3);
    p.arms(0.2, 0.4);
}

/// Both hands on the weapon, `k` of the way from rest: the right arm
/// forward with a bent elbow, the left reaching across to the fore-end,
/// held close to the chest rather than thrown straight out.
fn aim(p: &mut Pose, k: f32) {
    p.armed = k > 0.0;
    p.pitch(ARM_P, 1.15 * k);
    p.pitch(FOREARM_P, 0.35 * k);
    p.pitch(ARM_N, 1.0 * k);
    p.pitch(FOREARM_N, 0.9 * k);
    p.roll(ARM_P, -0.1 * k);
    p.roll(ARM_N, -0.3 * k);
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
