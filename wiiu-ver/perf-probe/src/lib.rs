#![no_std]
// `clippy.toml`: pictures are read with the consoles' ceiling.
#![deny(clippy::disallowed_methods)]
extern crate alloc;
mod bench_scene;
mod benchmark;
mod debrief;
mod dhc_look;
mod from_pc;
mod hunt_end_ffi;
mod hunt_setup;
mod install;
mod menu;
mod mission_hud;
mod overlay;
mod pick_mask;
mod sd_disk;
mod shadows;
mod static_scene;
mod ui;
use alloc::{boxed::Box, vec::Vec};
use c2_core::{
    area::Area,
    dino,
    game::{GameEvent, Hunt, HuntInput},
    model::PreparedModel,
    player::Controls,
};
use core::alloc::{GlobalAlloc, Layout};
use core::panic::PanicInfo;
use static_scene::{visible_sphere, SceneryCandidates, TerrainCache};
const CACHE_CHUNK_CELLS: usize = 8;
const CACHE_CHUNKS_PER_SIDE: usize = 1024 / CACHE_CHUNK_CELLS;
const CACHE_LIMIT: usize = 32 * 1024 * 1024;
struct CachedGeometry {
    positions: Vec<[f32; 4]>,
    attrs: Vec<[f32; 4]>,
}
struct SceneryChunk {
    objects: Vec<Option<CachedGeometry>>,
    bytes: usize,
    last_used: u64,
}
impl SceneryChunk {
    fn new() -> Self {
        Self {
            objects: (0..64).map(|_| None).collect(),
            bytes: 0,
            last_used: 0,
        }
    }
}
extern "C" {
    fn c2_move_alloc(size: usize, align: usize) -> *mut u8;
    fn c2_move_free(ptr: *mut u8);
    fn c2_move_panic(message: *const u8) -> !;
    fn c2_hunt_stage(stage: u32);
    fn c2_hunt_values(toggle: u32, hidden: u32, underwater: u32, health: i32, active: u32);
    fn c2_play_sound(kind: u32, slot: u32, owner: i32, left: f32, right: f32);
    fn c2_set_ambient(zone: i32, gain: f32);
    fn c2_stop_animal(index: u32);
    fn c2_sd_size(path: *const u8, len: usize) -> i64;
    fn c2_checkpoint(message: *const u8, len: usize);
    fn c2_sd_load(path: *const u8, len: usize, out: *mut u8, capacity: u32) -> i32;
}
/// The install's files on the SD card, through C (`c2_sd_*` in main.c, in
/// the app's folder), by the cooker's index; names are upper case there.
struct SdBackend {
    files: Vec<alloc::string::String>,
}
impl c2_vfs::Backend for SdBackend {
    fn files(&self) -> Vec<alloc::string::String> {
        self.files.clone()
    }
    fn read(&self, path: &str) -> Result<Vec<u8>, c2_vfs::VfsError> {
        let upper = path.replace('\\', "/").to_ascii_uppercase();
        let missing = || c2_vfs::VfsError::NotFound { path: path.into() };
        let size = unsafe { c2_sd_size(upper.as_ptr(), upper.len()) };
        let len = u32::try_from(size).map_err(|_| missing())?;
        let mut data = alloc::vec![0u8; len as usize];
        if unsafe { c2_sd_load(upper.as_ptr(), upper.len(), data.as_mut_ptr(), len) } != 0 {
            return Err(missing());
        }
        Ok(data)
    }
}
fn sd_read(path: &str) -> Option<Vec<u8>> {
    c2_vfs::Backend::read(&SdBackend { files: Vec::new() }, path).ok()
}
fn first_tick_state(toggle: u32, hidden: u32, underwater: u32, health: i32, active: u32) {
    unsafe {
        c2_hunt_values(toggle, hidden, underwater, health, active);
    }
}
// The hunt profiler invokes this at the start and after each tick section.
// Only enabled for the first tick so a failed update leaves a log breadcrumb.
static mut HUNT_STAGE: u32 = 0;
fn first_tick_clock() -> f64 {
    unsafe {
        HUNT_STAGE += 1;
        c2_hunt_stage(HUNT_STAGE);
    }
    0.0
}
struct Allocator;
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        c2_move_alloc(layout.size(), layout.align())
    }
    unsafe fn dealloc(&self, ptr: *mut u8, _: Layout) {
        c2_move_free(ptr)
    }
}
#[cfg(not(test))]
#[global_allocator]
static ALLOCATOR: Allocator = Allocator;
struct Simulation {
    area: Area,
    terrain_cache: TerrainCache,
    scenery_candidates: SceneryCandidates,
    resident_scenery: static_scene::ResidentScenery,
    resident_terrain: static_scene::ResidentTerrain,
    terrain_written: Vec<static_scene::DrawRange>,
    scenery_written: Vec<static_scene::DrawRange>,
    choice: hunt_setup::HuntChoice,
    models: Vec<PreparedModel>,
    model_uvs: Vec<Vec<[[f32; 2]; 3]>>,
    object_lights: Vec<f32>,
    cycle: Option<c2_core::day_cycle::DayCycle>,
    daylight_mean: [f32; 3],
    night_vision: bool,
    flashlight: bool,
    model_radii: Vec<f32>,
    transformed: Vec<[f32; 4]>,
    chunks: Vec<Option<SceneryChunk>>,
    cache_bytes: usize,
    cache_clock: u64,
    hunt: Hunt,
    events: Vec<GameEvent>,
    sprint: bool,
    crouch: bool,
    first_tick_done: bool,
    death_ms: u32,
    /// Per character (`_RES.TXT` order): its model, if loaded.
    cars: Vec<Option<c2_formats::car::Car>>,
    /// The carried weapons: view models, `_RES.TXT` numbers, pictures.
    weapon_cars: Vec<c2_formats::car::Car>,
    weapon_ids: Vec<usize>,
    weapon_icons: Vec<Option<c2_formats::tga::Picture>>,
    weapon_names: Vec<alloc::string::String>,
    /// The muzzle flash's model (`MUZZ4.CAR`) and its actor-atlas slot.
    muzzle: Option<(c2_formats::car::Car, usize)>,
    /// The actor atlas's models (256x256 slots) and their radii; which
    /// slot each character and carried weapon has.
    actor_models: Vec<PreparedModel>,
    actor_radii: Vec<f32>,
    char_slot: Vec<Option<usize>>,
    /// Setting "Show shadows".
    shadows: bool,
    weapon_slot: Vec<usize>,
    calls: Vec<hunt_setup::Call>,
    fx_sounds: Vec<Vec<u8>>,
    /// For a restart: the dialect's tables, the targets and roamers.
    tables: Option<c2_formats::mee::Tables>,
    targets: c2_formats::bits::Bits,
    roamers: Vec<install::Roam>,
    /// The kill notice and messages over the world, and what is drawn.
    notice: overlay::Notice,
    overlay: overlay::Overlay,
    /// The trophy room's question waiting for A / B.
    ask: Option<overlay::Ask>,
    /// The trophies as saved (this port's numbering): a restart after dying
    /// starts from them.
    saved_room: c2_formats::sav::Save,
    /// The mission this hunt plays (a restart plays it again).
    mission: Option<c2_core::game::MissionPlan>,
    /// Y at the exit prompt.
    restart: bool,
    /// The view model's last vertex on screen (NDC), where the scope's
    /// cross-hairs go (`DrawOpticCross`); set as the gun is posed.
    aim: core::cell::Cell<Option<[f32; 2]>>,
    /// The install has the phone's scope mask (`overlay::SCOPE_FILE`).
    scope_mask: bool,
    /// The DHC OS screens (`None`: the look is off, and the hunt has the
    /// exit prompt, the death page and its own ending).
    debrief: Option<debrief::Debrief>,
    /// The GamePad's mission status screen and button (`mission_hud.rs`).
    mission_hud: mission_hud::MissionHud,
}

/// Input bits beyond the movement ones (main.c): the exit prompt (PLUS) and
/// its answers (A / B while a question shows), and the trophy room's buttons.
const ESCAPE: u32 = 1 << 13;
const YES: u32 = 1 << 14;
const NO: u32 = 1 << 15;
const TROPHY_PREV: u32 = 1 << 20;
const TROPHY_NEXT: u32 = 1 << 21;
const TROPHY_REMOVE: u32 = 1 << 22;
const TROPHY_LOCK: u32 = 1 << 23;
/// Y at the exit prompt: start this hunt over, unsaved.
const RESTART: u32 = 1 << 24;
const PAUSE: u32 = 1 << 25;
/// D-pad Left: multi ammo's ammo switch; in advanced observer mode, fly.
/// Y in advanced observer mode: stop or start time (menu.h `IN_*`).
const AMMO_SWITCH: u32 = 1 << 16;
const TIME_STOP: u32 = 1 << 17;
/// A tap on the GamePad's weapon strip: switch the gun's firing mode.
const MODE_SWITCH: u32 = 1 << 19;

/// Sound kinds for `c2_play_sound` / `c2_sound_clip` (slots within each):
/// effects (steps 0-5, underwater 6, the hunter's screams 7-10), calls
/// (call n's answers at 3n..3n+2), the area's random sounds and ambient
/// loops, the carried weapons (`KIND_WEAPON` + slot), then the characters
/// (`KIND_CHAR` + `_RES.TXT` number).
const KIND_FX: u32 = 0;
const KIND_CALL: u32 = 1;
const KIND_RANDOM: u32 = 2;
const KIND_AMBIENT: u32 = 3;
const KIND_WEAPON: u32 = 4;
const KIND_CHAR: u32 = KIND_WEAPON + install::MAX_WEAPONS as u32;
/// Tapped call (index + 1) in `c2_move_tick`'s flags.
const CALL_SHIFT: u32 = 26;
// ABI contract with `ffi_layout.h` (tests/ffi_layout_test.c asserts the same
// table), checked by any build, including a host `cargo check`.
macro_rules! ffi_offsets {
    ($t:ident, $size:expr, $($f:ident = $o:expr),*) => {
        const _: () = assert!(core::mem::size_of::<$t>() == $size);
        $(const _: () = assert!(core::mem::offset_of!($t, $f) == $o);)*
    };
}
ffi_offsets!(
    Snapshot,
    28,
    x = 0,
    y = 4,
    z = 8,
    yaw_milli = 12,
    speed_milli = 16,
    sprint = 20,
    crouch = 24
);
ffi_offsets!(
    HudState,
    40,
    ammo = 0,
    weapon_ready = 4,
    call = 8,
    weapon = 12,
    kills = 16,
    prompt = 20,
    lethal = 24,
    tranq = 28,
    darts = 32,
    mode = 36
);
ffi_offsets!(RadarBlip, 12, x = 0, z = 4, rgba = 8);
#[repr(C)]
pub struct Snapshot {
    x: i32,
    y: i32,
    z: i32,
    yaw_milli: i32,
    speed_milli: i32,
    sprint: u32,
    crouch: u32,
}
#[repr(C)]
pub struct HudState {
    ammo: i32,
    weapon_ready: u32,
    call: i32,
    weapon: i32,
    kills: u32,
    prompt: u32,
    /// Multi ammo: the lethal and tranquilizer rounds, and which is loaded
    /// (1 darts); `lethal` -1 otherwise.
    lethal: i32,
    tranq: i32,
    darts: u32,
    /// The gun's firing mode when it has two: 1 semi auto, 2 full auto; 0 otherwise.
    mode: u32,
}
#[no_mangle]
pub extern "C" fn c2_hud_state(ptr: *mut core::ffi::c_void, out: *mut HudState) {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let w = &sim.hunt.weapons;
    unsafe {
        *out = HudState {
            call: sim.hunt.target_call,
            weapon: w.current as i32,
            ammo: w.rounds(w.current),
            weapon_ready: (w.state == c2_core::game::WeaponState::Ready) as u32,
            kills: if sim.hunt.survival.is_some() {
                sim.hunt.kills.len() as u32
            } else {
                sim.hunt.successes
            },
            // A question waits for A / B (main.c sends YES / NO then).
            prompt: (sim.hunt.health > 0 && (sim.hunt.exit_prompt || sim.ask.is_some())) as u32,
            lethal: if w.multi_ammo() {
                w.kinds(w.current).0
            } else {
                -1
            },
            tranq: w.kinds(w.current).1,
            darts: w.fires_darts(w.current) as u32,
            mode: if w.has_mode_switch() {
                1 + u32::from(w.fire_mode[w.current] == 1)
            } else {
                0
            },
        };
    }
}
#[no_mangle]
pub extern "C" fn c2_hunt_dead(
    ptr: *mut core::ffi::c_void,
    shots: *mut u32,
    kills: *mut u32,
) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let k = if sim.hunt.survival.is_some() {
        sim.hunt.kills.len() as u32
    } else {
        sim.hunt.successes
    };
    unsafe {
        *shots = sim.hunt.shots_made;
        *kills = k;
    }
    // The DHC OS screens have their own recap (`c2_hunt_screens`).
    (sim.debrief.is_none() && hunt_setup::death_menu_ready(&sim.hunt, sim.death_ms)) as u32
}

/// The view's magnification: the scope's (3x, or a dialect weapon's) or
/// the binoculars'; 1 otherwise. The original scales `CameraW` / `CameraH`,
/// so the world and the view model both zoom.
#[no_mangle]
pub extern "C" fn c2_hunt_zoom(ptr: *mut core::ffi::c_void) -> f32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    sim.hunt.zoom()
}

/// The water shimmer's time, `RealTime / 200` wrapped to one turn, for the
/// world shader (`terrain.vert`, water vertices).
#[no_mangle]
pub extern "C" fn c2_water_time(ptr: *mut core::ffi::c_void) -> f32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let t = f64::from(sim.hunt.real_time) / 200.0;
    (t % core::f64::consts::TAU) as f32
}

#[no_mangle]
pub extern "C" fn c2_death_active(ptr: *mut core::ffi::c_void) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    (sim.hunt.health <= 0) as u32
}

#[no_mangle]
pub extern "C" fn c2_restart_hunt(ptr: *mut core::ffi::c_void, seed: u32) -> i32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    let mut hunt = match hunt_setup::restart_mission(
        &sim.area,
        &sim.hunt,
        &sim.choice,
        sim.tables.as_ref(),
        sim.targets,
        &sim.roamers,
        &sim.saved_room,
        seed,
        sim.mission.as_ref(),
    ) {
        Ok(h) => h,
        Err(e) => return e,
    };
    hunt.clock = sim.hunt.clock;
    sim.hunt = hunt;
    sim.death_ms = 0;
    sim.events.clear();
    sim.sprint = false;
    sim.crouch = false;
    sim.first_tick_done = false;
    sim.notice = overlay::Notice::default();
    sim.ask = None;
    sim.restart = false;
    sim.mission_hud.reset();
    if let Some(screens) = &mut sim.debrief {
        screens.next_hunt();
    }
    0
}

/// 1 once the hunter has left (the exit confirmed, or the trophy room), 2
/// for a restart asked at the exit prompt.
#[no_mangle]
pub extern "C" fn c2_hunt_outcome(ptr: *mut core::ffi::c_void) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if sim.debrief.is_some() {
        0
    } else if sim.restart {
        2
    } else {
        matches!(sim.hunt.outcome(), Some(c2_core::game::Outcome::Exited)) as u32
    }
}

/// The local date and time, for trophies and the record.
#[no_mangle]
pub extern "C" fn c2_set_clock(
    ptr: *mut core::ffi::c_void,
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
) {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    sim.hunt.clock = (year, month, day, hour, minute);
}

/// A hunt is over (`left`: the hunter left; otherwise died or restarted)
/// with the original screens: it goes into the hunter's record and, on
/// leaving, its trophies and score into the save (`Menu::keep_hunt`). C then
/// writes both files (`c2_profile_save`).
#[no_mangle]
pub extern "C" fn c2_hunt_finish(
    ptr: *mut core::ffi::c_void,
    ui: *mut core::ffi::c_void,
    left: u32,
) {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    let m = menu_ref(ui);
    m.keep_hunt(&mut sim.hunt, &sim.weapon_ids, left != 0);
    if left != 0 && sim.hunt.survival.is_none() {
        sim.saved_room = sim.hunt.room.clone();
    }
}

/// Looking through a scope with the phone's mask: drawn over the view, and
/// the weapon model under it not drawn (as the PC's phone layout).
fn masked(sim: &Simulation) -> bool {
    sim.scope_mask && sim.hunt.weapons.optic_mode && sim.hunt.scope_cross()
}

/// Loads the hunt the menu picked from the install (its area, animals,
/// weapons, calls and sounds) into a new simulation in `result`. Returns
/// 0, or `hunt_setup::load`'s error, which the title then shows.
#[no_mangle]
pub extern "C" fn c2_hunt_load(
    ui: *mut core::ffi::c_void,
    seed: u32,
    result: *mut *mut core::ffi::c_void,
) -> i32 {
    let m = menu_ref(ui);
    let choice = m.choice;
    let room = m.room.clone();
    // A mission's plan goes with this hunt, loaded or not; the player's own
    // choice comes back.
    let mission = m.take_mission_plan();
    let l = match hunt_setup::load_mission(
        m.install.as_ref(),
        &choice,
        &room,
        seed,
        mission.as_ref(),
    ) {
        Ok(l) => l,
        Err(e) => {
            m.notice = Some(hunt_setup::load_error_text(e));
            return e;
        }
    };
    let debrief = debrief::Debrief::for_hunt(m, &l.hunt, &l.weapon_ids);
    let mut sim = simulation(m, l, choice, room, debrief);
    sim.mission = mission;
    unsafe {
        *result = Box::into_raw(sim).cast();
    }
    0
}
/// What the renderer needs of a loaded hunt.
fn simulation(
    m: &menu::Menu,
    l: hunt_setup::Loaded,
    choice: hunt_setup::HuntChoice,
    room: c2_formats::sav::Save,
    debrief: Option<debrief::Debrief>,
) -> Box<Simulation> {
    let area = l.area;
    // The map and time of day are fixed for the session; object lighting is static.
    let mut object_lights = alloc::vec![0.0; area.map.objects.len()];
    for placement in area.placements() {
        let index = usize::from(placement.cell.1) * 1024 + usize::from(placement.cell.0);
        object_lights[index] = area.object_light(&placement);
    }
    let models: Vec<PreparedModel> = area
        .rsc
        .objects
        .iter()
        .map(|o| PreparedModel::from_mesh(&o.model.mesh))
        .collect();
    // Atlas coordinates depend only on the model and face, never on the camera.
    let model_uvs = static_scene::scenery_uvs(&models);
    let model_radii = models.iter().map(PreparedModel::radius).collect();
    let max_vertices = models
        .iter()
        .map(|model| model.positions.len())
        .max()
        .unwrap_or(0);
    let transformed = alloc::vec![[0.0; 4]; max_vertices];
    let terrain_cache = TerrainCache::new(&area);
    // The actor atlas: each loaded character, then each carried weapon.
    let mut actor_models = Vec::new();
    let mut actor_radii = Vec::new();
    let mut slot_of = |car: &c2_formats::car::Car| {
        let model = PreparedModel::from_mesh(&car.mesh);
        actor_radii.push(hunt_setup::animation_radius(car).max(model.radius()));
        actor_models.push(model);
        actor_models.len() - 1
    };
    let char_slot = l
        .cars
        .iter()
        .map(|c| c.as_ref().map(&mut slot_of))
        .collect();
    let weapon_slot = l.weapon_cars.iter().map(&mut slot_of).collect();
    let muzzle = l.muzzle.map(|c| {
        let id = slot_of(&c);
        (c, id)
    });
    let cycle = (choice.dynamic_time != 0 && !choice.trophy())
        .then(|| c2_core::day_cycle::DayCycle::new(area.time));
    let daylight_mean = core::array::from_fn(|i| {
        let m = &area.map.light[i];
        m.iter().map(|v| *v as u64).sum::<u64>() as f32 / m.len().max(1) as f32
    });
    Box::new(Simulation {
        debrief,
        cycle,
        daylight_mean,
        night_vision: false,
        flashlight: false,
        area,
        terrain_cache,
        scenery_candidates: SceneryCandidates::default(),
        resident_scenery: static_scene::ResidentScenery::default(),
        resident_terrain: static_scene::ResidentTerrain::default(),
        terrain_written: Vec::new(),
        scenery_written: Vec::new(),
        choice,
        models,
        model_uvs,
        object_lights,
        model_radii,
        transformed,
        chunks: (0..CACHE_CHUNKS_PER_SIDE * CACHE_CHUNKS_PER_SIDE)
            .map(|_| None)
            .collect(),
        cache_bytes: 0,
        cache_clock: 0,
        hunt: l.hunt,
        events: Vec::new(),
        sprint: false,
        crouch: false,
        first_tick_done: false,
        death_ms: 0,
        cars: l.cars,
        weapon_cars: l.weapon_cars,
        weapon_ids: l.weapon_ids,
        weapon_icons: l.weapon_icons,
        weapon_names: l.weapon_names,
        muzzle,
        actor_models,
        actor_radii,
        char_slot,
        shadows: m.shadows(),
        weapon_slot,
        calls: l.calls,
        fx_sounds: l.fx,
        tables: l.tables,
        targets: l.targets,
        roamers: l.roamers,
        notice: overlay::Notice::default(),
        overlay: overlay::Overlay::default(),
        ask: None,
        saved_room: room,
        mission: None,
        restart: false,
        aim: core::cell::Cell::new(None),
        scope_mask: m
            .install
            .as_ref()
            .is_some_and(|i| i.vfs.resolve(overlay::SCOPE_FILE).is_some()),
        mission_hud: mission_hud::MissionHud::default(),
    })
}
// Compare a scripted path against a host run of this installation's AREA1.
// Run on a clone so the interactive player remains at the landing point.
#[no_mangle]
pub extern "C" fn c2_move_checks(ptr: *mut core::ffi::c_void) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let mut player = sim.hunt.player.clone();
    let mut events = Vec::new();
    let near = |a: f32, b: f32| (a - b).abs() < 4.0;
    let mut result = 0;
    if near(player.x, 155008.0) && near(player.y, 5248.0) && near(player.z, 45696.0) {
        result |= 1;
    }
    let walk = Controls {
        forward: true,
        ..Controls::default()
    };
    for _ in 0..125 {
        player.tick(&sim.area, &walk, 16, &mut events);
    }
    if near(player.x, 155008.0)
        && near(player.y, 5150.5)
        && near(player.z, 45126.102)
        && (player.vspeed - 0.3).abs() < 1e-4
    {
        result |= 2;
    }
    let run = Controls {
        forward: true,
        run: true,
        ..Controls::default()
    };
    for _ in 0..125 {
        player.tick(&sim.area, &run, 16, &mut events);
    }
    if near(player.x, 155008.0)
        && near(player.y, 5264.768)
        && near(player.z, 43802.586)
        && (player.vspeed - 0.7).abs() < 1e-4
    {
        result |= 4;
    }
    result
}

// Flags: held A, newly pressed B, newly pressed D-pad up.
#[no_mangle]
pub extern "C" fn c2_move_tick(
    ptr: *mut core::ffi::c_void,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    flags: u32,
    out: *mut Snapshot,
) {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    let dead = sim.hunt.health <= 0;
    // Under a DHC OS screen the controls are the screen's, and a finished
    // hunt with no death camera stands still.
    let blocked = sim.debrief.as_ref().is_some_and(|d| d.blocks_hunt());
    let still = sim.debrief.as_ref().is_some_and(|d| d.still(&sim.hunt));
    let (lx, ly, rx, ry, flags) = if dead || blocked {
        (0.0, 0.0, 0.0, 0.0, 0)
    } else {
        (lx, ly, rx, ry, flags)
    };
    if sim.cycle.is_some()
        && !dead
        && !sim.hunt.paused
        && !sim.hunt.exit_prompt
        && sim.choice.observer == 0
    {
        if flags & 1024 != 0 && sim.choice.night_vision != 0 {
            sim.night_vision = !sim.night_vision;
            sim.notice.message(
                alloc::format!(
                    "Night vision {}",
                    if sim.night_vision { "On" } else { "Off" }
                ),
                2000,
            );
        }
        if flags & 2048 != 0 && sim.choice.flashlight != 0 {
            sim.flashlight = !sim.flashlight;
            sim.notice.message(
                alloc::format!("Flashlight {}", if sim.flashlight { "On" } else { "Off" }),
                2000,
            );
        }
    }
    if !dead && !sim.hunt.paused && !sim.hunt.exit_prompt {
        let m = if sim.hunt.free_observer() {
            if flags & AMMO_SWITCH != 0 {
                Some(if sim.hunt.toggle_fly() {
                    "Flying"
                } else {
                    "Walking"
                })
            } else if flags & TIME_STOP != 0 {
                Some(if sim.hunt.toggle_time_stop() {
                    "Time stopped"
                } else {
                    "Time going"
                })
            } else {
                None
            }
        } else if flags & AMMO_SWITCH != 0 {
            sim.hunt.swap_ammo()
        } else {
            None
        };
        if let Some(m) = m {
            sim.notice.message(alloc::string::String::from(m), 2000);
        }
    }
    // Sprinting from a crouch stands up first; crouching ends a sprint.
    if flags & 2 != 0 {
        if sim.crouch {
            sim.crouch = false;
            sim.sprint = true;
        } else {
            sim.sprint = !sim.sprint;
        }
    }
    if flags & 4 != 0 {
        sim.crouch = !sim.crouch;
        if sim.crouch {
            sim.sprint = false;
        }
    }
    let controls = Controls {
        forward: ly > 0.25,
        backward: ly < -0.25,
        strafe_left: lx < -0.25,
        strafe_right: lx > 0.25,
        turn_left: rx < -0.25,
        turn_right: rx > 0.25,
        look_up: ry > 0.25,
        look_down: ry < -0.25,
        jump: flags & 1 != 0,
        run: sim.sprint,
        crouch: sim.crouch,
        ..Controls::default()
    };
    sim.events.clear();
    if still {
        unsafe {
            *out = snapshot(sim);
        }
        return;
    }
    if !sim.first_tick_done {
        unsafe {
            HUNT_STAGE = 0;
            c2_hunt_stage(0);
        }
        sim.hunt.prof.clock = Some(first_tick_clock);
        sim.hunt.prof.diagnostic_state = Some(first_tick_state);
    }
    let cars: Vec<Option<&c2_formats::car::Car>> = sim.cars.iter().map(Option::as_ref).collect();
    // D-pad Down: the next call.
    if flags & 128 != 0 && !sim.calls.is_empty() {
        let current = sim
            .calls
            .iter()
            .position(|c| c.id == sim.hunt.target_call)
            .unwrap_or(0);
        sim.hunt.target_call = sim.calls[(current + 1) % sim.calls.len()].id;
    }
    // The exit prompt and the trophy room's questions.
    if let Some(ask) = sim.ask {
        if flags & YES != 0 {
            match ask {
                overlay::Ask::Remove => sim.hunt.remove_current_trophy(),
                overlay::Ask::Lock => {
                    let _ = sim.hunt.toggle_lock_current();
                }
            }
        }
        if flags & (YES | NO | ESCAPE) != 0 || sim.hunt.trophy_body.is_none() {
            sim.ask = None;
        }
    } else {
        if flags & ESCAPE != 0 && !sim.notice.leaving {
            // From the pause, + goes straight to the exit prompt.
            sim.hunt.paused = false;
            sim.hunt.press_escape();
        }
        if flags & PAUSE != 0 && !sim.notice.leaving && sim.hunt.health > 0 {
            sim.hunt.toggle_pause();
        }
        if sim.hunt.exit_prompt && flags & RESTART != 0 && !sim.hunt.opts.trophy {
            sim.restart = true;
        }
        if sim.hunt.exit_prompt && flags & YES != 0 {
            sim.hunt.confirm_exit();
            sim.notice.leaving = true;
        } else if sim.hunt.exit_prompt && flags & NO != 0 {
            sim.hunt.press_escape();
        }
        if sim.hunt.opts.trophy {
            for (bit, dir) in [(TROPHY_PREV, -1), (TROPHY_NEXT, 1)] {
                if flags & bit != 0
                    && sim.hunt.trophy_body.is_some()
                    && !sim.hunt.move_current_trophy(&sim.area, dir)
                {
                    sim.notice
                        .message(alloc::string::String::from("No free stand that way"), 2000);
                }
            }
            let locked = sim
                .hunt
                .trophy_body
                .and_then(|s| sim.hunt.room.bodies.get(s))
                .is_some_and(|b| b.locked());
            if flags & TROPHY_REMOVE != 0 && sim.hunt.trophy_body.is_some() {
                if locked {
                    sim.notice.message(
                        alloc::string::String::from("Locked: Y to unlock it first"),
                        3000,
                    );
                } else {
                    sim.ask = Some(overlay::Ask::Remove);
                }
            }
            if flags & TROPHY_LOCK != 0 && sim.hunt.trophy_body.is_some() {
                sim.ask = Some(overlay::Ask::Lock);
            }
        }
    }
    // A question takes A and B (main.c sends YES / NO instead of jump and
    // sprint while one shows).
    let tapped_call = (flags >> CALL_SHIFT) as usize;
    if let Some(c) = tapped_call.checked_sub(1).and_then(|i| sim.calls.get(i)) {
        sim.hunt.target_call = c.id;
    }
    let tapped_weapon = ((flags >> 16) & 7) as usize;
    let select_weapon = if flags & 64 != 0 {
        Some(tapped_weapon)
    } else {
        None
    };
    let toggle_weapon = flags & 8 != 0;
    sim.hunt.opts.dynamic_night = sim.cycle.map(|c| c.is_night());
    sim.hunt.opts.night_vision_active = sim.night_vision;
    let before = sim.hunt.real_time;
    sim.hunt.tick(
        &sim.area,
        &cars,
        &HuntInput {
            controls,
            toggle_weapon,
            fire: flags & 16 != 0,
            switch_mode: flags & MODE_SWITCH != 0,
            call: flags & 32 != 0,
            select_weapon: if flags & 4096 != 0 && !sim.hunt.weapons.info.is_empty() {
                Some((sim.hunt.weapons.current + 1) % sim.hunt.weapons.info.len())
            } else {
                select_weapon
            },
            ..Default::default()
        },
        16,
        &mut sim.events,
    );
    if sim.hunt.health <= 0 {
        sim.death_ms += 16;
    }
    if let Some(cycle) = &mut sim.cycle {
        cycle.advance(sim.hunt.real_time.wrapping_sub(before) as u32);
    }
    sim.notice.tick(16);
    for event in &sim.events {
        match event {
            GameEvent::Scored {
                ctype,
                score,
                range,
                tranq,
                night_bonus,
            } => {
                let name = sim
                    .hunt
                    .herd
                    .species
                    .get(*ctype)
                    .map_or_else(alloc::string::String::new, |s| s.info.name.clone());
                sim.notice.kill(name, *score, *range, *tranq);
                sim.notice.night_bonus = Some(*night_bonus);
            }
            GameEvent::Message(m) => sim.notice.message(m.clone(), 2000),
            GameEvent::Killed { trophy: true, .. } if sim.hunt.survival.is_none() => sim
                .notice
                .message(alloc::string::String::from("Trophy!"), 2000),
            // The save keeps the original's weapon numbers, not the
            // carried slot.
            GameEvent::Trophy { slot, .. } => {
                let id = sim.weapon_ids.get(sim.hunt.weapons.current).copied();
                if let (Some(b), Some(id)) = (sim.hunt.room.bodies.get_mut(*slot), id) {
                    b.weapon = id as i32;
                }
            }
            _ => {}
        }
    }
    play_events(sim);
    if !sim.first_tick_done {
        unsafe {
            c2_hunt_stage(99);
        }
        sim.hunt.prof.clock = None;
        sim.hunt.prof.diagnostic_state = None;
        sim.first_tick_done = true;
    }
    unsafe {
        *out = snapshot(sim);
    }
}
/// Plays the sounds of the simulation's events.
fn play_events(sim: &Simulation) {
    let (eye, alpha, _) = sim.hunt.camera();
    for event in &sim.events {
        match *event {
            GameEvent::WeaponSound {
                weapon,
                sound: slot,
            } => {
                let (l, r) = c2_core::sound::lr_gains(256.0, None, eye, alpha);
                unsafe {
                    c2_play_sound(KIND_WEAPON + weapon as u32, slot as u32, -1, l, r);
                }
            }
            GameEvent::Dino(dino::DinoEvent::Sound { index, sound, pos }) => {
                if let Some(ch) = sim.hunt.herd.chars.get(index) {
                    // The hunter's scream is its own WAV effect.
                    if sim
                        .hunt
                        .herd
                        .species
                        .get(ch.ctype)
                        .is_some_and(|s| s.info.ai == 0)
                    {
                        continue;
                    }
                    let (l, r) = c2_core::sound::lr_gains(256.0, Some(pos), eye, alpha);
                    unsafe {
                        c2_play_sound(
                            KIND_CHAR + ch.ctype as u32,
                            sound as u32,
                            index as i32,
                            l,
                            r,
                        );
                    }
                }
            }
            GameEvent::Player(c2_core::player::PlayerEvent::Step)
            | GameEvent::Player(c2_core::player::PlayerEvent::StepWater)
            | GameEvent::Player(c2_core::player::PlayerEvent::Land) => {
                let variant = (sim.hunt.real_time % 3) as u32;
                let (slot, volume) = match *event {
                    GameEvent::Player(c2_core::player::PlayerEvent::Step) => {
                        (variant, 24 + (sim.hunt.player.vspeed * 50.0) as i32)
                    }
                    GameEvent::Player(c2_core::player::PlayerEvent::StepWater) => {
                        (3 + variant, 64 + (sim.hunt.player.vspeed * 30.0) as i32)
                    }
                    _ => (variant, 64),
                };
                let (l, r) = c2_core::sound::lr_gains(volume as f32, None, eye, alpha);
                unsafe {
                    c2_play_sound(KIND_FX, slot, -1, l, r);
                }
            }
            GameEvent::HunterDied { kind, scream: true } if kind != dino::hunt::BREATH => {
                let (l, r) = c2_core::sound::lr_gains(256.0, None, eye, alpha);
                unsafe {
                    c2_play_sound(KIND_FX, 7 + (sim.hunt.real_time % 4) as u32, -1, l, r);
                }
            }
            GameEvent::RandomSound { sound, pos, volume } => {
                let (l, r) = c2_core::sound::lr_gains(volume as f32, Some(pos), eye, alpha);
                unsafe {
                    c2_play_sound(KIND_RANDOM, sound as u32, -1, l, r);
                }
            }
            GameEvent::Ambient { zone, volume } => unsafe {
                c2_set_ambient(
                    zone.map_or(-1, |z| z as i32),
                    c2_core::sound::ambient_gain(volume),
                );
            },
            GameEvent::Killed { index, .. } => unsafe {
                c2_stop_animal(index as u32);
            },
            GameEvent::Call { call, variant, pos } => {
                let Some(index) = sim.calls.iter().position(|c| c.id == call) else {
                    continue;
                };
                let (l, r) = c2_core::sound::lr_gains(256.0, pos, eye, alpha);
                unsafe {
                    c2_play_sound(KIND_CALL, (index * 3 + variant) as u32, -1, l, r);
                }
            }
            _ => {}
        }
    }
}
fn snapshot(sim: &Simulation) -> Snapshot {
    let p = &sim.hunt.player;
    Snapshot {
        x: p.x as i32,
        y: p.y as i32,
        z: p.z as i32,
        yaw_milli: (p.alpha * 1000.0) as i32,
        speed_milli: (p.vspeed * 1000.0) as i32,
        sprint: sim.sprint as u32,
        crouch: sim.crouch as u32,
    }
}
#[no_mangle]
pub extern "C" fn c2_move_destroy(ptr: *mut core::ffi::c_void) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr.cast::<Simulation>()) });
    }
}

/// The actor atlas's size: 2048 wide, 256 rows a band of 8 models.
pub const ACTOR_ATLAS: u32 = 2048;
/// Blood's texel, in the last slot (never a model's: `MODEL_SLOTS`).
const BLOOD_TEXEL: (usize, usize) = (1800, 1800);

/// The models into the 2048x2048 RGBA8 actor atlas (`pitch` in pixels).
#[no_mangle]
pub extern "C" fn c2_actor_atlas(ptr: *mut core::ffi::c_void, pixels: *mut u8, pitch: u32) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if sim.actor_models.len() > hunt_setup::MODEL_SLOTS || pitch < ACTOR_ATLAS {
        return -1;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(
            [160u8, 8, 4, 255].as_ptr(),
            pixels.add((BLOOD_TEXEL.1 * pitch as usize + BLOOD_TEXEL.0) * 4),
            4,
        );
    }
    unsafe {
        core::ptr::copy_nonoverlapping(
            [0u8, 0, 0, 255].as_ptr(),
            pixels.add((shadows::TEXEL.1 * pitch as usize + shadows::TEXEL.0) * 4),
            4,
        );
    }
    for (i, model) in sim.actor_models.iter().enumerate() {
        for y in 0..256usize {
            unsafe {
                core::ptr::copy_nonoverlapping(
                    model.texture_rgba.as_ptr().add(y * 1024),
                    pixels.add(((y + i / 8 * 256) * pitch as usize + i % 8 * 256) * 4),
                    1024,
                );
            }
        }
    }
    unsafe {
        night_vision_rows(
            sim,
            pixels,
            pitch,
            ACTOR_ATLAS as usize,
            sim.actor_models.len().div_ceil(8) * 256,
        );
    }
    0
}

// Night hunts are seen through night vision (`BrightenTexture`): every texel
// of the world becomes (G/8, G, G/8).
fn night_vision(pixels: &mut [u8]) {
    for p in pixels.chunks_exact_mut(4) {
        let g = p[1];
        p[0] = g / 8;
        p[2] = g / 8;
    }
}
/// Dawn, warmer than the original's data alone (the owner's ask: dawn
/// looked too close to day): red and green up, blue down, over the world,
/// the sky and the fog.
const DAWN_TINT: [u32; 3] = [282, 266, 210];
fn dawn_warmth(pixels: &mut [u8]) {
    for p in pixels.chunks_exact_mut(4) {
        for k in 0..3 {
            p[k] = (p[k] as u32 * DAWN_TINT[k] / 256).min(255) as u8;
        }
    }
}
// The time of day's look over atlas rows: night vision, or dawn's warmth.
unsafe fn night_vision_rows(
    sim: &Simulation,
    pixels: *mut u8,
    pitch: u32,
    width: usize,
    rows: usize,
) {
    if sim.cycle.is_some() {
        return;
    }
    let grade: fn(&mut [u8]) = match sim.area.time {
        _ if sim.area.time.night_vision() => night_vision,
        c2_core::area::TimeOfDay::Dusk => dawn_warmth,
        _ => return,
    };
    for y in 0..rows {
        grade(core::slice::from_raw_parts_mut(
            pixels.add(y * pitch as usize * 4),
            width * 4,
        ));
    }
}

/// Carried weapon `slot`'s name for the GamePad's label (upper case, at
/// most `capacity - 1` letters) as a C string; -1 if none is carried.
#[no_mangle]
pub extern "C" fn c2_weapon_label(
    ptr: *mut core::ffi::c_void,
    slot: u32,
    out: *mut u8,
    capacity: u32,
) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let Some(name) = sim.weapon_names.get(slot as usize) else {
        return -1;
    };
    let name = name.to_ascii_uppercase();
    let n = name.len().min(capacity.saturating_sub(1).min(14) as usize);
    unsafe {
        core::ptr::copy_nonoverlapping(name.as_ptr(), out, n);
        *out.add(n) = 0;
    }
    0
}

/// The carried weapons (the GamePad's weapon grid).
#[no_mangle]
pub extern "C" fn c2_weapon_count(ptr: *mut core::ffi::c_void) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    sim.hunt.weapons.info.len() as u32
}

// ---- The GamePad's call picker: the calls in pages of six.
#[no_mangle]
pub extern "C" fn c2_call_count(ptr: *mut core::ffi::c_void) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    sim.calls.len() as u32
}
/// The page showing the current call.
#[no_mangle]
pub extern "C" fn c2_call_page(ptr: *mut core::ffi::c_void) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    (sim.calls
        .iter()
        .position(|c| c.id == sim.hunt.target_call)
        .unwrap_or(0)
        / 6) as u32
}
/// The call at picture `slot` (0..6) of `page`, or -1.
#[no_mangle]
pub extern "C" fn c2_call_at(ptr: *mut core::ffi::c_void, page: u32, slot: u32) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let i = page as usize * 6 + slot as usize;
    if slot < 6 && i < sim.calls.len() {
        i as i32
    } else {
        -1
    }
}
/// Call `index`'s label (its animal, upper case, at most `capacity - 1`
/// letters) as a C string; 1 if it is the current call.
#[no_mangle]
pub extern "C" fn c2_call_label(
    ptr: *mut core::ffi::c_void,
    index: u32,
    out: *mut u8,
    capacity: u32,
) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let Some(c) = sim.calls.get(index as usize) else {
        return -1;
    };
    let name = c.name.to_ascii_uppercase();
    let n = name.len().min(capacity.saturating_sub(1) as usize);
    unsafe {
        core::ptr::copy_nonoverlapping(name.as_ptr(), out, n);
        *out.add(n) = 0;
    }
    (c.id == sim.hunt.target_call) as i32
}

/// The GamePad's weapon grid (2 x 4, 128x64 cells, the current one
/// framed) and `page`'s call icons (2 x 3, 128x72, from x 256) into the
/// 512x256 RGBA8 icon texture.
#[no_mangle]
pub extern "C" fn c2_icon_atlas(
    ptr: *mut core::ffi::c_void,
    pixels: *mut u8,
    pitch: u32,
    page: u32,
    weapon: u32,
) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if pitch < 512 {
        return -1;
    }
    let out = unsafe { core::slice::from_raw_parts_mut(pixels, pitch as usize * 256 * 4) };
    for rgba in out.chunks_exact_mut(4) {
        rgba.copy_from_slice(&[16, 22, 16, 255]);
    }
    let mut draw = |pic: &c2_formats::tga::Picture,
                    x0: usize,
                    y0: usize,
                    width: usize,
                    height: usize,
                    highlight: bool| {
        for y in 0..height {
            for x in 0..width {
                let sx = x * pic.width / width;
                let sy = y * pic.height / height;
                let rgba = c2_core::color::rgb555_to_rgba8(pic.pixels[sy * pic.width + sx], 255);
                let offset = ((y0 + y) * pitch as usize + x0 + x) * 4;
                out[offset..offset + 4].copy_from_slice(&rgba);
            }
        }
        if highlight {
            for x in x0.saturating_sub(2)..(x0 + width + 2).min(256) {
                for y in [y0.saturating_sub(2), (y0 + height + 1).min(255)] {
                    let offset = (y * pitch as usize + x) * 4;
                    out[offset..offset + 4].copy_from_slice(&[255, 210, 60, 255]);
                }
            }
            for y in y0.saturating_sub(2)..(y0 + height + 2).min(256) {
                for x in [x0.saturating_sub(2), (x0 + width + 1).min(255)] {
                    let offset = (y * pitch as usize + x) * 4;
                    out[offset..offset + 4].copy_from_slice(&[255, 210, 60, 255]);
                }
            }
        }
    };
    for (slot, icon) in sim
        .weapon_icons
        .iter()
        .enumerate()
        .take(install::MAX_WEAPONS)
    {
        let Some(icon) = icon else { continue };
        draw(
            icon,
            (slot % 2) * 128 + 4,
            (slot / 2) * 64 + 2,
            120,
            60,
            slot == weapon as usize,
        );
    }
    for (slot, call) in sim.calls.iter().skip(page as usize * 6).take(6).enumerate() {
        let Some(icon) = &call.icon else { continue };
        draw(
            icon,
            260 + (slot % 2) * 128,
            4 + (slot / 2) * 72,
            120,
            46,
            false,
        );
    }
    0
}

/// How many sound kinds there are (`KIND_*`; the characters last).
#[no_mangle]
pub extern "C" fn c2_sound_kinds(ptr: *mut core::ffi::c_void) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    KIND_CHAR + sim.cars.len() as u32
}

// Returned bytes remain owned by Simulation until it is destroyed.
#[no_mangle]
pub extern "C" fn c2_sound_clip(
    ptr: *mut core::ffi::c_void,
    kind: u32,
    slot: u32,
    data: *mut *const u8,
    len: *mut u32,
) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let slot = slot as usize;
    let bytes = match kind {
        KIND_FX => sim.fx_sounds.get(slot).map(|v| v.as_slice()),
        KIND_CALL => sim
            .calls
            .get(slot / 3)
            .map(|c| c.sounds[slot % 3].as_slice()),
        KIND_RANDOM => sim.area.rsc.random_sounds.get(slot).map(|v| v.as_slice()),
        KIND_AMBIENT => sim.area.rsc.ambients.get(slot).map(|v| v.pcm.as_slice()),
        k if k < KIND_CHAR => sim
            .weapon_cars
            .get((k - KIND_WEAPON) as usize)
            .and_then(|c| c.sounds.get(slot))
            .map(|s| s.pcm.as_slice()),
        k => sim
            .cars
            .get((k - KIND_CHAR) as usize)
            .and_then(Option::as_ref)
            .and_then(|c| c.sounds.get(slot))
            .map(|s| s.pcm.as_slice()),
    };
    let Some(bytes) = bytes.filter(|b| !b.is_empty() && b.len() % 2 == 0) else {
        return -1;
    };
    unsafe {
        *data = bytes.as_ptr();
        *len = bytes.len() as u32;
    }
    0
}

/// Which faces of a model `emit_model` writes: all of them, or only the
/// ones that are (or are not) blended.
type FacePass = Option<bool>;

/// Appends a model's faces to the vertex streams, at most up to `limit`
/// vertices; `pass` picks the blended faces or the rest (None: all).
#[allow(clippy::too_many_arguments)]
fn emit_model(
    positions: *mut f32,
    attrs: *mut f32,
    n: &mut usize,
    limit: usize,
    model: &PreparedModel,
    posed: &[[f32; 3]],
    id: usize,
    transform: &dyn Fn([f32; 3]) -> [f32; 4],
    pass: FacePass,
) {
    let wanted = |f: &&c2_core::model::PreparedFace| pass.is_none_or(|t| f.is_transparent() == t);
    if *n + model.faces.iter().filter(wanted).count() * 3 > limit {
        return;
    }
    for face in model.faces.iter().filter(wanted) {
        for k in 0..3 {
            let p = transform(posed[face.v[k] as usize]);
            let uv = [
                ((id % 8 * 256) as f32 + (face.uv[k][0] * 256.0).clamp(0.0, 255.0) + 0.5) / 2048.0,
                ((id / 8 * 256) as f32 + (face.uv[k][1] * 256.0).clamp(0.0, 255.0) + 0.5)
                    / ACTOR_ATLAS as f32,
                0.75,
                static_scene::cutout_attr(face),
            ];
            unsafe {
                core::ptr::copy_nonoverlapping(p.as_ptr(), positions.add(*n * 4), 4);
                core::ptr::copy_nonoverlapping(uv.as_ptr(), attrs.add(*n * 4), 4);
            }
            *n += 1;
        }
    }
}

/// Where the blended faces begin in the weapon's vertices (the last
/// `c2_actor_vertices` mode 1 call): the opaque and keyed ones come first.
static WEAPON_TRANSPARENT_START: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(0);

#[no_mangle]
pub extern "C" fn c2_weapon_transparent_start() -> u32 {
    WEAPON_TRANSPARENT_START.load(core::sync::atomic::Ordering::Relaxed)
}

// mode 0 emits world-space animated animals; mode 1 emits the near pistol.
#[no_mangle]
pub extern "C" fn c2_actor_vertices(
    ptr: *mut core::ffi::c_void,
    positions: *mut f32,
    attrs: *mut f32,
    capacity: u32,
    mode: u32,
) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let mut n = 0usize;
    let cap = capacity as usize;
    let mut emit = |model: &PreparedModel,
                    posed: &[[f32; 3]],
                    id: usize,
                    transform: &dyn Fn([f32; 3]) -> [f32; 4]| {
        let limit = if mode == 0 {
            cap.saturating_sub(8192)
        } else {
            cap
        };
        emit_model(
            positions, attrs, &mut n, limit, model, posed, id, transform, None,
        );
    };
    if mode != 0 {
        sim.aim.set(None);
        WEAPON_TRANSPARENT_START.store(0, core::sync::atomic::Ordering::Relaxed);
    }
    if mode != 0 && sim.hunt.health <= 0 {
        return 0;
    }
    // "Show shadows": the animals' shadow triangles, drawn last.
    let mut shadow_tris: Vec<[f32; 3]> = Vec::new();
    if mode == 0 {
        let (eye, yaw, pitch) = sim.hunt.camera();
        let sun_k = c2_core::dino::shadow::sun_k(sim.area.time_weights());
        let distance = |ch: &dino::Character| {
            (ch.pos[0] - eye[0]) * (ch.pos[0] - eye[0])
                + (ch.pos[1] - eye[1]) * (ch.pos[1] - eye[1])
                + (ch.pos[2] - eye[2]) * (ch.pos[2] - eye[2])
        };
        let slot = |ch: &dino::Character| sim.char_slot.get(ch.ctype).copied().flatten();
        let mut visible: Vec<_> = sim
            .hunt
            .herd
            .chars
            .iter()
            .filter(|ch| {
                slot(ch)
                    .and_then(|id| sim.actor_radii.get(id))
                    .is_some_and(|r| {
                        hunt_setup::actor_visible(ch.pos, r * ch.scale, eye, yaw, pitch)
                    })
            })
            .collect();
        visible.sort_unstable_by(|a, b| distance(a).total_cmp(&distance(b)));
        for ch in visible {
            let Some(id) = slot(ch) else {
                continue;
            };
            let (Some(Some(car)), Some(model), Some(species)) = (
                sim.cars.get(ch.ctype),
                sim.actor_models.get(id),
                sim.hunt.herd.species.get(ch.ctype),
            ) else {
                continue;
            };
            let Some(posed) = dino::pose::pose(ch, car, species.rig()) else {
                continue;
            };
            let angle = dino::pose::quarter_turns(ch) * core::f32::consts::FRAC_PI_2;
            let (s, c) = (libm::sinf(angle), libm::cosf(angle));
            emit(model, &posed, id, &|v| {
                [
                    ch.pos[0] + v[0] * c + v[2] * s,
                    ch.pos[1] + v[1],
                    ch.pos[2] - v[0] * s + v[2] * c,
                    1.0,
                ]
            });
            if sim.shadows {
                shadows::collect(&mut shadow_tris, sim, ch, model, &posed, eye, sun_k);
            }
        }
    } else if let Some((slot, ftime)) = sim.hunt.weapons.pose().filter(|_| !masked(sim)) {
        let current = sim.hunt.weapons.current;
        if let Some(&model_slot) = sim.weapon_slot.get(current) {
            let (Some(car), Some(model)) = (
                sim.weapon_cars.get(current),
                sim.actor_models.get(model_slot),
            ) else {
                return 0;
            };
            if let Some(anim) = car.animations.get(slot) {
                let duration = c2_core::model::car_anim_duration_ms(anim).max(1);
                if let Some(posed) = c2_core::model::pose_car(
                    anim,
                    car.mesh.vertices.len(),
                    (ftime.max(0) as u32).min(duration - 1),
                ) {
                    let (da, db) = sim.hunt.weapon_sway();
                    let (sa, ca, sb, cb) = (
                        libm::sinf(-da),
                        libm::cosf(-da),
                        libm::sinf(-db),
                        libm::cosf(-db),
                    );
                    // Through a scope the view model zooms with the world (the
                    // original's `CameraW` x3); its frame is projected with the
                    // original's own 4:3 camera stretched to the whole screen
                    // (`hunt_setup::gun_ndc_scale`), not the world's wider one.
                    let (kx, ky) =
                        hunt_setup::gun_ndc_scale(sim.hunt.weapons.optic_mode, sim.hunt.zoom());
                    let project = |v: [f32; 3]| {
                        let x = v[0] * ca + v[2] * sa;
                        let vz = v[2] * ca - v[0] * sa;
                        let y = v[1] * cb - vz * sb;
                        let depth = -(vz * cb + v[1] * sb);
                        [x * kx, y * ky, hunt_setup::gun_clip_z(depth), depth]
                    };
                    // The muzzle flash (`MUZZ4.CAR` at the fire animation's time,
                    // turned by its roll), where the weapon is, as on the PC.
                    let mut muzzle_posed: Option<(
                        &PreparedModel,
                        alloc::vec::Vec<[f32; 3]>,
                        usize,
                    )> = None;
                    if let (Some((mc, mid)), Some(gamma), false) = (
                        &sim.muzzle,
                        sim.hunt.weapons.muzzle,
                        sim.hunt.player.underwater,
                    ) {
                        if let (Some(mm), Some(a)) =
                            (sim.actor_models.get(*mid), mc.animations.first())
                        {
                            if let Some(fp) = c2_core::model::pose_car(
                                a,
                                mc.mesh.vertices.len(),
                                ftime.max(0) as u32,
                            ) {
                                let (sg, cg) = (libm::sinf(gamma), libm::cosf(gamma));
                                let rolled: alloc::vec::Vec<[f32; 3]> = fp
                                    .iter()
                                    .map(|p| [cg * p[0] - sg * p[1], cg * p[1] + sg * p[0], p[2]])
                                    .collect();
                                emit_model(
                                    positions,
                                    attrs,
                                    &mut n,
                                    cap,
                                    mm,
                                    &rolled,
                                    *mid,
                                    &project,
                                    Some(false),
                                );
                                muzzle_posed = Some((mm, rolled, *mid));
                            }
                        }
                    }
                    emit_model(
                        positions,
                        attrs,
                        &mut n,
                        cap,
                        model,
                        &posed,
                        model_slot,
                        &project,
                        Some(false),
                    );
                    WEAPON_TRANSPARENT_START.store(n as u32, core::sync::atomic::Ordering::Relaxed);
                    if let Some((mm, rolled, mid)) = &muzzle_posed {
                        emit_model(
                            positions,
                            attrs,
                            &mut n,
                            cap,
                            mm,
                            rolled,
                            *mid,
                            &project,
                            Some(true),
                        );
                    }
                    emit_model(
                        positions,
                        attrs,
                        &mut n,
                        cap,
                        model,
                        &posed,
                        model_slot,
                        &project,
                        Some(true),
                    );
                    if let Some(&last) = posed.last() {
                        let p = project(last);
                        if p[3] > 0.0 {
                            sim.aim.set(Some([p[0] / p[3], p[1] / p[3]]));
                        }
                    }
                }
            }
        }
    }
    if mode == 0 && sim.hunt.opts.blood {
        let (_, a, b) = sim.hunt.camera();
        let right = [libm::cosf(a), 0.0, libm::sinf(a)];
        let up = [
            libm::sinf(a) * libm::sinf(b),
            libm::cosf(b),
            -libm::cosf(a) * libm::sinf(b),
        ];
        let mut diamond = |pos: [f32; 3], r: f32, ground: bool, light: f32| {
            if n + 6 > cap {
                return;
            }
            for (x, y) in [
                (0.0, 1.0),
                (-1.0, 0.0),
                (0.0, -1.0),
                (0.0, 1.0),
                (0.0, -1.0),
                (1.0, 0.0),
            ] {
                let p = if ground {
                    [pos[0] + x * r, pos[1] + 2.0, pos[2] + y * r, 1.0]
                } else {
                    [
                        pos[0] + r * (right[0] * x + up[0] * y),
                        pos[1] + r * up[1] * y,
                        pos[2] + r * (right[2] * x + up[2] * y),
                        1.0,
                    ]
                };
                let uv = [
                    (BLOOD_TEXEL.0 as f32 + 0.5) / ACTOR_ATLAS as f32,
                    (BLOOD_TEXEL.1 as f32 + 0.5) / ACTOR_ATLAS as f32,
                    light,
                    0.0,
                ];
                unsafe {
                    core::ptr::copy_nonoverlapping(p.as_ptr(), positions.add(n * 4), 4);
                    core::ptr::copy_nonoverlapping(uv.as_ptr(), attrs.add(n * 4), 4);
                }
                n += 1;
            }
        };
        for burst in &sim.hunt.effects.bursts {
            if burst.kind != c2_core::effects::Part::Blood {
                continue;
            }
            for part in &burst.parts {
                diamond(part.pos, part.r * 0.64, false, 1.0);
            }
        }
        for drop in &sim.hunt.effects.blood {
            diamond(
                drop.pos,
                12.0 * (drop.life as f32 / 20000.0).clamp(0.0, 1.0),
                true,
                0.65,
            );
        }
    }
    if mode == 0 {
        shadows::set_start(n);
        let uv = [
            (shadows::TEXEL.0 as f32 + 0.5) / ACTOR_ATLAS as f32,
            (shadows::TEXEL.1 as f32 + 0.5) / ACTOR_ATLAS as f32,
            1.0,
            shadows::BLENDED,
        ];
        for tri in shadow_tris.chunks_exact(3) {
            if n + 3 > cap {
                break;
            }
            for p in tri {
                let pos = [p[0], p[1], p[2], 1.0];
                unsafe {
                    core::ptr::copy_nonoverlapping(pos.as_ptr(), positions.add(n * 4), 4);
                    core::ptr::copy_nonoverlapping(uv.as_ptr(), attrs.add(n * 4), 4);
                }
                n += 1;
            }
        }
    }
    n as u32
}

#[repr(C)]
pub struct RadarBlip {
    x: f32,
    z: f32,
    rgba: u32,
}
#[no_mangle]
pub extern "C" fn c2_set_radar(ptr: *mut core::ffi::c_void, enabled: u32) {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    sim.hunt.opts.radar = enabled != 0;
}

#[no_mangle]
pub extern "C" fn c2_radar_blips(
    ptr: *mut core::ffi::c_void,
    out: *mut RadarBlip,
    capacity: u32,
) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if !sim.hunt.opts.radar {
        return 0;
    }
    let mut n = 0;
    // `Hunt::radar_dot`, shared with the other front ends. The "?" of a
    // `Mystery` animal is drawn by the overlay map only: a blip is a disc.
    for ch in &sim.hunt.herd.chars {
        let Some(d) = sim.hunt.radar_dot(ch, false) else {
            continue;
        };
        let tracked = d.kind == c2_core::game::radar::RadarKind::Tracked;
        if !tracked && ch.health <= 0 {
            continue;
        }
        if n >= capacity {
            break;
        }
        // Packed 0xRRGGBBAA: the authored or tracker colour, else the kind's.
        let color = match (d.rgb, d.kind) {
            (Some([r, g, b]), _) => u32::from_be_bytes([r, g, b, 0xff]),
            (None, c2_core::game::radar::RadarKind::Picked) => 0x00f800ff,
            (None, _) => 0x3c8cffff,
        };
        unsafe {
            *out.add(n as usize) = RadarBlip {
                x: ch.pos[0] / 256.0,
                z: ch.pos[2] / 256.0,
                rgba: color,
            };
        }
        n += 1;
    }
    n
}

// Fill a 16x16 atlas using the original RSC's RGB555 textures. The C caller
// supplies a GX2 linear RGBA8 surface and its pitch, in pixels.
#[no_mangle]
pub extern "C" fn c2_terrain_atlas(
    ptr: *mut core::ffi::c_void,
    pixels: *mut u8,
    pitch: u32,
) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if sim.area.rsc.textures.is_empty() || sim.area.rsc.textures.len() > 256 || pitch < 2048 {
        return -1;
    }
    for (index, texture) in sim.area.rsc.textures.iter().enumerate() {
        if texture.len() != 128 * 128 {
            return -2;
        }
        for y in 0..128usize {
            for x in 0..128usize {
                let pixel = c2_core::color::rgb555_to_rgba8(texture[y * 128 + x], 255);
                let dst = ((index / 16 * 128 + y) * pitch as usize + index % 16 * 128 + x) * 4;
                unsafe {
                    core::ptr::copy_nonoverlapping(pixel.as_ptr(), pixels.add(dst), 4);
                }
            }
        }
    }
    unsafe {
        night_vision_rows(
            sim,
            pixels,
            pitch,
            2048,
            sim.area.rsc.textures.len().div_ceil(16) * 128,
        );
    }
    0
}

// The C caller provides a 2048x2048 linear RGBA8 atlas: 64 256px models.
#[no_mangle]
pub extern "C" fn c2_scenery_atlas(
    ptr: *mut core::ffi::c_void,
    pixels: *mut u8,
    pitch: u32,
) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if sim.models.len() > 64 || pitch < 2048 {
        return -1;
    }
    for (index, model) in sim.models.iter().enumerate() {
        for y in 0..256usize {
            let dst = ((index / 8 * 256 + y) * pitch as usize + index % 8 * 256) * 4;
            unsafe {
                core::ptr::copy_nonoverlapping(
                    model.texture_rgba.as_ptr().add(y * 1024),
                    pixels.add(dst),
                    1024,
                );
            }
        }
    }
    unsafe {
        night_vision_rows(sim, pixels, pitch, 2048, sim.models.len().div_ceil(8) * 256);
    }
    0
}

// Diagnostic top-down map: one texel per terrain cell, colored from its
// terrain texture and daylight. The game data remains on the SD card.
#[no_mangle]
pub extern "C" fn c2_map_texture(ptr: *mut core::ffi::c_void, pixels: *mut u8, pitch: u32) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if pitch < 1024 || sim.area.rsc.textures.is_empty() {
        return -1;
    }
    for z in 0..1024usize {
        for x in 0..1024usize {
            let i = z * 1024 + x;
            let tex = sim.area.map.texture1[i] as usize;
            if sim.area.map.flags[i] & c2_core::area::cell_flags::WATER_ANY != 0 {
                let blue = [35u8, 105, 155, 255];
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        blue.as_ptr(),
                        pixels.add((z * pitch as usize + x) * 4),
                        4,
                    );
                }
                continue;
            }
            let color = sim
                .area
                .rsc
                .textures
                .get(tex)
                .and_then(|t| t.get(64 * 128 + 64))
                .copied()
                .unwrap_or(0);
            let mut rgba = c2_core::color::rgb555_to_rgba8(color, 255);
            let light = u32::from(sim.area.map.light[1][i]); // the full-day light map
            for c in &mut rgba[..3] {
                *c = (u32::from(*c) * light / 255) as u8;
            }
            unsafe {
                core::ptr::copy_nonoverlapping(
                    rgba.as_ptr(),
                    pixels.add((z * pitch as usize + x) * 4),
                    4,
                );
            }
        }
    }
    0
}
#[no_mangle]
pub extern "C" fn c2_map_player(
    ptr: *mut core::ffi::c_void,
    x: *mut f32,
    z: *mut f32,
    dx: *mut f32,
    dz: *mut f32,
) {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let (yaw, _) = sim.hunt.player.camera_angles();
    unsafe {
        *x = sim.hunt.player.x / 256.0;
        *z = sim.hunt.player.z / 256.0;
        *dx = libm::sinf(yaw);
        *dz = -libm::cosf(yaw);
    }
}

#[no_mangle]
pub extern "C" fn c2_scenery_camera(ptr: *mut core::ffi::c_void, out: *mut f32) {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let (eye, a, b) = sim.hunt.camera();
    let values = [
        eye[0],
        eye[1],
        eye[2],
        0.0,
        libm::sinf(a),
        libm::cosf(a),
        libm::sinf(b),
        libm::cosf(b),
    ];
    unsafe {
        core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
    }
}

// Static render dependencies include the player's terrain-window anchor even
// when the death camera has moved away from the player. No animated state is
// read by terrain, scenery, water or sky generation in this renderer.
#[no_mangle]
pub extern "C" fn c2_static_view_key(ptr: *mut core::ffi::c_void, out: *mut f32) {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let (eye, yaw, pitch) = sim.hunt.camera();
    let key = [
        eye[0],
        eye[1],
        eye[2],
        yaw,
        pitch,
        (sim.hunt.player.x / 256.0) as i32 as f32,
        (sim.hunt.player.z / 256.0) as i32 as f32,
    ];
    unsafe {
        core::ptr::copy_nonoverlapping(key.as_ptr(), out, key.len());
    }
}

// The original sky image for the time of day, converted to a linear RGBA GX2 texture.
#[no_mangle]
pub extern "C" fn c2_sky_texture(ptr: *mut core::ffi::c_void, pixels: *mut u8, pitch: u32) -> i32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let skies = &sim.area.rsc.skies;
    let sky = if skies[sim.area.time as usize].len() == 256 * 256 {
        &skies[sim.area.time as usize]
    } else {
        &skies[0]
    };
    if pitch < 256 || sky.len() != 256 * 256 {
        return -1;
    }
    for z in 0..256usize {
        for x in 0..256usize {
            let rgba = if let Some(cycle) = sim.cycle {
                let w = cycle.weights();
                let colors: [[u8; 4]; 3] = core::array::from_fn(|i| {
                    c2_core::color::rgb555_to_rgba8(
                        skies[i].get(z * 256 + x).copied().unwrap_or(0),
                        255,
                    )
                });
                core::array::from_fn(|k| {
                    (0..3)
                        .map(|i| colors[i][k] as f32 * w[i])
                        .sum::<f32>()
                        .clamp(0.0, 255.0) as u8
                })
            } else {
                c2_core::color::rgb555_to_rgba8(sky[z * 256 + x], 255)
            };
            unsafe {
                core::ptr::copy_nonoverlapping(
                    rgba.as_ptr(),
                    pixels.add((z * pitch as usize + x) * 4),
                    4,
                );
            }
        }
    }
    unsafe {
        night_vision_rows(sim, pixels, pitch, 256, 256);
    }
    0
}

// Horizon/fog color for the time of day, from the original area resources.
#[no_mangle]
pub extern "C" fn c2_fog_color(ptr: *mut core::ffi::c_void, out: *mut f32) {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if let Some(cycle) = sim.cycle {
        let w = cycle.weights();
        for k in 0..3 {
            let c: f32 = (0..3)
                .map(|i| {
                    let c = sim.area.rsc.fade_rgb[i][k] as f32;
                    let c = if i == 0 {
                        (c * DAWN_TINT[k] as f32 / 256.0).min(255.0)
                    } else {
                        c
                    };
                    c * w[i]
                })
                .sum();
            let c = if sim.night_vision && k != 1 { 0.0 } else { c };
            let ambient = if sim.night_vision {
                1.0
            } else {
                1.0 - 0.88 * w[2]
            };
            unsafe {
                *out.add(k) = c.clamp(0.0, 255.0) * ambient / 255.0;
            }
        }
        return;
    }
    let warm = sim.area.time == c2_core::area::TimeOfDay::Dusk;
    for (i, c) in sim.area.sky_rgb().iter().enumerate() {
        let c = if warm {
            *c * DAWN_TINT[i] as i32 / 256
        } else {
            *c
        };
        unsafe {
            *out.add(i) = c.clamp(0, 255) as f32 / 255.0;
        }
    }
}

// A single camera-following cloud plane avoids grid seams. The shader computes
// the distance fade per pixel, so extra subdivisions are unnecessary.
#[no_mangle]
pub extern "C" fn c2_sky_vertices(
    ptr: *mut core::ffi::c_void,
    positions: *mut f32,
    attribs: *mut f32,
) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let (eye, a, b) = sim.hunt.camera();
    let (sa, ca) = (libm::sinf(a), libm::cosf(a));
    let (sb, cb) = (libm::sinf(b), libm::cosf(b));
    for (i, (x, z)) in [
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (-1.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
    ]
    .iter()
    .enumerate()
    {
        let wx = x * 1_000_000.0;
        let wz = z * 1_000_000.0;
        let wy = 32768.0;
        let side = wx * ca + wz * sa;
        let forward = wx * sa - wz * ca;
        let up = wy * cb + forward * sb;
        let depth = forward * cb - wy * sb;
        let pos = [side * 0.75, up * 1.333, 0.0, depth];
        let attr = [
            (eye[0] + wx) * 0.002 / 256.0,
            (eye[2] + wz) * 0.002 / 256.0,
            1.0,
            0.0,
        ];
        unsafe {
            core::ptr::copy_nonoverlapping(pos.as_ptr(), positions.add(i * 4), 4);
            core::ptr::copy_nonoverlapping(attr.as_ptr(), attribs.add(i * 4), 4);
        }
    }
    6
}

// Build only objects that become visible; keep their world-space faces grouped
// by map chunk. Evict least-recently-used chunks to bound cached mesh memory.
fn cache_scenery_object(sim: &mut Simulation, x: usize, z: usize, id: usize) -> CachedGeometry {
    let i = z * 1024 + x;
    let turns = ((sim.area.map.flags[i] >> 2) & 3) as u8;
    let ox = x as f32 * 256.0 + 128.0;
    let oy = sim.area.map.object_height[i] as f32 * 64.0;
    let oz = z as f32 * 256.0 + 128.0;
    let model = &sim.models[id];
    for (q, pos) in model.positions.iter().zip(sim.transformed.iter_mut()) {
        let (vx, vz) = match turns {
            1 => (q[2], -q[0]),
            2 => (-q[0], -q[2]),
            3 => (-q[2], q[0]),
            _ => (q[0], q[2]),
        };
        *pos = [ox + vx, oy + q[1], oz + vz, 1.0];
    }
    let light = sim.object_lights[i];
    let mut positions = Vec::with_capacity(model.faces.len() * 3);
    let mut attrs = Vec::with_capacity(model.faces.len() * 3);
    for (face, face_uvs) in model.faces.iter().zip(&sim.model_uvs[id]) {
        for k in 0..3 {
            positions.push(sim.transformed[face.v[k] as usize]);
            attrs.push([
                face_uvs[k][0],
                face_uvs[k][1],
                light,
                static_scene::cutout_attr(face),
            ]);
        }
    }
    CachedGeometry { positions, attrs }
}

fn emit_cached(
    vertices: &CachedGeometry,
    positions: *mut f32,
    attribs: *mut f32,
    n: &mut usize,
    capacity: usize,
) -> bool {
    let count = vertices
        .positions
        .len()
        .min(capacity.saturating_sub(*n) / 3 * 3);
    unsafe {
        core::ptr::copy_nonoverlapping(
            vertices.positions.as_ptr().cast::<f32>(),
            positions.add(*n * 4),
            count * 4,
        );
        core::ptr::copy_nonoverlapping(
            vertices.attrs.as_ptr().cast::<f32>(),
            attribs.add(*n * 4),
            count * 4,
        );
    }
    *n += count;
    count == vertices.positions.len()
}

// Populate a bounded list of nearby static object triangles. Never emit a
// partial face if the supplied GPU buffers fill up.
#[no_mangle]
pub extern "C" fn c2_scenery_vertices(
    ptr: *mut core::ffi::c_void,
    positions: *mut f32,
    attribs: *mut f32,
    capacity: u32,
) -> u32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    let p = &sim.hunt.player;
    let (eye, a, b) = sim.hunt.camera();
    let (sa, ca) = (libm::sinf(a), libm::cosf(a));
    let (sb, cb) = (libm::sinf(b), libm::cosf(b));
    let cx = (p.x / 256.0) as i32;
    let cz = (p.z / 256.0) as i32;
    let mut n = 0usize;
    sim.scenery_candidates
        .update(&sim.area.map.objects, sim.models.len(), (cx, cz));
    for candidate in 0..sim.scenery_candidates.cells.len() {
        let i = sim.scenery_candidates.cells[candidate];
        let (x, z) = ((i % 1024) as i32, (i / 1024) as i32);
        let id = sim.area.map.objects[i] as usize;
        let ox = x as f32 * 256.0 + 128.0;
        let oy = sim.area.map.object_height[i] as f32 * 64.0;
        let oz = z as f32 * 256.0 + 128.0;
        if !visible_sphere(
            ox - eye[0],
            oy - eye[1],
            oz - eye[2],
            sim.model_radii[id],
            sa,
            ca,
            sb,
            cb,
        ) {
            continue;
        }
        let x = x as usize;
        let z = z as usize;
        let chunk_id = (z / CACHE_CHUNK_CELLS) * CACHE_CHUNKS_PER_SIDE + x / CACHE_CHUNK_CELLS;
        let slot = (z % CACHE_CHUNK_CELLS) * CACHE_CHUNK_CELLS + x % CACHE_CHUNK_CELLS;
        let missing = sim.chunks[chunk_id]
            .as_ref()
            .and_then(|c| c.objects[slot].as_ref())
            .is_none();
        if missing {
            let vertices = cache_scenery_object(sim, x, z, id);
            let bytes = (vertices.positions.capacity() + vertices.attrs.capacity())
                * core::mem::size_of::<[f32; 4]>();
            if bytes > CACHE_LIMIT {
                if !emit_cached(&vertices, positions, attribs, &mut n, capacity as usize) {
                    return n as u32;
                }
                continue;
            }
            while sim.cache_bytes + bytes > CACHE_LIMIT {
                let victim = sim
                    .chunks
                    .iter()
                    .enumerate()
                    .filter_map(|(index, c)| c.as_ref().map(|v| (index, v.last_used)))
                    .min_by_key(|&(_, used)| used)
                    .map(|(index, _)| index);
                let Some(victim) = victim else {
                    break;
                };
                if let Some(old) = sim.chunks[victim].take() {
                    sim.cache_bytes -= old.bytes;
                }
            }
            let chunk = sim.chunks[chunk_id].get_or_insert_with(SceneryChunk::new);
            chunk.bytes += bytes;
            sim.cache_bytes += bytes;
            chunk.objects[slot] = Some(vertices);
        }
        sim.cache_clock = sim.cache_clock.wrapping_add(1);
        let chunk = sim.chunks[chunk_id].as_mut().unwrap();
        chunk.last_used = sim.cache_clock;
        if !emit_cached(
            chunk.objects[slot].as_ref().unwrap(),
            positions,
            attribs,
            &mut n,
            capacity as usize,
        ) {
            return n as u32;
        }
    }
    n as u32
}

// Keep nearby scenery in all directions resident, updating it when the player
// changes cell (see ResidentScenery). `reset` forces a full rebuild (the legacy
// path shares these buffers). The vertex ranges written go to `written` for the
// cache flush. Returns the vertices written, or -1 if the window cannot fit (or
// `capacity` ranges are too few); C then keeps the legacy visible-stream path.
// The existing 1,048,576-vertex GPU streams are reused, not extra resident copies.
#[no_mangle]
pub extern "C" fn c2_scenery_resident_prepare(
    ptr: *mut core::ffi::c_void,
    reset: i32,
    positions: *mut f32,
    attrs: *mut f32,
    capacity: u32,
    written: *mut static_scene::DrawRange,
    written_capacity: u32,
    written_count: *mut u32,
) -> i32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    if reset != 0 {
        sim.resident_scenery.invalidate();
    }
    let cell = (
        (sim.hunt.player.x / 256.0) as i32,
        (sim.hunt.player.z / 256.0) as i32,
    );
    unsafe {
        *written_count = 0;
    }
    let Simulation {
        area,
        models,
        model_uvs,
        model_radii,
        object_lights,
        transformed,
        scenery_candidates,
        resident_scenery,
        scenery_written,
        ..
    } = sim;
    let updated = resident_scenery.update(
        scenery_candidates,
        &area.map.objects,
        models.len(),
        cell,
        capacity,
        |i| models[area.map.objects[i] as usize].faces.len(),
        |i, n| {
            let id = area.map.objects[i] as usize;
            let center = [
                (i % 1024) as f32 * 256.0 + 128.0,
                area.map.object_height[i] as f32 * 64.0,
                (i / 1024) as f32 * 256.0 + 128.0,
            ];
            let count = unsafe {
                static_scene::emit_scenery_model(
                    &models[id],
                    &model_uvs[id],
                    object_lights[i],
                    center,
                    ((area.map.flags[i] >> 2) & 3) as u8,
                    transformed,
                    positions.add(n as usize * 4),
                    attrs.add(n as usize * 4),
                )
            };
            static_scene::ResidentObject {
                center,
                radius: model_radii[id],
                range: static_scene::DrawRange { first: n, count },
            }
        },
        scenery_written,
    );
    if updated.is_none() || scenery_written.len() > written_capacity as usize {
        resident_scenery.invalidate();
        return -1;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(scenery_written.as_ptr(), written, scenery_written.len());
        *written_count = scenery_written.len() as u32;
    }
    scenery_written.iter().map(|r| r.count).sum::<u32>() as i32
}
#[no_mangle]
pub extern "C" fn c2_scenery_resident_ranges(
    ptr: *mut core::ffi::c_void,
    ranges: *mut static_scene::DrawRange,
    capacity: u32,
    vertices: *mut u32,
) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    if (capacity as usize) < sim.resident_scenery.objects.len() {
        unsafe {
            *vertices = 0;
        }
        return u32::MAX;
    }
    let out = unsafe { core::slice::from_raw_parts_mut(ranges, capacity as usize) };
    let (eye, yaw, pitch) = sim.hunt.camera();
    let (count, total) =
        static_scene::resident_ranges(&sim.resident_scenery.objects, eye, yaw, pitch, out);
    unsafe {
        *vertices = total;
    }
    count as u32
}

// Keep the terrain/water window in world space on the GPU, rewriting only the
// cells that entered it. `reset` forces a full rewrite (the legacy path shares
// these buffers). Written vertex ranges go to `written` for the cache flush;
// returns the cells rewritten, or u32::MAX if `capacity` ranges are too few.
#[no_mangle]
pub extern "C" fn c2_terrain_resident_update(
    ptr: *mut core::ffi::c_void,
    reset: i32,
    terrain_positions: *mut f32,
    terrain_attrs: *mut f32,
    water_positions: *mut f32,
    water_attrs: *mut f32,
    written: *mut static_scene::DrawRange,
    capacity: u32,
    written_count: *mut u32,
) -> u32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    if reset != 0 {
        sim.resident_terrain.invalidate();
    }
    let cell = (
        (sim.hunt.player.x / 256.0) as i32,
        (sim.hunt.player.z / 256.0) as i32,
    );
    let cells = unsafe {
        sim.resident_terrain.update(
            &sim.area,
            &sim.terrain_cache,
            cell,
            (terrain_positions, terrain_attrs),
            (water_positions, water_attrs),
            &mut sim.terrain_written,
        )
    };
    if sim.terrain_written.len() > capacity as usize {
        unsafe {
            *written_count = 0;
        }
        return u32::MAX;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(
            sim.terrain_written.as_ptr(),
            written,
            sim.terrain_written.len(),
        );
        *written_count = sim.terrain_written.len() as u32;
    }
    cells
}
#[no_mangle]
pub extern "C" fn c2_terrain_resident_ranges(
    ptr: *mut core::ffi::c_void,
    terrain: *mut static_scene::DrawRange,
    water: *mut static_scene::DrawRange,
    capacity: u32,
    terrain_count: *mut u32,
    terrain_vertices: *mut u32,
    water_count: *mut u32,
    water_vertices: *mut u32,
) {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    assert!(
        capacity as usize >= static_scene::BLOCK_COUNT,
        "terrain range capacity {capacity}"
    );
    let terrain = unsafe { core::slice::from_raw_parts_mut(terrain, capacity as usize) };
    let water = unsafe { core::slice::from_raw_parts_mut(water, capacity as usize) };
    let (eye, yaw, pitch) = sim.hunt.camera();
    let (tn, tv, wn, wv) = sim.resident_terrain.ranges(eye, yaw, pitch, terrain, water);
    unsafe {
        *terrain_count = tn as u32;
        *terrain_vertices = tv;
        *water_count = wn as u32;
        *water_vertices = wv;
    }
}

// Emit water only when all four corners belong to water, matching the
// existing PC renderer. This first pass is opaque and has no animation.
#[no_mangle]
pub extern "C" fn c2_water_vertices(
    ptr: *mut core::ffi::c_void,
    positions: *mut f32,
    attribs: *mut f32,
) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let p = &sim.hunt.player;
    let (eye, a, b) = sim.hunt.camera();
    let (sa, ca) = (libm::sinf(a), libm::cosf(a));
    let (sb, cb) = (libm::sinf(b), libm::cosf(b));
    let cx = (p.x / 256.0) as i32;
    let cz = (p.z / 256.0) as i32;
    let mut n = 0usize;
    for dz in -74i32..74 {
        for dx in -74i32..74 {
            let x = cx + dx;
            let z = cz + dz;
            if x < 0 || z < 0 || x >= 1023 || z >= 1023 {
                continue;
            }
            let i = z as usize * 1024 + x as usize;
            let w = sim.area.map.water[i] as usize;
            let Some(water) = sim.area.rsc.waters.get(w) else {
                continue;
            };
            if [i + 1, i + 1024, i + 1025]
                .iter()
                .any(|&j| sim.area.map.water[j] == c2_core::area::NO_WATER)
            {
                continue;
            }
            let Some(level) = sim.area.water_level(x as usize, z as usize) else {
                continue;
            };
            if !visible_sphere(
                x as f32 * 256.0 + 128.0 - eye[0],
                level - eye[1],
                z as f32 * 256.0 + 128.0 - eye[2],
                182.0,
                sa,
                ca,
                sb,
                cb,
            ) {
                continue;
            }
            let tex = (water.texture_index.max(0) as usize)
                .min(sim.area.rsc.textures.len().saturating_sub(1));
            for (ox, oz) in [(0, 0), (1, 0), (1, 1), (0, 0), (1, 1), (0, 1)] {
                let wx = (x + ox) as f32 * 256.0 - eye[0];
                let wy = level - eye[1];
                let wz = (z + oz) as f32 * 256.0 - eye[2];
                let side = wx * ca + wz * sa;
                let forward = wx * sa - wz * ca;
                let up = wy * cb + forward * sb;
                let depth = forward * cb - wy * sb;
                let pos = [
                    side * 0.75,
                    up * 1.333,
                    (32768.0 / (32768.0 - 16.0)) * (depth - 16.0),
                    depth,
                ];
                let u = ((tex % 16) as f32 * 128.0 + 0.9465 + ox as f32 * 126.107) / 2048.0;
                let v = ((tex / 16) as f32 * 128.0 + 0.9465 + oz as f32 * 126.107) / 2048.0;
                let attr = [
                    u,
                    v,
                    static_scene::water_marker(&sim.area, x + ox, z + oz),
                    0.0,
                ];
                unsafe {
                    core::ptr::copy_nonoverlapping(pos.as_ptr(), positions.add(n * 4), 4);
                    core::ptr::copy_nonoverlapping(attr.as_ptr(), attribs.add(n * 4), 4);
                }
                n += 1;
            }
        }
    }
    n as u32
}

// A bounded diagnostic mesh, with GX2-compatible perspective depth. The C
// caller supplies capacity for 148*148*6 float4 vertices in each buffer.
#[no_mangle]
pub extern "C" fn c2_terrain_vertices(
    ptr: *mut core::ffi::c_void,
    positions: *mut f32,
    colors: *mut f32,
) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    let (eye, yaw, pitch) = sim.hunt.camera();
    let cell = (
        (sim.hunt.player.x / 256.0) as i32,
        (sim.hunt.player.z / 256.0) as i32,
    );
    unsafe {
        sim.terrain_cache
            .emit(&sim.area, eye, yaw, pitch, cell, positions, colors)
    }
}

// ---- The menus (menu.rs), for C. The handle lives for the whole app, so the
// picks survive between hunts. `font` is the console's system font (shared,
// never freed) or null for the built-in bitmap font.
#[no_mangle]
pub extern "C" fn c2_menu_new(font: *const u8, len: u32) -> *mut core::ffi::c_void {
    let bytes: Option<&'static [u8]> = if font.is_null() || len == 0 {
        None
    } else {
        Some(unsafe { core::slice::from_raw_parts(font, len as usize) })
    };
    Box::into_raw(Box::new(menu::Menu::new(ui::Font::new(bytes)))).cast()
}
fn menu_ref<'a>(ptr: *mut core::ffi::c_void) -> &'a mut menu::Menu {
    unsafe { &mut *ptr.cast::<menu::Menu>() }
}
/// Opens the install in the app's SD folder (its `FILES.TXT` index and
/// `INFO.TXT`, then its rules and menu files) for the menus and hunts.
/// Returns 0; -1 without an index, -2 without rules (`_RES.TXT`).
#[no_mangle]
pub extern "C" fn c2_install_open(ptr: *mut core::ffi::c_void) -> i32 {
    let mark = |m: &str| unsafe { c2_checkpoint(m.as_ptr(), m.len()) };
    let Some(index) = sd_read("FILES.TXT") else {
        return -1;
    };
    mark("Install: index read");
    let files = alloc::string::String::from_utf8_lossy(&index)
        .lines()
        .map(alloc::string::String::from)
        .collect();
    let info = install::Info::parse(&alloc::string::String::from_utf8_lossy(
        &sd_read("INFO.TXT").unwrap_or_default(),
    ));
    let mut vfs = c2_vfs::Vfs::new();
    vfs.push("sd", Box::new(SdBackend { files }));
    mark("Install: rules...");
    let rules = install::Rules::load(&vfs);
    mark(if rules.is_some() {
        "Install: rules parsed; menu lists..."
    } else {
        "Install: no rules"
    });
    let Some(inst) = install::Install::open_traced(vfs, info, &mark) else {
        return -2;
    };
    menu_ref(ptr).set_install(inst);
    0
}
#[no_mangle]
pub extern "C" fn c2_menu_load_settings(ptr: *mut core::ffi::c_void, data: *const u8, len: u32) {
    if data.is_null() {
        return;
    }
    menu_ref(ptr).load_settings(&alloc::string::String::from_utf8_lossy(unsafe {
        core::slice::from_raw_parts(data, len as usize)
    }));
}
/// The settings file's text in `out`; returns its length (0 if it does not fit).
#[no_mangle]
pub extern "C" fn c2_menu_settings(
    ptr: *mut core::ffi::c_void,
    out: *mut u8,
    capacity: u32,
) -> u32 {
    let text = menu_ref(ptr).settings_text();
    if text.len() > capacity as usize {
        return 0;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len());
    }
    text.len() as u32
}
/// 1 if the settings have logging on.
#[no_mangle]
pub extern "C" fn c2_menu_logging(ptr: *mut core::ffi::c_void) -> u32 {
    menu_ref(ptr).logging() as u32
}
/// The same, from a settings file's text, for before the menu exists.
#[no_mangle]
pub extern "C" fn c2_settings_logging(data: *const u8, len: u32) -> u32 {
    if data.is_null() {
        return 0;
    }
    let text = unsafe { core::slice::from_raw_parts(data, len as usize) };
    u32::from(
        text.split(|&b| b == b'\n')
            .any(|line| line.trim_ascii() == b"logging=1"),
    )
}
/// Open the title (death = 0) or the death screen with its shots and kills.
#[no_mangle]
pub extern "C" fn c2_menu_open(ptr: *mut core::ffi::c_void, death: u32, shots: u32, kills: u32) {
    let m = menu_ref(ptr);
    if death != 0 {
        m.open_death(shots, kills)
    } else {
        m.open_title()
    }
}
/// Button edges (menu.rs `button`); 1 if the menu changed.
#[no_mangle]
pub extern "C" fn c2_menu_input(ptr: *mut core::ffi::c_void, buttons: u32) -> u32 {
    let m = menu_ref(ptr);
    let changed = m.input(buttons) as u32;
    hunt_end_ffi::write_missions(m);
    changed
}
/// A GamePad touch in its 854x480 pixels; 1 if it hit something.
#[no_mangle]
pub extern "C" fn c2_menu_touch(ptr: *mut core::ffi::c_void, x: f32, y: f32) -> u32 {
    let m = menu_ref(ptr);
    let hit = m.touch(x * ui::WIDTH / 854.0, y * ui::HEIGHT / 480.0) as u32;
    hunt_end_ffi::write_missions(m);
    hit
}
#[no_mangle]
pub extern "C" fn c2_menu_action(ptr: *mut core::ffi::c_void) -> u32 {
    menu_ref(ptr).action as u32
}
#[no_mangle]
pub extern "C" fn c2_menu_choice(ptr: *mut core::ffi::c_void, out: *mut hunt_setup::HuntChoice) {
    unsafe {
        *out = menu_ref(ptr).choice;
    }
}
/// The hunt overlay (overlay.rs): redraws its changed regions into the
/// 1024x512 RGBA8 texture (`pitch` in pixels) and writes the visible quads
/// (6 vertices each, 4 floats) into `pos` and `uv` (room for 5). Returns
/// the quad count, plus 256 if the texture changed.
#[no_mangle]
pub extern "C" fn c2_overlay_draw(
    ui: *mut core::ffi::c_void,
    ptr: *mut core::ffi::c_void,
    pixels: *mut u8,
    pitch: u32,
    pos: *mut f32,
    uv: *mut f32,
    flags: u32,
) -> u32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    let m: &menu::Menu = menu_ref(ui);
    let px =
        unsafe { core::slice::from_raw_parts_mut(pixels, pitch as usize * overlay::TEX_H * 4) };
    let n = overlay::MAX_QUADS * overlay::QUAD_FLOATS;
    let (pos, uv) = unsafe {
        (
            core::slice::from_raw_parts_mut(pos, n),
            core::slice::from_raw_parts_mut(uv, n),
        )
    };
    let view = overlay::View {
        menu: m,
        hunt: &sim.hunt,
        area: &sim.area,
        map: flags & 1 != 0,
        map_mobile: sim.choice.map_mobile != 0,
        hints: sim.choice.hints != 0,
        notice: &sim.notice,
        ask: sim.ask,
        units_us: m.choice.units_us != 0,
        night: sim.choice.time == 2,
        cross: if sim.hunt.scope_cross() {
            sim.aim.get()
        } else {
            None
        },
        masked: masked(sim),
    };
    let canvas = &mut overlay::canvas(px, pitch as usize);
    let screen = sim.debrief.as_ref().and_then(|d| d.view(&sim.hunt));
    let (quads, changed) = match screen {
        Some(screen) => debrief::draw(&mut sim.overlay, m, &screen, canvas, pos, uv),
        None => sim.overlay.draw(m, &view, canvas, pos, uv),
    };
    quads as u32 | if changed { 256 } else { 0 }
}

/// The GamePad's mission HUD (`mission_hud.rs`): draws the button or the
/// status screen into its own 1024x1024 texture and the one quad (6
/// vertices of 4 floats each) for the GamePad's view. Returns the quad count
/// (0 or 1), plus 256 if the texture changed.
#[no_mangle]
pub extern "C" fn c2_mission_hud_draw(
    ui: *mut core::ffi::c_void,
    ptr: *mut core::ffi::c_void,
    pixels: *mut u8,
    pitch: u32,
    pos: *mut f32,
    uv: *mut f32,
) -> u32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    let m: &menu::Menu = menu_ref(ui);
    let px =
        unsafe { core::slice::from_raw_parts_mut(pixels, pitch as usize * mission_hud::TEX_H * 4) };
    let (pos, uv) = unsafe {
        (
            core::slice::from_raw_parts_mut(pos, mission_hud::QUAD_FLOATS),
            core::slice::from_raw_parts_mut(uv, mission_hud::QUAD_FLOATS),
        )
    };
    sim.mission_hud.draw(
        m,
        &sim.hunt,
        &mut mission_hud::canvas(px, pitch as usize),
        pos,
        uv,
    )
}

/// A GamePad touch (854x480) for the mission HUD: 1 if it took it (the
/// button, or anything on the status screen), 0 otherwise.
#[no_mangle]
pub extern "C" fn c2_mission_hud_touch(ptr: *mut core::ffi::c_void, x: f32, y: f32) -> u32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    sim.mission_hud.touch(&sim.hunt, x, y) as u32
}

/// A tap on the GamePad map: teleport to world (`x`, `z`) if the option is
/// on; says why not otherwise. Returns 1 if it started.
#[no_mangle]
pub extern "C" fn c2_teleport(ptr: *mut core::ffi::c_void, x: f32, z: f32) -> u32 {
    let sim = unsafe { &mut *ptr.cast::<Simulation>() };
    if !sim.hunt.can_teleport() || sim.debrief.as_ref().is_some_and(|d| d.blocks_hunt()) {
        return 0;
    }
    match sim.hunt.request_teleport(&sim.area, x, z) {
        Ok(()) => 1,
        Err(e) => {
            sim.notice.message(e, 2000);
            0
        }
    }
}

/// After every display's texture is redrawn: the next draw only repaints what
/// changes from here.
#[no_mangle]
pub extern "C" fn c2_menu_drawn(ptr: *mut core::ffi::c_void) {
    menu_ref(ptr).drawn();
}
/// One menu frame (the DHC OS boot log's clock, and a sixtieth of a second
/// for a save that waits); 1 if the screen changed.
#[no_mangle]
pub extern "C" fn c2_menu_tick(ptr: *mut core::ffi::c_void) -> u32 {
    let m = menu_ref(ptr);
    let saved = hunt_end_ffi::retry_saves(m, 16);
    (m.tick() || saved) as u32
}
/// Draw the menu into an RGBA8 surface (`pitch` in pixels): only what changed
/// since `c2_menu_drawn`, so the surface must keep its previous contents.
/// `surface`: 0 the TV, 1 the GamePad (the Field Guide differs between them).
#[no_mangle]
pub extern "C" fn c2_menu_draw(
    ptr: *mut core::ffi::c_void,
    pixels: *mut u8,
    pitch: u32,
    width: u32,
    height: u32,
    surface: u32,
) {
    let px =
        unsafe { core::slice::from_raw_parts_mut(pixels, pitch as usize * height as usize * 4) };
    let surface = if surface == 1 {
        menu::Surface::GamePad
    } else {
        menu::Surface::Tv
    };
    menu_ref(ptr).draw(
        &mut ui::Canvas::new(px, pitch as usize, width as usize, height as usize),
        surface,
    );
}

// The panic's place and message as a C string for the SD log and the error
// screen (truncated to fit; no allocation).
#[cfg(not(test))]
#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    struct Line {
        buf: [u8; 256],
        len: usize,
    }
    impl core::fmt::Write for Line {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for &b in s.as_bytes() {
                if self.len + 1 < self.buf.len() {
                    self.buf[self.len] = b;
                    self.len += 1;
                }
            }
            Ok(())
        }
    }
    static mut LINE: Line = Line {
        buf: [0; 256],
        len: 0,
    };
    let line = unsafe { &mut *core::ptr::addr_of_mut!(LINE) };
    line.len = 0;
    let _ = match info.location() {
        Some(at) => core::fmt::write(
            line,
            format_args!(
                "Rust panic at {}:{}: {}",
                at.file(),
                at.line(),
                info.message()
            ),
        ),
        None => core::fmt::write(line, format_args!("Rust panic: {}", info.message())),
    };
    line.buf[line.len] = 0;
    unsafe { c2_move_panic(line.buf.as_ptr()) }
}

/// Experimental GPU grading; keeps cached geometry and its shadow pattern.
#[no_mangle]
pub extern "C" fn c2_daylight(
    ptr: *mut core::ffi::c_void,
    out: *mut f32,
    flashlight: *mut f32,
) -> u32 {
    let sim = unsafe { &*ptr.cast::<Simulation>() };
    unsafe {
        *flashlight = if sim.flashlight { 1.0 } else { 0.0 };
    }
    let Some(cycle) = sim.cycle else {
        unsafe {
            core::ptr::copy_nonoverlapping([0.0f32, 0.0, 1.0, 1.0].as_ptr(), out, 4);
        }
        return 0;
    };
    let w = cycle.weights();
    let mean: f32 = (0..3).map(|i| sim.daylight_mean[i] * w[i]).sum();
    let gain = mean / sim.daylight_mean[sim.area.time as usize].max(1.0);
    let ambient = if sim.night_vision {
        1.0
    } else {
        1.0 - 0.88 * w[2]
    };
    unsafe {
        core::ptr::copy_nonoverlapping(
            [
                w[0],
                if sim.night_vision { 1.0 } else { 0.0 },
                gain * ambient,
                ambient,
            ]
            .as_ptr(),
            out,
            4,
        );
    }
    (sim.hunt.real_time.max(0) as u32 / 1000) + 1
}

#[cfg(test)]
mod weapon_order_tests {
    use super::*;
    use c2_formats::model::face_flags;

    fn face(flags: u16) -> c2_core::model::PreparedFace {
        c2_core::model::PreparedFace {
            v: [0, 1, 2],
            uv: [[0.0; 2]; 3],
            flags,
        }
    }

    #[test]
    fn blended_faces_follow_the_solid_and_keyed_ones() {
        // A holo sight's glass sits between the body and a keyed decal.
        let model = PreparedModel {
            positions: Vec::new(),
            faces: alloc::vec![
                face(0),
                face(face_flags::TRANSPARENT),
                face(face_flags::OPACITY),
                face(face_flags::TRANSPARENT),
                face(0)
            ],
            texture_rgba: Vec::new(),
        };
        let posed = [[0.0f32; 3]; 3];
        let mut positions = alloc::vec![0.0f32; 64 * 4];
        let mut attrs = alloc::vec![0.0f32; 64 * 4];
        let mut n = 0usize;
        let place = |v: [f32; 3]| [v[0], v[1], v[2], 1.0];
        emit_model(
            positions.as_mut_ptr(),
            attrs.as_mut_ptr(),
            &mut n,
            64,
            &model,
            &posed,
            0,
            &place,
            Some(false),
        );
        let start = n;
        emit_model(
            positions.as_mut_ptr(),
            attrs.as_mut_ptr(),
            &mut n,
            64,
            &model,
            &posed,
            0,
            &place,
            Some(true),
        );
        assert_eq!((start, n), (9, 15));
        let cutout: Vec<f32> = (0..n).map(|i| attrs[i * 4 + 3]).collect();
        assert!(
            cutout[..start].iter().all(|&c| c < 1.5),
            "solid and keyed first"
        );
        assert!(cutout[..3].iter().all(|&c| c == 0.0) && cutout[3..6].iter().all(|&c| c == 1.0));
        assert!(cutout[start..].iter().all(|&c| c == 2.0), "blended last");
    }
}
