//! The Field Guide index's search and filters (FG-SEARCH,
//! `dhc::filter`): the list the index shows is a view of the guide's
//! items, and its rows are positions in that view.

use alloc::vec::Vec;

use super::{Action, Terminal};
use crate::dhc::filter::{Facts, Filter, Kind};
use crate::dhc::guide::Find;
use crate::dhc::specimen::native_areas;
use crate::dhc::Tab;

/// Longest search text.
const MAX_QUERY: usize = 24;

impl Terminal {
    /// The index's search and filters.
    pub fn index_filter(&self) -> &Filter {
        &self.index_filter
    }

    /// The search text is being typed (the keys go to it).
    pub fn index_searching(&self) -> bool {
        self.searching
    }

    /// What the filter knows of guide animal `i`.
    fn animal_facts(&self, i: usize) -> Facts<'_> {
        let n = self.cat.animals.len();
        if let Some(a) = self.cat.animals.get(i) {
            return Facts {
                name: Some(&a.name),
                kind: Kind::Dinosaurs,
                found: self.guide.listed_found.get(i).copied().unwrap_or(false),
                areas: None,
            };
        }
        if let Some(f) = self.guide.found.get(i.wrapping_sub(n)).filter(|_| i >= n) {
            let kind = match f.kind {
                Find::Secret => Kind::Dinosaurs,
                Find::Aquatic | Find::AquaticAmbient => Kind::Aquatic,
                Find::Ambient => Kind::Ambient,
            };
            // Ambient wildlife is listed from the start: it counts as found.
            return Facts {
                name: Some(&f.name),
                kind,
                found: true,
                areas: Some(&f.areas),
            };
        }
        // Unidentified: no name, and no kind beyond "a dinosaur".
        Facts {
            name: None,
            kind: Kind::Dinosaurs,
            found: false,
            areas: self.guide_unknown(i).map(|u| &u.areas[..]),
        }
    }

    /// Whether guide item `i` of `tab` passes the filter.
    fn passes(&self, tab: Tab, i: usize) -> bool {
        if tab != Tab::Targets {
            let name = self.cat.list(tab).get(i).map(|it| it.name.as_str());
            return self.index_filter.accepts_name(name);
        }
        let facts = self.animal_facts(i);
        // A catalog animal's map: where the island rules issue it.
        match (self.index_filter.map, self.cat.animals.get(i)) {
            (Some(m), Some(_)) => {
                let on = native_areas(&self.cat, &self.rules, i, None);
                self.index_filter.accepts(&Facts {
                    areas: None,
                    ..facts
                }) && on.is_none_or(|a| a.contains(&m))
            }
            _ => self.index_filter.accepts(&facts),
        }
    }

    /// The guide items (indices into [`Terminal::guide_item`]) the index
    /// shows for `tab`, in order.
    pub fn index_view(&self, tab: Tab) -> Vec<usize> {
        (0..self.guide_len(tab))
            .filter(|&i| self.passes(tab, i))
            .collect()
    }

    /// The guide item the index's focused row shows.
    pub fn index_focus(&self) -> Option<usize> {
        let tab = self.index_tab;
        self.index_view(tab).get(self.index_row()).copied()
    }

    /// A filter or the search changed: every list starts from its top.
    fn refilter(&mut self) {
        self.index_rows = [0; 4];
    }

    /// Search and filter actions of the index; whether `a` was one.
    pub(super) fn act_filter(&mut self, a: Action) -> bool {
        if self.searching {
            match a {
                Action::Type(c) if !c.is_control() && self.index_filter.query.len() < MAX_QUERY => {
                    self.index_filter.query.push(c);
                    self.refilter();
                }
                Action::Erase => {
                    self.index_filter.query.pop();
                    self.refilter();
                }
                // Anything that is not typing leaves the text.
                _ => self.searching = false,
            }
            return true;
        }
        match a {
            Action::Search if self.index_search => self.searching = true,
            Action::CycleKind => self.index_filter.kind = self.index_filter.kind.next(),
            Action::CycleStatus => self.index_filter.status = self.index_filter.status.next(),
            Action::CycleMap => {
                let n = self.cat.areas.len();
                self.index_filter.cycle_map(n);
            }
            Action::ClearFilters => self.index_filter = Filter::default(),
            _ => return false,
        }
        self.refilter();
        true
    }
}
