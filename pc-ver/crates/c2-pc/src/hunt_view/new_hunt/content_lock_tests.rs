//! The locks on blood and the death animation, from the `_RULES.TXT` of the
//! game played to the hunt's options. Synthetic data only.

use super::instance_options;
use super::radar_lock_tests::{huntdat, setup};
use crate::hunt_view::HuntSetup;
use crate::settings::PcSettings;
use c2_formats::rules::Rules;

/// A hunt of the game whose data folder holds `rules`.
fn hunt_in(name: &str, rules: &str, pc: PcSettings) -> HuntSetup {
    let mut s = setup(pc);
    s.map = huntdat(name, rules).join("AREAS/AREA1.MAP");
    s
}

fn shows(setup: &HuntSetup) -> (bool, bool) {
    let o = instance_options(&c2_formats::sav::Options::default(), setup);
    (o.blood, o.death_anim)
}

/// A hunt started without the menu (`c2-pc hunt`, whose settings never saw
/// the rules) obeys the game's locks in every mode.
#[test]
fn locks_hold_for_a_hunt_that_never_loaded_the_menu() {
    let on = PcSettings::default();
    let rules = "lock blood 0\nlock death_animation 0\n";
    let mut s = hunt_in("content-off", rules, on);
    assert_eq!(shows(&s), (false, false));
    for survival in [
        c2_core::game::SurvivalKind::Classic,
        c2_core::game::SurvivalKind::Modded,
        c2_core::game::SurvivalKind::Hardcore,
    ] {
        s.survival = Some(survival);
        assert_eq!(shows(&s), (false, false), "{survival:?}");
    }
    s.survival = None;
    s.hardcore = true;
    assert_eq!(shows(&s), (false, false));
    s.hardcore = false;
    s.map = s.map.with_file_name("TROPHY.MAP");
    assert_eq!(shows(&s), (false, false), "the trophy room");
}

/// Locked on beats the player's off; unlocked leaves the player's own.
#[test]
fn locked_on_and_unlocked() {
    let off = PcSettings::parse("blood = 0\ndeath_animation = 0\n");
    let s = hunt_in("content-on", "lock blood 1\nlock death_animation 1\n", off);
    assert_eq!(shows(&s), (true, true));
    assert_eq!(shows(&hunt_in("content-free", "", off)), (false, false));
    assert_eq!(
        shows(&hunt_in("content-own", "", PcSettings::default())),
        (true, true)
    );
}

/// Play Vanilla: the recipe's classic build writes the two locks, and the
/// classic session's settings and hunt obey them.
#[test]
fn a_play_vanilla_session_cannot_bypass_the_locks() {
    let recipe = c2_mods::recipe::Recipe::parse(
        "[recipe]\nid = \"r\"\nbase = \"c2-vanilla\"\n\
         [settings.rules.locks]\nblood = false\ndeath_animation = false\nteleport = true\n",
    )
    .expect("recipe");
    let classic = c2_mods::classic::classic_recipe(&recipe);
    let text = classic.settings.rules.to_format(&[]).to_text();
    let rules = Rules::parse(text.as_bytes());
    assert_eq!(rules.locks.len(), 2, "{text}");
    let own = PcSettings::default();
    // As `PcSettings::load` layers them.
    let loaded = crate::classic::apply(crate::instance_rules::apply(own, &rules));
    assert_eq!((loaded.blood, loaded.death_anim), (0, 0));
    assert_eq!(
        shows(&hunt_in("content-classic", &text, loaded)),
        (false, false)
    );
}
