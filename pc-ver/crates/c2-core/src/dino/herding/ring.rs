//! Circle defense (herding, phase 2): when a threat nears a herd's young,
//! the adults with `circle` walk a ring round them, calm, until the threat
//! closes in (they scatter, and defenders charge), an adult dies or is
//! wounded, the threat leaves, or [`CIRCLE_MS`] pass.
//!
//! The original herbivores have no guard clip and no hold state, so each
//! member is held calm and given a waypoint a little way round its ring.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use super::{alarm, alarmed_by_hunter, Herding, ALARM_MS};
use crate::dino::predation::run::Goal;
use crate::dino::{flee, Character, HunterView};
use crate::CELL;

/// A threat within this of the juveniles makes the adults ring them.
pub const DEFENSE: f32 = 30.0 * CELL;
/// The adults' ring and the juveniles' inner ring, radius.
pub const RING: f32 = 5.0 * CELL;
pub(super) const INNER: f32 = 2.0 * CELL;
/// A threat this close to the juveniles breaks the ring into flight (and
/// a defender's charge): far enough that no adult on the ring is within
/// the 4-cell distance at which the original's herbivores bolt.
pub const BREAK: f32 = RING + 6.0 * CELL;
/// How far round the ring ahead of itself a member walks, radians (each
/// waypoint stays beyond the 456 units at which its AI picks a new one).
const RING_LEAD: f32 = 0.6;
const INNER_LEAD: f32 = 1.2;
/// A ring lasts at most this; then the herd waits before ringing again.
pub const CIRCLE_MS: i32 = 20_000;
pub const RING_REST_MS: i32 = 30_000;

/// What a ring stands against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Threat {
    Hunter,
    /// Character `n`.
    Animal(usize),
}

/// A herd's defense ring, as each member keeps it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub threat: Threat,
    /// The juveniles' centre (x, z).
    pub center: [f32; 2],
    /// Ms since it formed.
    pub ms: i32,
    /// The ringing adults when it formed: one fewer breaks it.
    pub(super) adults: u8,
    /// 1 or -1: which way round this member walks.
    pub(super) dir: f32,
}

impl Herding {
    /// Forms, keeps and breaks each herd's defense ring.
    pub(super) fn rings(
        &mut self,
        chars: &mut [Character],
        herds: &[Vec<usize>],
        hunter: HunterView,
        others: &[HunterView],
        flee: Option<&flee::FleeTable>,
        awareness: bool,
    ) {
        // A member that left its herd, or is far from its ring (put back
        // elsewhere), is let go.
        for (i, m) in self.members.iter_mut().enumerate() {
            let far = m.ring.is_some_and(|r| {
                let c = &chars[i];
                let (dx, dz) = (c.pos[0] - r.center[0], c.pos[2] - r.center[1]);
                dx * dx + dz * dz > DEFENSE * DEFENSE
            });
            if far || m.herd.is_none() {
                m.ring = None;
            }
        }
        for h in herds {
            let hunter = h.first().map_or(hunter, |&i| {
                crate::dino::nearest_hunter(hunter, others, chars[i].pos[0], chars[i].pos[2])
            });
            let young: Vec<usize> = h
                .iter()
                .copied()
                .filter(|&i| self.members[i].juvenile)
                .collect();
            let adults = h
                .iter()
                .filter(|&&i| {
                    !self.members[i].juvenile
                        && self.circle.get(chars[i].ctype).copied().unwrap_or(false)
                })
                .count();
            let existing = h.iter().find_map(|&i| self.members[i].ring);
            if young.is_empty() || adults == 0 {
                if existing.is_some() {
                    self.release(chars, h, None, hunter, flee, awareness);
                }
                continue;
            }
            let center = centroid(chars, &young);
            let dist = |t: Threat| -> Option<f32> {
                let p = match t {
                    Threat::Hunter => hunter.alive.then_some([hunter.x, hunter.z]),
                    Threat::Animal(j) => chars
                        .get(j)
                        .filter(|x| x.health != 0)
                        .map(|x| [x.pos[0], x.pos[2]]),
                }?;
                Some(((p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2)).sqrt())
            };
            match existing {
                Some(r) => {
                    let d = dist(r.threat);
                    let wounded = h.iter().any(|&i| chars[i].blood_ttime > 0);
                    if adults < usize::from(r.adults) || wounded || d.is_some_and(|d| d <= BREAK) {
                        self.release(chars, h, Some(r.threat), hunter, flee, awareness);
                    } else if d.is_none_or(|d| d > DEFENSE * 1.25) || r.ms >= CIRCLE_MS {
                        self.release(chars, h, None, hunter, flee, awareness);
                    } else {
                        for (k, &i) in h.iter().enumerate() {
                            self.members[i].ring = Some(Ring {
                                center,
                                dir: turn(k),
                                ..r
                            });
                            clear_flight(&mut chars[i]);
                        }
                    }
                }
                None => {
                    if h.iter().any(|&i| self.members[i].ring_rest > 0) {
                        continue;
                    }
                    let threat = h.iter().find_map(|&i| match chars[i].predation.goal {
                        Goal::Flee(j) => Some(Threat::Animal(j)),
                        _ if alarmed_by_hunter(&chars[i]) => Some(Threat::Hunter),
                        _ => None,
                    });
                    let Some(t) = threat else { continue };
                    if !dist(t).is_some_and(|d| d > BREAK && d <= DEFENSE) {
                        continue;
                    }
                    for (k, &i) in h.iter().enumerate() {
                        self.members[i].ring = Some(Ring {
                            threat: t,
                            center,
                            ms: 0,
                            adults: adults.min(u8::MAX as usize) as u8,
                            dir: turn(k),
                        });
                        clear_flight(&mut chars[i]);
                    }
                }
            }
        }
    }

    /// Breaks herd `h`'s ring. `alarm`: what it now runs from (the hunter,
    /// or an animal predation then has it flee or charge).
    fn release(
        &mut self,
        chars: &mut [Character],
        h: &[usize],
        alarm_from: Option<Threat>,
        hunter: HunterView,
        flee: Option<&flee::FleeTable>,
        awareness: bool,
    ) {
        for &i in h {
            let m = &mut self.members[i];
            m.ring = None;
            m.ring_rest = RING_REST_MS;
            match alarm_from {
                Some(Threat::Hunter) => {
                    m.shared |= alarm(&mut chars[i], ALARM_MS, flee, awareness.then_some(hunter));
                }
                Some(Threat::Animal(j)) if chars.get(j).is_some_and(|x| x.health != 0) => {
                    chars[i].predation.goal = Goal::Flee(j);
                }
                _ => {}
            }
        }
    }

    /// Before character `i`'s AI step: a ring member walks round its ring,
    /// calm, instead of fleeing. True when it does (its AI then chases the
    /// hunter only as calm animals do: not at all).
    pub fn hold(&self, i: usize, c: &mut Character) -> bool {
        let m = self.member(i);
        let Some(r) = m.ring else { return false };
        if c.health == 0 || matches!(c.predation.goal, Goal::Charge(_)) {
            return false;
        }
        let (radius, lead) = if m.juvenile {
            (INNER, INNER_LEAD)
        } else {
            (RING, RING_LEAD)
        };
        let (dx, dz) = (c.pos[0] - r.center[0], c.pos[2] - r.center[1]);
        let a = dz.atan2(dx) + lead * r.dir;
        let (s, co) = a.sin_cos();
        c.tgx = r.center[0] + co * radius;
        c.tgz = r.center[1] + s * radius;
        c.tgtime = 0;
        c.state = 0;
        c.afraid_time = 0;
        true
    }
}

/// Alternate members walk the ring the other way round.
fn turn(k: usize) -> f32 {
    if k.is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

/// A ring member stops fleeing an animal (predation picks the goal again
/// once the ring breaks).
fn clear_flight(c: &mut Character) {
    if matches!(c.predation.goal, Goal::Flee(_) | Goal::Run(_)) {
        c.predation.goal = Goal::None;
    }
}

fn centroid(chars: &[Character], idx: &[usize]) -> [f32; 2] {
    let k = idx.len().max(1) as f32;
    let (x, z) = idx.iter().fold((0.0, 0.0), |(x, z), &i| {
        (x + chars[i].pos[0], z + chars[i].pos[2])
    });
    [x / k, z / k]
}
