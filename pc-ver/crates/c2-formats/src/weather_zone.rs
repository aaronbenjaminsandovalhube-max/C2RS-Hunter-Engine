//! Weather zones (RT MODE, not in the original game): a `weather` line after
//! a `_WORLD.TXT` zone ([`crate::world`]) makes entering that zone able to
//! start a weather event.
//!
//! ```text
//! zone marsh circle 512 300.5 40
//! weather fog 0.5 300 60 180 0.8
//!         kind chance cooldown min max [strength]
//! ```
//!
//! `chance` is the odds (0..1) of an event on each entry, `cooldown` the
//! seconds before the zone rolls again, `min` and `max` the event's duration
//! in seconds, `strength` how strongly it shows (0..1, default 1). The rules
//! of what happens at run time are in `c2-pc`'s `rt_weather`.

use alloc::{format, string::String};

/// What the weather event is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fog,
    Rain,
    Dust,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Fog, Kind::Rain, Kind::Dust];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Fog => "fog",
            Kind::Rain => "rain",
            Kind::Dust => "dust",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|k| k.name().eq_ignore_ascii_case(s))
    }
}

/// Longest cooldown or duration accepted, seconds.
pub const MAX_SECONDS: f32 = 3600.0;

/// One zone's weather rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherRule {
    pub kind: Kind,
    /// Odds of an event on each entry, 0..1.
    pub chance: f32,
    /// Seconds after a roll before the zone rolls again.
    pub cooldown: f32,
    /// The event's duration, seconds: least and most.
    pub duration: (f32, f32),
    /// How strongly it shows, 0..1.
    pub strength: f32,
}

impl WeatherRule {
    /// Reads the rest of a `weather` line; none when it is unusable.
    pub fn parse(rest: &str) -> Option<Self> {
        let mut w = rest.split_whitespace();
        let kind = Kind::parse(w.next()?)?;
        let mut num = |lo: f32, hi: f32| -> Option<f32> {
            let v: f32 = w.next()?.parse().ok()?;
            v.is_finite().then(|| v.clamp(lo, hi))
        };
        let chance = num(0.0, 1.0)?;
        let cooldown = num(0.0, MAX_SECONDS)?;
        let (min, max) = (num(0.0, MAX_SECONDS)?, num(0.0, MAX_SECONDS)?);
        let strength = num(0.0, 1.0).unwrap_or(1.0);
        Some(Self {
            kind,
            chance,
            cooldown,
            duration: (min.min(max), min.max(max)),
            strength,
        })
    }

    pub(crate) fn write(&self, s: &mut String) {
        s.push_str(&format!(
            "weather {} {} {} {} {} {}\n",
            self.kind.name(),
            self.chance,
            self.cooldown,
            self.duration.0,
            self.duration.1,
            self.strength
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_round_trips_and_bad_ones_are_skipped() {
        let r = WeatherRule::parse("Fog 0.5 300 180 60 0.8").unwrap();
        assert_eq!(r.kind, Kind::Fog);
        assert_eq!(r.duration, (60.0, 180.0));
        let mut s = String::new();
        r.write(&mut s);
        let back = WeatherRule::parse(s.trim_start_matches("weather ")).unwrap();
        assert_eq!(back, r);
        assert_eq!(WeatherRule::parse("rain 2 0 1 2").unwrap().chance, 1.0);
        assert_eq!(WeatherRule::parse("dust 1 0 1 2").unwrap().strength, 1.0);
        assert!(WeatherRule::parse("snow 1 0 1 2").is_none());
        assert!(WeatherRule::parse("rain 1 0 1").is_none());
        assert!(WeatherRule::parse("rain nan 0 1 2").is_none());
    }
}
