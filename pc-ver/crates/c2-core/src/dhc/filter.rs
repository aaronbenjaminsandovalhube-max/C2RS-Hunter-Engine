//! Search and filters for the Field Guide's animal list (FG-SEARCH): kind,
//! status and map, plus a text search on PC and Android (the consoles use
//! the filters only). The rules are here so every platform shares them; a
//! platform lists [`Facts`] per item and keeps the [`Filter`].
//!
//! Nothing here can reveal an unidentified species: its name is never
//! searched, and for the kind filter it counts as a dinosaur, whatever it
//! is (the file's own heading does not say either).

use alloc::string::String;

/// The kinds the animals filter tells apart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    All,
    Dinosaurs,
    Aquatic,
    Ambient,
}

impl Kind {
    pub fn next(self) -> Self {
        match self {
            Kind::All => Kind::Dinosaurs,
            Kind::Dinosaurs => Kind::Aquatic,
            Kind::Aquatic => Kind::Ambient,
            Kind::Ambient => Kind::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::All => "ALL",
            Kind::Dinosaurs => "DINOSAURS",
            Kind::Aquatic => "AQUATIC",
            Kind::Ambient => "AMBIENT",
        }
    }
}

/// Whether the hunter has found the species.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    All,
    Found,
    NotFound,
}

impl Status {
    pub fn next(self) -> Self {
        match self {
            Status::All => Status::Found,
            Status::Found => Status::NotFound,
            Status::NotFound => Status::All,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::All => "ALL",
            Status::Found => "FOUND",
            Status::NotFound => "NOT FOUND",
        }
    }
}

/// What the guide knows of one animal, for the filter.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// Its name; none while it is unidentified (never searched).
    pub name: Option<&'a str>,
    /// Its kind: `Dinosaurs`, `Aquatic` or `Ambient`. An unidentified
    /// species is given as `Dinosaurs`.
    pub kind: Kind,
    /// The hunter found it (ambient wildlife counts as found).
    pub found: bool,
    /// The maps (catalog areas) it can be found on; none: every map.
    pub areas: Option<&'a [usize]>,
}

/// The guide's search and filters. The default shows everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Text the names must contain, ignoring case.
    pub query: String,
    pub kind: Kind,
    pub status: Status,
    /// Only the species found on this map (a catalog area).
    pub map: Option<usize>,
}

impl Filter {
    /// Whether anything narrows the list.
    pub fn active(&self) -> bool {
        *self != Filter::default()
    }

    /// Whether the kind, status or map narrows it (the search aside).
    pub fn narrows(&self) -> bool {
        self.kind != Kind::All || self.status != Status::All || self.map.is_some()
    }

    /// The next map of `areas`: none (every map), then each in turn.
    pub fn cycle_map(&mut self, areas: usize) {
        self.map = match self.map {
            None if areas > 0 => Some(0),
            Some(m) if m + 1 < areas => Some(m + 1),
            _ => None,
        };
    }

    /// Whether an animal passes the search and all three filters.
    pub fn accepts(&self, f: &Facts) -> bool {
        self.accepts_name(f.name)
            && (self.kind == Kind::All || self.kind == f.kind)
            && match self.status {
                Status::All => true,
                Status::Found => f.found,
                Status::NotFound => !f.found,
            }
            && self
                .map
                .is_none_or(|m| f.areas.is_none_or(|a| a.contains(&m)))
    }

    /// Whether an item called `name` passes the search (areas and weapons
    /// use this alone). An unrevealed name never matches a search.
    pub fn accepts_name(&self, name: Option<&str>) -> bool {
        let q = self.query.trim();
        q.is_empty()
            || name.is_some_and(|n| n.to_ascii_lowercase().contains(&q.to_ascii_lowercase()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(name: Option<&str>, kind: Kind, found: bool) -> Facts<'_> {
        Facts {
            name,
            kind,
            found,
            areas: None,
        }
    }

    #[test]
    fn search_ignores_case_and_never_matches_an_unrevealed_name() {
        let f = Filter {
            query: "RAPT".into(),
            ..Filter::default()
        };
        assert!(f.accepts(&facts(Some("Velociraptor"), Kind::Dinosaurs, true)));
        assert!(!f.accepts(&facts(Some("Rex"), Kind::Dinosaurs, true)));
        assert!(!f.accepts(&facts(None, Kind::Dinosaurs, false)));
        assert!(Filter::default().accepts(&facts(None, Kind::Dinosaurs, false)));
    }

    #[test]
    fn kind_status_and_map_combine() {
        let mut f = Filter {
            kind: Kind::Aquatic,
            status: Status::NotFound,
            map: Some(1),
            ..Filter::default()
        };
        let on = [1usize];
        let off = [0usize, 2];
        let mut a = Facts {
            areas: Some(&on),
            ..facts(Some("Mosa"), Kind::Aquatic, false)
        };
        assert!(f.accepts(&a));
        a.areas = Some(&off);
        assert!(!f.accepts(&a), "wrong map");
        a.areas = Some(&on);
        a.found = true;
        assert!(!f.accepts(&a), "found");
        f.status = Status::Found;
        assert!(f.accepts(&a));
        a.kind = Kind::Ambient;
        assert!(!f.accepts(&a), "wrong kind");
    }

    #[test]
    fn map_cycles_through_every_area_then_off() {
        let mut f = Filter::default();
        let mut seen = alloc::vec::Vec::new();
        for _ in 0..4 {
            f.cycle_map(2);
            seen.push(f.map);
        }
        assert_eq!(seen, [Some(0), Some(1), None, Some(0)]);
        f.cycle_map(0);
        assert_eq!(f.map, None);
    }
}
