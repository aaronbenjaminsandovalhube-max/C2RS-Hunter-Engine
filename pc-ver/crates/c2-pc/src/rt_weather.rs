//! RT MODE's weather: what the composite draws of fog, rain and dust
//! (`render::RtLook`) and where each value comes from. Priority per channel
//! (docs/DECISIONS.md, Overhauled graphics 5): a script's weather first, then a dynamic
//! weather event ([`zones`]), then the map's own.

pub mod zones;

pub use crate::render::rt_look::MAP_FOG;

/// One source's say on each channel; `None`: it does not set that channel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layer {
    pub fog: Option<f32>,
    pub rain: Option<f32>,
    pub dust: Option<f32>,
}

impl Layer {
    /// Every channel at `v`.
    pub fn all(v: f32) -> Self {
        Self {
            fog: Some(v),
            rain: Some(v),
            dust: Some(v),
        }
    }

    /// The map's own weather: a light fog drift, no rain, no dust.
    pub fn map() -> Self {
        Self {
            fog: Some(MAP_FOG),
            rain: Some(0.0),
            dust: Some(0.0),
        }
    }

    /// A script's weather: while a script's sky is on it owns every channel
    /// (RT MODE draws none of its own), else it sets none.
    pub fn script(sky_on: bool) -> Self {
        if sky_on {
            Self::all(0.0)
        } else {
            Self::default()
        }
    }
}

/// The values to draw, `(fog, rain, dust)`: each channel from the first of
/// `script`, `event`, `map` that sets it, 0 when none does.
pub fn resolve(script: Layer, event: Layer, map: Layer) -> (f32, f32, f32) {
    let pick = |s: Option<f32>, e: Option<f32>, m: Option<f32>| {
        s.or(e).or(m).unwrap_or(0.0).clamp(0.0, 1.0)
    };
    (
        pick(script.fog, event.fog, map.fog),
        pick(script.rain, event.rain, map.rain),
        pick(script.dust, event.dust, map.dust),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_beats_an_event_beats_the_map() {
        let event = Layer {
            rain: Some(0.8),
            fog: Some(0.6),
            ..Default::default()
        };
        // No script: the event's channels win, the map fills the rest.
        assert_eq!(
            resolve(Layer::script(false), event, Layer::map()),
            (0.6, 0.8, 0.0)
        );
        // A script's sky owns everything: no event, no map drift.
        assert_eq!(
            resolve(Layer::script(true), event, Layer::map()),
            (0.0, 0.0, 0.0)
        );
        // A script that sets only rain leaves the event's fog.
        let rain_only = Layer {
            rain: Some(0.1),
            ..Default::default()
        };
        assert_eq!(resolve(rain_only, event, Layer::map()), (0.6, 0.1, 0.0));
        // Nothing set: the map's drift.
        assert_eq!(
            resolve(Layer::default(), Layer::default(), Layer::map()),
            (MAP_FOG, 0.0, 0.0)
        );
    }
}
