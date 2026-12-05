//! What the original hunt setup lists (both layouts): each list's rows
//! without what the picked area hides, another map group's exclusives
//! (`_DHC.TXT`). A hidden item is not drawn, reached, kept picked or paid
//! for. What the area's island lists merely do not issue stays listed, dimmed.

use c2_core::dhc::{island_hides_at, island_listed, Tab};

use super::*;

impl Menu {
    /// The island that shapes the lists: the picked area's. A survival
    /// brings its own area and animals, so it hides nothing.
    fn listing_island(&self) -> Option<&c2_core::dhc::Island> {
        self.choice.survival.map_or_else(|| self.island(), |_| None)
    }

    /// Whether the area picked hides item `r` of list `col`.
    pub(super) fn hides(&self, col: usize, r: usize) -> bool {
        let Some(c) = self.columns.get(col) else {
            return false;
        };
        r < c.names.len()
            && island_hides_at(self.listing_island(), Tab::ALL[col.min(3)], &c.names, r)
    }

    /// The items list `col` shows, in its rows' order.
    pub(super) fn listed(&self, col: usize) -> Vec<usize> {
        let Some(c) = self.columns.get(col) else {
            return Vec::new();
        };
        island_listed(
            self.listing_island(),
            Tab::ALL[col.min(3)],
            &c.names,
            c.order.iter().copied(),
        )
    }

    /// What the picked animals and weapons that map `area` hides cost: given
    /// back on arrival there, as those picks are dropped.
    pub(super) fn hidden_cost(&self, area: usize) -> i32 {
        if self.choice.observer || self.choice.survival.is_some() {
            return 0;
        }
        let island = self.island_of(area);
        [(1, Tab::Targets), (2, Tab::Arms)]
            .into_iter()
            .map(|(col, tab)| {
                let (mask, c) = (self.picked_mask(col), &self.columns[col]);
                (0..c.names.len())
                    .filter(|&i| mask.has(i) && island_hides_at(island, tab, &c.names, i))
                    .map(|i| c.prices.get(i).copied().unwrap_or(0))
                    .sum::<i32>()
            })
            .sum()
    }

    /// Drops the picks the area hides, which the lists could not show or
    /// take out again, and the shown item if it is one of them.
    pub(super) fn drop_hidden(&mut self) {
        for i in 0..self.columns.get(1).map_or(0, |c| c.names.len()) {
            if self.hides(1, i) {
                self.choice.dinos.clear(i);
            }
        }
        for i in 0..self.columns.get(2).map_or(0, |c| c.names.len().min(128)) {
            if self.hides(2, i) {
                self.choice.weapons &= !(1u128 << i);
            }
        }
        if self.choice.focus.is_some_and(|(c, i)| self.hides(c, i)) {
            self.choice.focus = None;
        }
    }

    /// Keeps each list's scroll within the rows it shows now.
    pub(super) fn fit_scroll(&mut self) {
        for col in 0..self.columns.len() {
            let rows = self.listed(col).len();
            let c = &mut self.columns[col];
            c.scroll = c.scroll.min(rows.saturating_sub(c.visible()));
        }
    }

    /// Scrolls list `col` by `step` rows, within the rows it shows.
    pub(super) fn scroll_list(&mut self, col: usize, step: isize) {
        let rows = self.listed(col).len();
        let c = &mut self.columns[col];
        let max = rows.saturating_sub(c.visible());
        c.scroll = c.scroll.min(max).saturating_add_signed(step).min(max);
    }

    /// Opens the hunt setup for a regular hunt. The choice may still hold a
    /// survival's weapon, which the area may hide.
    pub(super) fn open_setup(&mut self) {
        self.choice.survival = None;
        self.drop_hidden();
        self.fit_scroll();
        self.screen = Screen::Setup;
    }
}

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
