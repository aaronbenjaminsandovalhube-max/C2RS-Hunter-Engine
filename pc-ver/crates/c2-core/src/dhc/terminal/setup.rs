//! The hunt setup: its tabs (area, targets, arms, gear), the focus on each
//! tab's list, the time of day and the keys of the setup screen. What a pick
//! costs and whether it is allowed is in `picks.rs`.

use alloc::vec::Vec;

use super::{Action, Outcome, Screen, Terminal};
use crate::dhc::Tab;

impl Terminal {
    /// Opens the hunt setup as a regular or a hardcore hunt: the limits
    /// switch, and picks the new ones bar or cap are dropped.
    pub(super) fn open_setup(&mut self, hardcore: bool) {
        self.hardcore = hardcore && self.hardcore_limits.is_some();
        self.rules.limits = match (&self.hardcore_limits, self.hardcore) {
            (Some(l), true) => l.clone(),
            _ => self.regular_limits.clone(),
        };
        self.prune();
        if let Some(cap) = self.rules.limits.max_weapons {
            let mut kept = 0;
            for p in self.picks[Tab::Arms.index() - 1].iter_mut().filter(|p| **p) {
                kept += 1;
                *p = kept <= cap;
            }
        }
        self.go(Screen::Setup);
    }

    /// The items of `tab` the setup lists on the chosen area, in order:
    /// all but those the map hides ([`Rules::listed`]).
    pub fn listed(&self, tab: Tab) -> Vec<usize> {
        self.rules.listed(&self.cat, self.area, tab)
    }

    /// Whether the setup lists item `i` of `tab` on the chosen area.
    fn lists(&self, tab: Tab, i: usize) -> bool {
        i < self.cat.list(tab).len() && !self.rules.hides(&self.cat, self.area, tab, i)
    }

    /// The setup's focused item of `tab`: [`Terminal::rows`]' while it is
    /// listed, else the list's first (none: nothing is listed).
    pub fn focused(&self, tab: Tab) -> Option<usize> {
        let i = self.rows[tab.index()];
        if self.lists(tab, i) {
            Some(i)
        } else {
            self.listed(tab).first().copied()
        }
    }

    /// Moves the focus a row down the tab's list (`down` false: up),
    /// stopping at its ends.
    fn step_row(&mut self, down: bool) {
        let list = self.listed(self.tab);
        let Some(at) = self
            .focused(self.tab)
            .and_then(|i| list.iter().position(|&j| j == i))
        else {
            return;
        };
        let to = if down {
            (at + 1).min(list.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.rows[self.tab.index()] = list[to];
    }

    pub(super) fn act_setup(&mut self, a: Action) {
        let tab = self.tab;
        match a {
            Action::Up => self.step_row(false),
            Action::Down => self.step_row(true),
            Action::Left => self.tab = Tab::ALL[(self.tab.index() + 3) % 4],
            Action::Right => self.tab = Tab::ALL[(self.tab.index() + 1) % 4],
            Action::Tab(t) => self.tab = t,
            Action::Focus(i) if self.lists(tab, i) => self.rows[tab.index()] = i,
            Action::Pick(i) if self.lists(tab, i) => {
                self.rows[tab.index()] = i;
                self.toggle(tab, i);
            }
            Action::Confirm => {
                if let Some(i) = self.focused(tab) {
                    self.rows[tab.index()] = i;
                    self.toggle(tab, i);
                }
            }
            Action::Back => {
                self.go(Screen::Main);
            }
            Action::CycleTime => self.cycle_time(),
            Action::ToggleTranq => self.outcome = Some(Outcome::ToggleTranq),
            Action::ToggleObserver => self.toggle_observer(),
            Action::SetTime(t) if self.rules.allows_time(&self.cat, self.area, t) => self.time = t,
            Action::Inspect if self.specimen_db && tab != Tab::Gear => {
                if let Some(i) = self.focused(tab) {
                    self.rows[tab.index()] = i;
                    self.open_file(tab, i, Screen::Setup);
                }
            }
            Action::Deploy => match self.deploy_problem() {
                None => self.go(Screen::Deploy),
                Some(n) => self.refuse(n),
            },
            _ => {}
        }
    }

    /// Drops picks the island does not allow, and keeps the time offered.
    pub(super) fn prune(&mut self) {
        for tab in [Tab::Targets, Tab::Arms, Tab::Gear] {
            for i in 0..self.cat.list(tab).len() {
                if !self.allowed(tab, i) {
                    self.picks[tab.index() - 1][i] = false;
                }
            }
        }
        self.fit_time();
    }

    pub(super) fn fit_time(&mut self) {
        if !self.rules.allows_time(&self.cat, self.area, self.time) {
            if let Some(t) = [1, 0, 2]
                .into_iter()
                .find(|&t| self.rules.allows_time(&self.cat, self.area, t))
            {
                self.time = t;
            }
        }
    }

    fn cycle_time(&mut self) {
        for k in 1..=3 {
            let t = (self.time + k) % 3;
            if self.rules.allows_time(&self.cat, self.area, t) {
                self.time = t;
                return;
            }
        }
    }
}
