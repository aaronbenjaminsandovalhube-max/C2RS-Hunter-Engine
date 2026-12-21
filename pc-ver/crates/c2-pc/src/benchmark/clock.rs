//! The benchmark's clock. Without RT MODE the day is the segment's time of
//! day as the game draws it, with no cycle. RT MODE's sky, sun and moon
//! arc, shadows and fog read a day cycle, so a run with RT MODE engaged gives
//! each segment a cycle frozen at the segment's time: the same light on
//! every run, never advancing during a segment.

use c2_core::area::TimeOfDay;
use c2_core::day_cycle::DayCycle;

use super::TIMES;

/// How a segment's time of day is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    /// No cycle: the time of day is the segment's, as the plain game draws it.
    Static,
    /// A cycle held at the stop of this time of day (RT MODE).
    Frozen(TimeOfDay),
}

impl Clock {
    /// The clock of a segment at `time`; `rt_engaged`: the hunt runs RT MODE's
    /// lighting.
    pub fn for_segment(rt_engaged: bool, time: TimeOfDay) -> Self {
        if rt_engaged {
            Clock::Frozen(time)
        } else {
            Clock::Static
        }
    }

    /// The held cycle to give the hunt, if any.
    pub fn cycle(self) -> Option<DayCycle> {
        match self {
            Clock::Static => None,
            Clock::Frozen(t) => Some(DayCycle::frozen(t)),
        }
    }

    /// For the report: "static" or "frozen at dawn".
    pub fn label(self) -> String {
        match self {
            Clock::Static => "static".into(),
            Clock::Frozen(t) => {
                let name = TIMES.iter().find(|(x, _)| *x == t).map_or("?", |(_, n)| n);
                format!("frozen at {name}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rt_off_keeps_the_plain_clock() {
        for (t, _) in TIMES {
            assert_eq!(Clock::for_segment(false, t), Clock::Static);
            assert!(Clock::Static.cycle().is_none());
        }
        assert_eq!(Clock::Static.label(), "static");
    }

    #[test]
    fn rt_on_freezes_at_each_segments_time() {
        let want = [
            (TimeOfDay::Day, "frozen at day"),
            (TimeOfDay::Dusk, "frozen at dawn"),
            (TimeOfDay::Night, "frozen at night"),
        ];
        for (t, label) in want {
            let c = Clock::for_segment(true, t);
            assert_eq!(c, Clock::Frozen(t));
            assert_eq!(c.label(), label);
            assert_eq!(c.cycle().unwrap().period(), t);
        }
    }

    #[test]
    fn the_frozen_clock_does_not_advance() {
        for (t, _) in TIMES {
            let mut c = Clock::Frozen(t).cycle().unwrap();
            let (sun, w, night) = (c.sun_dir(), c.weights(), c.is_night());
            for _ in 0..(25 * 60 * 60) {
                c.advance(16);
            }
            assert_eq!(c.sun_dir(), sun);
            assert_eq!(c.weights(), w);
            assert_eq!(c.is_night(), night);
        }
    }

    #[test]
    fn frozen_runs_start_from_the_same_light() {
        let a = Clock::Frozen(TimeOfDay::Dusk).cycle().unwrap();
        let b = Clock::Frozen(TimeOfDay::Dusk).cycle().unwrap();
        assert_eq!(a.sun_dir(), b.sun_dir());
        assert_eq!(a.moon_dir(), b.moon_dir());
    }
}
