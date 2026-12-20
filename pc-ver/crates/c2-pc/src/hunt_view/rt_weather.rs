//! RT MODE's dynamic weather in a hunt (`crate::rt_weather`): the map's
//! weather zones, run against the hunter's place, and the resolved look
//! handed to the view's composite.

use super::HuntView;
use crate::rt_weather::{self, zones::Dice, zones::Director, Layer};
use std::path::Path;

/// The map's weather zones and their dice; built only with RT MODE on.
pub(super) struct Weather {
    director: Option<Director>,
    dice: Dice,
}

impl Weather {
    /// `map`: the hunt's map file (`HUNTDAT/AREAS/AREA3.MAP`).
    pub(super) fn new(map: &Path, rt: bool) -> Self {
        let director = rt.then(|| zones(map)).flatten();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64)
            | 1;
        Self {
            director,
            dice: Dice(seed),
        }
    }
}

fn zones(map: &Path) -> Option<Director> {
    let huntdat = map.parent()?.parent()?;
    let file = crate::area_view::find_file(
        huntdat,
        c2_formats::world::PATH.trim_start_matches("HUNTDAT/"),
    )?;
    let world = c2_formats::world::World::parse(&std::fs::read(file).ok()?);
    let stem = map.file_stem()?.to_string_lossy();
    let d = Director::from_world(&world, &stem)?;
    tracing::info!(area = %stem, "weather zones on");
    Some(d)
}

impl HuntView {
    /// Runs the weather zones for `dt` and sets the view's fog, rain and
    /// dust. Does nothing without RT MODE's sky.
    pub(super) fn update_rt_weather(&mut self, dt: f32) {
        if !self.view.rt_sky {
            return;
        }
        let script = Layer::script(crate::look::with(|l| l.sky.is_some()));
        let p = &self.hunt.player;
        let at = [p.x / c2_core::CELL, p.z / c2_core::CELL];
        let w = &mut self.weather;
        let event = match &mut w.director {
            Some(d) => {
                let dice = &mut w.dice;
                d.update(at, dt, &mut || dice.next());
                d.layer(Layer::map())
            }
            None => Layer::default(),
        };
        self.view.rt_weather = rt_weather::resolve(script, event, Layer::map());
    }
}
