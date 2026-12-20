//! What the setup pages list: the install's animals and weapons without the
//! ones the picked area hides (another map group's exclusives, `_DHC.TXT`),
//! which are neither drawn, reached nor kept picked. What an area's island
//! lists merely do not issue stays listed, dimmed.

use alloc::borrow::Cow;
use alloc::vec::Vec;
use c2_core::dhc::{island_allows, island_hides, Tab};
use c2_formats::item_keys::key_at;

use super::{Id, Menu, EQUIPMENT_NAMES};
use crate::pick_mask::PICKS;

impl Menu {
    /// The key the island rules know item `id` by (`Name #2`: the second of
    /// that name in the game's menu order), and its list. The animals carry
    /// theirs ([`crate::install::Animal::key`]); the weapons and the gear are
    /// listed in menu order.
    fn island_key(&self, id: Id) -> Option<(Tab, Cow<'_, str>)> {
        let n = self.install.as_ref()?;
        Some(match id {
            Id::Animal(i) => (Tab::Targets, Cow::from(n.animals.get(i)?.key.as_str())),
            Id::Weapon(i) if i < n.weapons.len() => (Tab::Arms, Cow::from(key_at(&n.weapons, i))),
            Id::Equip(i) => (Tab::Gear, Cow::from(*EQUIPMENT_NAMES.get(i)?)),
            _ => return None,
        })
    }

    /// Whether the area's island lets item `id` be picked.
    pub(super) fn island_allows(&self, id: Id) -> bool {
        let (Some(isl), Some((tab, key))) = (self.island(), self.island_key(id)) else {
            return true;
        };
        island_allows(Some(isl), tab, &key)
    }

    /// Whether the area hides item `id`.
    fn hidden(&self, id: Id) -> bool {
        let (Some(isl), Some((tab, key))) = (self.island(), self.island_key(id)) else {
            return false;
        };
        island_hides(Some(isl), tab, &key)
    }

    /// The items list `kind` (0 areas, 1 animals, 2 weapons) shows, in
    /// order: indices into the install's list.
    pub(super) fn rows(&self, kind: usize) -> Vec<usize> {
        let (item, count): (fn(usize) -> Id, usize) = match kind {
            0 => (Id::Area, self.area_count()),
            1 => (Id::Animal, self.animal_count()),
            _ => (Id::Weapon, self.weapon_count()),
        };
        (0..count).filter(|&i| !self.hidden(item(i))).collect()
    }

    /// Drops the picked animals and weapons the area hides: picks the pages
    /// could not show, or take out again.
    pub(super) fn drop_hidden_picks(&mut self) {
        for i in 0..self.animal_count().min(PICKS) {
            if self.hidden(Id::Animal(i)) {
                self.choice.animals.set(i, false);
            }
        }
        for i in 0..self.weapon_count().min(PICKS) {
            if self.hidden(Id::Weapon(i)) {
                self.choice.weapons.set(i, false);
            }
        }
    }
}
