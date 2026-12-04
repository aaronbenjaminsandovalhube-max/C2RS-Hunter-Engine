//! The instance's survival setup, from the launcher (Game modes > Survival
//! mode): the wave source and animals of Modded and Hardcore survival and
//! whether Hardcore is offered (the `survival_*` lines of `_RULES.TXT`), the
//! starting budget (`lock survival_budget`) and the waves file
//! (`--survival-waves FILE`). The game's options keep only one survival
//! setting: a switch that turns off a Hardcore survival the instance offers.

use std::path::PathBuf;

use c2_core::game::WaveSetup;
use c2_formats::rules::{Lock, Rules, SurvivalWaves};

use crate::settings::PcSettings;

/// `--survival-waves FILE`: the instance's waves file (the launcher's "Edit
/// waves"), read when a scripted Modded or Hardcore survival starts.
pub static WAVES_FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The options row that turns off the instance's Hardcore survival; shown
/// only when the instance offers it.
pub const HARDCORE_SURVIVAL: &str = "Hardcore survival";

/// The first wave's points: the instance's (the launcher's starting
/// budget), else the menu's `survival_start`; 0 is automatic (twice the
/// cheapest price, `SurvivalOptions::initial_budget`).
pub fn budget(rules: &Rules, menu: u32) -> u32 {
    match rules.lock(Lock::SurvivalBudget) {
        Some(v) => v.max(0) as u32,
        None => menu,
    }
}

/// Whether Hardcore survival is offered: the instance enables it and the
/// player has not turned it off.
pub fn hardcore_offered(rules: &Rules, pc: &PcSettings) -> bool {
    rules.survival_setup.hardcore && pc.hardcore_survival != 0
}

/// The setup Modded and Hardcore waves are picked by; a scripted one reads
/// the waves file ([`WAVES_FILE`]), the built-in list without one or when
/// it cannot be read.
pub fn wave_setup(rules: &Rules) -> WaveSetup {
    let scripted = rules.survival_setup.waves == SurvivalWaves::Scripted;
    let text = WAVES_FILE
        .get()
        .filter(|_| scripted)
        .and_then(|p| match std::fs::read(p) {
            Ok(b) => Some(String::from_utf8_lossy(&b).into_owned()),
            Err(e) => {
                tracing::warn!("survival waves {}: {e}; the built-in list", p.display());
                None
            }
        });
    WaveSetup::new(&rules.survival_setup, text.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_budget_is_the_instances_else_the_menus() {
        let none = Rules::default();
        assert_eq!(budget(&none, 0), 0, "automatic");
        assert_eq!(budget(&none, 150), 150, "the menu's survival_start");
        let set = Rules::parse(b"lock survival_budget 400\n");
        assert_eq!(budget(&set, 150), 400);
        assert_eq!(budget(&Rules::parse(b"lock survival_budget -5\n"), 150), 0);
    }

    /// Hardcore survival appears only when the instance enables it, and
    /// the player's switch can still turn it off.
    #[test]
    fn hardcore_is_offered_only_when_the_instance_enables_it() {
        let on = PcSettings::default();
        assert_eq!(on.hardcore_survival, 1, "on unless the player turns it off");
        let off = PcSettings {
            hardcore_survival: 0,
            ..on
        };
        let enabled = Rules::parse(b"survival_hardcore\n");
        assert!(hardcore_offered(&enabled, &on));
        assert!(!hardcore_offered(&enabled, &off));
        assert!(!hardcore_offered(&Rules::default(), &on));
        assert!(!hardcore_offered(&Rules::parse(b"survival\n"), &on));
    }

    #[test]
    fn budget_waves_read_no_file() {
        let s = wave_setup(&Rules::default());
        assert_eq!(s, WaveSetup::default());
        let scripted = wave_setup(&Rules::parse(b"survival_waves scripted\n"));
        assert_eq!(scripted.waves, SurvivalWaves::Scripted);
    }
}
