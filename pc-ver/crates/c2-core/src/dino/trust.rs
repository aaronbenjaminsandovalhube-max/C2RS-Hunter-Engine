//! The hunter relationship (creature behavior, phase 5, trust slice; not in
//! the original): animals a modder makes able to like the hunter's company.
//! Design: `docs/BEHAVIOR.md` 2.2, "Phase 5 (trust slice) as implemented".
//!
//! Each species has a starting level toward the hunter (wary, the
//! original's behavior; trusted; friendly) and may be eligible for
//! coexistence: quiet company (crouched, 6 to 24 cells away, not running,
//! no shot or call, the animal calm) for half its time makes it trusted,
//! for all of it friendly. A threat action (a shot it hears, a call,
//! standing up or running inside 6 cells) applies its reset; hitting it or
//! a herdmate makes it hostile for the rest of the hunt.
//!
//! No AI is changed. [`Trust::calm_toward`] keeps a sight or smell of the
//! hunter from alarming a trusted or friendly animal (`CheckAfraid`), and
//! every [`THINK_MS`] [`Trust::think`] runs the timers and gives calm
//! trusted and friendly animals wander targets near the hunter. Nothing
//! here draws from the random stream, and nothing touches scoring.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, vec::Vec};

pub use c2_formats::behavior::{Level, Reset};

use super::herding::Herding;
use super::predation::run::Goal;
use super::predation::{self, Role};
use super::{behave, Character, HunterView, Species};
use crate::CELL;

/// How often the timers run and attraction is set, ms (predation's schedule).
pub const THINK_MS: i32 = predation::run::THINK_MS;
/// Quiet company counts between these distances (the band's inner and
/// outer edges); standing up or running inside the inner edge is a threat.
pub const INNER: f32 = 6.0 * CELL;
pub const OUTER: f32 = 24.0 * CELL;
/// Trusted and friendly animals keep their wander targets this far from
/// the hunter (nearest, farthest).
pub const TRUSTED_BAND: (f32, f32) = (10.0 * CELL, 20.0 * CELL);
pub const FRIENDLY_BAND: (f32, f32) = (8.0 * CELL, 14.0 * CELL);
/// Beyond this the hunter has not kept with it: no pull.
pub const ATTRACT: f32 = 32.0 * CELL;
/// `head_y` at or below this is crouched (`CheckAfraid`'s `kstand` test).
const CROUCH_Y: f32 = 180.0;
/// The turn between successive follow points (the golden angle).
const GOLDEN: f32 = 2.4;

/// One species' resolved relationship.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Entry {
    start: Level,
    eligible: bool,
    time_ms: i32,
    reset: Reset,
}

/// One animal's standing with the hunter.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bond {
    pub level: Level,
    /// Quiet company built up, ms (at most the species' time).
    pub ms: i32,
    /// Hit, or a herdmate hit or killed: wary for the rest of the hunt,
    /// and it notices the hunter sooner.
    pub hostile: bool,
    /// Set from its species' start level.
    init: bool,
    /// A threat action reached it since the last think.
    threatened: bool,
    /// Follow points taken so far (turns each new one).
    pulls: u8,
}

/// The hunt's hunter relationships.
#[derive(Debug, Clone, Default)]
pub struct Trust {
    species: Vec<Option<Entry>>,
    pub bonds: Vec<Bond>,
    since: i32,
    /// The hunter is running this frame (set by the hunt every frame).
    pub running: bool,
    /// A call since the last think.
    called: bool,
}

impl Trust {
    /// The relationships for `species` under creature behavior `b`
    /// (`roles`: the predation rules', when predation is on). `None` when
    /// no species accepts the hunter ([`c2_formats::behavior::Hunter::accepts`]).
    pub fn new(
        b: &behave::Rules,
        species: &[Species],
        roles: Option<&predation::Rules>,
    ) -> Option<Box<Self>> {
        let entries: Vec<Option<Entry>> = species
            .iter()
            .enumerate()
            .map(|(i, sp)| {
                let role = roles.map_or_else(|| predation::auto_role(sp), |r| r.kind(i).role);
                if role == Role::None {
                    return None;
                }
                let h = b.hunter.get(i).copied().unwrap_or_default();
                let start = h.accepts(role == Role::Carnivore)?;
                Some(Entry {
                    start,
                    eligible: h.eligible == Some(true),
                    time_ms: h.time_s() as i32 * 1000,
                    reset: h.reset.unwrap_or_default(),
                })
            })
            .collect();
        entries.iter().any(Option::is_some).then(|| {
            Box::new(Self {
                species: entries,
                ..Self::default()
            })
        })
    }

    fn entry(&self, ctype: usize) -> Option<Entry> {
        self.species.get(ctype).copied().flatten()
    }

    /// Character `i`'s bond (of a `c.ctype` animal), its species' start
    /// level before the first think.
    pub fn bond(&self, i: usize, c: &Character) -> Bond {
        match self.bonds.get(i) {
            Some(b) if b.init => *b,
            _ => Bond {
                level: self.entry(c.ctype).map_or(Level::Wary, |e| e.start),
                ..Bond::default()
            },
        }
    }

    fn bond_mut(&mut self, i: usize, c: &Character) -> &mut Bond {
        if self.bonds.len() <= i {
            self.bonds.resize(i + 1, Bond::default());
        }
        if !self.bonds[i].init {
            self.bonds[i] = Bond {
                init: true,
                ..self.bond(i, c)
            };
        }
        &mut self.bonds[i]
    }

    /// Character `index` was removed: renumber what refers past it.
    pub fn forget(&mut self, index: usize) {
        if index < self.bonds.len() {
            self.bonds.remove(index);
        }
    }

    /// Whether a sight or smell of the hunter leaves character `i` calm:
    /// trusted, he is crouched and not running; friendly, he is not
    /// running. Shots and wounds alarm it as usual.
    pub fn calm_toward(&self, i: usize, c: &Character, head_y: f32) -> bool {
        let b = self.bond(i, c);
        !b.hostile
            && !self.running
            && match b.level {
                Level::Wary => false,
                Level::Trusted => head_y <= CROUCH_Y,
                Level::Friendly => true,
            }
    }

    /// Whether character `i` is hostile (it notices the hunter sooner).
    pub fn hostile(&self, i: usize) -> bool {
        self.bonds.get(i).is_some_and(|b| b.hostile)
    }

    /// A threat action reached character `i` (it heard a shot).
    pub fn threat(&mut self, i: usize, c: &Character) {
        if self.entry(c.ctype).is_some() {
            self.bond_mut(i, c).threatened = true;
        }
    }

    /// The hunter used a call: a threat action for every animal.
    pub fn note_call(&mut self) {
        self.called = true;
    }

    /// The hunter hit (or killed) character `i`: it and its herdmates are
    /// reset to wary and hostile for the rest of the hunt, whatever their
    /// reset.
    pub fn aggression(&mut self, i: usize, chars: &[Character], herding: Option<&Herding>) {
        let herd = herding.and_then(|h| h.member(i).herd);
        for (j, c) in chars.iter().enumerate() {
            let mate =
                j == i || herd.is_some() && herding.is_some_and(|h| h.member(j).herd == herd);
            if mate && !c.puppet && self.entry(c.ctype).is_some() {
                let b = self.bond_mut(j, c);
                b.level = Level::Wary;
                b.ms = 0;
                b.hostile = true;
            }
        }
    }

    /// Runs the timers, applies threat actions and sets attraction, every
    /// [`THINK_MS`]. Called after herding's think (`herding`: its leaders
    /// and rings).
    pub fn think(
        &mut self,
        chars: &mut [Character],
        hunter: HunterView,
        herding: Option<&Herding>,
        dt: i32,
    ) {
        self.think_with_others(chars, hunter, &[], herding, dt);
    }

    /// As [`Self::think`], considering `others` in multiplayer.
    pub fn think_with_others(
        &mut self,
        chars: &mut [Character],
        hunter: HunterView,
        others: &[HunterView],
        herding: Option<&Herding>,
        dt: i32,
    ) {
        self.since += dt;
        if self.since < THINK_MS {
            return;
        }
        let elapsed = core::mem::take(&mut self.since);
        let called = core::mem::take(&mut self.called);
        let any_present = (hunter.alive && !hunter.observer && !hunter.underwater)
            || (!others.is_empty()
                && others
                    .iter()
                    .any(|h| h.alive && !h.observer && !h.underwater));
        for (i, c) in chars.iter().enumerate() {
            if c.puppet {
                continue;
            }
            let Some(e) = self.entry(c.ctype) else {
                continue;
            };
            let h = super::nearest_hunter(hunter, others, c.pos[0], c.pos[2]);
            let crouched = h.head_y <= CROUCH_Y;
            let present = h.alive && !h.observer && !h.underwater;
            let d = flat_dist(c.pos[0], c.pos[2], h);
            let running = self.running;
            let b = self.bond_mut(i, c);
            let threatened = core::mem::take(&mut b.threatened);
            if c.health == 0 || b.hostile {
                continue;
            }
            let close = present && d < INNER && (running || !crouched);
            if threatened || called || close {
                apply_reset(b, e);
                continue;
            }
            let calm = c.state == 0 && c.afraid_time == 0 && c.predation.goal == Goal::None;
            let quiet = present && crouched && !running && (INNER..=OUTER).contains(&d);
            if e.eligible && calm && quiet {
                b.ms = (b.ms + elapsed).min(e.time_ms);
                b.level = b.level.max(level_for(b.ms, e.time_ms));
            }
        }
        if any_present {
            self.attract(chars, hunter, others, herding);
        }
    }

    /// Calm trusted and friendly animals that lead their herd (or have
    /// none), with the hunter within [`ATTRACT`], wander inside their band
    /// round him. Herd followers keep following their leader.
    fn attract(
        &mut self,
        chars: &mut [Character],
        hunter: HunterView,
        others: &[HunterView],
        herding: Option<&Herding>,
    ) {
        for (i, c) in chars.iter_mut().enumerate() {
            if c.puppet || self.entry(c.ctype).is_none() {
                continue;
            }
            let hunter = super::nearest_hunter(hunter, others, c.pos[0], c.pos[2]);
            if !(hunter.alive && !hunter.observer && !hunter.underwater) {
                continue;
            }
            let b = self.bond(i, c);
            let (near, far) = match b.level {
                _ if b.hostile => continue,
                Level::Wary => continue,
                Level::Trusted => TRUSTED_BAND,
                Level::Friendly => FRIENDLY_BAND,
            };
            let m = herding.map(|h| h.member(i)).unwrap_or_default();
            if c.health == 0
                || c.state != 0
                || c.state_f == 0xff
                || c.wave != 0
                || c.lure.is_some()
                || c.pack.is_some()
                || c.predation.goal != Goal::None
                || c.predation.eat_ms != 0
                || m.ring.is_some()
                || m.herd.is_some_and(|l| l != i)
                || flat_dist(c.pos[0], c.pos[2], hunter) > ATTRACT
            {
                continue;
            }
            let t = flat_dist(c.tgx, c.tgz, hunter);
            if (near..=far).contains(&t) {
                continue;
            }
            let pulls = b.pulls.wrapping_add(1);
            let turn = i as f32 * GOLDEN + f32::from(pulls) * 1.1;
            let r = near + (far - near) * ((f32::from(pulls) * 0.618) % 1.0);
            let (s, co) = turn.sin_cos();
            c.tgx = (hunter.x + co * r).clamp(crate::collide::WALK_MIN, crate::collide::WALK_MAX);
            c.tgz = (hunter.z + s * r).clamp(crate::collide::WALK_MIN, crate::collide::WALK_MAX);
            c.tgtime = 0;
            self.bond_mut(i, c).pulls = pulls;
        }
    }
}

/// The level `ms` of quiet company reaches out of `time` ms.
fn level_for(ms: i32, time: i32) -> Level {
    if ms >= time {
        Level::Friendly
    } else if ms >= time / 2 {
        Level::Trusted
    } else {
        Level::Wary
    }
}

/// A threat action under the species' reset.
fn apply_reset(b: &mut Bond, e: Entry) {
    match e.reset {
        Reset::Reset => {
            b.level = e.start;
            b.ms = 0;
        }
        Reset::Pause => {}
        Reset::Decay => {
            b.ms = (b.ms - e.time_ms / 4).max(0);
            b.level = e.start.max(level_for(b.ms, e.time_ms));
        }
    }
}

fn flat_dist(x: f32, z: f32, h: HunterView) -> f32 {
    ((x - h.x).powi(2) + (z - h.z).powi(2)).sqrt()
}

#[cfg(test)]
mod tests;
