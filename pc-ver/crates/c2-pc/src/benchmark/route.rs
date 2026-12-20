//! The scripted walk: a short out-and-back route from the landing over dry
//! ground, and the controls that follow it. The hunter's own movement and
//! collision do the rest, so the cost includes normal walking.

use c2_core::game::HuntInput;
use c2_core::player::{Controls, Player};

/// Where the hunter is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pose {
    pub x: f32,
    pub z: f32,
    pub alpha: f32,
    pub time_ms: u32,
}

impl From<&Player> for Pose {
    fn from(p: &Player) -> Self {
        Pose {
            x: p.x,
            z: p.z,
            alpha: p.alpha,
            time_ms: p.time_ms,
        }
    }
}
use c2_core::CELL;

/// Directions tried from the landing.
const RAYS: usize = 16;
/// The longest leg, in cells.
const MAX_LEG: f32 = 70.0;
/// Closer than this to a waypoint, the next one is the target.
const ARRIVE: f32 = 3.0 * CELL;
/// The turn a heading error may keep before the hunter turns, in radians.
const DEAD_ZONE: f32 = 0.04;
/// Moving less than this in `STUCK_MS` skips to the next waypoint.
const STUCK_DIST: f32 = 0.5 * CELL;
const STUCK_MS: u32 = 1500;

/// The waypoints of an out-and-back walk from `start` along the longest
/// run of ground `walkable` allows (sampled every half cell).
pub fn plan(start: (f32, f32), walkable: &dyn Fn(f32, f32) -> bool) -> Vec<(f32, f32)> {
    let dir = |k: usize| {
        let a = k as f32 * std::f32::consts::TAU / RAYS as f32;
        (a.sin(), -a.cos())
    };
    let run = |k: usize| {
        let (dx, dz) = dir(k);
        let mut d = 0.0;
        while d < MAX_LEG * CELL && walkable(start.0 + dx * (d + 128.0), start.1 + dz * (d + 128.0))
        {
            d += 128.0;
        }
        d
    };
    let (best, len) = (0..RAYS)
        .map(|k| (k, run(k)))
        .fold((0, -1.0), |b, c| if c.1 > b.1 { c } else { b });
    let (dx, dz) = dir(best);
    let far = (len * 0.9).max(0.0);
    vec![(start.0 + dx * far, start.1 + dz * far), start]
}

/// The turn (-1 left, 0, 1 right) and whether to walk, to reach `target`
/// from `at` facing `alpha`. Forward is (sin alpha, -cos alpha).
pub fn steer(alpha: f32, at: (f32, f32), target: (f32, f32)) -> (i8, bool) {
    let want = (target.0 - at.0).atan2(-(target.1 - at.1));
    let tau = std::f32::consts::TAU;
    let diff = (want - alpha + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI;
    let turn = if diff > DEAD_ZONE {
        1
    } else if diff < -DEAD_ZONE {
        -1
    } else {
        0
    };
    (turn, diff.abs() < 0.8)
}

/// Follows `points` round and round.
pub struct Walker {
    points: Vec<(f32, f32)>,
    next: usize,
    checked: (u32, f32, f32),
    /// Frames since the last check, and how many of them walked ahead.
    frames: (u32, u32),
    last: Option<(f32, f32)>,
    /// Waypoints skipped because the hunter could not get on.
    pub stuck: u32,
    /// Ground covered, in cells.
    pub walked: f32,
}

impl Walker {
    pub fn new(points: Vec<(f32, f32)>) -> Self {
        Walker {
            points,
            next: 0,
            checked: (0, f32::NAN, f32::NAN),
            frames: (0, 0),
            last: None,
            stuck: 0,
            walked: 0.0,
        }
    }

    /// Sets the frame's controls from where the hunter is.
    pub fn drive(&mut self, hin: &mut HuntInput, p: Pose) {
        if self.points.is_empty() {
            return;
        }
        let at = (p.x, p.z);
        let target = self.points[self.next % self.points.len()];
        if (target.0 - at.0).hypot(target.1 - at.1) < ARRIVE {
            self.next += 1;
        }
        if let Some(l) = self.last {
            self.walked += (at.0 - l.0).hypot(at.1 - l.1) / CELL;
        }
        self.last = Some(at);
        // Standing still while turning is not being stuck: only a walk that
        // was mostly asked for and got nowhere skips the waypoint.
        if p.time_ms.wrapping_sub(self.checked.0) >= STUCK_MS {
            let moved = (p.x - self.checked.1).hypot(p.z - self.checked.2);
            let walking = self.frames.0 > 0 && self.frames.1 * 10 >= self.frames.0 * 8;
            if self.checked.1.is_finite() && moved < STUCK_DIST && walking {
                self.next += 1;
                self.stuck += 1;
            }
            self.checked = (p.time_ms, p.x, p.z);
            self.frames = (0, 0);
        }
        let target = self.points[self.next % self.points.len()];
        let (turn, forward) = steer(p.alpha, at, target);
        self.frames.0 += 1;
        self.frames.1 += u32::from(forward);
        hin.controls = Controls {
            forward,
            turn_left: turn < 0,
            turn_right: turn > 0,
            mouse_sens: hin.controls.mouse_sens,
            ..Controls::default()
        };
        hin.fire = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_route_takes_the_longest_dry_run_and_comes_back() {
        // Dry only to the east of x = 0 and within 40 cells of the start.
        let dry = |x: f32, z: f32| {
            x > 100.0 * CELL && x < 140.0 * CELL && (z - 50.0 * CELL).abs() < 2.0 * CELL
        };
        let r = plan((100.0 * CELL + 1.0, 50.0 * CELL), &dry);
        assert_eq!(r.len(), 2);
        assert!(r[0].0 > 130.0 * CELL, "out to the far end: {:?}", r[0]);
        assert_eq!(r[1], (100.0 * CELL + 1.0, 50.0 * CELL));
    }

    #[test]
    fn every_waypoint_is_on_ground_the_ray_found_dry() {
        let dry = |x: f32, z: f32| (x - 200.0 * CELL).hypot(z - 200.0 * CELL) < 30.0 * CELL;
        let start = (200.0 * CELL, 200.0 * CELL);
        for (x, z) in plan(start, &dry) {
            assert!(dry(x, z));
        }
    }

    #[test]
    fn steering_turns_toward_the_target() {
        // Facing north (alpha 0 is -z); a target east is to the right.
        assert_eq!(steer(0.0, (0.0, 0.0), (1000.0, 0.0)).0, 1);
        assert_eq!(steer(0.0, (0.0, 0.0), (-1000.0, 0.0)).0, -1);
        assert_eq!(steer(0.0, (0.0, 0.0), (0.0, -1000.0)), (0, true));
        // Turned away: turn first, do not walk.
        assert!(!steer(0.0, (0.0, 0.0), (0.0, 1000.0)).1);
        // The short way round the wrap.
        assert_eq!(steer(6.2, (0.0, 0.0), (100.0, -1000.0)).0, 1);
    }

    #[test]
    fn a_hunter_that_cannot_get_on_skips_the_waypoint() {
        let mut w = Walker::new(vec![(0.0, -50_000.0), (50_000.0, 0.0)]);
        let mut p = Pose::default();
        let mut hin = HuntInput::default();
        for t in 0..8u32 {
            p.time_ms = t * 500;
            p.alpha = 0.0;
            w.drive(&mut hin, p);
        }
        assert!(w.stuck >= 1);
    }

    #[test]
    fn turning_in_place_is_not_being_stuck() {
        let mut w = Walker::new(vec![(0.0, 50_000.0), (0.0, -50_000.0)]);
        let mut p = Pose::default();
        let mut hin = HuntInput::default();
        // Facing away from the first target: the hunter only turns.
        for t in 0..20u32 {
            p.time_ms = t * 250;
            w.drive(&mut hin, p);
        }
        assert_eq!(w.stuck, 0);
    }

    #[test]
    fn the_walk_sets_only_walking_controls() {
        let mut w = Walker::new(vec![(0.0, -50_000.0)]);
        let mut hin = HuntInput {
            fire: true,
            ..HuntInput::default()
        };
        w.drive(&mut hin, Pose::default());
        assert!(!hin.fire);
        assert!(!hin.controls.backward && !hin.controls.jump);
    }
}
