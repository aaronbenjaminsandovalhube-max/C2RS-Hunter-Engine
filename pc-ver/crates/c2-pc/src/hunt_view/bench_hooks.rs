//! What the benchmark (`crate::benchmark`) needs from a hunt: a scripted
//! walk, a cast of animals placed by hand, and a few readings.

use super::*;
use c2_core::area::Area;
use c2_core::player::Player;

/// Rewrites a frame's input from the hunter's place (the scripted walk).
pub(crate) type Drive = Box<dyn FnMut(&mut HuntInput, &Player, &Area)>;

/// A living animal of the hunt, as the cast sees it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Seen {
    pub x: f32,
    pub z: f32,
    pub alive: bool,
}

/// One kind of animal the game can place.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kind {
    pub ctype: usize,
    pub ai: i32,
    pub mass: f32,
}

impl HuntView {
    /// The scripted walk (`None`: the player's own input again).
    pub(crate) fn bench_drive(&mut self, drive: Option<Drive>) {
        self.drive = drive;
    }

    pub(crate) fn bench_area(&self) -> &Area {
        self.view.area()
    }

    /// The hunter's x, z and the way he faces.
    pub(crate) fn bench_hunter(&self) -> (f32, f32, f32) {
        let p = &self.hunt.player;
        (p.x, p.z, p.alpha)
    }

    pub(crate) fn bench_dead(&self) -> bool {
        self.hunt.death.is_some()
    }

    /// The kinds the game can place (a model loaded).
    pub(crate) fn bench_kinds(&self) -> Vec<Kind> {
        let herd = &self.hunt.herd;
        (0..herd.species.len())
            .filter(|&i| !herd.species[i].ani_time.is_empty())
            .map(|ctype| Kind {
                ctype,
                ai: herd.species[ctype].info.ai,
                mass: herd.species[ctype].info.mass,
            })
            .collect()
    }

    /// Every animal now, to find the cast among.
    pub(crate) fn bench_animals(&self) -> Vec<Seen> {
        self.hunt
            .herd
            .chars
            .iter()
            .map(|c| Seen {
                x: c.pos[0],
                z: c.pos[2],
                alive: c.health > 0,
            })
            .collect()
    }

    /// Takes the animals the hunt placed out: the cast is the whole herd.
    pub(crate) fn bench_clear_herd(&mut self) {
        self.hunt.herd.chars.clear();
        self.hunt.herd.packs.clear();
    }

    pub(crate) fn bench_cast(&mut self, ctype: usize, at: [f32; 2]) -> Option<usize> {
        self.hunt.cast_at(self.view.area(), ctype, at)
    }

    pub(crate) fn bench_recast(&mut self, index: usize, at: [f32; 2]) -> bool {
        self.hunt.recast_to(self.view.area(), index, at)
    }

    /// The options a run is measured with, for the report.
    pub(crate) fn bench_options(
        &self,
    ) -> (&c2_formats::sav::Options, &crate::settings::PcSettings) {
        (&self.hunt.room.options, &self.setup.pc)
    }

    /// RT MODE's tier when this hunt runs its lighting (the setting on, on a
    /// backend that allows it).
    pub(crate) fn bench_rt_tier(&self) -> Option<crate::rt::Tier> {
        self.view.rt_sky.then_some(self.view.rt_tier)
    }

    /// Gives the hunt the clock RT MODE's sky reads, as a dynamic-time hunt
    /// has it (`load`), but held where it was set.
    pub(crate) fn bench_set_clock(&mut self, clock: c2_core::day_cycle::DayCycle) {
        self.view.area.cycle = Some(clock);
        self.view.night_vision = Some(false);
    }
}
