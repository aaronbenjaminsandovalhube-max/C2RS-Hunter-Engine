//! Paying for a mission: the one permanent spend of the account (hunts
//! spend a per-hunt budget and never lower it). An unlock may not leave the
//! account below [`Missions::spending_floor`]; before the first one the
//! hunter is warned, and may hide the warning next time (kept per hunter,
//! in the hunter's record). Also resolves a mission to the loadout the
//! hunt starts with.

use alloc::vec::Vec;

use super::missions::Row;
use super::{Action, Notice, Outcome, Terminal};
use crate::dhc::missions::Missions;
use crate::dhc::{Catalog, Loadout, Tab};

/// The text of the warning before an unlock is paid.
pub const UNLOCK_WARNING: &str =
    "Warning, spending points will be a permanent expenditure of funds for the missions";

/// The warning waiting for an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnlockAsk {
    /// Index into [`Missions::list`].
    pub index: usize,
    pub cost: i32,
    /// The "Hide next time" box is ticked.
    pub hide: bool,
}

fn find(cat: &Catalog, tab: Tab, name: &str) -> Option<usize> {
    cat.list(tab)
        .iter()
        .position(|it| it.name.trim().eq_ignore_ascii_case(name.trim()))
}

impl Missions {
    /// The loadout mission `i` starts with, from the catalog: its map, its
    /// animals (those listed, and any a kill names), only its weapons and
    /// only its equipment (none listed: none). `None` when the catalog has
    /// no such map, no animal or no weapon for it, so the mission cannot
    /// be played here.
    pub fn loadout(&self, i: usize, cat: &Catalog) -> Option<Loadout> {
        let e = self.list.get(i)?;
        let m = &e.mission;
        let area = cat.areas.iter().position(|a| {
            a.stem.trim().eq_ignore_ascii_case(e.area.trim())
                || a.name.trim().eq_ignore_ascii_case(e.area.trim())
        })?;
        let mut animals: Vec<usize> = Vec::new();
        for n in m
            .animals
            .iter()
            .chain(m.kills.iter().map(|k| &k.name).filter(|n| !n.is_empty()))
        {
            if let Some(a) = find(cat, Tab::Targets, n) {
                if !animals.contains(&a) {
                    animals.push(a);
                }
            }
        }
        let pick = |tab: Tab, names: &[alloc::string::String]| -> Vec<usize> {
            let mut v: Vec<usize> = names.iter().filter_map(|n| find(cat, tab, n)).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let weapons = pick(Tab::Arms, &m.weapons);
        if animals.is_empty() || weapons.is_empty() {
            return None;
        }
        Some(Loadout {
            area,
            animals,
            weapons,
            equipment: pick(Tab::Gear, &m.equipment),
            time: (m.time as usize).min(2),
            observer: false,
            hardcore: false,
        })
    }

    /// Leaves out the missions the catalog cannot play (the platform's
    /// own lists lack a map, animal or weapon they need).
    pub fn retain_playable(&mut self, cat: &Catalog) {
        let keep: Vec<bool> = (0..self.list.len())
            .map(|i| self.loadout(i, cat).is_some())
            .collect();
        let mut it = keep.into_iter();
        self.list.retain(|_| it.next().unwrap_or(false));
    }
}

impl Terminal {
    /// The loadout of mission `index` of [`Terminal::missions`].
    pub fn mission_loadout(&self, index: usize) -> Option<Loadout> {
        self.missions()?.loadout(index, &self.cat)
    }

    /// The warning waiting for an answer.
    pub fn unlock_ask(&self) -> Option<UnlockAsk> {
        self.unlock_ask
    }

    /// An unlock was asked for: refused below the floor, else warned
    /// about (unless hidden), else paid for.
    pub(super) fn ask_unlock(&mut self, row: &Row) {
        let floor = Missions::spending_floor(&self.cat);
        if self.score < row.cost {
            self.notice = Some(Notice::Funds);
        } else if self.score - row.cost < floor {
            self.notice = Some(Notice::MissionFloor(floor));
        } else if self.mission_state.hide_warning {
            self.outcome = Some(Outcome::MissionUnlock {
                index: row.index,
                cost: row.cost,
                hide: false,
            });
        } else {
            self.unlock_ask = Some(UnlockAsk {
                index: row.index,
                cost: row.cost,
                hide: false,
            });
        }
    }

    /// The warning's answer: pay (Enter, `Pick(0)`), cancel (Escape,
    /// `Pick(1)`), or tick "Hide next time" (`Pick(2)`, `HideWarning`).
    pub(super) fn act_unlock_ask(&mut self, a: Action) {
        let Some(ask) = self.unlock_ask else { return };
        match a {
            Action::Confirm | Action::Deploy | Action::Pick(0) => {
                self.unlock_ask = None;
                self.outcome = Some(Outcome::MissionUnlock {
                    index: ask.index,
                    cost: ask.cost,
                    hide: ask.hide,
                });
            }
            Action::Back | Action::Pick(1) => self.unlock_ask = None,
            Action::HideWarning | Action::Pick(2) => {
                self.unlock_ask = Some(UnlockAsk {
                    hide: !ask.hide,
                    ..ask
                });
            }
            _ => {}
        }
    }

    /// The platform has stored an unlock: the mission is open for good,
    /// the account is `cost` lower, and a ticked box hides the warning.
    pub fn apply_unlock(&mut self, index: usize, cost: i32, hide: bool) {
        let Some(id) = self
            .missions
            .as_ref()
            .and_then(|m| m.list.get(index))
            .map(|e| e.mission.id.clone())
        else {
            return;
        };
        self.mission_state.unlock(&id);
        if hide {
            self.mission_state.hide_warning = true;
        }
        self.score = self.score.saturating_sub(cost);
    }
}
