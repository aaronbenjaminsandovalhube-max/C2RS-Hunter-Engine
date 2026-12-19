//! The terminal's Missions screen: two tabs (easy and hard) of rows, each
//! a mission with its lock, price and the hunter's record. Offered only
//! when the platform gives the terminal the pack's missions
//! ([`Terminal::offer_missions`]). Confirming a row that is open and
//! affordable ends with [`Outcome::Mission`]; the platform pays the price
//! from the hunter's account and starts the hunt with the mission's locked
//! loadout.

use alloc::vec::Vec;

use super::{Action, Notice, Outcome, Screen, Terminal};
use crate::dhc::missions::{Lock, Missions, State};

/// What the platform draws for one row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Index into [`Missions::list`].
    pub index: usize,
    pub lock: Option<Lock>,
    pub cost: i32,
    pub done: bool,
    /// Tried and failed (and not yet completed): the glowing row.
    pub failed: bool,
    pub best: u32,
}

impl Terminal {
    /// Offers the Missions entry, with the pack's `missions` and what the
    /// hunter has `done` on them.
    pub fn offer_missions(&mut self, missions: Missions, done: State) {
        self.missions = (!missions.is_empty()).then_some(missions);
        self.mission_state = done;
    }

    /// The hunter's records changed (a mission just ended).
    pub fn set_mission_state(&mut self, done: State) {
        self.mission_state = done;
    }

    pub fn missions(&self) -> Option<&Missions> {
        self.missions.as_ref()
    }

    /// The tab shown: false easy, true hard.
    pub fn mission_hard(&self) -> bool {
        self.mission_hard
    }

    /// The shown tab's rows, in order.
    pub fn mission_rows(&self) -> Vec<Row> {
        let Some(m) = &self.missions else {
            return Vec::new();
        };
        m.tier(self.mission_hard)
            .into_iter()
            .map(|index| {
                let rec = m
                    .list
                    .get(index)
                    .and_then(|e| self.mission_state.record(&e.mission.id));
                Row {
                    index,
                    lock: m.lock(index, &self.mission_state),
                    cost: m.cost(index, &self.cat),
                    done: rec.is_some_and(|r| r.done),
                    failed: rec.is_some_and(|r| r.failed && !r.done),
                    best: rec.map_or(0, |r| r.best),
                }
            })
            .collect()
    }

    /// The focused row of the shown tab.
    pub fn mission_row(&self) -> usize {
        self.mission_row
    }

    pub(super) fn open_missions(&mut self) {
        self.mission_hard = false;
        self.mission_row = 0;
        self.go(Screen::Missions);
    }

    pub(super) fn act_missions(&mut self, a: Action) {
        let rows = self.mission_rows();
        let n = rows.len();
        match a {
            Action::Up => self.mission_row = self.mission_row.saturating_sub(1),
            Action::Down => self.mission_row = (self.mission_row + 1).min(n.saturating_sub(1)),
            Action::Left | Action::Right => {
                let hard = a == Action::Right;
                if hard != self.mission_hard {
                    self.mission_hard = hard;
                    self.mission_row = 0;
                }
            }
            Action::Focus(i) if i < n => self.mission_row = i,
            Action::Pick(i) if i < n => {
                self.mission_row = i;
                self.start_mission(&rows[i]);
            }
            Action::Confirm | Action::Deploy if n > 0 => {
                self.start_mission(&rows[self.mission_row.min(n - 1)]);
            }
            Action::Back => self.go(Screen::Main),
            _ => {}
        }
    }

    fn start_mission(&mut self, row: &Row) {
        if row.lock.is_some() {
            self.notice = Some(Notice::MissionLocked);
        } else if !self.observer && self.score < row.cost {
            self.notice = Some(Notice::Funds);
        } else {
            self.outcome = Some(Outcome::Mission {
                index: row.index,
                cost: row.cost,
            });
        }
    }
}
