//! The map's own weather in the script API's terms, and what the hunt
//! view draws of the weather a script made. Plain data in and out (the
//! API's types live in `c2-script` without its Lua runtime), so a
//! multiplayer session can fill the same values from the network without
//! the `lua` feature.

use c2_core::area::{Area, TimeOfDay};
use c2_core::game::Hunt;
use c2_core::H_SCALE;
use c2_script::{FogVolume, MapWeather, WaterInfo, WeatherDraw, WeatherValues};

use super::{map_water, with, Sky};

/// Where the hunt view's fog starts, a fraction of how far it draws, when
/// no view told it (`AreaView::FOG_START`).
const FOG_START: f32 = 0.6;

/// The map's own weather values, as the hunt view draws it without
/// scripts, and how far it draws.
fn map_values(hunt: &Hunt, area: &Area) -> (WeatherValues, f64) {
    let (far, fog_start) =
        with(|l| l.view).unwrap_or((hunt.opts.view_r.max(1) as f32 * 256.0, FOG_START));
    let far = f64::from(far);
    // The sky colour before the view's brightness, as the area gives it.
    let sky = area.sky_rgb().map(|c| f64::from(c.clamp(0, 255)) / 255.0);
    // C2RS has no sun colour of its own: its light by the time of day.
    let sun = match area.time {
        TimeOfDay::Dusk => [1.0, 0.85, 0.7],
        TimeOfDay::Day => [1.0, 1.0, 1.0],
        TimeOfDay::Night => [0.5, 0.55, 0.7],
    };
    // The creatures' shadows darken the ground to this (`dino::shadow`).
    let shadow = sun.map(|c| c * (1.0 - 96.0 / 255.0));
    let snow = hunt
        .effects
        .snow
        .as_ref()
        .map_or(0.0, |s| (f64::from(s.kind.dens) / 2048.0).clamp(0.0, 1.0));
    let values = WeatherValues {
        fog_start: far * f64::from(fog_start),
        fog_end: far,
        sky,
        sun,
        shadow,
        sky_plane: [1.0; 4],
        clouds_speed: 1.0,
        snow,
        ..Default::default()
    };
    (values, far)
}

/// The map's own weather.
pub(crate) fn map_weather(hunt: &Hunt, area: &Area) -> MapWeather {
    let (values, far) = map_values(hunt, area);
    let fogs = area
        .rsc
        .fogs
        .iter()
        .map(|f| FogVolume {
            altitude: f64::from(f.y_begin * H_SCALE),
            poisonous: f.mortal != 0,
        })
        .collect();
    let waters = area
        .rsc
        .waters
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let (color, opacity) = map_water(area, i).unwrap_or_default();
            WaterInfo {
                level: f64::from(w.level as f32 * H_SCALE),
                color: color.map(f64::from),
                opacity: f64::from(opacity),
            }
        })
        .collect();
    MapWeather {
        values,
        view_distance: far,
        fogs,
        waters,
    }
}

fn ratio(a: f64, b: f64) -> f32 {
    if b > 0.0 {
        (a / b) as f32
    } else {
        1.0
    }
}

/// What the hunt view draws: the weather scripts made, against the map's.
/// The fog volumes go to the hunt, whose poison check reads them each tick.
pub(crate) fn draw_weather(hunt: &mut Hunt, area: &Area, sky: Option<&WeatherDraw>) {
    hunt.fogs = sky.map(|d| {
        d.fogs
            .iter()
            .map(|f| (f.altitude as f32 / H_SCALE, f.poisonous))
            .collect()
    });
    let sky = sky.map(|d| {
        let map = map_values(hunt, area).0;
        let (v, m) = (&d.values, &map);
        Sky {
            fog: (v.fog_start as f32, v.fog_end as f32),
            clear_rgb: v.sky.map(|c| c as f32),
            sun: core::array::from_fn(|i| ratio(v.sun[i], m.sun[i])),
            shadow: core::array::from_fn(|i| ratio(v.shadow[i], m.shadow[i])),
            sky_plane: core::array::from_fn(|i| ratio(v.sky_plane[i], m.sky_plane[i])),
            clouds_speed: ratio(v.clouds_speed, m.clouds_speed),
            cover: v.cover as f32,
            rain: v.rain as f32,
            snow: v.snow as f32,
            flash: d.flash as f32,
            view_distance: d.view_distance.map(|v| v as f32),
            waters: d
                .waters
                .iter()
                .map(|w| (w.color.map(|c| c as f32), w.opacity as f32))
                .collect(),
        }
    });
    with(|l| l.sky = sky);
}
