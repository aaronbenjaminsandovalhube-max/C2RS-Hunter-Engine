//! Opt-in visual day cycle. Authored dawn is also used for dusk.
use crate::area::TimeOfDay;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

pub const HALF_CYCLE_MS: u32 = 30 * 60 * 1000;
const QUARTER_MS: u32 = HALF_CYCLE_MS / 2;
const CYCLE_MS: u32 = HALF_CYCLE_MS * 2;

#[derive(Debug, Clone, Copy)]
pub struct DayCycle {
    elapsed: u32,
    /// Held where it is: time played doesn't move it.
    held: bool,
}

/// RT MODE's sky: the sun's path is the circle a sun on the equinox draws
/// for an observer at this latitude (degrees). Its noon height is
/// `90 - LATITUDE_DEG` (55 degrees: the original day sun's), and it is on the
/// horizon exactly at the dusk and dawn stops of the cycle.
pub const LATITUDE_DEG: f32 = 35.0;

/// The horizontal direction the day sun leans towards (`TimeOfDay::Day`'s
/// offset, `(-1, -1)` on the ground plane); the sun sets towards the
/// perpendicular, and the moon, opposite the sun, rises there.
const NOON_LEAN: [f32; 2] = [
    -core::f32::consts::FRAC_1_SQRT_2,
    -core::f32::consts::FRAC_1_SQRT_2,
];

/// Starlight alone: the share of day light left at full night with no moon
/// above the horizon (the original's pitch black night keeps 0.12).
pub const STARLIGHT: f32 = 0.30;
/// What a moon straight overhead adds to [`STARLIGHT`].
pub const MOONLIGHT: f32 = 0.40;

/// The share of day light the night keeps, given the moon's height as the
/// y of its unit direction: starlight, and the moon's light by how high it
/// stands (none below the horizon).
pub fn night_floor(moon_y: f32) -> f32 {
    STARLIGHT + MOONLIGHT * moon_y.clamp(0.0, 1.0)
}

pub fn weights(time: TimeOfDay) -> [f32; 3] {
    let mut w = [0.0; 3];
    w[time as usize] = 1.0;
    w
}

impl DayCycle {
    pub fn new(start: TimeOfDay) -> Self {
        Self {
            elapsed: match start {
                TimeOfDay::Day => 0,
                TimeOfDay::Night => HALF_CYCLE_MS,
                TimeOfDay::Dusk => 3 * QUARTER_MS,
            },
            held: false,
        }
    }

    /// The cycle stopped at `at`'s stop: the same sun, moon and light every
    /// time, however long it is played (the benchmark's RT MODE clock).
    pub fn frozen(at: TimeOfDay) -> Self {
        Self {
            held: true,
            ..Self::new(at)
        }
    }

    /// Midnight that never ends (hardcore survival): full night, held.
    pub fn endless_night() -> Self {
        Self {
            held: true,
            ..Self::new(TimeOfDay::Night)
        }
    }

    /// Advance only by simulation time actually played, never wall time.
    pub fn advance(&mut self, ms: u32) {
        if self.held {
            return;
        }
        self.elapsed = ((u64::from(self.elapsed) + u64::from(ms)) % u64::from(CYCLE_MS)) as u32;
    }
    /// Night runs from the dusk stop to the dawn stop (half the cycle).
    pub fn is_night(self) -> bool {
        self.elapsed >= QUARTER_MS && self.elapsed < 3 * QUARTER_MS
    }

    /// The time of day the cycle is nearest to: the one whose light
    /// weighs most.
    pub fn period(self) -> TimeOfDay {
        let w = self.weights();
        if w[2] >= w[0] && w[2] >= w[1] {
            TimeOfDay::Night
        } else if w[1] >= w[0] {
            TimeOfDay::Day
        } else {
            TimeOfDay::Dusk
        }
    }

    pub fn weights(self) -> [f32; 3] {
        let phase = (self.elapsed / QUARTER_MS) as usize;
        let t = (self.elapsed % QUARTER_MS) as f32 / QUARTER_MS as f32;
        let t = t * t * (3.0 - 2.0 * t);
        let stops = [1, 0, 2, 0, 1];
        let mut w = [0.0; 3];
        w[stops[phase]] = 1.0 - t;
        w[stops[phase + 1]] = t;
        w
    }
    /// Where the cycle is as an angle: 0 at noon, a quarter turn at dusk.
    fn angle(self) -> f32 {
        core::f32::consts::TAU * self.elapsed as f32 / CYCLE_MS as f32
    }

    /// RT MODE: the unit direction towards the sun along its arc (y up).
    /// It is the day sun's direction at noon, on the horizon at the dusk and
    /// dawn stops, and straight below the noon sun at midnight.
    pub fn sun_dir(self) -> [f32; 3] {
        let (sin, cos) = self.angle().sin_cos();
        let (lat_sin, lat_cos) = LATITUDE_DEG.to_radians().sin_cos();
        let [lx, lz] = NOON_LEAN;
        // The sunset side is the lean's perpendicular.
        let (ex, ez) = (-lz, lx);
        [
            cos * lat_sin * lx + sin * ex,
            cos * lat_cos,
            cos * lat_sin * lz + sin * ez,
        ]
    }

    /// RT MODE: the moon, opposite the sun.
    pub fn moon_dir(self) -> [f32; 3] {
        self.sun_dir().map(|v| -v)
    }

    pub fn sun_pos(self) -> [f32; 3] {
        let w = self.weights();
        let positions = [
            TimeOfDay::Dusk.sun_pos(),
            TimeOfDay::Day.sun_pos(),
            TimeOfDay::Night.sun_pos(),
        ];
        core::array::from_fn(|k| (0..3).map(|i| positions[i][k] * w[i]).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_frozen_cycle_starts_at_its_stop_and_stays() {
        for start in [TimeOfDay::Day, TimeOfDay::Dusk, TimeOfDay::Night] {
            let mut c = DayCycle::frozen(start);
            assert_eq!(c.weights(), weights(start));
            let sun = c.sun_dir();
            c.advance(HALF_CYCLE_MS / 3);
            assert_eq!(c.weights(), weights(start));
            assert_eq!(c.sun_dir(), sun);
        }
    }
    #[test]
    fn starts_at_selection_and_completes_hour() {
        for start in [TimeOfDay::Day, TimeOfDay::Dusk, TimeOfDay::Night] {
            let mut c = DayCycle::new(start);
            assert_eq!(c.weights(), weights(start));
            c.advance(CYCLE_MS);
            assert_eq!(c.weights(), weights(start));
        }
    }
    #[test]
    fn endless_night_stays_full_night() {
        let mut c = DayCycle::endless_night();
        for _ in 0..10 {
            assert!(c.is_night());
            assert_eq!(c.weights(), weights(TimeOfDay::Night));
            c.advance(QUARTER_MS);
        }
        c.advance(u32::MAX);
        assert_eq!(c.weights(), weights(TimeOfDay::Night));
    }
    #[test]
    fn day_night_and_dawn_order() {
        let mut c = DayCycle::new(TimeOfDay::Day);
        c.advance(QUARTER_MS);
        assert_eq!(c.weights(), weights(TimeOfDay::Dusk));
        c.advance(QUARTER_MS);
        assert_eq!(c.weights(), weights(TimeOfDay::Night));
        c.advance(QUARTER_MS);
        assert_eq!(c.weights(), weights(TimeOfDay::Dusk));
        c.advance(QUARTER_MS);
        assert_eq!(c.weights(), weights(TimeOfDay::Day));
    }
    #[test]
    fn smooth_bounded_and_independent_of_tick_size() {
        let mut a = DayCycle::new(TimeOfDay::Night);
        let mut b = a;
        for _ in 0..1000 {
            a.advance(10);
        }
        b.advance(10000);
        assert_eq!(a.weights(), b.weights());
        for _ in 0..3600 {
            a.advance(1000);
            let w = a.weights();
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 0.00001);
            assert!(w.iter().all(|v| (0.0..=1.0).contains(v)));
        }
        a.advance(u32::MAX);
        assert!(a.weights().iter().all(|v| v.is_finite()));
    }
    #[test]
    fn area_blends_light_and_fog_without_changing_hunt_rules() {
        let mut area = crate::area::Area::flat(0);
        for (i, map) in area.map.light.iter_mut().enumerate() {
            map.fill([80, 160, 40][i]);
        }
        area.rsc.fade_rgb = [[80, 40, 20], [160, 180, 200], [20, 60, 80]];
        assert_eq!(area.light_at(0), 160.0);
        area.cycle = Some(DayCycle::new(TimeOfDay::Day));
        area.cycle.as_mut().unwrap().advance(QUARTER_MS / 2);
        assert_eq!(area.light_at(0), 120.0);
        assert_eq!(area.ground_light(512.0, 512.0), 120.0);
        assert_eq!(area.sky_rgb(), [120, 110, 110]);
        area.cycle
            .as_mut()
            .unwrap()
            .advance(HALF_CYCLE_MS - QUARTER_MS / 2);
        assert_eq!(area.light_at(0), 40.0);
        assert_eq!(area.sky_rgb(), [0, 60, 0]);
        assert_eq!(area.time, TimeOfDay::Day);
    }
    #[test]
    fn the_sun_arc_runs_noon_dusk_midnight_dawn() {
        let at = |t| DayCycle::new(t).sun_dir();
        let len = |d: [f32; 3]| d.iter().map(|v| v * v).sum::<f32>().sqrt();
        let day = TimeOfDay::Day.sun_pos();
        let n = len(day);
        let noon = at(TimeOfDay::Day);
        for k in 0..3 {
            assert!((noon[k] - day[k] / n).abs() < 0.07, "noon {noon:?}");
        }
        let mut c = DayCycle::new(TimeOfDay::Day);
        for quarter in 1..=4 {
            c.advance(QUARTER_MS);
            let d = c.sun_dir();
            assert!((len(d) - 1.0).abs() < 1e-4);
            let moon = c.moon_dir();
            assert!((d[1] + moon[1]).abs() < 1e-6, "the moon is opposite");
            match quarter {
                1 | 3 => assert!(d[1].abs() < 1e-4, "on the horizon at dusk and dawn: {d:?}"),
                2 => assert!(d[1] < -0.8 && moon[1] > 0.8, "midnight: {d:?}"),
                _ => assert!(d[1] > 0.8),
            }
        }
        // It sets on one side of the noon lean and rises on the other.
        let mut c = DayCycle::new(TimeOfDay::Day);
        c.advance(QUARTER_MS);
        let (set, rise) = (c.sun_dir(), at(TimeOfDay::Dusk));
        assert!(set[0] > 0.5 && set[2] < -0.5, "sets towards +x -z: {set:?}");
        assert!(rise[0] < -0.5 && rise[2] > 0.5, "rises at -x +z: {rise:?}");
    }

    #[test]
    fn the_night_floor_is_starlight_plus_the_moon_above_the_horizon() {
        assert_eq!(night_floor(-0.5), STARLIGHT);
        assert_eq!(night_floor(0.0), STARLIGHT);
        assert!((night_floor(1.0) - (STARLIGHT + MOONLIGHT)).abs() < 1e-6);
        assert!(night_floor(0.3) > night_floor(0.1));
        assert!(night_floor(2.0) <= STARLIGHT + MOONLIGHT);
    }

    #[test]
    fn night_bonus_interval_runs_from_dusk_to_dawn() {
        let mut c = DayCycle::new(TimeOfDay::Day);
        c.advance(QUARTER_MS - 1);
        assert!(!c.is_night());
        c.advance(1);
        assert!(c.is_night());
        c.advance(HALF_CYCLE_MS - 1);
        assert!(c.is_night());
        c.advance(1);
        assert!(!c.is_night());
        assert!(!DayCycle::new(TimeOfDay::Dusk).is_night());
        assert!(DayCycle::new(TimeOfDay::Night).is_night());
    }
}
