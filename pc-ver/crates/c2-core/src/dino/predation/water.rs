//! Predation in water. A carnivore swimming when it kills (or reaches a body
//! to scavenge) has no meal: the eating clips stand on the ground. It plays
//! one bite, if its model has a clip for that ([`bite_phase`]), at its
//! swimming height, and swims on. What it killed in the water sinks, and
//! stays there unscavenged.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{string::String, vec::Vec};

use c2_formats::car::{Animation, Car};

use crate::area::Area;
use crate::dino::mee::MeeInfo;
use crate::dino::{
    ai, anim, delta_func, trex, CarnivoreParams, Character, Ctx, Species, CS_ON_WATER,
};

/// Units a sinking body drops per ms (about 2 m a second).
pub(super) const SINK_SPEED: f32 = 0.125;
/// A clip that lifts the model's lowest point by more than this part of its
/// height is a leap: in water it would jump out of it.
const LEAP: f32 = 0.5;
/// Attacks with something other than the mouth.
const NOT_MOUTH: [&str; 5] = ["horn", "tail", "claw", "arm", "kick"];

/// The clips of a model a swimming kill can be shown with, as model
/// animation numbers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BiteClips {
    /// Named for a bite or an attack and not a leap; bites first.
    bites: Vec<usize>,
    /// The original T-Rex's kill clip, when it is named a kill.
    rex_kill: Option<usize>,
    /// The clip named `Tx_kill`: the T-Rex's jaw grab, which dialect
    /// entries reuse.
    tx_kill: Option<usize>,
}

impl BiteClips {
    /// Reads them from `car`'s clip names and frames.
    pub fn read(car: &Car) -> Self {
        let names: Vec<String> = car
            .animations
            .iter()
            .map(|a| a.name().to_ascii_lowercase())
            .collect();
        let mut ranked: Vec<(u8, usize)> = car
            .animations
            .iter()
            .zip(&names)
            .enumerate()
            .filter_map(|(k, (a, name))| rank(name).filter(|_| !leaps(a)).map(|r| (r, k)))
            .collect();
        ranked.sort_unstable();
        Self {
            bites: ranked.into_iter().map(|(_, k)| k).collect(),
            rex_kill: names
                .get(trex::EAT)
                .filter(|n| n.contains("kill"))
                .map(|_| trex::EAT),
            tx_kill: names.iter().position(|n| n == "tx_kill"),
        }
    }
}

/// How well a clip's name (lower case) says "bite": smaller is better.
fn rank(name: &str) -> Option<u8> {
    if name.contains("bite") || name.contains("chomp") {
        return Some(0);
    }
    let attack = name.contains("attack")
        || name
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|w| w == "att" || w == "atk");
    (attack && !NOT_MOUTH.iter().any(|w| name.contains(w))).then_some(1)
}

/// Whether `a` takes the whole model off the ground ([`LEAP`]).
fn leaps(a: &Animation) -> bool {
    // `frames * vertices * 3` values; y is the height.
    let n = a.data.len() / a.frames.max(1);
    if n == 0 {
        return false;
    }
    let ys = |f: &'_ [i16]| {
        f.as_chunks::<3>()
            .0
            .iter()
            .map(|v| i32::from(v[1]))
            .fold((i32::MAX, i32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)))
    };
    let mut frames = a.data.chunks_exact(n).map(ys);
    let Some((first, top)) = frames.next() else {
        return false;
    };
    let (low, high) = frames.fold((first, first), |(low, high), (y, _)| {
        (low.min(y), high.max(y))
    });
    (high - low) as f32 > (top - first) as f32 * LEAP
}

/// The phase `sp` bites with in water, `None` when its model has no clip
/// that is clearly a bite there. A dialect species has only the clips its
/// entry lists, and takes its kill type's if that is a bite.
pub fn bite_phase(sp: &Species, kill_type: usize) -> Option<usize> {
    let clips = &sp.bites;
    let Some(m) = &sp.mee else {
        let grab = clips.rex_kill.filter(|_| sp.runs_as() == ai::TREX);
        return clips.bites.first().copied().or(grab);
    };
    let listed = |clip: usize| m.anim_index.iter().position(|&a| a == clip);
    let own = m
        .kill(kill_type)
        .map(|k| k.anim)
        .filter(|&p| p < m.anim_index.len())
        .filter(|&p| clips.bites.contains(&anim(&m.anim_index, p)));
    own.or_else(|| clips.bites.iter().copied().find_map(listed))
        .or_else(|| clips.tx_kill.filter(|_| m.ai == ai::TREX).and_then(listed))
}

/// The clip it swims with.
fn swim_phase(sp: &Species) -> Option<usize> {
    if let Some(m) = &sp.mee {
        return Some(m.swim);
    }
    match sp.runs_as() {
        ai::TREX => Some(trex::SWIM),
        a => CarnivoreParams::for_ai(a).map(|p| p.swim),
    }
}

/// The water depth at `c` and the height it swims at there, as its AI has
/// them; `None` for one that does not swim.
fn waterline(c: &Character, sp: &Species, area: &Area) -> Option<(bool, f32)> {
    let (depth, below) = match &sp.mee {
        Some(m) if !m.can_swim => return None,
        Some(m) => (m.water_level as f32, swim_below(m)),
        None => match sp.runs_as() {
            ai::TREX => (trex::SWIM_DEPTH, trex::SWIM_BELOW),
            a => {
                let p = sp.tuning.carnivore(CarnivoreParams::for_ai(a)?);
                (p.water_depth, p.water_y)
            }
        },
    };
    let surface = area.land_up_h(c.pos[0], c.pos[2]);
    let deep = surface - area.land_height(c.pos[0], c.pos[2]) > depth * c.scale;
    Some((deep, surface - below * c.scale))
}

/// How far under the surface a dialect carnivore swims, before scaling
/// (`AnimateHuntable`, `AnimateTRex`).
fn swim_below(m: &MeeInfo) -> f32 {
    if m.ai == ai::TREX {
        m.trex_swim_below()
    } else {
        m.swim_below()
    }
}

/// Whether carnivore `c` is swimming: flagged by its last step, or now in
/// water deep enough that its next one will.
pub(super) fn swimming(c: &Character, sp: &Species, area: &Area) -> bool {
    waterline(c, sp, area).is_some_and(|(deep, _)| deep || c.state_f & CS_ON_WATER != 0)
}

/// Changes to `phase` from its first frame, blending from the clip shown.
fn change(c: &mut Character, phase: usize) {
    if c.pp_morph_time > 128 {
        c.prev_phase = c.phase;
        c.prev_pf_time = c.ftime;
        c.pp_morph_time = 0;
    }
    c.phase = phase;
    c.ftime = 0;
}

/// Starts the one bite, if there is a clip for it; returns its length, ms.
pub(super) fn bite(c: &mut Character, sp: &Species) -> i32 {
    let Some(ph) = bite_phase(sp, c.kill_type) else {
        return 0;
    };
    change(c, ph);
    c.predation.bite = Some(ph);
    sp.time(ph)
}

/// The bite, in place of the AI: plays the clip once, holding the swimming
/// height. `false` when it is not biting. A shot, a noise or noticing the
/// hunter ends it, and the AI takes over in the same step.
pub fn biting(c: &mut Character, index: usize, sp: &Species, ctx: &mut Ctx<'_>) -> bool {
    let Some(ph) = c.predation.bite else {
        return false;
    };
    if c.health == 0 {
        c.predation.bite = None;
        return false;
    }
    if c.state != 0 || c.aware_hunter || c.phase != ph {
        end_bite(c, sp, ph);
        return false;
    }
    let dt = ctx.dt;
    if c.ftime == 0 {
        c.activate_fx(index, sp, ctx);
    }
    c.process_prev_phase(sp, dt);
    c.ftime += dt;
    if c.ftime >= sp.time(ph) {
        c.ftime = sp.time(ph) - 1;
        end_bite(c, sp, ph);
    }
    c.vspeed = 0.0;
    c.rspeed = 0.0;
    c.beta /= 2.0;
    c.tggamma = 0.0;
    delta_func(&mut c.gamma, 0.0, dt as f32 / 1624.0);
    if let Some((_, y)) = waterline(c, sp, ctx.area) {
        c.pos[1] = y;
    }
    true
}

/// Back to swimming, off the bite clip (which no AI leaves on its own).
fn end_bite(c: &mut Character, sp: &Species, ph: usize) {
    c.predation.bite = None;
    if c.phase == ph {
        if let Some(swim) = swim_phase(sp) {
            change(c, swim);
        }
    }
}

/// A sinking body's step, after its death animation put it on the ground:
/// it drops from `from`, where it was, instead. A body in water rests on
/// the bed; a direct survival wave's goes down into the ground until the
/// survival removes it.
pub fn sink(c: &mut Character, from: f32, dt: i32) {
    if c.health == 0 && c.predation.sunk {
        let floor = if c.direct_wave {
            f32::NEG_INFINITY
        } else {
            c.pos[1]
        };
        c.pos[1] = (from - SINK_SPEED * dt as f32).max(floor);
    }
}
