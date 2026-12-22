//! Dynamic weather zones (docs/DECISIONS.md, Overhauled graphics 6 and 7): each zone with
//! a weather rule ([`c2_formats::weather_zone`]) rolls once when the hunter
//! walks into it, and only after its cooldown. A won roll starts an event
//! whose duration is drawn within the rule's range; it fades in and out and
//! keeps running if the hunter leaves. Pure: the hunter's place, the elapsed
//! time and the dice come from the caller, so the rolls are testable.

use super::Layer;
use c2_formats::weather_zone::{Kind, WeatherRule};
use c2_formats::world::World;
use c2_formats::zone::Shape;

/// Seconds an event takes to fade in, and again to fade out.
pub const FADE: f32 = 6.0;

struct Event {
    left: f32,
    total: f32,
}

impl Event {
    /// 0..1: up over [`FADE`] from its start, down over it to its end.
    fn envelope(&self) -> f32 {
        ((self.total - self.left) / FADE)
            .min(self.left / FADE)
            .clamp(0.0, 1.0)
    }
}

struct ZoneRun {
    shape: Shape,
    rule: WeatherRule,
    inside: bool,
    /// Seconds until the zone may roll again.
    cooldown: f32,
    event: Option<Event>,
}

/// A map's weather zones, running.
pub struct Director {
    zones: Vec<ZoneRun>,
}

impl Director {
    pub fn new(zones: impl IntoIterator<Item = (Shape, WeatherRule)>) -> Self {
        Self {
            zones: zones
                .into_iter()
                .map(|(shape, rule)| ZoneRun {
                    shape,
                    rule,
                    inside: false,
                    cooldown: 0.0,
                    event: None,
                })
                .collect(),
        }
    }

    /// The zones with a weather rule on map `map` (`_WORLD.TXT`'s `area`
    /// name); none when it has none.
    pub fn from_world(world: &World, map: &str) -> Option<Self> {
        let area = world.area(map)?;
        let d = Self::new(
            area.zones
                .iter()
                .filter_map(|z| Some((z.shape.clone(), z.weather?))),
        );
        (!d.zones.is_empty()).then_some(d)
    }

    /// Advances `dt` seconds with the hunter at `at` (map cells, `[x, z]`).
    /// `roll` gives dice in 0..1.
    pub fn update(&mut self, at: [f32; 2], dt: f32, roll: &mut impl FnMut() -> f32) {
        for z in &mut self.zones {
            z.cooldown = (z.cooldown - dt).max(0.0);
            if let Some(e) = &mut z.event {
                e.left -= dt;
                if e.left <= 0.0 {
                    z.event = None;
                }
            }
            let inside = z.shape.contains(at[0], at[1]);
            let entered = inside && !z.inside;
            z.inside = inside;
            if !entered || z.cooldown > 0.0 || z.event.is_some() {
                continue;
            }
            z.cooldown = z.rule.cooldown;
            if roll() < z.rule.chance {
                let (lo, hi) = z.rule.duration;
                let total = (lo + roll().clamp(0.0, 1.0) * (hi - lo)).max(0.0);
                if total > 0.0 {
                    z.event = Some(Event { left: total, total });
                }
            }
        }
    }

    /// What the running events set, over `map`'s values: a channel with an
    /// event moves from the map's value toward the event's by its fade; the
    /// strongest event wins a channel. Channels with no event are `None`.
    pub fn layer(&self, map: Layer) -> Layer {
        let mut out = Layer::default();
        for z in &self.zones {
            let Some(e) = &z.event else { continue };
            let (slot, base) = match z.rule.kind {
                Kind::Fog => (&mut out.fog, map.fog),
                Kind::Rain => (&mut out.rain, map.rain),
                Kind::Dust => (&mut out.dust, map.dust),
            };
            let base = base.unwrap_or(0.0);
            let v = base + (z.rule.strength - base) * e.envelope();
            *slot = Some(slot.map_or(v, |s| s.max(v)));
        }
        out
    }

    /// Whether any event is running.
    #[cfg(test)]
    fn active(&self) -> bool {
        self.zones.iter().any(|z| z.event.is_some())
    }
}

/// A small, fast dice source for the director (not the game's: weather is
/// only looked at, so it never touches the simulation's random numbers).
pub struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self) -> f32 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let v = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(kind: Kind, chance: f32, cooldown: f32) -> WeatherRule {
        WeatherRule {
            kind,
            chance,
            cooldown,
            duration: (60.0, 120.0),
            strength: 0.8,
        }
    }

    fn zone() -> Shape {
        Shape::Circle {
            center: [100.0, 100.0],
            radius: 10.0,
        }
    }

    const IN: [f32; 2] = [100.0, 100.0];
    const OUT: [f32; 2] = [200.0, 200.0];

    /// Dice that give `values` in turn, then the last again.
    fn dice(values: &[f32]) -> impl FnMut() -> f32 + '_ {
        let mut i = 0;
        move || {
            let v = values[i.min(values.len() - 1)];
            i += 1;
            v
        }
    }

    #[test]
    fn a_roll_happens_on_entry_only() {
        let mut d = Director::new([(zone(), rule(Kind::Rain, 1.0, 0.0))]);
        let mut r = dice(&[0.0, 0.5]);
        d.update(OUT, 1.0, &mut r);
        assert!(!d.active());
        d.update(IN, 1.0, &mut r);
        assert!(d.active());
        // Staying in never rolls again: an ended event stays ended.
        d.update(IN, 500.0, &mut r);
        assert!(!d.active());
        d.update(IN, 1.0, &mut r);
        assert!(!d.active());
        // Out and back in rolls (no cooldown).
        d.update(OUT, 1.0, &mut r);
        d.update(IN, 1.0, &mut r);
        assert!(d.active());
    }

    #[test]
    fn a_lost_roll_starts_nothing_and_still_costs_the_cooldown() {
        let mut d = Director::new([(zone(), rule(Kind::Fog, 0.3, 100.0))]);
        d.update(IN, 1.0, &mut dice(&[0.9]));
        assert!(!d.active());
        // Re-entering inside the cooldown does not roll (a winning die is ignored).
        d.update(OUT, 10.0, &mut dice(&[0.0]));
        d.update(IN, 10.0, &mut dice(&[0.0, 0.5]));
        assert!(!d.active());
        // After it has run out, the next entry rolls.
        d.update(OUT, 100.0, &mut dice(&[0.0]));
        d.update(IN, 1.0, &mut dice(&[0.0, 0.5]));
        assert!(d.active());
    }

    #[test]
    fn the_duration_is_drawn_within_the_range_and_the_event_ends() {
        for (die, total) in [(0.0, 60.0), (0.5, 90.0), (1.0, 120.0)] {
            let mut d = Director::new([(zone(), rule(Kind::Dust, 1.0, 0.0))]);
            d.update(IN, 0.0, &mut dice(&[0.0, die]));
            d.update(OUT, total - 1.0, &mut dice(&[0.0]));
            assert!(d.active(), "ended before {total}");
            d.update(OUT, 2.0, &mut dice(&[0.0]));
            assert!(!d.active(), "still on after {total}");
        }
    }

    #[test]
    fn an_event_fades_in_and_out_from_the_maps_value() {
        let mut d = Director::new([(zone(), rule(Kind::Fog, 1.0, 0.0))]);
        d.update(IN, 0.0, &mut dice(&[0.0, 0.0]));
        let map = Layer::map();
        assert_eq!(d.layer(map).fog, Some(super::super::MAP_FOG));
        d.update(IN, FADE / 2.0, &mut dice(&[0.0]));
        let half = d.layer(map).fog.unwrap();
        assert!(half > super::super::MAP_FOG && half < 0.8, "{half}");
        d.update(IN, FADE, &mut dice(&[0.0]));
        assert!((d.layer(map).fog.unwrap() - 0.8).abs() < 1e-6);
        // Other channels stay the map's to set.
        assert_eq!((d.layer(map).rain, d.layer(map).dust), (None, None));
    }

    #[test]
    fn the_strongest_event_wins_a_channel() {
        let mut weak = rule(Kind::Rain, 1.0, 0.0);
        weak.strength = 0.3;
        let mut d = Director::new([(zone(), weak), (zone(), rule(Kind::Rain, 1.0, 0.0))]);
        d.update(IN, 0.0, &mut dice(&[0.0, 0.0]));
        d.update(IN, 30.0, &mut dice(&[0.0]));
        assert_eq!(d.layer(Layer::map()).rain, Some(0.8));
    }

    #[test]
    fn from_world_takes_only_the_zones_with_a_rule() {
        let w = World::parse(
            b"area area2\nzone a circle 10 10 5\nweather rain 1 0 10 20\nzone b circle 50 50 5\n",
        );
        assert_eq!(Director::from_world(&w, "area2").unwrap().zones.len(), 1);
        assert!(Director::from_world(&w, "area3").is_none());
    }

    #[test]
    fn the_dice_stay_in_range() {
        let mut d = Dice(0x9E37_79B9_7F4A_7C15);
        assert!((0..1000).map(|_| d.next()).all(|v| (0.0..1.0).contains(&v)));
    }
}
