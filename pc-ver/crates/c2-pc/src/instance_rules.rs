//! The game's instance rules (`HUNTDAT/_RULES.TXT`, see
//! [`c2_formats::rules`]), read when the menus load the game: the times of
//! day offered, the settings the instance fixes (applied over the player's
//! own and hidden from the options) and the spawn rules a hunt applies.
//!
//! The settings file (`c2rs.cfg`) is shared by every game, so a locked
//! setting never overwrites the player's own value there.
//!
//! The launcher's "Advanced DHC OS UI: Always On" (`advanced_dhc_ui`) is
//! applied the same way but is not a [`Lock`]: it fixes that one
//! presentation switch and nothing else.
//!
//! The survival budget lock has no options row: the starting budget is the
//! launcher's survival setup ([`crate::survival_setup`]), and the only
//! survival row, Hardcore survival, shows only when the instance offers it.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;

use c2_formats::rules::{Lock, Rules};

use crate::area_view::find_file;
use crate::settings::PcSettings;

static RULES: RwLock<Option<Rules>> = RwLock::new(None);

/// Reads the rules of the game whose data folder is `huntdat` (none:
/// nothing differs from the game) and makes them the ones in force.
pub fn load(huntdat: &Path) -> Rules {
    let r = read(huntdat);
    if !r.is_empty() {
        tracing::info!(
            "instance rules: {}",
            r.to_text().lines().skip(1).collect::<Vec<_>>().join("; ")
        );
    }
    if let Ok(mut g) = RULES.write() {
        *g = Some(r.clone());
    }
    r
}

/// The rules file in `huntdat`, without making it the one in force.
pub fn read(huntdat: &Path) -> Rules {
    find_file(
        huntdat,
        c2_formats::rules::PATH.trim_start_matches("HUNTDAT/"),
    )
    .and_then(|p| std::fs::read(p).ok())
    .map(|b| Rules::parse(&b))
    .unwrap_or_default()
}

/// The rules in force (empty before a game is loaded).
pub fn get() -> Rules {
    RULES
        .read()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_default()
}

/// The settings field a lock fixes (none for the survival budget, which
/// the hunt reads from the rules: [`crate::survival_setup::budget`]).
fn field(s: &mut PcSettings, l: Lock) -> Option<&mut i32> {
    Some(match l {
        Lock::DynamicTime => &mut s.dynamic_time,
        Lock::AdvancedObserver => &mut s.advanced_observer,
        Lock::MultiAmmo => &mut s.multi_ammo,
        Lock::MobileRadar => &mut s.map_mobile,
        Lock::Teleport => &mut s.teleport,
        Lock::AllHuntable => &mut s.all_huntable,
        Lock::SecretDinos => &mut s.secret_dinos,
        Lock::SurvivalBudget => return None,
        Lock::SecretRadar => &mut s.secret_radar,
        Lock::Blood => &mut s.blood,
        Lock::DeathAnimation => &mut s.death_anim,
    })
}

/// The options row the Always On lock fixes.
pub const ADVANCED_DHC_UI: &str = "Advanced DHC OS UI";

/// The options row `--dhc-only` fixes on, with [`ADVANCED_DHC_UI`].
pub const DHC_TERMINAL: &str = "DHC OS terminal";

/// The options row for rifle sway, offered only in an APK-based game.
pub const RIFLE_SWAY: &str = "Rifle sway";

/// The options row choosing bullet pictures or a count, offered only in an
/// APK-based game.
pub const AMMO_COUNT: &str = "Ammo as count (6/6)";

static PHONE_KIT: AtomicBool = AtomicBool::new(false);

/// Records whether the game loaded plays with the phone's kit
/// (`HUNTDAT/MOBILE`: a game built from the Android APK, or any game with
/// the UI-only overlay over it), which decides what the options offer.
pub fn set_phone_kit(on: bool) {
    PHONE_KIT.store(on, Ordering::Relaxed);
}

/// Whether the game plays with the phone's kit (see [`set_phone_kit`]).
pub fn phone_kit() -> bool {
    PHONE_KIT.load(Ordering::Relaxed)
}

/// Whether the aim sways in a game with (`kit`: an APK base) or without
/// the phone's kit: the original sways, the phone's game never did, so
/// there the player's switch (`rifle_sway`, off by default) decides.
pub fn sways(kit: bool, s: &PcSettings) -> bool {
    !kit || s.rifle_sway != 0
}

static DHC_ONLY: AtomicBool = AtomicBool::new(false);

/// `--dhc-only`: the game is locked into the DHC OS menu (the terminal
/// with the Advanced DHC OS UI). The Android app sets it for a game built
/// from a PC install, which has no phone art. Presentation only, like
/// Always On.
pub fn set_dhc_only() {
    DHC_ONLY.store(true, Ordering::Relaxed);
}

/// Whether the game is locked into the DHC OS menu.
pub fn dhc_only() -> bool {
    DHC_ONLY.load(Ordering::Relaxed)
}

/// `s` with the DHC OS menu fixed on.
pub fn fix_dhc_only(mut s: PcSettings) -> PcSettings {
    s.dhc_terminal = 1;
    s.dhc_advanced = 1;
    s
}

/// `s` with the DHC OS switches back at the player's own (`own`).
pub fn unfix_dhc_only(mut s: PcSettings, own: &PcSettings) -> PcSettings {
    s.dhc_terminal = own.dhc_terminal;
    s.dhc_advanced = own.dhc_advanced;
    s
}

/// `s` with the locked settings at their instance values.
pub fn apply(mut s: PcSettings, r: &Rules) -> PcSettings {
    if r.advanced_dhc_ui {
        s.dhc_advanced = 1;
    }
    for &(l, v) in &r.locks {
        if let Some(f) = field(&mut s, l) {
            *f = match l {
                Lock::SecretDinos => v.clamp(0, 255),
                _ => i32::from(v != 0),
            };
        }
    }
    s
}

/// `s` with the locked settings back at the player's own (`own`, as the
/// settings file has them): what is stored.
pub fn unapply(mut s: PcSettings, own: &PcSettings, r: &Rules) -> PcSettings {
    let mut own = *own;
    if r.advanced_dhc_ui {
        s.dhc_advanced = own.dhc_advanced;
    }
    for &(l, _) in &r.locks {
        if let (Some(f), Some(o)) = (field(&mut s, l), field(&mut own, l)) {
            *f = *o;
        }
    }
    s
}

/// The lock behind an options row, by its label.
pub fn lock_of(label: &str) -> Option<Lock> {
    Some(match label {
        "Dynamic time" => Lock::DynamicTime,
        "Advanced observer mode" => Lock::AdvancedObserver,
        "Multi ammo" => Lock::MultiAmmo,
        "Mobile radar" => Lock::MobileRadar,
        "Teleport (map)" => Lock::Teleport,
        "All dinos huntable" => Lock::AllHuntable,
        "Total number of secret dinos on map" => Lock::SecretDinos,
        "Show secret dinosaurs on radar" => Lock::SecretRadar,
        "Blood" => Lock::Blood,
        "Death animation" => Lock::DeathAnimation,
        _ => return None,
    })
}

/// Whether the options row labelled `label` is hidden (its setting fixed).
pub fn hides(label: &str) -> bool {
    hides_with(label, phone_kit(), &get())
}

/// [`hides`] for a game built from the APK (`apk`) or not, under rules `r`.
fn hides_with(label: &str, apk: bool, r: &Rules) -> bool {
    if label == RIFLE_SWAY || label == AMMO_COUNT {
        return !apk;
    }
    // The touch rows: a game with the phone's kit, or the drawn buttons.
    if crate::settings_touch::is_row(label) {
        return !(apk || crate::touch_theme::kitless_touch());
    }
    if dhc_only() && (label == DHC_TERMINAL || label == ADVANCED_DHC_UI) {
        return true;
    }
    if label == ADVANCED_DHC_UI {
        return r.advanced_dhc_ui;
    }
    if label == crate::survival_setup::HARDCORE_SURVIVAL {
        return !r.survival_setup.hardcore;
    }
    lock_of(label).is_some_and(|l| r.is_locked(l))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ammo_choice_is_offered_only_in_an_apk_base() {
        assert!(!hides_with(AMMO_COUNT, true, &Rules::default()));
        assert!(hides_with(AMMO_COUNT, false, &Rules::default()));
    }

    #[test]
    fn rifle_sway_is_offered_and_off_by_default_only_in_an_apk_base() {
        let off = PcSettings::default();
        let on = PcSettings {
            rifle_sway: 1,
            ..off
        };
        // The original sways whatever the switch says; the phone's game
        // only when it is on.
        assert!(sways(false, &off) && sways(false, &on));
        assert!(!sways(true, &off) && sways(true, &on));
        // The row appears only in an APK base (this test leaves the global
        // alone: the options tests run beside it).
        assert!(!phone_kit() || !hides(RIFLE_SWAY));
        assert!(!hides_with(RIFLE_SWAY, true, &Rules::default()));
        assert!(hides_with(RIFLE_SWAY, false, &Rules::default()));
    }

    #[test]
    fn locks_apply_over_and_store_back_the_players_own() {
        let r = Rules::parse(b"lock teleport 1\nlock secret_dinos 900\nlock dynamic_time 0\n");
        let own = PcSettings {
            dynamic_time: 1,
            ..PcSettings::default()
        };
        let s = apply(own, &r);
        assert_eq!((s.teleport, s.secret_dinos, s.dynamic_time), (1, 255, 0));
        let mut changed = s;
        changed.blood = 0;
        let stored = unapply(changed, &own, &r);
        assert_eq!(stored.teleport, own.teleport);
        assert_eq!(stored.dynamic_time, 1);
        assert_eq!(stored.blood, 0, "unlocked changes are kept");
    }

    #[test]
    fn blood_and_death_animation_locks_keep_the_players_own() {
        for (value, own_value) in [(0, 1), (1, 0)] {
            let r = Rules::parse(
                format!("lock blood {value}\nlock death_animation {value}\n").as_bytes(),
            );
            let own = PcSettings {
                blood: own_value,
                death_anim: own_value,
                ..PcSettings::default()
            };
            let s = apply(own, &r);
            assert_eq!((s.blood, s.death_anim), (value, value));
            assert_eq!(unapply(s, &own, &r), own, "the file keeps the player's");
            // A Play Vanilla session over it leaves both in force and stores
            // the player's own.
            let classic = crate::classic::apply(s);
            assert_eq!((classic.blood, classic.death_anim), (value, value));
            let stored = crate::classic::unapply(unapply(classic, &own, &r), &own);
            assert_eq!(stored, own);
        }
    }

    #[test]
    fn secret_radar_defaults_off_persists_and_a_lock_fixes_it_over_the_players_own() {
        assert_eq!(PcSettings::default().secret_radar, 0);
        // A settings file from before the setting: off.
        assert_eq!(PcSettings::parse("teleport = 1\n").secret_radar, 0);
        // Saved choices survive a round trip, both ways.
        assert_eq!(
            PcSettings::parse(&PcSettings::default().to_text()).secret_radar,
            0
        );
        let on = PcSettings {
            secret_radar: 1,
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&on.to_text()).secret_radar, 1);
        let own = on;
        let r = Rules::parse(b"lock secret_radar 0\n");
        let s = apply(own, &r);
        assert_eq!(s.secret_radar, 0);
        // Whatever the player did while locked, the file keeps their own.
        let mut changed = s;
        changed.secret_radar = 1;
        assert_eq!(unapply(changed, &own, &r).secret_radar, 1);
        assert_eq!(
            lock_of("Show secret dinosaurs on radar"),
            Some(Lock::SecretRadar)
        );
    }

    /// The launcher's Always On fixes the Advanced DHC OS UI on (over the
    /// player's off), turns on nothing else, and stores the player's own.
    #[test]
    fn the_advanced_ui_lock_overrides_the_toggle_and_enables_nothing_else() {
        let r = Rules::parse(b"advanced_dhc_ui\n");
        let own = PcSettings {
            dhc_terminal: 1,
            ..PcSettings::default()
        };
        let s = apply(own, &r);
        assert_eq!(s.dhc_advanced, 1, "the lock overrides the toggle");
        assert_eq!(
            PcSettings {
                dhc_advanced: own.dhc_advanced,
                ..s
            },
            own,
            "nothing else changes: no advanced AI, hardcore, observer or other rule"
        );
        assert_eq!(
            unapply(s, &own, &r).dhc_advanced,
            0,
            "the player's own is stored"
        );
        // Without DHC OS it shows nothing: the terminal's look decides.
        let off = apply(PcSettings::default(), &r);
        assert!(!crate::menu::advanced_ui_look(&off));
        assert_eq!(
            crate::menu::advanced_ui_look(&s),
            crate::menu::terminal_look(&s)
        );
        assert!(!crate::menu::advanced_ui_look(&own), "off by default");
    }

    #[test]
    fn dhc_only_fixes_the_terminal_and_advanced_ui_and_stores_the_players_own() {
        let own = PcSettings::default();
        let s = fix_dhc_only(own);
        assert_eq!((s.dhc_terminal, s.dhc_advanced), (1, 1));
        assert_eq!(unfix_dhc_only(s, &own), own);
    }

    /// Every lock but the survival budget has an options row it hides; the
    /// budget is the launcher's survival setup and has none in the game.
    #[test]
    fn every_lock_but_the_survival_budget_has_an_options_row() {
        let options = include_str!("menu/options.rs");
        for l in Lock::ALL {
            let label = [
                "Dynamic time",
                "Advanced observer mode",
                "Multi ammo",
                "Mobile radar",
                "Teleport (map)",
                "All dinos huntable",
                "Total number of secret dinos on map",
                "Show secret dinosaurs on radar",
                "Blood",
                "Death animation",
            ]
            .into_iter()
            .find(|n| lock_of(n) == Some(l));
            if l == Lock::SurvivalBudget {
                assert!(label.is_none());
                continue;
            }
            assert!(label.is_some(), "{l:?}");
            // The label names a row the options screens have.
            let row = format!("\"{}\"", label.unwrap_or_default());
            assert!(options.contains(&row), "{l:?}");
        }
        assert_eq!(lock_of("Survival starting budget"), None);
        assert!(!options.contains("Survival starting budget"));
        // A locked budget fixes no setting and stores nothing.
        let r = Rules::parse(b"lock survival_budget 500\n");
        let own = PcSettings::default();
        assert_eq!(apply(own, &r), own);
        assert_eq!(unapply(own, &own, &r), own);
    }

    /// The one survival row left in the game: shown only when the instance
    /// offers Hardcore survival, so the player can turn it off.
    #[test]
    fn the_hardcore_survival_switch_shows_only_when_the_instance_enables_it() {
        use crate::survival_setup::HARDCORE_SURVIVAL;
        let row = format!("\"{HARDCORE_SURVIVAL}\"");
        assert!(include_str!("menu/options.rs").contains("HARDCORE_SURVIVAL"));
        assert_eq!(row, "\"Hardcore survival\"");
        let off = Rules::parse(b"survival\n");
        assert!(
            hides_with(HARDCORE_SURVIVAL, false, &off),
            "not enabled: hidden"
        );
        let on = Rules::parse(b"survival\nsurvival_hardcore\n");
        assert!(!hides_with(HARDCORE_SURVIVAL, false, &on), "enabled: shown");
        assert!(hides_with(HARDCORE_SURVIVAL, true, &Rules::default()));
    }
}
