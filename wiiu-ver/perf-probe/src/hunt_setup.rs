//! A hunt from the install's game (`install.rs`): its area, the animals
//! and weapons picked, placed as this port places them (the original
//! game's data) or by the Modder's Edition's spawn tables. Characters keep
//! their `_RES.TXT` numbers (the hunter is 0 in the original's), as the
//! saves do, so saves work on the PC and the 3DS too.
use alloc::{format, string::String, vec::Vec};
use c2_core::{
    area::Area,
    dino::{self, Character, Herd, Species},
    game::{Hunt, HuntOptions, MissionPlan, SurvivalKind, SurvivalOptions, WeaponInfo, Weapons},
    load,
    player::Player,
    rng::MsRand,
};
use c2_formats::{bits::Bits, car::Car, mee::Tables, sav::Save, tga::Picture};

use crate::install::{HuntRules, Install, Roam, Role};
use crate::pick_mask::PickMask;

pub const AMBIENT_POPULATION: usize = 18;
pub const TARGET_POPULATION: usize = 48;
/// Model slots in the actor atlas (2048x2048, 256x256 each); the last
/// slot's corner holds blood's texel.
pub const MODEL_SLOTS: usize = 63;
/// The view model's own depth range (camera units): it is drawn into the
/// front of the depth buffer, so its parts hide each other but the world never
/// hides it (main.c, as the 3DS does).
pub const GUN_NEAR: f32 = 1.0;
pub const GUN_FAR: f32 = 4096.0;
/// Clip-space z for a view-model vertex `depth` units ahead (w = depth):
/// z / w runs 0..1 from GUN_NEAR to GUN_FAR.
pub fn gun_clip_z(depth: f32) -> f32 {
    GUN_FAR / (GUN_FAR - GUN_NEAR) * (depth - GUN_NEAR)
}
/// Clip-space x and y per unit of view-model x/depth and y/depth. A gun is
/// drawn with the world's camera (0.75, 1.333). The scope or binocular
/// frame is modelled for the original's 4:3 camera (`CameraW` = 1.25
/// `VideoCX`, tan 0.8 across and 0.6 down, times 3 in optic mode), whose
/// view is the whole screen: its edge texels reach the screen's edges
/// there, so it uses those scales (1.25 and 1/0.6 per zoom) whatever the
/// screen's shape, and never less than the original's 3x so a dialect
/// gun's smaller zoom still covers the view. Through the world's wider
/// camera the frame filled about 84% of the screen.
pub fn gun_ndc_scale(optic: bool, zoom: f32) -> (f32, f32) {
    if optic {
        let z = zoom.max(3.0);
        (1.25 * z, z / 0.6)
    } else {
        (0.75 * zoom, 1.333 * zoom)
    }
}
/// Snowflakes at most (the 3DS's).
const SNOW_MAX: usize = 300;

/// Everything the hunt menu picks, shared with C (`HuntChoice` in menu.h).
/// Flags are 0 or 1.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HuntChoice {
    /// Index in `Install::areas`.
    pub area: u32,
    /// 0 dawn, 1 day, 2 night.
    pub time: u32,
    /// Bit n: `Install::animals[n]` (up to `pick_mask::PICKS`).
    pub animals: PickMask,
    /// Bit n: `_RES.TXT` weapon n.
    pub weapons: PickMask,
    pub radar: u32,
    pub camo: u32,
    pub scent: u32,
    pub double_ammo: u32,
    pub tranq: u32,
    pub observer: u32,
    /// Animals' running speed, 50..=100 (%).
    pub run_pct: u32,
    pub blood: u32,
    pub death_anim: u32,
    /// The small animals that score nothing.
    pub ambient: u32,
    /// Descriptions in US units (`DINOn.TXU`) instead of metric (`.TXM`).
    pub units_us: u32,
    /// `MODE_HUNT`, `MODE_SURVIVAL` or `MODE_TROPHY` (the trophy room).
    pub mode: u32,
    /// A survival's kind: 0 Classic, 1 Modded (`SurvivalKind::ALL`).
    pub survival: u32,
    /// The maps in the mobile game's look (a yellow frame, ring and view
    /// cone) instead of the original's.
    pub map_mobile: u32,
    /// Tapping the GamePad map teleports there (the mobile game's).
    pub teleport: u32,
    /// The controls along the bottom of the TV in a hunt.
    pub hints: u32,
    /// Roaming add-ons listed among the animals; off, they only roam
    /// their own maps (as their makers meant).
    pub all_huntable: u32,
    /// "Show secret dinosaurs on radar" (`c2_core::game::radar`): off by default.
    pub secret_radar: u32,
    /// Experimental visual day/night cycle (Wii U only).
    pub dynamic_time: u32,
    pub night_vision: u32,
    pub flashlight: u32,
    /// Multi ammo (a setting): with the tranquilizer picked, the gear page
    /// asks Half tranq (rounds split between lethal ones and darts, D-pad
    /// Left swaps them in the hunt) or Full tranq; and that answer.
    pub multi_ammo: u32,
    pub half_tranq: u32,
    /// Advanced observer mode (a setting): observing, unlimited instant
    /// teleports, flying (D-pad Left) and stopping time (Y).
    pub free_observer: u32,
    /// Bounded fleeing (a setting, experimental here): scared animals stay
    /// on the map and stop running after a set distance or time.
    pub bounded_flee: u32,
}
// ABI contract with `hunt_choice.h` (tests/hunt_choice_test.c asserts the same
// table). Evaluated by any build, including a host `cargo check`, so a field
// added or moved here without the C header fails the build, not the console.
macro_rules! abi_offsets {
    ($($f:ident = $o:expr),* $(,)?) => {
        $(const _: () = assert!(core::mem::offset_of!(HuntChoice, $f) == $o);)*
    };
}
abi_offsets!(
    area = 0,
    time = 4,
    animals = 8,
    weapons = 72,
    radar = 136,
    camo = 140,
    scent = 144,
    double_ammo = 148,
    tranq = 152,
    observer = 156,
    run_pct = 160,
    blood = 164,
    death_anim = 168,
    ambient = 172,
    units_us = 176,
    mode = 180,
    survival = 184,
    map_mobile = 188,
    teleport = 192,
    hints = 196,
    all_huntable = 200,
    secret_radar = 204,
    dynamic_time = 208,
    night_vision = 212,
    flashlight = 216,
    multi_ammo = 220,
    half_tranq = 224,
    free_observer = 228,
    bounded_flee = 232,
);
const _: () = assert!(core::mem::size_of::<HuntChoice>() == 240);
const _: () = assert!(core::mem::align_of::<HuntChoice>() == 8);
pub const MODE_HUNT: u32 = 0;
pub const MODE_SURVIVAL: u32 = 1;
pub const MODE_TROPHY: u32 = 2;
/// The most animals in a survival wave.
pub const SURVIVAL_MAX: usize = 8;
/// The trophy room's door (`TROPHY.MAP`), as the PC and 3DS.
pub const TROPHY_DOOR: (u16, u16) = (76, 70);
impl Default for HuntChoice {
    fn default() -> Self {
        Self {
            area: 0,
            time: 1,
            animals: PickMask::bit(0),
            weapons: PickMask::bit(0),
            radar: 1,
            camo: 0,
            scent: 0,
            double_ammo: 0,
            tranq: 0,
            observer: 0,
            run_pct: 100,
            blood: 1,
            death_anim: 1,
            ambient: 1,
            units_us: 0,
            mode: MODE_HUNT,
            survival: 0,
            map_mobile: 1,
            teleport: 0,
            hints: 0,
            all_huntable: 0,
            secret_radar: 0,
            dynamic_time: 0,
            night_vision: 0,
            flashlight: 0,
            multi_ammo: 0,
            half_tranq: 1,
            free_observer: 0,
            bounded_flee: 0,
        }
    }
}
impl HuntChoice {
    /// The menu's times in order: dawn, day, night.
    pub fn time_of_day(&self) -> c2_core::area::TimeOfDay {
        use c2_core::area::TimeOfDay;
        match self.time {
            0 => TimeOfDay::Dusk,
            2 => TimeOfDay::Night,
            _ => TimeOfDay::Day,
        }
    }
    pub fn trophy(&self) -> bool {
        self.mode == MODE_TROPHY
    }
    pub fn survival_kind(&self) -> Option<SurvivalKind> {
        (self.mode == MODE_SURVIVAL).then(|| SurvivalKind::ALL[(self.survival as usize).min(1)])
    }
    fn observer(&self) -> bool {
        self.observer != 0 && self.mode == MODE_HUNT
    }
    /// Multi ammo's Half tranq for this hunt.
    pub fn half_tranq(&self) -> bool {
        self.tranq != 0 && self.multi_ammo != 0 && self.half_tranq != 0 && self.mode == MODE_HUNT
    }
}

/// A new hunter's save: no trophies yet.
pub fn new_save() -> Save {
    c2_core::profile::new_player("Hunter", 0, 0)
}

/// A call the hunter can make: its id (10 + menu slot), the three answers
/// (`CALLn_A/B/C.WAV`, 16-bit PCM), its icon and the animal's name.
pub struct Call {
    pub id: i32,
    pub sounds: [Vec<u8>; 3],
    pub icon: Option<Picture>,
    pub name: String,
}

/// A hunt and what it loaded.
pub struct Loaded {
    pub area: Area,
    pub hunt: Hunt,
    /// Per character (`_RES.TXT` order): its model, if loaded.
    pub cars: Vec<Option<Car>>,
    /// Per carried weapon (`hunt.weapons.info` order): its view model,
    /// `_RES.TXT` number and menu picture.
    pub weapon_cars: Vec<Car>,
    pub weapon_ids: Vec<usize>,
    pub weapon_icons: Vec<Option<Picture>>,
    pub weapon_names: Vec<String>,
    /// The muzzle flash's model (`HUNTDAT/MUZZ4.CAR`), when a carried weapon's
    /// dialect asks for one.
    pub muzzle: Option<Car>,
    pub calls: Vec<Call>,
    /// Steps (HWALK1-3, FOOTW1-3), underwater, the hunter's screams
    /// (HUM_DIE1-4), as `c2_sound_clip`'s effects.
    pub fx: Vec<Vec<u8>>,
    pub tables: Option<Tables>,
    pub targets: Bits,
    pub roamers: Vec<Roam>,
}

/// A WAV's 16-bit PCM, if it is the original's format.
pub fn pcm(install: &Install, path: &str) -> Vec<u8> {
    install
        .vfs
        .read(path)
        .ok()
        .and_then(|d| c2_formats::wav::parse(&d).ok())
        .filter(|w| w.format == Some(c2_formats::wav::WavFormat::VANILLA) && w.pcm.len() % 2 == 0)
        .map_or_else(Vec::new, |w| w.pcm)
}

fn picture(install: &Install, path: &str) -> Option<Picture> {
    let p = c2_formats::tga::parse_console(&install.vfs.read(path).ok()?).ok()?;
    (p.width > 0 && p.height > 0).then_some(p)
}

/// The sound effects, in `c2_sound_clip`'s order.
pub const FX_FILES: [&str; 11] = [
    "STEPS/HWALK1.WAV",
    "STEPS/HWALK2.WAV",
    "STEPS/HWALK3.WAV",
    "STEPS/FOOTW1.WAV",
    "STEPS/FOOTW2.WAV",
    "STEPS/FOOTW3.WAV",
    "A_UNDERW.WAV",
    "HUM_DIE1.WAV",
    "HUM_DIE2.WAV",
    "HUM_DIE3.WAV",
    "HUM_DIE4.WAV",
];

/// The choice field a lock fixes (`None`: not a choice setting).
fn lock_field(c: &mut HuntChoice, l: c2_formats::rules::Lock) -> Option<&mut u32> {
    use c2_formats::rules::Lock;
    Some(match l {
        Lock::AllHuntable => &mut c.all_huntable,
        Lock::SecretRadar => &mut c.secret_radar,
        Lock::MobileRadar => &mut c.map_mobile,
        Lock::Teleport => &mut c.teleport,
        Lock::DynamicTime => &mut c.dynamic_time,
        Lock::MultiAmmo => &mut c.multi_ammo,
        Lock::AdvancedObserver => &mut c.free_observer,
        Lock::Blood => &mut c.blood,
        Lock::DeathAnimation => &mut c.death_anim,
        Lock::SecretDinos | Lock::SurvivalBudget => return None,
    })
}

/// `c` with the instance's locked settings at their values and its time of
/// day one that is offered (`_RULES.TXT`).
pub fn apply_locks(c: &mut HuntChoice, r: &c2_formats::rules::Rules) {
    for &(l, v) in &r.locks {
        if let Some(f) = lock_field(c, l) {
            *f = u32::from(v != 0);
        }
    }
    c.time = r.allowed_time(c.time as usize) as u32;
}

/// The locks that hold in every mode, the trophy room and survival
/// included: blood and the death animation.
pub fn apply_content_locks(c: &mut HuntChoice, r: &c2_formats::rules::Rules) {
    for l in c2_formats::rules::Lock::CONTENT {
        if let (Some(v), Some(f)) = (r.lock(l), lock_field(c, l)) {
            *f = u32::from(v != 0);
        }
    }
}

/// `c` with the locked settings back at the player's own (`own`), for the
/// settings file: a lock is applied in memory only.
pub fn unlock(c: &HuntChoice, own: &HuntChoice, r: &c2_formats::rules::Rules) -> HuntChoice {
    let (mut out, mut mine) = (*c, *own);
    for &(l, _) in &r.locks {
        if let (Some(f), Some(o)) = (lock_field(&mut out, l), lock_field(&mut mine, l)) {
            *f = *o;
        }
    }
    out
}

/// The survival's starting points: the instance's, when it fixes more
/// than zero, else the menu's.
fn survival_budget(install: &Install) -> u32 {
    match install.inst.lock(c2_formats::rules::Lock::SurvivalBudget) {
        Some(v) if v > 0 => v as u32,
        _ => install.rules.menu.survival_budget,
    }
}

/// `load`'s error when the picks need more models than the actor atlas has
/// slots.
pub const TOO_MANY_MODELS: i32 = -25;

/// What the title says when `load` fails with `status`.
pub fn load_error_text(status: i32) -> String {
    let why = match status {
        -1 => "no game is installed",
        -2 => "the map could not be loaded",
        -10 => "no animal to hunt could be loaded",
        -11 => "the map has no landing place",
        -12 => "there is no room to place the animals",
        -13 => "no weapon could be loaded",
        -24 => "survival has no animal that can attack",
        TOO_MANY_MODELS => "too many animals for one hunt, pick fewer",
        _ => "the game data could not be loaded",
    };
    format!("The hunt could not start: {why} ({status})")
}

/// The choice as a hunt plays it: the instance's locks applied, or a
/// survival's fixed area, weapon and kit.
fn effective(install: &Install, choice: &HuntChoice) -> Result<HuntChoice, i32> {
    let mut fixed = *choice;
    apply_content_locks(&mut fixed, &install.inst);
    if choice.mode == MODE_HUNT {
        apply_locks(&mut fixed, &install.inst);
    }
    if choice.mode == MODE_SURVIVAL {
        fixed.area = install.survival_area().ok_or(-2)? as u32;
        let shotgun = install.survival_weapon().ok_or(-13)?;
        fixed.weapons = PickMask::bit(shotgun);
        fixed.time = 1;
        fixed.observer = 0;
        fixed.tranq = 0;
        fixed.double_ammo = 0;
        fixed.camo = 0;
        fixed.radar = 0;
        fixed.scent = 0;
        fixed.night_vision = 0;
        fixed.flashlight = 0;
        fixed.teleport = 0;
    }
    Ok(fixed)
}

/// What a hunt takes before anything is loaded.
struct Selection {
    targets: Bits,
    roamers: Vec<Roam>,
    rules: HuntRules,
    /// The weapons carried (`_RES.TXT` numbers).
    carried: Vec<usize>,
    /// Per character: the hunter, the picked animals, the trophies on
    /// display and (if on) the ambient animals.
    keep: Vec<bool>,
    /// A dialect's muzzle flash takes a model slot of its own.
    wants_muzzle: bool,
}

/// The selection of `choice` (as [`effective`] gives it) on `area_file`;
/// `shown`: the characters a trophy room displays.
fn select(install: &Install, choice: &HuntChoice, area_file: &str, shown: &[usize]) -> Selection {
    let trophy = choice.trophy();
    let time = if trophy {
        c2_core::area::TimeOfDay::Day
    } else {
        choice.time_of_day()
    };
    let (targets, roamers) = if trophy {
        (Bits::NONE, Vec::new())
    } else {
        install.targets(if choice.mode == MODE_SURVIVAL {
            PickMask::ALL
        } else {
            choice.animals
        })
    };
    let rules = install.rules.hunt_with(area_file, time, targets, &roamers);
    let carried: Vec<usize> = if trophy || choice.observer() {
        Vec::new()
    } else {
        // Offered weapons only, whatever else the choice has set.
        (0..install.weapons.len().min(rules.res.weapons.len()))
            .filter(|&i| choice.weapons.has(i))
            .collect()
    };
    let keep = rules
        .roles
        .iter()
        .enumerate()
        .map(|(i, r)| match r {
            Role::Hunter => true,
            _ if trophy => shown.contains(&i),
            Role::Ambient => choice.ambient != 0,
            Role::Slot(k) => targets.has(10 + k),
            Role::Roamer | Role::Off => false,
        })
        .collect();
    let wants_muzzle = carried.iter().any(|&i| {
        rules.res.weapons.get(i).is_some_and(|d| {
            c2_core::game::WeaponInfo::from_def(d)
                .mee
                .is_some_and(|m| m.muzz_flash)
        })
    });
    Selection {
        targets,
        roamers,
        rules,
        carried,
        keep,
        wants_muzzle,
    }
}

/// The actor atlas slots a hunt cannot do without: its weapons and their
/// muzzle flash, and each character it must have (not the ambient animals,
/// which come while slots last, as secret animals and roamers do) whose
/// model is there.
fn slots_needed(install: &Install, s: &Selection) -> usize {
    let characters = s
        .rules
        .res
        .characters
        .iter()
        .enumerate()
        .filter(|&(i, d)| {
            s.keep[i]
                && s.rules.roles[i] != Role::Ambient
                && install
                    .vfs
                    .resolve(&format!(
                        "HUNTDAT/{}",
                        c2_core::dino::DinoInfo::from_def(d).file
                    ))
                    .is_some()
        })
        .count();
    s.carried.len() + usize::from(s.wants_muzzle) + characters
}

/// Whether the picks of `choice` need more models than one hunt holds: the
/// menu refuses such a hunt before it loads (`load` does too).
pub fn too_many_models(install: &Install, choice: &HuntChoice) -> bool {
    let Ok(choice) = effective(install, choice) else {
        return false;
    };
    if choice.trophy() {
        return false;
    }
    let Some(area) = install.areas.get(choice.area as usize) else {
        return false;
    };
    slots_needed(install, &select(install, &choice, &area.file, &[])) > MODEL_SLOTS
}

/// Loads the hunt `choice` picks, with the hunter's trophies `room`.
/// Errors: -1 no install, -2 area, -10 nothing to hunt, -11 no landing,
/// -12 no room for an animal, -13 no weapon, -24 no affordable survival
/// attacker, [`TOO_MANY_MODELS`].
pub fn load(
    install: Option<&Install>,
    choice: &HuntChoice,
    room: &Save,
    seed: u32,
) -> Result<Loaded, i32> {
    load_mission(install, choice, room, seed, None)
}

/// [`load`], playing the mission `plan` if there is one: the hunter starts
/// at one of its entries and the hunt runs it (`Hunt::start_mission`).
pub fn load_mission(
    install: Option<&Install>,
    choice: &HuntChoice,
    room: &Save,
    seed: u32,
    plan: Option<&MissionPlan>,
) -> Result<Loaded, i32> {
    let install = install.ok_or(-1)?;
    let choice = &effective(install, choice)?;
    let trophy = choice.trophy();
    // The species registry (docs/SPECIES-VARIANTS.md P11): trophies taken
    // with a registry token follow their animal; an unreadable file is left
    // out (the hunt plays as without it).
    let registry = load::species_registry(&install.vfs).and_then(Result::ok);
    let mut room = room.clone();
    if let Some(reg) = &registry {
        c2_core::dino::registry::remap_room(reg, &mut room);
    }
    let room = &room;
    let area_file = if trophy {
        String::from("TROPHY")
    } else {
        install
            .areas
            .get(choice.area as usize)
            .ok_or(-2)?
            .file
            .clone()
    };
    let time = if trophy {
        c2_core::area::TimeOfDay::Day
    } else {
        choice.time_of_day()
    };
    let area = load::area(&install.vfs, &area_file, time).map_err(|_| -2)?;
    // What to load: the hunter, the picked animals, the ambient ones (if
    // on), or the trophies on display; at most the atlas's slots with the
    // weapons, ambient animals giving way first.
    let shown: Vec<usize> = room
        .bodies
        .iter()
        .filter_map(|b| usize::try_from(b.ctype).ok().filter(|&c| c != 0))
        .collect();
    let selection = select(install, choice, &area_file, &shown);
    if selection.carried.is_empty() && !trophy && !choice.observer() {
        return Err(-13);
    }
    // The console's atlas holds no more, and stops the app if asked to.
    if slots_needed(install, &selection) > MODEL_SLOTS {
        return Err(TOO_MANY_MODELS);
    }
    let Selection {
        targets,
        roamers,
        rules,
        carried,
        mut keep,
        wants_muzzle,
    } = selection;
    // Roaming add-ons not picked whose tables put them on this map come
    // too (after the picks, before ambient animals, if there's room).
    let natives: Vec<usize> = match &rules.tables {
        Some(t) if !trophy && choice.mode == MODE_HUNT => (0..rules.roles.len())
            .filter(|&i| {
                rules.roles[i] == Role::Roamer && t.characters.get(i).is_some_and(|c| c.spawns())
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut budget = MODEL_SLOTS - carried.len() - usize::from(wants_muzzle);
    for (i, r) in rules.roles.iter().enumerate() {
        if keep[i] && *r != Role::Ambient {
            budget = budget.saturating_sub(1);
        }
    }
    // The instance's secret animals for this area (`_RULES.TXT`), before
    // roamers and ambient animals, while model slots last.
    let hunting = !trophy && choice.mode == MODE_HUNT;
    if hunting {
        let names: Vec<String> = rules
            .res
            .characters
            .iter()
            .map(|d| c2_core::dino::DinoInfo::from_def(d).name)
            .collect();
        for s in install.inst.secrets_on(&area_file) {
            let Some(i) = c2_core::game::index_named(names.iter().map(String::as_str), &s.name)
            else {
                continue;
            };
            if !keep[i] && budget > 0 {
                keep[i] = true;
                budget -= 1;
            }
        }
    }
    for &i in &natives {
        if budget > 0 {
            keep[i] = true;
            budget -= 1;
        }
    }
    for (i, r) in rules.roles.iter().enumerate() {
        if keep[i] && *r == Role::Ambient {
            if budget == 0 {
                keep[i] = false;
            } else {
                budget -= 1;
            }
        }
    }
    if !trophy
        && !rules
            .roles
            .iter()
            .enumerate()
            .any(|(i, r)| keep[i] && matches!(r, Role::Slot(_)))
    {
        return Err(-10);
    }
    let (mut species, cars) = load::species_with(&install.vfs, &rules.res, &|i| {
        keep.get(i).copied().unwrap_or(false)
    });
    if let Some(t) = &rules.tables {
        c2_core::mee::tune(&mut species, t);
    }
    // The record's names, trophy identity and skin groups; a draw never
    // picks a character left unloaded.
    if let Some(reg) = &registry {
        c2_core::dino::registry::apply(&mut species, reg, c2_formats::mee::area_of(&area_file));
        c2_core::dino::registry::keep_loaded(&mut species, |i| {
            cars.get(i).is_some_and(Option::is_some)
        });
    }
    c2_core::game::price_species(&mut species, &install.rules.menu);
    let weapons = load::weapons_with(&install.vfs, &rules.res, &|i| carried.contains(&i));
    let mut infos = Vec::new();
    let mut anims = Vec::new();
    let mut weapon_cars = Vec::new();
    let mut weapon_ids = Vec::new();
    let mut weapon_icons = Vec::new();
    let mut weapon_names = Vec::new();
    for (i, w) in weapons.into_iter().enumerate() {
        let Some(car) = w.car else { continue };
        infos.push(w.info);
        anims.push(w.anims);
        weapon_cars.push(car);
        weapon_ids.push(i);
        weapon_icons.push(picture(
            install,
            &format!("HUNTDAT/MENU/PICS/WEAPON{}.TGA", i + 1),
        ));
        weapon_names.push(install.weapons.get(i).cloned().unwrap_or_default());
    }
    if infos.is_empty() && !carried.is_empty() {
        return Err(-13);
    }
    let muzzle = (wants_muzzle && !weapon_cars.is_empty())
        .then(|| {
            install
                .vfs
                .read("HUNTDAT/MUZZ4.CAR")
                .ok()
                .and_then(|d| c2_formats::car::parse(&d).ok())
        })
        .flatten()
        .filter(|c| !c.animations.is_empty());
    let mut hunt = new_hunt(
        &area,
        species,
        infos,
        anims,
        choice,
        rules.tables.as_ref(),
        targets,
        &roamers,
        room,
        seed,
        survival_budget(install),
        plan,
    )?;
    // The flash lasts its model's animation.
    if let Some(a) = muzzle.as_ref().and_then(|c| c.animations.first()) {
        hunt.weapons.muzzle_ms = c2_core::model::car_anim_duration_ms(a).max(1) as i32;
    }
    hunt.area_no = c2_formats::mee::area_of(&area_file).map_or(0, |n| n as i32);
    // Predation (an instance setting, experimental here): the install's
    // `_PREDATION.TXT`, when its recipe turns it on.
    if !trophy && choice.mode != MODE_SURVIVAL {
        hunt.herd.predation = load::predation(&install.vfs, &hunt.herd.species);
    }
    // Bounded fleeing, when the player turned it on: the instance's limits
    // (`_FLEE.TXT`) or the built-in ones.
    if choice.bounded_flee != 0 {
        hunt.herd.flee = Some(load::flee(&install.vfs, &hunt.herd.species));
    }
    // The instance's spawn rules: picked animals capped, secret ones added.
    if hunting && !install.inst.is_empty() {
        hunt.apply_spawn_rules(&area, &install.inst, &area_file);
    }
    // Snow of the area's own (the phone's Ice Age areas).
    if let (None, Some(s), false) = (&hunt.effects.snow, area.snow, trophy) {
        hunt.effects.snow = Some(c2_core::effects::Snowfall::new(s, SNOW_MAX));
    }
    // Snow by the area's `.c2map` (Ice Age's areas beside C2's).
    if hunt.effects.snow.is_none()
        && !trophy
        && install
            .info
            .snow
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&area_file))
    {
        hunt.effects.snow = Some(c2_core::effects::Snowfall::new(
            c2_formats::mee::Snow::ICE_AGE,
            SNOW_MAX,
        ));
    }
    // Calls: the picked menu slots (roamers have none), each with its
    // answers and icon (the animal's menu picture if the call has none).
    let mut calls = Vec::new();
    for (i, r) in rules.roles.iter().enumerate() {
        let Role::Slot(k) = *r else { continue };
        if !keep[i]
            || k >= crate::install::ROAM_SLOT0
            || calls.iter().any(|c: &Call| c.id == 10 + k as i32)
        {
            continue;
        }
        let n = k + 1;
        let sounds = ['A', 'B', 'C']
            .map(|v| pcm(install, &format!("HUNTDAT/SOUNDFX/CALLS/CALL{n}_{v}.WAV")));
        if sounds.iter().all(Vec::is_empty) {
            continue;
        }
        let icon = picture(install, &format!("HUNTDAT/MENU/PICS/CALL{n}.TGA"))
            .or_else(|| picture(install, &format!("HUNTDAT/MENU/PICS/DINO{n}.TGA")));
        let name = hunt
            .herd
            .species
            .get(i)
            .map_or_else(String::new, |s| s.info.name.clone());
        calls.push(Call {
            id: 10 + k as i32,
            sounds,
            icon,
            name,
        });
    }
    calls.sort_by_key(|c| c.id);
    // Start on a call that sounds.
    if let Some(c) = calls.first() {
        if !calls.iter().any(|c| c.id == hunt.target_call) {
            hunt.target_call = c.id;
        }
    }
    let fx = FX_FILES
        .iter()
        .map(|f| pcm(install, &format!("HUNTDAT/SOUNDFX/{f}")))
        .collect();
    Ok(Loaded {
        area,
        hunt,
        cars,
        weapon_cars,
        weapon_ids,
        weapon_icons,
        weapon_names,
        muzzle,
        calls,
        fx,
        tables: rules.tables,
        targets,
        roamers,
    })
}

/// A new hunt like `previous` (same animals, weapons and options) with the
/// trophies of `room` (the saved ones: a hunt that ended in death keeps
/// none of its own).
#[allow(clippy::too_many_arguments)]
pub fn restart(
    area: &Area,
    previous: &Hunt,
    choice: &HuntChoice,
    tables: Option<&Tables>,
    targets: Bits,
    roamers: &[Roam],
    room: &Save,
    seed: u32,
) -> Result<Hunt, i32> {
    restart_mission(
        area, previous, choice, tables, targets, roamers, room, seed, None,
    )
}

/// [`restart`] of a mission hunt: the same plan again.
#[allow(clippy::too_many_arguments)]
pub fn restart_mission(
    area: &Area,
    previous: &Hunt,
    choice: &HuntChoice,
    tables: Option<&Tables>,
    targets: Bits,
    roamers: &[Roam],
    room: &Save,
    seed: u32,
    plan: Option<&MissionPlan>,
) -> Result<Hunt, i32> {
    let mut hunt = new_hunt(
        area,
        previous.herd.species.clone(),
        previous.weapons.info.clone(),
        previous.weapons.anims.clone(),
        choice,
        tables,
        targets,
        roamers,
        room,
        seed,
        previous
            .survival
            .as_ref()
            .map_or(0, |s| s.opts.starting_budget),
        plan,
    )?;
    hunt.area_no = previous.area_no;
    hunt.target_call = previous.target_call;
    Ok(hunt)
}

#[allow(clippy::too_many_arguments)]
fn new_hunt(
    area: &Area,
    species: Vec<Species>,
    info: Vec<WeaponInfo>,
    anim_ms: Vec<c2_core::game::WeaponAnims>,
    choice: &HuntChoice,
    tables: Option<&Tables>,
    targets: Bits,
    roamers: &[Roam],
    room: &Save,
    seed: u32,
    survival_budget: u32,
    mission: Option<&MissionPlan>,
) -> Result<Hunt, i32> {
    let trophy = choice.trophy();
    let mut rng = MsRand::new(seed);
    let player = if trophy {
        Player::new(
            area,
            tables
                .and_then(|t| t.trophy_start)
                .or(area.trophy_start)
                .unwrap_or(TROPHY_DOOR),
        )
    } else {
        // A mission starts at one of its entries, else where a hunt does.
        let own = mission.and_then(|m| m.start_cell(area, seed));
        Player::new(area, own.unwrap_or(*area.landings.first().ok_or(-11)?))
    };
    // Registry skin draws: from the hunt's seed, apart from the main
    // sequence (docs/SPECIES-VARIANTS.md D44).
    let mut herd = Herd {
        species,
        skin_rng: Some(rng.fork(c2_core::dino::variants::SKIN_STREAM)),
        ..Default::default()
    };
    if let Some(t) = tables {
        herd.trophy_spots = t.trophies.clone();
    }
    if trophy {
        herd.place_trophies(area, room, &mut rng);
    } else if let Some(t) = tables {
        herd.place_mee(area, (player.x, player.z), &mut rng, t, 128);
    } else {
        place(area, &mut herd, &player, targets, &mut rng)?;
    }
    let present = (0..info.len()).fold(Bits::NONE, |bits, i| bits | Bits::bit(i));
    let weapons = Weapons::new(
        info,
        anim_ms,
        if trophy { Bits::NONE } else { present },
        choice.double_ammo != 0,
    );
    let observer = choice.observer();
    let opts = if trophy {
        HuntOptions {
            trophy: true,
            view_r: 60,
            blood: choice.blood != 0,
            ..Default::default()
        }
    } else {
        HuntOptions {
            targets,
            radar: choice.radar != 0,
            secret_radar: choice.secret_radar != 0,
            camo: choice.camo != 0,
            scent: choice.scent != 0,
            tranq: choice.tranq != 0 && choice.mode == MODE_HUNT && !choice.half_tranq(),
            half_tranq: choice.half_tranq(),
            free_observer: observer && choice.free_observer != 0,
            observer,
            dino_run_k: choice.run_pct.clamp(50, 100) as f32 / 100.0,
            blood: choice.blood != 0,
            death_anim: choice.death_anim != 0,
            teleport: choice.teleport != 0,
            distant_every: 4,
            no_call_bonus: roamers.iter().map(|r| r.slot + 10).collect(),
            // No buttons left for the dialect's reload and rack.
            auto_chamber: true,
            ..Default::default()
        }
    };
    let mut hunt = Hunt::new(area, player, herd, weapons, rng, opts, room.clone());
    hunt.effects.snow = tables
        .and_then(|t| t.snow)
        .filter(|_| !trophy)
        .map(|s| c2_core::effects::Snowfall::new(s, SNOW_MAX));
    if let Some(kind) = choice.survival_kind() {
        let mut opts = SurvivalOptions::pick(&hunt, kind, SURVIVAL_MAX);
        opts.starting_budget = survival_budget;
        if !opts.budget_ready() {
            return Err(-24);
        }
        hunt.start_survival(area, opts);
    }
    if let Some(plan) = mission.filter(|_| !trophy) {
        hunt.start_mission(plan.clone());
    }
    Ok(hunt)
}

/// This port's placement for the original game's data: 18 ambient animals
/// (the loaded ambient kinds in turn) and 48 of the picked animals, by
/// bounded rejection sampling over the walkable map with the shared slope,
/// water and object rules; none close to the hunter.
fn place(
    area: &Area,
    herd: &mut Herd,
    player: &Player,
    targets: Bits,
    rng: &mut MsRand,
) -> Result<(), i32> {
    let loaded = |s: &Species| !s.ani_time.is_empty() && s.info.ai > 0;
    let ambient: Vec<usize> = (0..herd.species.len())
        .filter(|&i| loaded(&herd.species[i]) && herd.species[i].info.ai < 10)
        .collect();
    let hunted: Vec<usize> = (0..herd.species.len())
        .filter(|&i| {
            loaded(&herd.species[i])
                && herd.species[i].info.ai >= 10
                && targets.has(herd.species[i].info.ai as usize)
        })
        .collect();
    if hunted.is_empty() {
        return Err(-10);
    }
    let first_target = rng.r_rand(hunted.len() as i32 - 1) as usize;
    let first_slot = if ambient.is_empty() {
        AMBIENT_POPULATION
    } else {
        0
    };
    for slot in first_slot..AMBIENT_POPULATION + TARGET_POPULATION {
        let (id, clearance) = if slot < AMBIENT_POPULATION {
            (ambient[slot % ambient.len()], 2048.0)
        } else {
            (
                hunted[(slot - AMBIENT_POPULATION + first_target) % hunted.len()],
                10240.0,
            )
        };
        let mut found = None;
        for _ in 0..16384 {
            let x = (508 * 256 + rng.si_rand(472 * 256)) as f32;
            let z = (508 * 256 + rng.si_rand(472 * 256)) as f32;
            let dx = x - player.x;
            let dz = z - player.z;
            if dx * dx + dz * dz < clearance * clearance {
                continue;
            }
            let mut pos = [x, 0.0, z];
            if dino::check_place_collision_p(area, &mut pos) {
                continue;
            }
            if herd.chars.iter().any(|c| {
                let dx = c.pos[0] - x;
                let dz = c.pos[2] - z;
                dx * dx + dz * dz < 2048.0 * 2048.0
            }) {
                continue;
            }
            found = Some(pos);
            break;
        }
        let pos = found.ok_or(-12)?;
        let alpha = rng.rand() as f32 / 32768.0 * core::f32::consts::TAU;
        let mut ch = Character {
            ctype: id,
            pos,
            alpha,
            tgx: pos[0],
            tgz: pos[2],
            ..Default::default()
        };
        ch.reset(&herd.species[id], rng, 128);
        if matches!(ch.ai, 3 | 4) {
            ch.pos[1] += 2048.0;
        }
        herd.chars.push(ch);
    }
    Ok(())
}

pub fn death_menu_ready(hunt: &Hunt, elapsed_ms: u32) -> bool {
    hunt.health <= 0 && (!hunt.opts.death_anim || elapsed_ms >= 12000)
}

/// Conservative bound over every animation frame, before character scaling.
pub fn animation_radius(car: &Car) -> f32 {
    let squared = car
        .animations
        .iter()
        .flat_map(|a| a.data.chunks_exact(3))
        .map(|v| {
            let x = v[0] as f32 / 8.0;
            let y = v[1] as f32 / 8.0;
            let z = v[2] as f32 / 8.0;
            x * x + y * y + z * z
        })
        .fold(0.0, f32::max);
    libm::sqrtf(squared)
}

/// Matches the world's horizontal frustum and fog distance; accepts a sphere
/// spanning any edge so a dinosaur's limbs cannot disappear at the boundary.
pub fn actor_visible(pos: [f32; 3], radius: f32, eye: [f32; 3], yaw: f32, pitch: f32) -> bool {
    let x = pos[0] - eye[0];
    let y = pos[1] - eye[1];
    let z = pos[2] - eye[2];
    if x * x + y * y + z * z > (18944.0 + radius) * (18944.0 + radius) {
        return false;
    }
    let (sa, ca) = (libm::sinf(yaw), libm::cosf(yaw));
    let side = x * ca + z * sa;
    let depth = (x * sa - z * ca) * libm::cosf(pitch) - y * libm::sinf(pitch);
    depth + radius >= 0.0 && (side * 0.75).abs() <= depth + radius * 1.25
}

/// Bit 0 disables blood; bit 1 skips death playback. Zero keeps original behavior.
#[allow(dead_code)] // the host tests' shorthand
pub fn configure(hunt: &mut Hunt, disabled: u32) {
    hunt.opts.blood = disabled & 1 == 0;
    hunt.opts.death_anim = disabled & 2 == 0;
}

#[cfg(test)]
mod scope_frame_tests {
    use super::gun_ndc_scale;

    /// The original's projection of a frame vertex at 4:3 (640x480):
    /// `VideoCX - x / z * CameraW`, as a fraction of the half screen.
    fn original(x: f32, y: f32, z: f32) -> (f32, f32) {
        let (w, h, cx, cy) = (640.0f32, 480.0f32, 320.0f32, 240.0f32);
        let cam_w = cx * 1.25 * 3.0;
        let cam_h = cam_w * (h * 1.3333 / w);
        (x / z * cam_w / cx, y / z * cam_h / cy)
    }

    #[test]
    fn frame_matches_original_screen_extent() {
        let (kx, ky) = gun_ndc_scale(true, 3.0);
        for (x, y, z) in [(30.0, 20.0, 40.0), (-12.0, 9.0, 25.0), (7.0, -50.0, 60.0)] {
            let (ox, oy) = original(x, y, z);
            assert!((x * kx / z - ox).abs() < 1e-3 * ox.abs().max(1.0));
            assert!((y * ky / z - oy).abs() < 1e-3 * oy.abs().max(1.0));
        }
    }

    #[test]
    fn frame_covers_screen_at_any_zoom() {
        // A frame vertex the original puts on the screen edge stays on or
        // past it, also for a dialect gun zooming less than 3x or more.
        let (ex, ey) = original(1.0, 1.0, 1.0);
        for zoom in [1.0f32, 1.5, 3.0, 6.0] {
            let (kx, ky) = gun_ndc_scale(true, zoom);
            assert!(kx >= ex * 0.999 && ky >= ey * 0.999, "zoom {zoom}");
        }
    }

    #[test]
    fn plain_gun_keeps_world_camera() {
        assert_eq!(gun_ndc_scale(false, 1.0), (0.75, 1.333));
    }
}
