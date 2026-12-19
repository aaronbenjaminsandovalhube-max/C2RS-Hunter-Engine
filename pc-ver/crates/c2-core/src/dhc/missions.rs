//! Missions as the terminal lists them (ADV-WORLD phase 9): the recipe's
//! challenges resolved from `_WORLD.TXT` ([`Missions`]), what unlocks and
//! costs each, and what each hunter has done on them ([`State`]). No
//! rendering and no I/O, the same on every platform.
//!
//! Easy missions are free and open; a hard mission costs a flat price plus
//! the balance price of the weapons and equipment locked to it, and stays
//! locked until every easy mission is completed. The recipe's
//! [`MissionRules`] change all of that. `requires` chains apply on top.

pub mod state;

use alloc::string::String;
use alloc::vec::Vec;

use c2_formats::mission::{Mission, MissionRules};
use c2_formats::world::World;

use super::{Catalog, Tab};

pub use state::{Record, State};

/// Why a mission cannot be started yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lock {
    /// A mission it requires (its id) is not completed.
    Requires(String),
    /// A hard mission waits for every easy mission.
    EasyFirst,
}

/// One mission, with the map it is on.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The map's name (`area1`), as `_WORLD.TXT` has it.
    pub area: String,
    pub mission: Mission,
}

/// Every mission of a built game, in file order, with the rules on them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Missions {
    pub rules: MissionRules,
    pub list: Vec<Entry>,
}

impl Missions {
    /// The missions of `w`.
    pub fn from_world(w: &World) -> Self {
        let list = w
            .areas
            .iter()
            .flat_map(|a| {
                a.missions.iter().map(|m| Entry {
                    area: a.map.clone(),
                    mission: m.clone(),
                })
            })
            .collect();
        Self {
            rules: w.mission_rules.clone(),
            list,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The indices of the easy (`hard` false) or hard missions, in order.
    pub fn tier(&self, hard: bool) -> Vec<usize> {
        (0..self.list.len())
            .filter(|&i| self.list[i].mission.hard == hard)
            .collect()
    }

    fn done(&self, state: &State, id: &str) -> bool {
        state.record(id).is_some_and(|r| r.done)
    }

    /// Whether every easy mission is completed (true with none).
    pub fn easy_cleared(&self, state: &State) -> bool {
        self.tier(false)
            .into_iter()
            .all(|i| self.done(state, &self.list[i].mission.id))
    }

    /// What keeps mission `i` from starting, if anything.
    pub fn lock(&self, i: usize, state: &State) -> Option<Lock> {
        let m = &self.list.get(i)?.mission;
        if m.hard
            && !self.rules.hard_open
            && self.rules.hard_after_easy
            && !self.easy_cleared(state)
        {
            return Some(Lock::EasyFirst);
        }
        m.requires
            .iter()
            .find(|r| {
                self.list
                    .iter()
                    .any(|e| e.mission.id.eq_ignore_ascii_case(r))
                    && !self.done(state, r)
            })
            .map(|r| Lock::Requires(r.clone()))
    }

    /// The price of mission `i` in points: the tier's flat price, and for
    /// a hard mission the balance price of its locked weapons and
    /// equipment too. Free under the rules' switches.
    pub fn cost(&self, i: usize, cat: &Catalog) -> i32 {
        let Some(e) = self.list.get(i) else { return 0 };
        let m = &e.mission;
        if self.rules.free_all || (m.hard && self.rules.free_hard) {
            return 0;
        }
        if !m.hard {
            return self.rules.easy_cost as i32;
        }
        let price = |tab: Tab, names: &[String]| -> i32 {
            names
                .iter()
                .filter_map(|n| {
                    cat.list(tab)
                        .iter()
                        .find(|it| it.name.trim().eq_ignore_ascii_case(n.trim()))
                })
                .map(|it| it.price.max(0))
                .sum()
        };
        (self.rules.hard_cost as i32)
            .saturating_add(price(Tab::Arms, &m.weapons))
            .saturating_add(price(Tab::Gear, &m.equipment))
    }

    /// Whether mission `i`'s kills count as trophies: the recipe-wide
    /// switch overrides the mission's own flag.
    pub fn trophies(&self, i: usize) -> bool {
        self.rules.trophies && self.list.get(i).is_some_and(|e| e.mission.trophies)
    }

    /// Whether the account `score` can pay for mission `i`.
    pub fn affordable(&self, i: usize, cat: &Catalog, score: i32) -> bool {
        score >= self.cost(i, cat)
    }
}
