//! What the setup pages list: the install's animals and weapons without the
//! ones the picked area hides (another map group's exclusives, `_DHC.TXT`),
//! which are neither drawn, reached nor kept picked. What an area's island
//! lists merely do not issue stays listed, dimmed.

use alloc::vec::Vec;
use c2_core::dhc::{island_allows_at, island_hides_at, island_listed, Tab};

use super::{Id, Menu, EQUIPMENT_NAMES};

impl Menu {
    /// The names the island rules know list `tab`'s items by, in the order
    /// the item ids count them.
    fn island_names(&self, tab: Tab) -> Vec<&str> {
        let Some(n) = self.install.as_ref() else { return Vec::new() };
        match tab {
            Tab::Area => Vec::new(),
            Tab::Targets => n.animals.iter().map(|a| a.name.as_str()).collect(),
            Tab::Arms => n.weapons.iter().map(|w| w.as_str()).collect(),
            Tab::Gear => EQUIPMENT_NAMES.to_vec(),
        }
    }

    /// The list and index item `id` stands for to the island rules.
    fn island_item(id: Id) -> Option<(Tab, usize)> {
        match id {
            Id::Animal(i) => Some((Tab::Targets, i)),
            Id::Weapon(i) => Some((Tab::Arms, i)),
            Id::Equip(i) => Some((Tab::Gear, i)),
            _ => None,
        }
    }

    /// Whether the area's island lets item `id` be picked.
    pub(super) fn island_allows(&self, id: Id) -> bool {
        let (Some(isl), Some((tab, i))) = (self.island(), Self::island_item(id)) else { return true };
        let names = self.island_names(tab);
        i >= names.len() || island_allows_at(Some(isl), tab, &names, i)
    }

    /// Whether the area hides item `id`.
    fn hidden(&self, id: Id) -> bool {
        let (Some(isl), Some((tab, i))) = (self.island(), Self::island_item(id)) else { return false };
        island_hides_at(Some(isl), tab, &self.island_names(tab), i)
    }

    /// The items list `kind` (0 areas, 1 animals, 2 weapons) shows, in
    /// order: indices into the install's list.
    pub(super) fn rows(&self, kind: usize) -> Vec<usize> {
        let (tab, count) = match kind {
            0 => (Tab::Area, self.area_count()),
            1 => (Tab::Targets, self.animal_count()),
            _ => (Tab::Arms, self.weapon_count()),
        };
        match self.island() {
            Some(isl) => island_listed(Some(isl), tab, &self.island_names(tab), 0..count),
            None => (0..count).collect(),
        }
    }

    /// Drops the picked animals and weapons the area hides: picks the pages
    /// could not show, or take out again.
    pub(super) fn drop_hidden_picks(&mut self) {
        for i in 0..self.animal_count().min(64) {
            if self.hidden(Id::Animal(i)) {
                self.choice.animals &= !(1 << i);
            }
        }
        for i in 0..self.weapon_count().min(32) {
            if self.hidden(Id::Weapon(i)) {
                self.choice.weapons &= !(1 << i);
            }
        }
    }
}
