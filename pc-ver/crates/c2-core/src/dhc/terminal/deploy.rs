//! The deploy: the loadout the picks make, why a hunt cannot start yet, the
//! deploy sequence's log and the restore of a loadout kept from an earlier hunt.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{Notice, Outcome, Screen, Terminal};
use crate::dhc::{Loadout, Tab};

impl Terminal {
    pub(super) fn finish_deploy(&mut self) {
        self.outcome = Some(Outcome::Deploy(self.loadout()));
        self.go(Screen::Setup);
    }

    /// Why the hunt can't start now (none: it can).
    pub fn deploy_problem(&self) -> Option<Notice> {
        let l = self.loadout();
        if self.cat.areas.is_empty() {
            return Some(Notice::NotAuthorised);
        }
        if !self.rules.allows_time(&self.cat, l.area, l.time) {
            return Some(Notice::TimeUnavailable);
        }
        if l.animals.is_empty() && !self.observer {
            return Some(Notice::NoTargets);
        }
        if l.weapons.is_empty() && !self.observer {
            return Some(Notice::NoArms);
        }
        let lim = &self.rules.limits;
        if let Some(n) = lim.max_animals.filter(|&n| l.animals.len() > n) {
            return Some(Notice::LimitAnimals(n));
        }
        if let Some(n) = lim.max_weapons.filter(|&n| l.weapons.len() > n) {
            return Some(Notice::LimitWeapons(n));
        }
        let forbidden = [
            (Tab::Targets, &l.animals),
            (Tab::Arms, &l.weapons),
            (Tab::Gear, &l.equipment),
        ]
        .into_iter()
        .any(|(t, list)| list.iter().any(|&i| !self.allowed(t, i)));
        if forbidden {
            return Some(Notice::NotAuthorised);
        }
        if self.remaining() < 0 {
            return Some(Notice::Funds);
        }
        None
    }

    pub fn loadout(&self) -> Loadout {
        Loadout {
            area: self.area,
            animals: self.picked_list(Tab::Targets),
            weapons: self.picked_list(Tab::Arms),
            equipment: self.picked_list(Tab::Gear),
            time: self.time,
            observer: self.observer,
            hardcore: self.hardcore,
        }
    }

    /// Picks `l` as far as the rules and the account allow (a loadout kept
    /// from an earlier hunt, or read from a save edited by hand).
    pub fn restore(&mut self, l: &Loadout) {
        self.observer = l.observer;
        if l.area < self.cat.areas.len() {
            self.area = l.area;
        }
        for (tab, list) in [
            (Tab::Targets, &l.animals),
            (Tab::Arms, &l.weapons),
            (Tab::Gear, &l.equipment),
        ] {
            for &i in list {
                if !self.picked(tab, i) {
                    self.toggle(tab, i);
                }
            }
        }
        self.notice = None;
        if self.rules.allows_time(&self.cat, self.area, l.time) {
            self.time = l.time;
        }
        self.fit_time();
    }

    /// The deploy sequence's log, for the loadout picked.
    pub fn deploy_log(&self) -> Vec<String> {
        let l = self.loadout();
        let area = self.cat.areas.get(l.area).map_or("?", |a| a.name.as_str());
        let time = ["DAWN", "DAY", "NIGHT"][l.time.min(2)];
        let mut log = vec![
            format!("> FLIGHT PLAN FILED: {area} / {time}"),
            format!("> PERMITS ISSUED: {}", l.animals.len()),
            format!("> ARMS CRATED: {}", l.weapons.len()),
            format!("> PERMITS FILED: {} PTS", self.spent()),
            "> DROPSHIP DEPARTING...".into(),
        ];
        if self.hardcore {
            log.insert(1, "> RULESET: HARDCORE".into());
        }
        log
    }
}
