//! The benchmark's hunts (`c2_core::bench_plan`'s scenes), set up and
//! stepped as an Old 3DS does (`c2-3ds/src/benchmark.rs` and `hunt.rs`), so
//! a scene's `state` checksum is the same on both consoles. None of this
//! console's menu settings apply. Nothing here touches the console, so
//! `c2-mods/tests/wiiu_benchmark.rs` runs it on the host.
use alloc::vec::Vec;
use c2_core::{
    area::{Area, TimeOfDay},
    bench_plan::{self as plan, Scene},
    dino::{self, predation::bench, Herd, PlaceOptions},
    effects::SprayCap,
    game::{GameEvent, Hunt, HuntInput, HuntOptions, Weapons},
    load,
    player::{Controls, Player},
    rng::MsRand,
};
use c2_formats::{bits::Bits, car::Car};

use crate::hunt_setup::{pcm, Loaded, FX_FILES};
use crate::install::{Install, Role};

/// The 3DS benchmark's hunt step, and steps per frame
/// (`plan::FRAME_SECS`).
pub const TICK_MS: i32 = 20;
pub const TICKS_PER_FRAME: u32 = 2;
/// The Old 3DS's simulation settings: how far animals notice the hunter
/// (`MOBILE_VIEW_R`), past what they are re-placed (its pack's view), and
/// how often far ones think.
const VIEW_R: i32 = 76;
const RENDER_R: i32 = 56;
const DISTANT_EVERY: u32 = 8;
const AFRAID_EVERY: u32 = 2;
/// Ambient animals, and so ambient species loaded.
const AMBIENTS: usize = 4;
const SPRAY_CAP: SprayCap = SprayCap {
    bursts: 60,
    rings: 64,
};

/// The hunted menu animals: the first three slots.
fn targets() -> Bits {
    let mut targets = Bits::NONE;
    for ai in 10..13 {
        targets.set(ai);
    }
    targets
}

/// The 3DS's seed for a hunt begun with `plan::SEED` (`next_seed`).
fn hunt_seed() -> u32 {
    plan::SEED.wrapping_mul(1_103_515_245).wrapping_add(12345)
}

/// An observer hunt by day for `scene`. Errors as `hunt_setup::load`'s.
pub fn load(install: &Install, scene: &Scene) -> Result<Loaded, i32> {
    let targets = targets();
    let area = load::area(&install.vfs, scene.area, TimeOfDay::Day).map_err(|_| -2)?;
    let rules = install
        .rules
        .hunt_with(scene.area, TimeOfDay::Day, targets, &[]);
    // The species the Old 3DS's memory plan loads for these picks: the
    // hunter, the targets, the first ambient species and the brachiosaur.
    let brach = |i: usize| {
        rules
            .res
            .characters
            .get(i)
            .is_some_and(|d| dino::DinoInfo::from_def(d).ai == dino::ai::BRACH)
    };
    let ambients: Vec<usize> = (0..rules.roles.len())
        .filter(|&i| rules.roles[i] == Role::Ambient && !brach(i))
        .take(AMBIENTS)
        .collect();
    let keep = |i: usize| match rules.roles.get(i) {
        Some(Role::Hunter) => true,
        Some(Role::Slot(k)) => targets.has(10 + k),
        Some(Role::Ambient) => brach(i) || ambients.contains(&i),
        _ => false,
    };
    let (mut species, cars) = load::species_with(&install.vfs, &rules.res, &keep);
    c2_core::game::price_species(&mut species, &install.rules.menu);

    let seed = hunt_seed();
    let room = c2_core::profile::new_player("Benchmark", 0, 0);
    let o = room.options;
    let mut rng = MsRand::new(seed);
    let cell = area
        .landings
        .get(seed as usize % area.landings.len().max(1))
        .copied()
        .ok_or(-11)?;
    let player = Player::new(&area, cell);
    let mut herd = Herd {
        species,
        skin_rng: Some(rng.fork(dino::variants::SKIN_STREAM)),
        ..Default::default()
    };
    herd.place(
        &area,
        (player.x, player.z),
        &mut rng,
        PlaceOptions {
            density: o.dens,
            opt_agres: o.agres,
            targets,
            max_ambient: Some(AMBIENTS as i32),
        },
    );
    let weapons = Weapons::new(Vec::new(), Vec::new(), Bits::NONE, false);
    let opts = HuntOptions {
        targets,
        radar: o.radar != 0,
        opt_agres: o.agres,
        opt_sens: o.sens,
        view_r: VIEW_R,
        render_r: RENDER_R,
        camo: o.camo != 0,
        scent: o.scent != 0,
        observer: true,
        blood: true,
        death_anim: false,
        map_holsters: false,
        rifle_sway: false,
        auto_chamber: true,
        afraid_every: AFRAID_EVERY,
        distant_every: DISTANT_EVERY,
        ..Default::default()
    };
    let mut hunt = Hunt::new(&area, player, herd, weapons, rng, opts, room);
    hunt.ship_anim_ms = load::ship_anim_ms(&install.vfs);
    hunt.effects.spray_cap = SPRAY_CAP;
    hunt.area_no = c2_formats::mee::area_of(scene.area).map_or(0, |n| n as i32);
    if let Some(n) = scene.crowd {
        let start = (hunt.player.x, hunt.player.z);
        let mut rng = MsRand::new(plan::SEED);
        bench::fill(&mut hunt.herd, &area, start, &mut rng, n);
        bench::gather(&mut hunt.herd, &area, start, &mut rng, plan::CROWD_CELLS);
    }
    let fx = FX_FILES
        .iter()
        .map(|f| pcm(install, &alloc::format!("HUNTDAT/SOUNDFX/{f}")))
        .collect();
    Ok(Loaded {
        area,
        hunt,
        cars,
        weapon_cars: Vec::new(),
        weapon_ids: Vec::new(),
        weapon_icons: Vec::new(),
        weapon_names: Vec::new(),
        muzzle: None,
        calls: Vec::new(),
        fx,
        tables: rules.tables,
        targets,
        roamers: Vec::new(),
    })
}

/// Frame `frame` of `scene`: the camera put on its path from `start` (the
/// landing spot), then the hunt run for one frame's game time with no
/// controls. `events` collects what the frame played.
pub fn step(
    hunt: &mut Hunt,
    area: &Area,
    cars: &[Option<&Car>],
    scene: &Scene,
    start: (f32, f32),
    frame: u32,
    events: &mut Vec<GameEvent>,
) {
    let (x, z, alpha) = plan::camera_at(scene.motion, start, frame);
    let y = area.land_height(x, z);
    let p = &mut hunt.player;
    (p.x, p.y, p.z, p.alpha, p.beta) = (x, y, z, alpha, 0.0);
    let input = HuntInput {
        controls: Controls {
            mouse_sens: 128.0,
            ..Controls::default()
        },
        ..Default::default()
    };
    for _ in 0..TICKS_PER_FRAME {
        hunt.tick(area, cars, &input, TICK_MS, events);
    }
}

/// Where the herd is, as the results' `state` column.
pub fn state(hunt: &Hunt) -> u32 {
    plan::fnv(
        hunt.herd
            .chars
            .iter()
            .flat_map(|c| c.pos.iter().map(|v| v.to_bits())),
    )
}
