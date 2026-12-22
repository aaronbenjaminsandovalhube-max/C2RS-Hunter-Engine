//! The picks of the hunt setup: what each is, what they cost against the
//! account, the observer mode and the earnings they give.

use alloc::vec::Vec;

use super::{Notice, Terminal};
use crate::dhc::{earnings_factor, Tab};

impl Terminal {
    pub fn picked(&self, tab: Tab, i: usize) -> bool {
        match tab {
            Tab::Area => i == self.area,
            _ => self.picks[tab.index() - 1].get(i).copied().unwrap_or(false),
        }
    }

    pub(super) fn picked_list(&self, tab: Tab) -> Vec<usize> {
        (0..self.cat.list(tab).len())
            .filter(|&i| self.picked(tab, i))
            .collect()
    }

    pub fn allowed(&self, tab: Tab, i: usize) -> bool {
        self.rules.allows(&self.cat, self.area, tab, i)
    }

    /// Observer mode on or off; off, picks the account can't pay go.
    pub(super) fn toggle_observer(&mut self) {
        self.observer = !self.observer;
        if !self.observer && self.remaining() < 0 {
            for p in &mut self.picks {
                p.iter_mut().for_each(|b| *b = false);
            }
        }
    }

    /// What the picks cost (nothing to an observer).
    pub fn spent(&self) -> i32 {
        if self.observer {
            return 0;
        }
        Tab::ALL
            .into_iter()
            .flat_map(|t| {
                self.picked_list(t)
                    .into_iter()
                    .map(move |i| self.cat.list(t)[i].price)
            })
            .sum()
    }

    /// The account after the picks.
    pub fn remaining(&self) -> i32 {
        self.score - self.spent()
    }

    /// Whether picking item `i` of `tab` (not yet picked) is affordable.
    pub fn affordable(&self, tab: Tab, i: usize) -> bool {
        let price = self.cat.list(tab).get(i).map_or(0, |it| it.price);
        if self.observer || self.picked(tab, i) || price <= 0 {
            return true;
        }
        // Another map gives back the one chosen, and the picks it hides,
        // which are dropped on arrival.
        let swap = if tab == Tab::Area {
            self.cat.areas.get(self.area).map_or(0, |a| a.price) + self.hidden_cost(i)
        } else {
            0
        };
        self.remaining() + swap - price >= 0
    }

    /// What the picked targets and arms area `area` hides cost.
    fn hidden_cost(&self, area: usize) -> i32 {
        [Tab::Targets, Tab::Arms]
            .into_iter()
            .flat_map(|t| {
                self.picked_list(t)
                    .into_iter()
                    .filter(move |&i| self.rules.hides(&self.cat, area, t, i))
                    .map(move |i| self.cat.list(t)[i].price)
            })
            .sum()
    }

    /// The kill-score multiplier the gear and tranquilizer give.
    pub fn earnings(&self) -> f32 {
        let names = self
            .picked_list(Tab::Gear)
            .into_iter()
            .map(|i| self.cat.equipment[i].name.as_str());
        earnings_factor(names, self.tranq)
    }

    pub(super) fn toggle(&mut self, tab: Tab, i: usize) {
        self.notice = None;
        if !self.allowed(tab, i) {
            self.refuse(Notice::NotAuthorised);
            return;
        }
        if !self.affordable(tab, i) {
            self.refuse(Notice::Funds);
            return;
        }
        if tab == Tab::Area {
            self.area = i;
            self.prune();
            return;
        }
        let adding = !self.picked(tab, i);
        let count = self.picked_list(tab).len();
        let cap = match tab {
            Tab::Targets => self.rules.limits.max_animals.map(Notice::LimitAnimals),
            Tab::Arms => self.rules.limits.max_weapons.map(Notice::LimitWeapons),
            _ => None,
        };
        if let Some(n @ (Notice::LimitAnimals(c) | Notice::LimitWeapons(c))) = cap {
            if adding && count >= c {
                self.refuse(n);
                return;
            }
        }
        if let Some(p) = self.picks[tab.index() - 1].get_mut(i) {
            *p = adding;
        }
    }
}
