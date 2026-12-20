//! The five groups the Variant manager files every species under
//! (docs/SPECIES-VARIANTS.md D53). Display only: species IDs keep the
//! [`Wild`] word they were made with, so a group never changes what a
//! recipe's answer refers to.
//!
//! A wader (`Habitat::Wades`) is always Aquatic. A swimmer
//! (`Habitat::Swims`) is Aquatic when it counts as scored and Aquatic
//! ambient when it does not.
//! The poacher and hunter entries are Other, every other non-huntable is
//! Ambient. A recipe's Field Guide class ([`GuideClass`]) overrides the
//! rule for every group.

use c2_formats::guide_class::GuideClass;

use super::Wild;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    /// Land ambient wildlife and non-huntables.
    Ambient,
    #[default]
    Huntable,
    /// A swimmer or wader that counts as scored.
    Aquatic,
    /// A swimmer or wader with no score and no trophy spot.
    AquaticAmbient,
    /// The poacher and the hunter entries.
    Other,
}

/// The dialect's poacher AI (`c2_core::dino::mee::mee_ai::POACHER`).
const POACHER: i32 = 8;
/// The dialect's hunting dog AI (`mee_ai::HUNTDOG`): stays ambient.
const HUNTDOG: i32 = 9;

/// Swimmers and waders: AI 30 to 34 (`Habitat::Swims` for Fish and
/// Mosasaurus, `Habitat::Wades` for BRACH, BRACHDANGER and ICTH;
/// c2-core `dino/place.rs` `habitat`, `mee::is_fish`).
fn in_water(ai: i32) -> bool {
    matches!(ai, 30..=34)
}

/// Waders (`Habitat::Wades`: BRACH 30, ICTH 31, BRACHDANGER 34): Aquatic
/// even with no score. Swimmers (32, 33) are Aquatic only when scored.
fn wades(ai: i32) -> bool {
    matches!(ai, 30 | 31 | 34)
}

/// The poacher, or a hunter entry (an ambient-range AI other than the dog,
/// named for a hunter or poacher).
fn is_other(ai: i32, name: &str) -> bool {
    if ai == POACHER {
        return true;
    }
    let n = name.to_ascii_lowercase();
    (0..10).contains(&ai) && ai != HUNTDOG && (n.contains("poacher") || n.contains("hunter"))
}

impl Category {
    /// Every group, in the manager's order.
    pub const ALL: [Category; 5] = [
        Category::Huntable,
        Category::Aquatic,
        Category::AquaticAmbient,
        Category::Ambient,
        Category::Other,
    ];

    /// The game's rule for a species named `name` whose character has `ai`.
    /// `scored`: a base score above 0 on any skin, or a trophy spot (the
    /// test of `Trophies::counts_as_trophy`, c2-core `game/trophies.rs`).
    pub fn of(wild: Option<Wild>, ai: i32, name: &str, scored: bool) -> Self {
        if is_other(ai, name) {
            return Category::Other;
        }
        match wild {
            None => Category::Huntable,
            Some(Wild::Aquatic) if in_water(ai) => {
                if scored || wades(ai) {
                    Category::Aquatic
                } else {
                    Category::AquaticAmbient
                }
            }
            Some(_) => Category::Ambient,
        }
    }

    /// `self` with a Field Guide class applied, whatever the group.
    pub fn with_class(self, class: Option<GuideClass>) -> Self {
        match class {
            None => self,
            Some(GuideClass::Huntable) => Category::Huntable,
            Some(GuideClass::Aquatic) => Category::Aquatic,
            Some(GuideClass::WaterAmbient) => Category::AquaticAmbient,
            Some(GuideClass::Ambient) => Category::Ambient,
            Some(GuideClass::Other) => Category::Other,
        }
    }

    pub fn heading(self) -> &'static str {
        match self {
            Category::Ambient => "Ambients",
            Category::Huntable => "Huntables",
            Category::Aquatic => "Aquatics",
            Category::AquaticAmbient => "Aquatic ambients",
            Category::Other => "Other",
        }
    }

    /// The singular name, for a row.
    pub fn name(self) -> &'static str {
        match self {
            Category::Ambient => "Ambient",
            Category::Huntable => "Huntable",
            Category::Aquatic => "Aquatic",
            Category::AquaticAmbient => "Aquatic ambient",
            Category::Other => "Other",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Option<Wild> = Some(Wild::Ambient);
    const Q: Option<Wild> = Some(Wild::Aquatic);

    #[test]
    fn the_known_misfiles_land_in_their_groups() {
        assert_eq!(Category::of(A, 6, "Brachiosaurus", true), Category::Ambient);
        assert_eq!(
            Category::of(Q, 30, "Brachiosaurus", true),
            Category::Aquatic
        );
        assert_eq!(
            Category::of(Q, 34, "Brachiosaurus", true),
            Category::Aquatic
        );
        assert_eq!(Category::of(Q, 31, "Ichthyornis", true), Category::Aquatic);
        assert_eq!(Category::of(Q, 33, "Mosasaurus", true), Category::Aquatic);
        assert_eq!(Category::of(A, 8, "Poacher", false), Category::Other);
        assert_eq!(Category::of(A, 3, "Hunter Poacher", false), Category::Other);
        assert_eq!(Category::of(A, 9, "Hunt dog", false), Category::Ambient);
        assert_eq!(Category::of(None, 13, "Rex", true), Category::Huntable);
    }

    #[test]
    fn a_swimmer_is_aquatic_when_scored_or_has_a_trophy_spot() {
        // `scored` already folds a trophy spot in (see `review`).
        assert_eq!(Category::of(Q, 32, "Fish", false), Category::AquaticAmbient);
        assert_eq!(Category::of(Q, 32, "Fish", true), Category::Aquatic);
    }

    #[test]
    fn an_unscored_wader_is_aquatic_and_an_unscored_swimmer_is_not() {
        assert_eq!(Category::of(Q, 31, "Ichthyornis", false), Category::Aquatic);
        assert_eq!(
            Category::of(Q, 30, "Brachiosaurus", false),
            Category::Aquatic
        );
        assert_eq!(
            Category::of(Q, 34, "Brachiosaurus", false),
            Category::Aquatic
        );
        assert_eq!(
            Category::of(Q, 33, "Mosasaurus", false),
            Category::AquaticAmbient
        );
        let wader = Category::of(Q, 31, "Ichthyornis", false);
        assert_eq!(
            wader.with_class(Some(GuideClass::Ambient)),
            Category::Ambient
        );
    }

    #[test]
    fn a_guide_class_overrides_every_group() {
        let wader = Category::of(Q, 31, "Ichthyornis", true);
        assert_eq!(wader, Category::Aquatic);
        assert_eq!(
            wader.with_class(Some(GuideClass::Ambient)),
            Category::Ambient
        );
        assert_eq!(
            wader.with_class(Some(GuideClass::WaterAmbient)),
            Category::AquaticAmbient
        );
        assert_eq!(
            Category::Huntable.with_class(Some(GuideClass::Aquatic)),
            Category::Aquatic
        );
        assert_eq!(
            Category::Other.with_class(Some(GuideClass::Ambient)),
            Category::Ambient
        );
        for c in GuideClass::ALL {
            let group = Category::Huntable.with_class(Some(c));
            assert_eq!(Category::Ambient.with_class(Some(c)), group);
        }
        assert_eq!(wader.with_class(None), wader);
    }

    #[test]
    fn every_species_is_in_exactly_one_group() {
        for ai in 0..40 {
            for scored in [false, true] {
                let c = Category::of(Wild::of(ai), ai, "X", scored);
                assert_eq!(Category::ALL.iter().filter(|&&g| g == c).count(), 1);
            }
        }
    }
}
