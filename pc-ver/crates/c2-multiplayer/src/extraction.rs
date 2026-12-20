//! Extraction in a session: how the hunter's own exit maps to the
//! `Alive -> Evacuating -> Evacuated` life machine, and where it may start.
//!
//! The game's exit (the prompt's confirmed "leave", then the 4 s evacuation
//! countdown) is the extraction. The host keeps the hunter's life in step with
//! it so the others see "evacuating" and, once gone, no figure; the hunt ends
//! when no hunter is left (`hnet`). `fixed_exit` maps limit where the exit
//! may be confirmed ([`ExtractionPoints`]).

use c2_core::frame::shared;
use c2_core::game::{Hunt, Outcome};
use hnet_proto::types::{Life, Pos};

/// The next life step the hunter's exit asks for from `current`, if any.
///
/// `leaving`: the evacuation countdown runs; `left`: the hunter has left
/// alive. Alive goes to `Evacuating` first and then to `Evacuated`, one step
/// per call.
pub fn exit_step(current: Life, leaving: bool, left: bool) -> Option<Life> {
    match current {
        Life::Alive if leaving || left => Some(Life::Evacuating),
        Life::Evacuating if left => Some(Life::Evacuated),
        _ => None,
    }
}

/// [`exit_step`] for the exit state of `hunt`.
pub fn exit_step_for(hunt: &Hunt, current: Life) -> Option<Life> {
    exit_step(
        current,
        hunt.evacuation_seconds().is_some(),
        hunt.outcome() == Some(Outcome::Exited),
    )
}

/// The map's extraction points (`_WORLD.TXT`), and whether the exit is
/// limited to them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtractionPoints {
    /// Points in shared wire coordinates.
    pub points: Vec<Pos>,
    /// `fixed_exit`: leaving is only allowed at a point.
    pub fixed_exit: bool,
}

/// How near a point the hunter must stand to leave, in world units.
pub const EXTRACTION_RADIUS: f32 = 6.0 * c2_core::CELL;

impl ExtractionPoints {
    /// Whether a hunter at C2RS local `pos` may confirm its exit.
    pub fn allows(&self, pos: [f32; 3]) -> bool {
        if !self.fixed_exit || self.points.is_empty() {
            return true;
        }
        self.nearest(pos)
            .is_some_and(|d| d <= f64::from(EXTRACTION_RADIUS))
    }

    /// Horizontal distance to the nearest point, world units.
    pub fn nearest(&self, pos: [f32; 3]) -> Option<f64> {
        let s = shared(pos);
        self.points
            .iter()
            .map(|p| {
                let u = p.to_units();
                (s[0] - f64::from(u[0])).hypot(s[2] - f64::from(u[2]))
            })
            .min_by(f64::total_cmp)
    }

    /// Where the hunter leaves toward: the nearest point's local position.
    pub fn nearest_local(&self, pos: [f32; 3]) -> Option<[f32; 2]> {
        let s = shared(pos);
        self.points
            .iter()
            .map(|p| p.to_units())
            .min_by(|a, b| {
                let da = (s[0] - f64::from(a[0])).hypot(s[2] - f64::from(a[2]));
                let db = (s[0] - f64::from(b[0])).hypot(s[2] - f64::from(b[2]));
                da.total_cmp(&db)
            })
            .map(|u| {
                let (x, z) = c2_core::frame::local(f64::from(u[0]), f64::from(u[2]));
                [x, z]
            })
    }
}

impl From<&crate::host::MapDropPlan> for ExtractionPoints {
    fn from(plan: &crate::host::MapDropPlan) -> Self {
        Self {
            points: plan.extractions.clone(),
            fixed_exit: plan.fixed_exit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_countdown_evacuates_and_leaving_completes_it() {
        assert_eq!(exit_step(Life::Alive, false, false), None);
        assert_eq!(exit_step(Life::Alive, true, false), Some(Life::Evacuating));
        assert_eq!(exit_step(Life::Evacuating, true, false), None);
        assert_eq!(
            exit_step(Life::Evacuating, false, true),
            Some(Life::Evacuated)
        );
        // Leaving in one frame still goes through Evacuating.
        assert_eq!(exit_step(Life::Alive, false, true), Some(Life::Evacuating));
    }

    #[test]
    fn the_dead_and_the_gone_do_not_extract() {
        for life in [
            Life::Dead,
            Life::Spectating,
            Life::Arriving,
            Life::Evacuated,
        ] {
            assert_eq!(exit_step(life, true, true), None);
        }
    }

    #[test]
    fn a_fixed_exit_needs_the_hunter_at_a_point() {
        let at = shared([5000.0, 0.0, 5000.0]);
        let pts = ExtractionPoints {
            points: vec![Pos::from_units(at[0], 0.0, at[2])],
            fixed_exit: true,
        };
        assert!(pts.allows([5000.0 + 100.0, 0.0, 5000.0]));
        assert!(!pts.allows([9000.0, 0.0, 5000.0]));
        let open = ExtractionPoints {
            fixed_exit: false,
            ..pts.clone()
        };
        assert!(open.allows([9000.0, 0.0, 5000.0]));
        assert!(ExtractionPoints::default().allows([1.0, 0.0, 1.0]));
        let local = pts.nearest_local([0.0, 0.0, 0.0]).expect("point");
        assert!((local[0] - 5000.0).abs() < 2.0 && (local[1] - 5000.0).abs() < 2.0);
    }
}
