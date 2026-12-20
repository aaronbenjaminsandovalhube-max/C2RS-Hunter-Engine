//! Hunt options, input and call limits.

use crate::player::Controls;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)] // Shadowed by std's inherent methods in test builds.
use crate::portable_math::FloatMath;
use c2_formats::bits::Bits;
use c2_formats::rules::{Lock, Rules};

/// Canonical view and shot range for multiplayer sessions, in cells
/// (`76 * 256 = 19456` units, matching NETWORK 3.7 `DH_SHOT_RANGE`).
pub const SESSION_VIEW_R: i32 = 76;

/// Reason a multiplayer session refused to start or step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionRefusal {
    Mods,
    ScriptMods,
    BalanceFiles,
}

impl core::fmt::Display for SessionRefusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Mods => f.write_str("sessions refuse mods and add-ons"),
            Self::ScriptMods => f.write_str("sessions refuse script mods"),
            Self::BalanceFiles => f.write_str("sessions refuse balance files"),
        }
    }
}

/// Validates that no mods, script mods, or balance files are active for a
/// multiplayer session.
pub fn validate_session(
    has_mods: bool,
    has_script_mods: bool,
    has_balance_file: bool,
) -> Result<(), SessionRefusal> {
    if has_mods {
        return Err(SessionRefusal::Mods);
    }
    if has_script_mods {
        return Err(SessionRefusal::ScriptMods);
    }
    if has_balance_file {
        return Err(SessionRefusal::BalanceFiles);
    }
    Ok(())
}

/// Hunt options (from the menu / save file).
#[derive(Debug, Clone, Copy)]
pub struct HuntOptions {
    /// Bit `ai` set for each species chosen as a target (`TargetDino`).
    pub targets: Bits,
    pub radar: bool,
    /// "Show secret dinosaurs on radar" (`game::radar`): off by default.
    pub secret_radar: bool,
    pub opt_agres: i32,
    pub opt_sens: i32,
    pub view_r: i32,
    /// Cells drawn (at least `view_r`; more with a longer PC render
    /// distance): how far shots carry and where animals out of sight are
    /// re-placed, and the default binocular range. Animal detection and
    /// aggression keep `view_r`.
    pub render_r: i32,
    pub camo: bool,
    pub scent: bool,
    pub tranq: bool,
    /// Multi ammo's "Half tranq" (not in the original): each weapon's load
    /// is split between lethal rounds and darts ([`crate::game::Weapons::split_tranq`]).
    pub half_tranq: bool,
    /// "Map puts the gun away" (a setting, not in the original, which opens
    /// the map only with the weapon put away): the map pressed with a weapon
    /// out puts it away, and the map opens once it is.
    pub map_holsters: bool,
    /// Observer mode (`-observ`): no weapons or calls, animals ignore you.
    pub observer: bool,
    /// Advanced observer mode (a setting; with `observer`): unlimited
    /// instant teleports, flying, and stopping time for camera shots.
    pub free_observer: bool,
    /// The trophy room (`TrophyMode`): the area is `TROPHY.MAP` and the
    /// animals are the saved trophies, standing still.
    pub trophy: bool,
    /// A kill of a land ambient with a trophy spot earns a trophy (off:
    /// only scored animals do). Trophies already kept stay either way.
    pub all_trophies: bool,
    /// Multiplies every kill's score (1 in the original; the 3DS's extra
    /// ammo gear lowers it).
    pub score_factor: f32,
    /// Multiplies the animals' running speed (1 in the original; a 3DS
    /// setting, 0.5..=1).
    pub dino_run_k: f32,
    /// Blood (setting; on in the original): off drops the spray of a hit
    /// and the wounded animals' trails.
    pub blood: bool,
    /// The death camera (setting; on in the original): off shows a black
    /// screen and the leave / restart prompt at once.
    pub death_anim: bool,
    /// `CheckAfraid` every this many ticks (1; the 3DS: 2, i.e. 25 times a
    /// second, as the original did once a frame at 25 fps). Its look
    /// traces are the costliest part of a tick on an Old 3DS.
    pub afraid_every: u32,
    /// Calm animals beyond view range (stock and dialect alike) step once
    /// every this many ticks, with the skipped time carried over (1: every
    /// tick; the Wii U: 4; the 3DS: 4 on a New 3DS, 8 on an Old one).
    pub distant_every: u32,
    /// Bit `10 + slot` per call slot whose kills score +10% (not in the
    /// original; the 3DS's roaming add-ons, hunted with no call).
    pub no_call_bonus: Bits,
    /// How far animals notice the hunter, by sight or smell, as a share of
    /// the original's distance (1; the 3DS's "3DS friendly" setting: less,
    /// to match its shorter view). Every animal, modded ones too.
    pub notice_k: f32,
    /// Stealth crouch (a 3DS setting): crouched, the hunter is half as easy
    /// to see and his shots carry half as far.
    pub stealth: bool,
    /// Teleporting by the map (the mobile game's, a setting).
    pub teleport: bool,
    /// The dialect's weapons reload and rack on their own (as with
    /// `autoReload` and `autoRack`): the consoles, which have no buttons
    /// left for them.
    pub auto_chamber: bool,
    /// None: classic scoring. Some: dynamic clock is currently night/day.
    pub dynamic_night: Option<bool>,
    /// Active manual night vision cancels the dynamic-time night bonus.
    pub night_vision_active: bool,
    /// Advanced binoculars (gear, not in the original): animals are
    /// outlined through the binoculars ([`Hunt::binocular_outline`]); kills
    /// score [`ADVANCED_BINOCULARS_SCORE`].
    ///
    /// [`Hunt::binocular_outline`]: crate::game::Hunt::binocular_outline
    /// [`ADVANCED_BINOCULARS_SCORE`]: crate::game::ADVANCED_BINOCULARS_SCORE
    pub advanced_binoculars: bool,
    /// Scuba gear (gear, not in the original): faster diving and swimming
    /// ([`crate::player::SCUBA_DIVE_SPEED`]), a longer underwater view
    /// ([`crate::fog::SCUBA_VIEW_K`]), drowning at half the rate; kills
    /// score [`crate::game::SCUBA_SCORE`].
    pub scuba: bool,
    /// The aim sways (the original's; false: the phone game's, which has
    /// none). Holding the breath steadies it.
    pub rifle_sway: bool,
    /// Multiplayer session mode (NETWORK 3.8.1 movement, ground rule M,
    /// canonical range, no day cycle, no pausing, no teleport/sway changes/
    /// 3DS-friendly/survival/hardcore, no mods/scripts/balance files).
    pub session: bool,
}

impl Default for HuntOptions {
    fn default() -> Self {
        Self {
            targets: Bits::NONE,
            radar: false,
            secret_radar: false,
            opt_agres: 128,
            opt_sens: 128,
            view_r: 74,
            render_r: 74,
            camo: false,
            scent: false,
            tranq: false,
            half_tranq: false,
            map_holsters: false,
            observer: false,
            free_observer: false,
            trophy: false,
            all_trophies: false,
            score_factor: 1.0,
            dino_run_k: 1.0,
            blood: true,
            death_anim: true,
            afraid_every: 1,
            distant_every: 1,
            no_call_bonus: Bits::NONE,
            notice_k: 1.0,
            stealth: false,
            auto_chamber: false,
            dynamic_night: None,
            night_vision_active: false,
            advanced_binoculars: false,
            scuba: false,
            rifle_sway: true,
            teleport: false,
            session: false,
        }
    }
}

impl HuntOptions {
    /// Enforces multiplayer session policy over these options when
    /// `self.session` is true.
    pub fn apply_session_rules(&mut self) {
        if !self.session {
            return;
        }
        self.view_r = SESSION_VIEW_R;
        self.render_r = SESSION_VIEW_R;
        self.teleport = false;
        self.rifle_sway = true;
        self.notice_k = 1.0;
        self.dynamic_night = None;
        self.stealth = false;
        self.dino_run_k = 1.0;
        self.afraid_every = 1;
        self.distant_every = 1;
        self.free_observer = false;
        self.trophy = false;
        self.score_factor = 1.0;
        self.half_tranq = false;
        self.scuba = false;
        self.advanced_binoculars = false;
        self.no_call_bonus = Bits::NONE;
        self.auto_chamber = false;
    }

    /// The options a hunt runs with. An observer carries none of the saved
    /// accessories that act on the hunter or his kills (camouflage, scent,
    /// tranquilizer); the radar stays, to show the picked animals. The save
    /// keeps the hunter's loadout for his next hunt.
    pub fn for_hunt(mut self) -> Self {
        self.apply_session_rules();
        if self.observer {
            self.camo = false;
            self.scent = false;
            self.tranq = false;
            self.half_tranq = false;
        }
        self
    }

    /// Applies the instance's locks on what the hunt shows
    /// ([`Lock::CONTENT`]: blood and the death animation) over these
    /// options, whatever the front end's settings and mode made of them.
    pub fn apply_content_locks(&mut self, rules: &Rules) {
        for l in Lock::CONTENT {
            let Some(on) = rules.lock(l).map(|v| v != 0) else {
                continue;
            };
            match l {
                Lock::Blood => self.blood = on,
                Lock::DeathAnimation => self.death_anim = on,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_call_covers_the_top_menu_slot() {
        // Slot 1013 is call id 1023, the last the target set holds.
        assert_eq!(MAX_CALL, 1024);
        let mut t = Bits::NONE;
        t.set(1023);
        assert!(t.has(MAX_CALL as usize - 1) && !t.has(MAX_CALL as usize));
    }

    #[test]
    fn content_locks_fix_blood_and_the_death_animation_only() {
        let off = Rules::parse(b"lock blood 0\nlock death_animation 0\nlock teleport 1\n");
        let mut o = HuntOptions::default();
        o.apply_content_locks(&off);
        assert!(!o.blood && !o.death_anim && !o.teleport);
        let on = Rules::parse(b"lock blood 1\nlock death_animation 1\n");
        o.apply_content_locks(&on);
        assert!(o.blood && o.death_anim);
        // Unlocked: the player's own stays.
        o.blood = false;
        o.apply_content_locks(&Rules::default());
        assert!(!o.blood && o.death_anim);
    }
}

/// Call ids are `10 + menu slot` (the original's AI number); one past the
/// last the target set (`Bits`) can hold.
pub const MAX_CALL: i32 = Bits::LEN as i32;

/// One tick of player input.
#[derive(Debug, Clone, Copy, Default)]
pub struct HuntInput {
    pub controls: Controls,
    /// Fire held.
    pub fire: bool,
    /// Show/hide weapon pressed.
    pub toggle_weapon: bool,
    /// Weapon number key pressed (0-based).
    pub select_weapon: Option<usize>,
    /// Hold-breath button held ([`super::breath`]).
    pub hold_breath: bool,
    /// Binoculars key pressed.
    pub toggle_binoculars: bool,
    /// Binocular zoom keys held.
    pub zoom_in: bool,
    pub zoom_out: bool,
    /// Call key pressed (`kfCall`).
    pub call: bool,
    /// Change-call key pressed.
    pub change_call: bool,
    /// Map key pressed.
    pub toggle_map: bool,
    /// The dialect's reload, rack and firing-mode keys, held
    /// (`ProcessReload`, `ProcessPump`, `ProcessFireMode`).
    pub reload: bool,
    pub rack: bool,
    pub switch_mode: bool,
    /// A gun held in VR: shots start at its muzzle and go its way, with no
    /// sway or recoil. `None`: from the head along the view (the flat
    /// game's).
    pub aim: Option<Aim>,
}

/// Where a held gun's shots start and which way they go (world units).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aim {
    pub origin: [f32; 3],
    /// Any length but zero.
    pub dir: [f32; 3],
}

impl Aim {
    /// The view angles (`alpha`, `beta`) that look along `dir`: the inverse
    /// of `process_shoot`'s `[sin a cos b, -sin b, -cos a cos b]`.
    pub fn angles(&self) -> (f32, f32) {
        let [x, y, z] = self.dir;
        let flat = (x * x + z * z).sqrt();
        (x.atan2(-z), (-y).atan2(flat))
    }
}
