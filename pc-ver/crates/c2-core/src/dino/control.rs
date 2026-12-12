//! Script control of one character (a frontend's script mods: c2-pc's
//! `lua` feature, `c.ai`, `c.speed`, `c.sight`, `c.tame` ...). A character
//! without it ([`Character::control`] is `None`, always without script
//! mods) is the game's own; with it, factors at 1 keep the game's
//! arithmetic.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

use super::{ai, find_vector_alpha, trex, CarnivoreParams, Character, Species, PI};

/// What scripts changed about one character.
#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    /// False: its AI does not run; a script moves and animates it.
    pub ai: bool,
    /// Its time factor: its AI and animations run this much faster; 0
    /// freezes it.
    pub speed: f32,
    /// Factors on how well it sees, smells and hears the hunter (1: as its
    /// species does; 0: not at all).
    pub sight: f32,
    pub smell: f32,
    pub hearing: f32,
    /// It ignores the hunter: his sight, smell and noise never alarm it
    /// and its strikes never reach him.
    pub tame: bool,
    /// Factors on what its AI does in a step: the distance moved, the
    /// turn, the animation time.
    pub moving: f32,
    pub turning: f32,
    pub anim: f32,
    /// The time factor's leftover, ms.
    pub carry: f32,
    /// A script's roar: ms its AI still pauses, and the point it turns to
    /// meanwhile.
    pub hold: i32,
    pub face: Option<[f32; 2]>,
    /// A script's leap while its AI is off: ms left, speed (units per ms).
    pub leap: Option<(i32, f32)>,
}

impl Default for Control {
    fn default() -> Self {
        Self {
            ai: true,
            speed: 1.0,
            sight: 1.0,
            smell: 1.0,
            hearing: 1.0,
            tame: false,
            moving: 1.0,
            turning: 1.0,
            anim: 1.0,
            carry: 0.0,
            hold: 0,
            face: None,
            leap: None,
        }
    }
}

impl Control {
    /// Whether it leaves the character as the game has it.
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// Ms of its own time in `dt` ms of the hunt's.
    pub fn scale_time(&mut self, dt: i32) -> i32 {
        if self.speed == 1.0 {
            return dt;
        }
        let t = dt as f32 * self.speed + self.carry;
        let ms = t.floor();
        self.carry = t - ms;
        ms as i32
    }
}

/// What last told a character of the hunter (`c:awareOfHunter`): written
/// where the game alarms it, read by no rule of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    Sight,
    Smell,
    /// A call or another noise of his.
    Hearing,
    Shot,
    Hurt,
    Script,
}

impl Told {
    pub fn name(self) -> &'static str {
        match self {
            Told::Sight => "sight",
            Told::Smell => "smell",
            Told::Hearing => "hearing",
            Told::Shot => "shot",
            Told::Hurt => "hurt",
            Told::Script => "script",
        }
    }
}

impl Character {
    /// Its script control, made when it has none.
    pub fn control_mut(&mut self) -> &mut Control {
        self.control.get_or_insert_with(Default::default)
    }

    /// Drops its script control once it changes nothing.
    pub fn tidy_control(&mut self) {
        if self.control.as_deref().is_some_and(Control::is_plain) {
            self.control = None;
        }
    }

    /// Factors on its sight, smell and hearing of the hunter (1 without
    /// script control).
    pub fn senses(&self) -> [f32; 3] {
        self.control
            .as_deref()
            .map_or([1.0; 3], |k| [k.sight, k.smell, k.hearing])
    }

    /// A script made it ignore the hunter.
    pub fn tame(&self) -> bool {
        self.control.as_deref().is_some_and(|k| k.tame)
    }

    /// Its AI runs.
    pub fn ai_on(&self) -> bool {
        self.control.as_deref().is_none_or(|k| k.ai)
    }
}

/// A clip a script asks a character to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clip {
    Jump,
    Attack,
    Roar,
}

/// The phase of `kind` its AI plays, when its species has one: the
/// carnivores' jump and kill, the T-Rex's kill and roar, a dialect
/// species' jump and roar.
pub fn clip(c: &Character, sp: &Species, kind: Clip) -> Option<usize> {
    if let Some(m) = &sp.mee {
        let phase = match kind {
            Clip::Jump => Some(m.jump),
            Clip::Roar if m.roars.contains(&c.roar_anim) => Some(c.roar_anim),
            Clip::Roar => m.roars.first().copied(),
            Clip::Attack => None,
        };
        return phase.filter(|&p| p < sp.anims().len());
    }
    let a = sp.runs_as();
    let phase = if a == ai::TREX {
        match kind {
            Clip::Jump => None,
            Clip::Attack => Some(trex::EAT),
            Clip::Roar => Some(trex::SCREAM),
        }
    } else {
        let p = sp.tuning.carnivore(CarnivoreParams::for_ai(a)?);
        match kind {
            Clip::Jump => Some(p.jump),
            Clip::Attack => Some(p.eat),
            Clip::Roar => None,
        }
    };
    phase.filter(|&p| p < sp.ani_time.len())
}

/// Starts phase `phase` from its beginning, blending from the one playing
/// as the AIs switch.
pub fn play(c: &mut Character, phase: usize) {
    if c.phase != phase {
        c.prev_phase = c.phase;
        c.prev_pf_time = c.ftime;
        c.pp_morph_time = 0;
    }
    c.phase = phase;
    c.ftime = 0;
}

/// How far its attack reaches from its feet (units): its species'
/// `killRadius`, else its AI's own (the carnivores' kill distance, the
/// T-Rex's 380), else its body's radius and a stride.
pub fn reach(c: &Character, sp: &Species) -> f32 {
    if let Some(r) = sp.tuning.kill_radius {
        return r;
    }
    let a = sp.runs_as();
    if sp.mee.is_none() && a == ai::TREX {
        return 380.0;
    }
    if let Some(p) = CarnivoreParams::for_ai(a).filter(|_| sp.mee.is_none()) {
        return p.eat_dist;
    }
    sp.info.radius * c.scale + 256.0
}

/// Its leaping speed (units per ms, times its size): the species' own, its
/// AI's, else a run's.
pub fn leap_speed(c: &Character, sp: &Species) -> f32 {
    let own = sp
        .tuning
        .jump_speed
        .or_else(|| sp.mee.as_ref().map(|m| m.jump_speed))
        .or_else(|| CarnivoreParams::for_ai(sp.runs_as()).map(|p| p.jump_speed))
        .filter(|&s| s > 0.0)
        .unwrap_or(0.6);
    own * c.scale
}

/// A step its script control takes in place of its AI: with the AI off
/// (only a script's leap moves it) or while a script's roar plays (the
/// clip plays on and it turns to what it faces). Whether it took one.
pub(super) fn instead_of_ai(c: &mut Character, sp: &Species, dt: i32) -> bool {
    let Some(k) = c.control.as_deref_mut() else {
        return false;
    };
    if !k.ai {
        if let Some((left, speed)) = k.leap {
            let t = dt.min(left).max(0) as f32;
            c.pos[0] += c.alpha.cos() * speed * t;
            c.pos[2] += c.alpha.sin() * speed * t;
            k.leap = (left > dt).then_some((left - dt, speed));
        }
        return true;
    }
    if k.hold <= 0 {
        return false;
    }
    k.hold -= dt;
    if let Some([x, z]) = k.face {
        let want = find_vector_alpha(x - c.pos[0], z - c.pos[2]);
        let d = turn(c.alpha, want);
        let most = dt as f32 / 400.0;
        c.alpha = wrap(c.alpha + d.clamp(-most, most));
        c.tgalpha = c.alpha;
    }
    if k.hold <= 0 {
        k.hold = 0;
        k.face = None;
        c.tidy_control();
    }
    c.ftime = (c.ftime + dt).rem_euclid(sp.time(c.phase).max(1));
    true
}

/// Where an AI step started, for [`after_step`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Before {
    pos: [f32; 3],
    alpha: f32,
    phase: usize,
    ftime: i32,
}

/// The start of its AI step, when its control or its species' turning
/// while alarmed will change the step.
pub(super) fn before(c: &Character, sp: &Species) -> Option<Before> {
    (c.control.is_some() || sp.tuning.flee_turn.is_some()).then_some(Before {
        pos: c.pos,
        alpha: c.alpha,
        phase: c.phase,
        ftime: c.ftime,
    })
}

/// Its AI step with the factors applied: the distance it moved, its turn
/// (times its species' `fleeTurnSpeed` while alarmed) and, while the same
/// phase plays, the animation time.
pub(super) fn after_step(c: &mut Character, sp: &Species, b: Before) {
    let (moving, mut turning, anim) = c
        .control
        .as_deref()
        .map_or((1.0, 1.0, 1.0), |k| (k.moving, k.turning, k.anim));
    if c.afraid_time > 0 {
        turning *= sp.tuning.flee_turn.unwrap_or(1.0);
    }
    if moving != 1.0 {
        for (p, was) in c.pos.iter_mut().zip(b.pos) {
            *p = was + (*p - was) * moving;
        }
    }
    if turning != 1.0 {
        let d = turn(b.alpha, c.alpha);
        c.alpha = wrap(b.alpha + d * turning);
    }
    if anim != 1.0 && c.phase == b.phase {
        let len = sp.time(c.phase).max(1);
        let d = (c.ftime - b.ftime).rem_euclid(len);
        c.ftime = (b.ftime + (d as f32 * anim) as i32).rem_euclid(len);
    }
}

/// An angle in 0 to 2 pi (one that is not finite: not a number).
fn wrap(a: f32) -> f32 {
    let r = a.rem_euclid(2.0 * PI);
    // A tiny negative angle rounds up to 2 pi.
    if r >= 2.0 * PI {
        0.0
    } else {
        r
    }
}

/// The shortest turn from `from` to `to`, -pi to pi.
fn turn(from: f32, to: f32) -> f32 {
    let d = wrap(to - from);
    if d > PI {
        d - 2.0 * PI
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_holds_any_angle() {
        assert_eq!(wrap(-1e-9), 0.0);
        assert_eq!(wrap(2.0 * PI), 0.0);
        assert!((wrap(-PI / 2.0) - 1.5 * PI).abs() < 1e-6);
        assert!((0.0..2.0 * PI).contains(&wrap(1e30)));
        assert!(wrap(f32::INFINITY).is_nan() && wrap(f32::NAN).is_nan());
    }
}
