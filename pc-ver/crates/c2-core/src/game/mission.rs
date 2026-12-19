//! A mission hunt (ADV-WORLD phase 9, not in the original): a hunt on a
//! fixed start with a locked loadout, kills to make, an optional time limit
//! and an exit to reach. It runs the same on every platform; the frontend
//! only starts it ([`Hunt::start_mission`]) and reads how it ended
//! ([`Hunt::mission_end`]).
//!
//! * Kills count against the mission's `{name, count}` requirements. A
//!   named requirement counts that animal alone; an unnamed one counts any
//!   of the mission's animals. Tranquilized animals do not count.
//! * Once the kills are met, walking into an exit's radius completes the
//!   mission. A mission with no exit in its area completes when the kills
//!   are met; one with no kills completes at the exit. (Extraction by the
//!   hardcore ship is not used: it needs the hardcore ruleset's zone and
//!   rules state, and a mission must not depend on the recipe's hardcore
//!   switch.)
//! * The limit runs with the game: nothing counts while it is paused.
//! * Death, the limit running out, or leaving early fails it, unless the
//!   mission allows the normal escape (`escape normal`): then leaving at any
//!   point is no failed try and keeps and spends nothing. Retrying is free.
//! * The trophy room is saved only when the mission's trophies are on
//!   ([`Hunt::saves_room`]).

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, string::String, vec::Vec};

use c2_formats::mission::Kill;

use super::{GameEvent, Hunt, MissionEnd};
use crate::area::Area;
use crate::CELL;

/// How near an exit's centre the hunter must be, world units.
pub const EXIT_RADIUS: f32 = 6.0 * CELL;

/// A mission as the hunt plays it: names resolved, places in world units.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissionPlan {
    pub id: String,
    /// The name shown on the mission HUD (empty: the id).
    pub title: String,
    pub kills: Vec<Kill>,
    /// The mission's animals (an unnamed kill counts these; empty: any).
    pub animals: Vec<String>,
    /// The locked weapons.
    pub weapons: Vec<String>,
    /// The locked equipment (shown on the HUD).
    pub equipment: Vec<String>,
    /// Seconds; 0: no limit.
    pub limit_s: u32,
    /// Where the hunter may start, cells.
    pub entries: Vec<[f32; 2]>,
    /// Where the hunter may leave, cells.
    pub exits: Vec<[f32; 2]>,
    /// Whether the kills' trophies and points are kept.
    pub trophies: bool,
    /// Leaving early is the ordinary way out, not a failed try.
    pub escape_normal: bool,
}

impl MissionPlan {
    /// The start cell for `seed`, among the listed entries (none: the
    /// caller's own start).
    pub fn entry(&self, seed: u32) -> Option<[f32; 2]> {
        (!self.entries.is_empty()).then(|| self.entries[seed as usize % self.entries.len()])
    }

    /// The hunter's start cell on `area`: the chosen entry, moved to dry
    /// ground near it.
    pub fn start_cell(&self, area: &Area, seed: u32) -> Option<(u16, u16)> {
        let [x, z] = self.entry(seed)?;
        let (x, z) = super::teleport::landing(area, x * CELL, z * CELL)?;
        Some(((x / CELL) as u16, (z / CELL) as u16))
    }
}

/// How a mission failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    Died,
    TimeUp,
    /// The hunter left before finishing.
    Left,
}

/// How a mission ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionResult {
    /// In this many seconds.
    Complete(u32),
    Failed(Fail),
}

/// A mission under way.
#[derive(Debug, Clone)]
pub struct MissionPlay {
    pub plan: MissionPlan,
    /// Game time spent, ms (paused time is not counted).
    pub elapsed_ms: i32,
    pub result: Option<MissionResult>,
}

impl MissionPlay {
    /// Whole seconds left of the limit (none: no limit).
    pub fn seconds_left(&self) -> Option<u32> {
        (self.plan.limit_s > 0).then(|| {
            let left = self.plan.limit_s as i32 * 1000 - self.elapsed_ms;
            ((left + 999) / 1000).max(0) as u32
        })
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl Hunt {
    /// Starts the mission `plan` on this hunt: the weapons locked to the
    /// mission's. Not in a survival, the trophy room or an observer's hunt.
    pub fn start_mission(&mut self, plan: MissionPlan) {
        if self.survival.is_some() || self.opts.trophy || self.opts.observer {
            return;
        }
        if !plan.weapons.is_empty() {
            self.weapons.keep_named(&plan.weapons);
        }
        self.mission = Some(Box::new(MissionPlay {
            plan,
            elapsed_ms: 0,
            result: None,
        }));
    }

    pub fn mission(&self) -> Option<&MissionPlay> {
        self.mission.as_deref()
    }

    /// How many kills count toward requirement `k` of the plan.
    pub(super) fn kills_toward(&self, k: &Kill, animals: &[String]) -> u32 {
        self.kills
            .iter()
            .filter(|h| !h.tranq)
            .filter(|h| {
                let name = self.record_name(h.ctype).0;
                let own = self
                    .herd
                    .species
                    .get(h.ctype)
                    .map_or("", |s| s.info.name.as_str());
                if k.name.trim().is_empty() {
                    animals.is_empty() || animals.iter().any(|a| same(a, &name) || same(a, own))
                } else {
                    same(&k.name, &name) || same(&k.name, own)
                }
            })
            .count() as u32
    }

    /// Whether every kill requirement is met (true with none).
    pub fn mission_kills_met(&self) -> bool {
        self.mission().is_none_or(|m| {
            m.plan
                .kills
                .iter()
                .all(|k| self.kills_toward(k, &m.plan.animals) >= k.count)
        })
    }

    /// Each requirement's kills so far and asked, in order.
    pub fn mission_progress(&self) -> Vec<(u32, u32)> {
        self.mission()
            .map(|m| {
                m.plan
                    .kills
                    .iter()
                    .map(|k| (self.kills_toward(k, &m.plan.animals).min(k.count), k.count))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether the hunter stands at one of the mission's exits.
    fn at_mission_exit(&self) -> bool {
        self.mission().is_some_and(|m| {
            m.plan.exits.iter().any(|e| {
                let (x, z) = (e[0] * CELL, e[1] * CELL);
                (self.player.x - x).powi(2) + (self.player.z - z).powi(2)
                    <= EXIT_RADIUS * EXIT_RADIUS
            })
        })
    }

    /// Once a tick, with the game running.
    pub(super) fn mission_step(&mut self, dt: i32, out: &mut Vec<GameEvent>) {
        let Some(m) = self.mission.as_deref() else {
            return;
        };
        if m.result.is_some() {
            return;
        }
        let elapsed = m.elapsed_ms + dt;
        let limit = m.plan.limit_s as i32 * 1000;
        let (no_exit, no_kills) = (m.plan.exits.is_empty(), m.plan.kills.is_empty());
        let fail = if self.death.is_some() {
            Some(Fail::Died)
        } else if limit > 0 && elapsed >= limit {
            Some(Fail::TimeUp)
        } else {
            None
        };
        let met = self.mission_kills_met();
        let done = !no_kills || !no_exit;
        let complete =
            fail.is_none() && done && met && self.health > 0 && (no_exit || self.at_mission_exit());
        let result = match fail {
            Some(f) => Some(MissionResult::Failed(f)),
            None if complete => Some(MissionResult::Complete(
                ((elapsed + 999) / 1000).max(1) as u32
            )),
            None => None,
        };
        if let Some(m) = self.mission.as_deref_mut() {
            m.elapsed_ms = elapsed;
            m.result = result;
        }
        match result {
            Some(MissionResult::Complete(_)) => {
                out.push(GameEvent::Message("Mission complete".into()));
                self.leave_alive();
            }
            Some(MissionResult::Failed(Fail::TimeUp)) => {
                out.push(GameEvent::Message("Time is up".into()));
                self.outcome = Some(super::Outcome::Died);
            }
            _ => {}
        }
    }

    /// Leaving by the exit prompt before the mission is done fails it,
    /// unless the mission allows the normal escape.
    pub(super) fn mission_forfeits(&self) -> bool {
        self.mission().is_some_and(|m| {
            !m.plan.escape_normal && !matches!(m.result, Some(MissionResult::Complete(_)))
        })
    }

    /// Whether the hunter left the mission by the normal escape, before it
    /// was done.
    fn mission_left_early(&self) -> bool {
        self.mission()
            .is_some_and(|m| m.plan.escape_normal && m.result.is_none())
    }

    /// Whether the trophy room is saved when the hunt is left alive:
    /// always, except in a mission whose trophies are off or that was left
    /// early.
    pub fn saves_room(&self) -> bool {
        self.mission_unbanked().is_none()
    }

    /// Why a mission left alive keeps nothing (none: it keeps its kills, or
    /// this is no mission).
    pub(super) fn mission_unbanked(&self) -> Option<super::Unbanked> {
        let m = self.mission()?;
        if self.mission_left_early() {
            Some(super::Unbanked::Left)
        } else if !m.plan.trophies {
            Some(super::Unbanked::TrophiesOff)
        } else {
            None
        }
    }

    /// Whether a kill's trophy is kept (the ship collects it).
    pub(super) fn keeps_trophies(&self) -> bool {
        self.mission().is_none_or(|m| m.plan.trophies)
    }

    /// How the mission ended, for the record: none when this is no mission.
    pub fn mission_end(&self) -> Option<MissionEnd> {
        let m = self.mission()?;
        if self.mission_left_early() {
            return None;
        }
        Some(MissionEnd {
            id: m.plan.id.clone(),
            seconds: match m.result {
                Some(MissionResult::Complete(s)) => Some(s),
                _ => None,
            },
        })
    }
}
