//! The main menu and the screens it opens straight away: the survival
//! list and the entries' dispatch. Entry labels are [`MainItem::label`] and
//! [`Terminal::main_label`].

use alloc::vec;
use alloc::vec::Vec;

use super::{Action, MainItem, Outcome, Screen, Terminal};

impl MainItem {
    /// The entry's label; [`Terminal::main_label`] names the field manual
    /// as the platform offers it.
    pub fn label(self) -> &'static str {
        match self {
            MainItem::Hunt => "HUNT SETUP",
            MainItem::HardcoreHunt => "HARDCORE HUNT",
            MainItem::Survival => "SURVIVAL",
            MainItem::Multiplayer => "MULTIPLAYER",
            MainItem::Missions => "MISSIONS",
            MainItem::Manual => "FIELD MANUAL",
            MainItem::Trophy => "TROPHY ROOM",
            MainItem::Options => "SYSTEM OPTIONS",
            MainItem::Hunters => "CHANGE HUNTER",
            MainItem::Classic => "CLASSIC MENU",
            MainItem::Quit => "LOG OFF",
        }
    }
}

impl Terminal {
    /// The main menu's entries, in order.
    pub fn main_items(&self) -> Vec<MainItem> {
        let mut v = vec![MainItem::Hunt];
        if self.hardcore_limits.is_some() {
            v.push(MainItem::HardcoreHunt);
        }
        if !self.survival.is_empty() {
            v.push(MainItem::Survival);
        }
        if self.multiplayer {
            v.push(MainItem::Multiplayer);
        }
        if self.missions.is_some() {
            v.push(MainItem::Missions);
        }
        v.extend([
            MainItem::Manual,
            MainItem::Trophy,
            MainItem::Options,
            MainItem::Hunters,
            MainItem::Classic,
            MainItem::Quit,
        ]);
        v
    }

    /// Entry `item`'s label here: the field manual is the FIELD GUIDE
    /// where it is the specimen database (PC and Android), whose files keep
    /// the hunter's records; elsewhere it stays the text manual.
    pub fn main_label(&self, item: MainItem) -> &'static str {
        match item {
            MainItem::Manual if self.specimen_db => "FIELD GUIDE",
            _ => item.label(),
        }
    }

    /// The focused survival mode.
    pub fn survival_row(&self) -> usize {
        self.survival_row
    }

    pub(super) fn act_survival(&mut self, a: Action) {
        let n = self.survival.len();
        match a {
            Action::Up => self.survival_row = self.survival_row.saturating_sub(1),
            Action::Down => self.survival_row = (self.survival_row + 1).min(n.saturating_sub(1)),
            Action::Focus(i) if i < n => self.survival_row = i,
            Action::Pick(i) if i < n => {
                self.survival_row = i;
                self.outcome = Some(Outcome::Survival(i));
            }
            Action::Confirm if n > 0 => {
                self.outcome = Some(Outcome::Survival(self.survival_row.min(n - 1)));
            }
            Action::Back => self.go(Screen::Main),
            _ => {}
        }
    }

    pub(super) fn act_main(&mut self, a: Action) {
        let items = self.main_items();
        let n = items.len();
        match a {
            Action::Up => self.main_row = self.main_row.saturating_sub(1),
            Action::Down => self.main_row = (self.main_row + 1).min(n - 1),
            Action::Focus(i) if i < n => self.main_row = i,
            Action::Pick(i) if i < n => {
                self.main_row = i;
                self.open(items[i]);
            }
            Action::Confirm => self.open(items[self.main_row.min(n - 1)]),
            // As the original's Escape on its main menu: the quit prompt.
            Action::Back => self.outcome = Some(Outcome::Quit),
            _ => {}
        }
    }

    fn open(&mut self, item: MainItem) {
        match item {
            MainItem::Hunt => self.open_setup(false),
            MainItem::HardcoreHunt => self.open_setup(true),
            MainItem::Survival => {
                self.survival_row = 0;
                self.go(Screen::Survival);
            }
            MainItem::Multiplayer => self.outcome = Some(Outcome::Multiplayer),
            MainItem::Missions => self.open_missions(),
            MainItem::Manual if self.specimen_db => self.go(Screen::Specimens),
            MainItem::Manual => self.go(Screen::Manual),
            MainItem::Trophy => self.outcome = Some(Outcome::TrophyRoom),
            MainItem::Options => self.outcome = Some(Outcome::Options),
            MainItem::Hunters => self.outcome = Some(Outcome::Hunters),
            MainItem::Classic => self.outcome = Some(Outcome::ClassicMenu),
            MainItem::Quit => self.outcome = Some(Outcome::Quit),
        }
    }
}
