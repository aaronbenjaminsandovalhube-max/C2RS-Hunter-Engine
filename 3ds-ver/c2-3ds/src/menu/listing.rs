//! What the setup pages list, in both looks: the animals and weapons without
//! the ones the picked area hides (another map group's exclusives,
//! `_DHC.TXT`, `c2_core::dhc`), which are neither drawn, reached, kept
//! picked nor paid for. What an area's island lists merely do not issue
//! stays listed, dimmed or marked as restricted.

use c2_core::dhc::Tab;

use super::{Menu, Pick};

impl Menu {
    /// Whether area `area` hides item `i` of `tab` (catalog index). A
    /// survival brings its own area and animals, so nothing is hidden.
    fn hides_on(&self, area: usize, tab: Tab, i: usize) -> bool {
        self.survival.is_none() && self.term.rules.hides(&self.term.cat, area, tab, i)
    }

    /// The animals listed (indices in `dinos`): not kept off the menu by
    /// the instance, roamers only with "All dinos huntable", and not hidden
    /// by the area.
    pub(super) fn listed_animals(&self) -> Vec<usize> {
        (0..self.dinos.len())
            .filter(|&i| {
                !self.hidden_dinos.has(i)
                    && (self.settings.all_huntable || !matches!(self.dinos[i].0, Pick::Roamer(_)))
                    && !self.hides_on(self.area, Tab::Targets, i)
            })
            .collect()
    }

    /// The weapons listed (indices in `weapons`).
    pub(super) fn listed_weapons(&self) -> Vec<usize> {
        (0..self.weapons.len())
            .filter(|&i| !self.hides_on(self.area, Tab::Arms, i))
            .collect()
    }

    /// What the picked animals and weapons area `area` hides cost: given
    /// back on arrival there, as those picks are dropped.
    pub(super) fn hidden_cost(&self, area: usize) -> i32 {
        if self.observer {
            return 0;
        }
        let animals: i32 = (0..self.dinos.len())
            .filter(|&i| self.picked_dinos.has(i) && self.hides_on(area, Tab::Targets, i))
            .map(|i| self.dinos[i].1.price)
            .sum();
        let weapons: i32 = (0..self.weapons.len())
            .filter(|&i| self.picked_weapons.has(i) && self.hides_on(area, Tab::Arms, i))
            .map(|i| self.weapons[i].price)
            .sum();
        animals + weapons
    }

    /// Drops the picks the area hides, which the pages could not show or
    /// take out again.
    pub(super) fn drop_hidden(&mut self) {
        for i in 0..self.dinos.len() {
            if self.picked_dinos.has(i) && self.hides_on(self.area, Tab::Targets, i) {
                self.picked_dinos.clear(i);
            }
        }
        for i in 0..self.weapons.len() {
            if self.picked_weapons.has(i) && self.hides_on(self.area, Tab::Arms, i) {
                self.picked_weapons.clear(i);
            }
        }
    }

    /// Opens the hunt setup for a regular hunt. The picks may still hold a
    /// survival's weapon, which the area may hide.
    pub(super) fn open_setup(&mut self) {
        self.survival = None;
        self.extra_dinos = c2_formats::bits::Bits::NONE;
        self.drop_hidden();
        self.term_fit();
        self.step = super::Step::Area;
    }
}
