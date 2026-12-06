//! The touch stick as an analogue walk. The stick's offset from its centre
//! (a fraction of its travel, up forward) becomes a share of the hunter's
//! top speed instead of the pad's on/off threshold: a dead zone, then speed
//! growing with the push, full walking speed at the run threshold and the
//! run speed beyond it (the original's two speeds, 0.3 and 0.7).
//!
//! The simulation only knows pushed or not (`Controls`' booleans), so the
//! booleans come on past the dead zone and the touch side then holds the
//! hunter's speeds at the share's limit after each tick (`limit`): the
//! engine's own acceleration, friction, water and running rules are
//! untouched, and keys and pads still reach full speed as before.
//! The mapping is not from the mobile game (its stick code is not
//! recoverable): the dead zone and run threshold are ours.

/// The push under which the stick is still.
pub(super) const DEAD: f32 = 0.12;

/// The push (the share of the travel) from which the hunter runs.
pub(super) const RUN_AT: f32 = 0.92;

/// A share this small on one axis is none (a thumb's drift).
const AXIS_MIN: f32 = 0.04;

/// A share of the top speed on each axis, signed: forward and to the right
/// are positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Walk {
    pub fwd: f32,
    pub side: f32,
}

/// The walk for a stick at `w` = (right, forward), each -1..1: the push's
/// length gives the speed share, its direction splits it.
pub(super) fn walk(w: [f32; 2]) -> Walk {
    let m = w[0].hypot(w[1]);
    if m <= DEAD {
        return Walk::default();
    }
    let share = ((m - DEAD) / (RUN_AT - DEAD)).clamp(0.0, 1.0);
    let axis = |a: f32| {
        let s = a / m * share;
        if s.abs() < AXIS_MIN {
            0.0
        } else {
            s
        }
    };
    Walk {
        fwd: axis(w[1]),
        side: axis(w[0]),
    }
}

/// Whether the push runs.
pub(super) fn runs(w: [f32; 2]) -> bool {
    w[0].hypot(w[1]) >= RUN_AT
}

/// `speed` held to `share` of `top`, in whichever direction it goes; an
/// axis with no share is left to the engine's friction.
pub(super) fn limit(speed: f32, share: f32, top: f32) -> f32 {
    if share == 0.0 {
        return speed;
    }
    let cap = top * share.abs().min(1.0);
    speed.clamp(-cap, cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_zone_then_speed_grows_with_the_push() {
        assert_eq!(walk([0.0, 0.0]), Walk::default());
        assert_eq!(walk([0.0, DEAD]), Walk::default());
        let mut last = 0.0;
        for i in 1..=10 {
            let w = walk([0.0, DEAD + (RUN_AT - DEAD) * i as f32 / 10.0]);
            assert!(w.fwd > last, "{i}");
            last = w.fwd;
        }
        assert!(
            (last - 1.0).abs() < 1e-5,
            "full walking speed at the run push"
        );
        // Beyond it, no more walking speed.
        assert_eq!(walk([0.0, 1.0]).fwd, 1.0);
    }

    #[test]
    fn direction_splits_the_share_and_back_and_left_are_negative() {
        let w = walk([0.0, -0.6]);
        assert!(w.fwd < 0.0 && w.side == 0.0);
        let w = walk([-0.6, 0.0]);
        assert!(w.side < 0.0 && w.fwd == 0.0);
        let d = walk([0.5, 0.5]);
        assert!(d.fwd > 0.0 && (d.fwd - d.side).abs() < 1e-6);
        // Drift on the other axis is none.
        assert_eq!(walk([0.01, 0.9]).side, 0.0);
    }

    #[test]
    fn the_run_push_is_the_original_threshold() {
        assert!(!runs([0.0, 0.91]));
        assert!(runs([0.0, 0.92]));
        assert!(runs([0.7, 0.7]));
    }

    #[test]
    fn the_limit_holds_a_speed_to_its_share_either_way() {
        assert!((limit(0.3, 0.5, 0.3) - 0.15).abs() < 1e-6);
        assert!((limit(-0.7, -0.5, 0.7) + 0.35).abs() < 1e-6);
        assert_eq!(limit(0.1, 0.5, 0.3), 0.1, "slower is left alone");
        assert_eq!(limit(0.3, 0.0, 0.3), 0.3, "no share: friction's");
        assert_eq!(limit(0.7, 1.0, 0.7), 0.7, "full share, full speed");
    }
}
