//! Characters (dinosaurs) and their AI: `Characters.cpp`.
//!
//! Each AI is ported from its `Animate*` function. The shared types live
//! here (fields mirror `TCharacter`); species, angle helpers, place
//! collision, shared AI steps and the herd step are in their own files, the
//! per-family logic in the rest.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

mod angles;
pub mod aware;
pub mod behave;
mod brachi;
mod carnivore;
mod character;
mod collide;
pub mod control;
#[cfg(test)]
mod control_tests;
mod dead;
pub mod eco;
#[cfg(test)]
mod eco_tests;
pub mod estimate;
pub mod flee;
#[cfg(test)]
mod flee_tests;
mod flyer;
mod herbivore;
mod herd;
pub mod herding;
pub mod hesitate;
mod huntable;
pub mod mee;
mod mee_ambient;
mod mee_brachi;
mod mee_fish;
mod mee_flyer;
mod mee_icth;
pub mod mee_spray;
mod mee_titan;
#[cfg(test)]
mod mee_titan_tests;
mod mee_trex;
mod place;
pub mod pose;
pub mod predation;
#[cfg(test)]
mod puppet_tests;
pub mod reach;
pub mod registry;
pub mod shadow;
mod small;
mod species;
#[cfg(test)]
mod tests;
mod trex;
pub mod trust;
mod uid;
pub mod variants;

use crate::area::Area;
use crate::rng::MsRand;

pub use angles::{
    angle_difference, corrected_alpha, delta_func, find_vector_alpha, sgn, wrap_angle,
};
pub use carnivore::CarnivoreParams;
pub use collide::{
    check_place_collision, check_place_collision2, check_place_collision_aquatic,
    check_place_collision_p,
};
pub(crate) use collide::{
    check_place_collision2_avoid, check_place_collision_avoid, check_place_collision_brahi,
    check_place_collision_brahi_p, check_place_collision_fish, check_place_collision_fish_p,
    check_place_collision_land_brahi, check_place_collision_survival, in_region,
};
pub use herbivore::HerbivoreParams;
pub use herd::{Herd, Pack};
pub(crate) use place::Habitat;
pub use place::{clamp_mee_chars, PlaceOptions, MEE_CHARS_DEFAULT, MEE_CHARS_MAX};
pub use small::SmallParams;
pub use species::{anim, index_named, stock_ai, DinoInfo, KillCamera, Species, Tuning};
pub use uid::{is_puppet_uid, Uid, PUPPET_UID};

// The consoles' memory plan counts on it: a field added to `Character` must
// fit its padding or be a decision (a build for them fails here otherwise).
#[cfg(all(target_arch = "arm", target_pointer_width = "32"))]
const _: () = assert!(core::mem::size_of::<Character>() == 424);

/// `PMORPHTIME`: ms over which a previous animation blends out.
pub const PMORPH_TIME: i32 = 256;
/// `Hunt.h: pi` (3.1415926535f, i.e. f32 pi).
pub const PI: f32 = core::f32::consts::PI;

/// `AI_*` from `Hunt.h`.
pub mod ai {
    pub const HUNTER: i32 = 0;
    pub const MOSH: i32 = 1;
    pub const GALL: i32 = 2;
    pub const DIMOR: i32 = 3;
    pub const PTERA: i32 = 4;
    pub const DIMET: i32 = 5;
    pub const BRACH: i32 = 6;
    pub const PARA: i32 = 10;
    pub const ANKY: i32 = 11;
    pub const STEGO: i32 = 12;
    pub const ALLO: i32 = 13;
    pub const CHASM: i32 = 14;
    pub const VELO: i32 = 15;
    pub const SPINO: i32 = 16;
    pub const CERAT: i32 = 17;
    pub const TREX: i32 = 18;
}

/// `csONWATER` bit in `State`.
pub const CS_ON_WATER: i32 = 0x0001_0000;

/// A direct wave animal's body starts sinking this long after it
/// died (ms), at the shared sinking speed, ...
pub const SINK_AFTER_MS: i32 = 4000;
/// ... and is gone this long after (ms; the survival removes it).
pub const SUNK_MS: i32 = 12_000;

/// `TCharacter`.
#[derive(Debug, Clone, Default)]
pub struct Character {
    /// Unprocessed simulation time for optional distant-AI scheduling.
    pub pending_ai_ms: i32,
    pub ctype: usize,
    pub ai: i32,
    pub state_f: i32,
    pub state: i32,
    pub no_way_cnt: i32,
    pub no_find_cnt: i32,
    pub afraid_time: i32,
    /// Bounded fleeing's state ([`flee`]); idle when the setting is off.
    pub flight: flee::Flight,
    /// What it knows of the hunter ([`aware`]); idle when the setting is off.
    pub aware: aware::Aware,
    pub tgtime: i32,
    pub pp_morph_time: i32,
    pub prev_phase: usize,
    pub prev_pf_time: i32,
    pub phase: usize,
    pub ftime: i32,
    pub vspeed: f32,
    pub rspeed: f32,
    pub bend: f32,
    pub scale: f32,
    pub slide: i32,
    pub slidex: f32,
    pub slidez: f32,
    pub tgx: f32,
    pub tgz: f32,
    pub pos: [f32; 3],
    pub tgalpha: f32,
    pub alpha: f32,
    pub beta: f32,
    pub tggamma: f32,
    pub gamma: f32,
    pub lookx: f32,
    pub lookz: f32,
    pub health: i32,
    pub blood_time: i32,
    pub blood_ttime: i32,
    // The dialect's additions (`TCharacter`).
    /// A trophy on a dialect spot: where its plaque shows (`xdata`, `ydata`,
    /// `zdata`). `None`: ahead of the nose.
    pub plaque: Option<[f32; 3]>,
    /// Has seen, smelt or been hit by the hunter (`awareHunter`).
    pub aware_hunter: bool,
    /// Heard a shot (`heardShot`).
    pub heard_shot: bool,
    /// Has been hit (`damaged`).
    pub damaged: bool,
    /// The last round that hit it was a tranquilizer dart (multi ammo; not
    /// in the original, where the hunt's tranquilizer option decides).
    pub darted: bool,
    /// Weapon responsible for the last hit; retained after switching weapons.
    pub hit_weapon: Option<usize>,
    /// Hit by a tracker (a dialect weapon's `radar`): shown on the map in
    /// this colour, for the ms left (`None`: for good) (`tracker`, `RTime`).
    pub tracked: Option<([u8; 3], Option<i32>)>,
    /// Index into `Herd::packs` (`packId`).
    pub pack: Option<usize>,
    pub follow_leader: bool,
    pub pack_density: f32,
    /// Index into `Herd::groups` (`SpawnGroupType`).
    pub spawn_group: Option<usize>,
    /// The ecosystem zone it keeps to ([`eco`]; ours): set where it is
    /// placed, `None` with the setting off.
    pub home_zone: Option<u8>,
    /// Chosen kill type and death type of the species.
    /// The survival wave it came in (0: not a wave animal).
    pub wave: u32,
    /// Survival: where its AI is told the hunter is while it is far off (a
    /// point on a walkable way to him; ours).
    pub lure: Option<(f32, f32)>,
    /// A survival wave animal, which comes straight for the hunter:
    /// nothing on the ground holds it up (its ways and moves are never
    /// blocked), it leaves no blood trail, and its body sinks once dead.
    pub direct_wave: bool,
    /// Such a wave animal's time dead (ms): its body sinks from
    /// [`SINK_AFTER_MS`] and is gone at [`SUNK_MS`].
    pub dead_ms: i32,
    pub kill_type: usize,
    pub death_type: usize,
    /// The idle group being played (`currentIdleGroup`).
    pub idle_group: Option<usize>,
    /// Phase of the zig-zag while alarmed (`tgalphaOffset`).
    pub tgalpha_offset: f32,
    /// The wary flyer has called its alarm since it was alarmed (`_State`).
    pub alarm_called: bool,
    /// The roar this animal uses (`roarAnim`, picked at reset).
    pub roar_anim: usize,
    /// Its death in water (`waterDieAnim`, picked at reset).
    pub water_die_anim: usize,
    /// Falling flyers: the phase it was shot in, and whether it may fall
    /// asleep (tranquilizer) when down.
    pub death_phase: usize,
    pub can_sleep: bool,
    /// Fish: swimming height and the one aimed for, the pitch easing
    /// (`turny`, `lastTBeta`), idling, and the gap kept from surface and
    /// bottom (`spcDepth`).
    pub depth: f32,
    pub tdepth: f32,
    pub turny: f32,
    pub last_tbeta: f32,
    pub aquatic_idle: bool,
    pub spc_depth: f32,
    /// Ichthyornis: water idle group, gliding down, a take-off without a
    /// call (`notFlushed`), walk cycles since the last shake, and the water
    /// height where it was placed (`spawnAlt`).
    pub idle2_group: Option<usize>,
    pub gliding: bool,
    pub not_flushed: bool,
    pub shake_time: i32,
    pub spawn_alt: f32,
    /// Predation (a setting, [`predation`]): its goal, and as a body,
    /// whether an animal killed or ate from it.
    pub predation: predation::Track,
    /// The herd's number for this character, 0 = none issued yet
    /// ([`Herd::uid_of`], [`Herd::assign_uids`]); stable while it lives,
    /// whatever is removed before it. Script mods (c2-pc's `lua` feature)
    /// know creatures by it; the simulation never reads it. A puppet's is
    /// in the puppets' namespace ([`Herd::set_puppet_uid`]). Read it with
    /// [`Character::uid`]; only the herd can issue one ([`uid::Uid`] cannot
    /// be built outside it).
    pub uid: uid::Uid,
    /// Another machine's simulation drives it (a multiplayer session): its
    /// pose and health are set from outside and the AI never steps it. It
    /// makes no random draw, is never re-placed, replaced or capped, and a
    /// hit on it is an event ([`crate::game::GameEvent::PuppetHit`]) rather
    /// than damage. `false` in every single-player hunt.
    pub puppet: bool,
    /// A frontend's team for creature fights (script mods' `c.team`), 0 =
    /// none: with predation on, animals of two teams fight, whatever their
    /// species.
    pub team: u8,
    /// Script mods' control of it ([`control`]); `None`: the game's own.
    pub control: Option<Box<control::Control>>,
    /// What last told it of the hunter (script mods' `c:awareOfHunter`;
    /// no rule reads it).
    pub told: Option<control::Told>,
}

/// What the AI sees of the hunter.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HunterView {
    /// `CameraAlpha`: where the hunter is looking (yaw).
    pub alpha: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub head_y: f32,
    /// `MyHealth != 0`.
    pub alive: bool,
    pub underwater: bool,
    /// `ObservMode`: he only watches, and nothing starts on him.
    pub observer: bool,
}

/// What an AI's chase-or-flee code is aimed at for one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TargetKind {
    /// The player ([`Ctx::hunter`]).
    #[default]
    Hunter,
    /// Survival: a point on a walkable way to the player. Counts as the
    /// player for pack alarms, but reaching it is no kill.
    Waypoint,
    /// Character `n`, which it attacks (predation: a hunt or a charge).
    Animal(usize),
    /// A place to reach or run from (predation: a body to scavenge, or a
    /// point beyond what it flees): nothing to strike, no pack alarm.
    Place,
}

/// The target of one AI step: where it is, what it is, and what the animal
/// knows of it. [`Herd::step`] sets it per character; other callers leave
/// the default, which it overwrites.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Target {
    pub view: HunterView,
    pub kind: TargetKind,
    /// The animal is aware of it (`awareHunter` for the player).
    pub aware: bool,
    /// The animal heard a shot from it (`heardShot`; only the player shoots).
    pub heard_shot: bool,
}

impl Target {
    /// The player, as `c` knows him.
    pub fn hunter(view: HunterView, c: &Character) -> Self {
        Self {
            view,
            kind: TargetKind::Hunter,
            aware: c.aware_hunter,
            heard_shot: c.heard_shot,
        }
    }

    /// Whether reaching it is a strike (the player or an attacked animal).
    pub fn strikes(&self) -> bool {
        matches!(self.kind, TargetKind::Hunter | TargetKind::Animal(_))
    }

    /// Whether it is the player.
    pub fn is_hunter(&self) -> bool {
        self.kind == TargetKind::Hunter
    }

    /// Whether the pack may hear of it: alarms and attacks are about the
    /// player (or the way to him), never another animal.
    pub fn alarms_pack(&self) -> bool {
        matches!(self.kind, TargetKind::Hunter | TargetKind::Waypoint)
    }
}

/// Side effects the AI asks the game for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DinoEvent {
    /// `ActivateCharacterFx`: play sound `sound` of character `index` at `pos`.
    Sound {
        index: usize,
        sound: usize,
        pos: [f32; 3],
    },
    /// `AddDeadBody(cptr, kind)`: the hunter is killed by character `index`
    /// (and screams, unless a dialect kill type says not to).
    KillHunter {
        index: usize,
        kind: i32,
        scream: bool,
        /// The struck hunter's place in [`Ctx::others`] (a remote hunter
        /// on a hosted hunt); `None` is the local player.
        victim: Option<usize>,
    },
    /// `AddBloodTrail`.
    BloodTrail { pos: [f32; 3] },
    /// A falling flyer hit the water surface (`AddWCircle` ripples).
    Splash { pos: [f32; 3] },
    /// A falling flyer landed in shallow water (`AddElements` spray).
    Spray { pos: [f32; 3] },
    /// A dialect fish's `jumpPart*` / `idlePart*` water, this step
    /// ([`mee_spray`]).
    WaterSpray {
        pos: [f32; 3],
        alpha: f32,
        scale: f32,
        spray: mee_spray::WaterSpray,
    },
}

/// `HUNT_*` kill kinds.
pub mod hunt {
    pub const EAT: i32 = 0;
    pub const BREATH: i32 = 1;
    pub const FALL: i32 = 2;
    pub const KILL: i32 = 3;
}

/// Shared state for one AI step (`TimeDt`, `RealTime`, options...).
pub struct Ctx<'a> {
    pub area: &'a Area,
    pub rng: &'a mut MsRand,
    /// `TimeDt`, ms.
    pub dt: i32,
    /// `RealTime`, ms.
    pub real_time: i32,
    /// The player. Sounds are heard and animals re-placed relative to him.
    pub hunter: HunterView,
    /// Other hunters in multiplayer (empty in single player).
    pub others: &'a [HunterView],
    /// What the stepping AI chases or flees ([`Herd::step`] sets it).
    pub target: Target,
    /// Set by [`Ctx::strike`] when the AI struck an animal target; read
    /// and cleared by the herd after each character's step.
    pub struck: Option<usize>,
    /// `OptAgres` 0..=255 (128 default).
    pub opt_agres: i32,
    /// Tranquilizer mode: dying animals fall asleep instead.
    pub tranq: bool,
    /// `ctViewR`: view distance in cells (carnivores use it to give up).
    pub view_r: i32,
    /// Cells the player can see (`view_r`, or more with a longer PC render
    /// distance): animals out of sight are re-placed just beyond it.
    pub render_r: i32,
    /// Multiplies every species' running speed (1 in the original; a 3DS
    /// setting lowers it).
    pub run_k: f32,
    /// Bounded fleeing's limits for the character being stepped (`None`:
    /// the original's fleeing). [`Herd::step`] sets it per character.
    pub flee: Option<flee::FleeLimits>,
    /// The spawn ecosystem's rules, for the zones a flight keeps to or out
    /// of (`None`: no rules). [`Herd::step`] sets it.
    pub eco: Option<alloc::sync::Arc<eco::Eco>>,
    pub events: &'a mut Vec<DinoEvent>,
}

impl Ctx<'_> {
    /// The hunter closest to `(x, z)` in XZ (`self.hunter` when `others` is empty).
    pub fn nearest_hunter(&self, x: f32, z: f32) -> HunterView {
        nearest_hunter(self.hunter, self.others, x, z)
    }

    /// Which of [`Self::others`] the target is, when it is nearer one of
    /// them than the local player (the target is a copy of a hunter view).
    fn struck_other(&self) -> Option<usize> {
        let t = &self.target.view;
        let d2 = |h: &HunterView| (h.x - t.x).powi(2) + (h.z - t.z).powi(2);
        let (best, best_d2) = self
            .others
            .iter()
            .enumerate()
            .map(|(i, h)| (i, d2(h)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        (best_d2 < d2(&self.hunter)).then_some(best)
    }

    /// Whether at least one hunter is alive.
    pub fn any_hunter_alive(&self) -> bool {
        self.hunter.alive || (!self.others.is_empty() && self.others.iter().any(|h| h.alive))
    }

    /// Character `index` strikes its target: kills the player (an event for
    /// the game) or, for an animal target, records the strike for the herd.
    /// A survival waypoint or a place is never struck.
    pub fn strike(&mut self, index: usize, kind: i32, scream: bool) {
        match self.target.kind {
            TargetKind::Hunter if self.target.view.alive => {
                let victim = self.struck_other();
                self.events.push(DinoEvent::KillHunter {
                    index,
                    kind,
                    scream,
                    victim,
                });
            }
            TargetKind::Animal(n) => self.struck = Some(n),
            _ => {}
        }
    }
}

/// The hunter closest to `(x, z)` in XZ, preferring living hunters when
/// `others` is non-empty. Returns `hunter` directly when `others` is empty.
pub(crate) fn nearest_hunter(
    hunter: HunterView,
    others: &[HunterView],
    x: f32,
    z: f32,
) -> HunterView {
    if others.is_empty() {
        return hunter;
    }
    let dist2 = |h: &HunterView| {
        let (dx, dz) = (h.x - x, h.z - z);
        dx * dx + dz * dz
    };
    let mut best = hunter;
    let mut best_d2 = dist2(&best);
    for h in others {
        let d2 = dist2(h);
        if (!best.alive && h.alive) || (best.alive == h.alive && d2 < best_d2) {
            best = *h;
            best_d2 = d2;
        }
    }
    best
}

/// Whether `c` is currently in a player-kill eating/feeding clip.
pub fn is_eating_player(c: &Character, sp: &Species) -> bool {
    if c.health <= 0 {
        return false;
    }
    if let Some(m) = &sp.mee {
        return m
            .kill_types
            .iter()
            .any(|k| k.anim != usize::MAX && c.phase == k.anim);
    }
    match sp.runs_as() {
        ai::TREX => c.phase == trex::EAT,
        a => CarnivoreParams::for_ai(a).is_some_and(|p| c.phase == p.eat),
    }
}

/// The walking clip a predator returns to when exiting an eating animation.
pub fn resume_walk_phase(sp: &Species) -> Option<usize> {
    if let Some(m) = &sp.mee {
        return Some(m.walk);
    }
    match sp.runs_as() {
        ai::TREX => Some(trex::WALK),
        a => CarnivoreParams::for_ai(a).map(|p| p.walk),
    }
}

/// Interrupts a feeding animation (from either a player kill or prey meal)
/// without clearing `state`, `afraid_time`, or `aware_hunter` so damage
/// reactions (aggro/flee) take effect immediately.
pub fn interrupt_eating(c: &mut Character, sp: &Species) -> bool {
    if !is_eating_player(c, sp) && c.predation.eat_ms <= 0 {
        return false;
    }
    c.predation.eat_ms = 0;
    c.predation.eat_phase = None;
    if let Some(walk) = resume_walk_phase(sp) {
        c.phase = walk;
        c.ftime = 0;
    }
    true
}

/// Ends player-kill feeding calmly (timer expiry, victim respawn, or
/// disconnect) and returns the predator to normal roaming AI.
pub fn finish_player_feeding(c: &mut Character, sp: &Species) -> bool {
    if !interrupt_eating(c, sp) {
        return false;
    }
    c.state = 0;
    c.afraid_time = 0;
    true
}
