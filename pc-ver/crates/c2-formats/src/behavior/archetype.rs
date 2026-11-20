//! Archetypes and capabilities (`docs/BEHAVIOR.md`, 2.1): an archetype is a
//! named set of default capabilities drawn from how the classic animals
//! already behave. A species gets one archetype; each capability can then
//! be turned on or off for it.
//!
//! Only some capabilities have an engine yet ([`Capability::applied`]); the
//! others are kept in the file so a recipe written for a later phase still
//! loads and round-trips.

/// One behavior an animal may have beyond its AI's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    /// Walks over to look at what it half-noticed (awareness).
    Investigate,
    /// A predator that loses the hunter searches where it last sensed him
    /// (awareness).
    Search,
    /// Eats from bodies it senses (predation's scavenger).
    Scavenge,
    /// Charges an intruder (predation's defensive charge, for herbivores).
    Defend,
    Stalk,
    Ambush,
    /// Goes to a sound it heard but did not locate.
    Listen,
    Hesitate,
    Retreat,
    Herd,
    Juveniles,
    Circle,
    /// Pack hunters share a target and approach from different sides.
    Coordinate,
    Needs,
}

impl Capability {
    pub const ALL: [Capability; 14] = [
        Capability::Investigate,
        Capability::Search,
        Capability::Scavenge,
        Capability::Defend,
        Capability::Stalk,
        Capability::Ambush,
        Capability::Listen,
        Capability::Hesitate,
        Capability::Retreat,
        Capability::Herd,
        Capability::Juveniles,
        Capability::Circle,
        Capability::Coordinate,
        Capability::Needs,
    ];

    /// The name used in the recipe and the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Capability::Investigate => "investigate",
            Capability::Search => "search",
            Capability::Scavenge => "scavenge",
            Capability::Defend => "defend",
            Capability::Stalk => "stalk",
            Capability::Ambush => "ambush",
            Capability::Listen => "listen",
            Capability::Hesitate => "hesitate",
            Capability::Retreat => "retreat",
            Capability::Herd => "herd",
            Capability::Juveniles => "juveniles",
            Capability::Circle => "circle",
            Capability::Coordinate => "coordinate",
            Capability::Needs => "needs",
        }
    }

    /// The capability called `name` (case ignored).
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim();
        Self::ALL
            .into_iter()
            .find(|c| c.name().eq_ignore_ascii_case(name))
    }

    /// Whether the engine acts on it yet. `investigate` and `search` need
    /// awareness on; `scavenge` and `defend` steer through predation;
    /// `herd`, `juveniles`, `circle` and `coordinate` are herding's
    /// (phase 2).
    pub fn applied(self) -> bool {
        matches!(
            self,
            Capability::Investigate
                | Capability::Search
                | Capability::Scavenge
                | Capability::Defend
                | Capability::Herd
                | Capability::Juveniles
                | Capability::Circle
                | Capability::Coordinate
        )
    }

    fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// A set of capabilities.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CapSet(u16);

impl CapSet {
    pub const fn empty() -> Self {
        Self(0)
    }

    pub fn of(caps: &[Capability]) -> Self {
        Self(caps.iter().fold(0, |m, c| m | c.bit()))
    }

    pub fn has(self, c: Capability) -> bool {
        self.0 & c.bit() != 0
    }
}

/// A named set of default capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Archetype {
    Grazer,
    HerdGrazer,
    Defender,
    PursuitPredator,
    PackHunter,
    AmbushPredator,
    Apex,
    IceAgeGrazer,
    IceAgePredator,
}

impl Archetype {
    pub const ALL: [Archetype; 9] = [
        Archetype::Grazer,
        Archetype::HerdGrazer,
        Archetype::Defender,
        Archetype::PursuitPredator,
        Archetype::PackHunter,
        Archetype::AmbushPredator,
        Archetype::Apex,
        Archetype::IceAgeGrazer,
        Archetype::IceAgePredator,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Archetype::Grazer => "grazer",
            Archetype::HerdGrazer => "herd_grazer",
            Archetype::Defender => "defender",
            Archetype::PursuitPredator => "pursuit_predator",
            Archetype::PackHunter => "pack_hunter",
            Archetype::AmbushPredator => "ambush_predator",
            Archetype::Apex => "apex",
            Archetype::IceAgeGrazer => "ice_age_grazer",
            Archetype::IceAgePredator => "ice_age_predator",
        }
    }

    /// The archetype called `name` (case ignored).
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim();
        Self::ALL
            .into_iter()
            .find(|a| a.name().eq_ignore_ascii_case(name))
    }

    /// Whether it is a predator's archetype.
    pub fn predator(self) -> bool {
        matches!(
            self,
            Archetype::PursuitPredator
                | Archetype::PackHunter
                | Archetype::AmbushPredator
                | Archetype::Apex
                | Archetype::IceAgePredator
        )
    }

    /// Its default capabilities (`docs/BEHAVIOR.md`, the archetype table).
    /// Fleeing is the AI's own and not a capability.
    pub fn defaults(self) -> CapSet {
        use Capability::*;
        CapSet::of(match self {
            Archetype::Grazer | Archetype::IceAgeGrazer => &[Investigate, Needs],
            Archetype::HerdGrazer => &[Investigate, Needs, Herd, Juveniles, Circle],
            Archetype::Defender => &[Defend, Herd],
            Archetype::PursuitPredator | Archetype::IceAgePredator => &[Search, Scavenge, Retreat],
            Archetype::PackHunter => &[Search, Scavenge, Retreat, Herd, Coordinate],
            Archetype::AmbushPredator => &[Stalk, Ambush, Listen, Hesitate],
            // Pursuit, territorial defense, scavenging; no retreat, and no
            // lost-target search.
            Archetype::Apex => &[Defend, Scavenge],
        })
    }

    /// Auto mode's guess for a huntable animal with AI number `ai` (the
    /// original's 10 to 18, the Modder's Edition's Ice Age animals 19 to
    /// 27). `herbivore`: the predation settings tag it a herbivore. `None`:
    /// an AI that takes no part (ambients, flyers, fish, brachiosaurs, or
    /// unknown). A herbivore's AI is never guessed a predator.
    pub fn guess(ai: i32, herbivore: bool) -> Option<Self> {
        let a = match ai {
            10..=12 | 19 => Archetype::Grazer,
            // The original's Triceratops (`TRI_*`) charges when close.
            14 => Archetype::Defender,
            13 | 15..=17 => Archetype::PursuitPredator,
            18 => Archetype::Apex,
            20 | 21 | 23 | 24 | 26 | 27 => Archetype::IceAgeGrazer,
            22 | 25 => Archetype::IceAgePredator,
            _ => return None,
        };
        Some(match a {
            Archetype::IceAgePredator if herbivore => Archetype::IceAgeGrazer,
            a if herbivore && a.predator() => Archetype::Grazer,
            a => a,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for a in Archetype::ALL {
            assert_eq!(Archetype::from_name(a.name()), Some(a));
        }
        for c in Capability::ALL {
            assert_eq!(Capability::from_name(c.name()), Some(c));
        }
        assert_eq!(Archetype::from_name(" APEX "), Some(Archetype::Apex));
        assert_eq!(Archetype::from_name("lurker"), None);
    }

    #[test]
    fn archetype_defaults_follow_the_design_table() {
        use Capability::*;
        let d = Archetype::Apex.defaults();
        assert!(d.has(Scavenge) && d.has(Defend));
        assert!(
            !d.has(Retreat) && !d.has(Search),
            "the apex neither retreats nor searches"
        );
        assert!(Archetype::PackHunter.defaults().has(Coordinate));
        assert!(Archetype::HerdGrazer.defaults().has(Circle));
        assert!(!Archetype::Grazer.defaults().has(Herd));
    }

    #[test]
    fn auto_never_guesses_a_herbivore_a_predator() {
        for ai in [10, 11, 12, 14, 19, 20, 21, 23, 24, 26, 27] {
            let g = Archetype::guess(ai, false).unwrap_or(Archetype::Apex);
            assert!(!g.predator(), "AI {ai} guessed {g:?}");
        }
        for ai in 0..64 {
            if let Some(g) = Archetype::guess(ai, true) {
                assert!(!g.predator(), "AI {ai} tagged herbivore guessed {g:?}");
            }
        }
        assert_eq!(Archetype::guess(18, false), Some(Archetype::Apex));
        assert_eq!(Archetype::guess(22, true), Some(Archetype::IceAgeGrazer));
        assert_eq!(
            Archetype::guess(6, false),
            None,
            "brachiosaurs take no part"
        );
    }
}
