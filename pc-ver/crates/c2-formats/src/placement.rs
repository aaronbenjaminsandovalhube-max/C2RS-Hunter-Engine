//! Where a hunt begins and where the hunter may leave, resolved from an
//! area's `_WORLD.TXT` entries: the one reading multiplayer drops and
//! single-player missions share. Pure data, no ground and no randomness
//! (the caller shuffles, snaps to dry ground and sets heights).

use alloc::vec::Vec;

use crate::mission::Mission;
use crate::world::{Area, Marker};

fn find<'a>(list: &'a [Marker], id: &str) -> Option<&'a Marker> {
    list.iter()
        .find(|m| m.id.trim().eq_ignore_ascii_case(id.trim()))
}

impl Area {
    /// The player starts a hunt here may begin at: the `fixed_start`
    /// marker alone when it names one of the area's starts, else every
    /// start (a fixed start naming no marker is ignored).
    pub fn start_markers(&self) -> Vec<&Marker> {
        if let Some(m) = self
            .fixed_start
            .as_deref()
            .and_then(|id| find(&self.spawns, id))
        {
            return alloc::vec![m];
        }
        self.spawns.iter().collect()
    }

    /// The extraction points the hunter may be picked up at; empty: no
    /// restriction (even with `fixed_exit`, which needs a point to mean
    /// anything).
    pub fn exit_markers(&self) -> Vec<&Marker> {
        if self.fixed_exit {
            self.extractions.iter().collect()
        } else {
            Vec::new()
        }
    }

    /// The starts mission `m` may use: its listed entries that exist; with
    /// none listed or none resolving, the area's own starts
    /// ([`Area::start_markers`]).
    pub fn mission_entries(&self, m: &Mission) -> Vec<&Marker> {
        let own: Vec<&Marker> = m
            .entries
            .iter()
            .filter_map(|id| find(&self.spawns, id))
            .collect();
        if own.is_empty() {
            self.start_markers()
        } else {
            own
        }
    }

    /// The exits mission `m` may leave by: its listed exits that exist;
    /// with none listed or none resolving, every extraction point of the
    /// area. Empty: the area has none, and the mission has no fixed exit.
    pub fn mission_exits(&self, m: &Mission) -> Vec<&Marker> {
        let own: Vec<&Marker> = m
            .exits
            .iter()
            .filter_map(|id| find(&self.extractions, id))
            .collect();
        if own.is_empty() {
            self.extractions.iter().collect()
        } else {
            own
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: &str, x: f32) -> Marker {
        Marker {
            id: id.into(),
            at: [x, 0.0],
        }
    }

    fn area() -> Area {
        Area {
            map: "area1".into(),
            spawns: alloc::vec![mk("a", 1.0), mk("b", 2.0), mk("c", 3.0)],
            extractions: alloc::vec![mk("x", 9.0), mk("y", 8.0)],
            ..Area::default()
        }
    }

    fn ids(v: Vec<&Marker>) -> Vec<&str> {
        v.into_iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn fixed_start_picks_one_marker() {
        let mut a = area();
        a.fixed_start = Some("B".into());
        assert_eq!(ids(a.start_markers()), ["b"]);
    }

    #[test]
    fn unknown_fixed_start_falls_back_to_every_start() {
        let mut a = area();
        a.fixed_start = Some("nope".into());
        assert_eq!(ids(a.start_markers()), ["a", "b", "c"]);
    }

    #[test]
    fn fixed_exit_restricts_to_the_points() {
        let mut a = area();
        assert!(a.exit_markers().is_empty());
        a.fixed_exit = true;
        assert_eq!(ids(a.exit_markers()), ["x", "y"]);
        a.extractions.clear();
        assert!(a.exit_markers().is_empty());
    }

    #[test]
    fn mission_entries_and_exits_use_the_listed_ids() {
        let a = area();
        let mut m = Mission::new("m");
        m.entries = alloc::vec!["c".into(), "gone".into()];
        m.exits = alloc::vec!["Y".into()];
        assert_eq!(ids(a.mission_entries(&m)), ["c"]);
        assert_eq!(ids(a.mission_exits(&m)), ["y"]);
    }

    #[test]
    fn mission_without_listed_places_uses_the_area() {
        let a = area();
        let mut m = Mission::new("m");
        assert_eq!(ids(a.mission_entries(&m)), ["a", "b", "c"]);
        assert_eq!(ids(a.mission_exits(&m)), ["x", "y"]);
        m.entries = alloc::vec!["gone".into()];
        m.exits = alloc::vec!["gone".into()];
        assert_eq!(ids(a.mission_entries(&m)), ["a", "b", "c"]);
        assert_eq!(ids(a.mission_exits(&m)), ["x", "y"]);
    }
}
