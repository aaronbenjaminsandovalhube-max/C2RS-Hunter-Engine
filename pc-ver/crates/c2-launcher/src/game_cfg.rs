//! Switches in the game's own settings file (`c2rs.cfg` in the game's data
//! folder, `c2-pc/src/settings.rs`) that the launcher also offers, so both
//! show and change the same value. The DHC OS terminal's switch is each
//! instance's own, in its `instance.cfg` (`c2-pc/src/settings_instance.rs`),
//! with the settings file's value as the default. Only the key changed (and
//! its former name, see [`legacy_key`]) is touched; every other line is kept
//! as it is.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The DHC OS terminal as the main menu and hunt setup (`dhc_terminal`).
pub const DHC_TERMINAL: &str = "dhc_terminal";

/// Characters placed in one hunt of a Modder's Edition game
/// (`animals_per_hunt`); the game clamps it to `ANIMALS_MIN..=ANIMALS_MAX`.
pub const ANIMALS_PER_HUNT: &str = "animals_per_hunt";
/// The original's limit and the setting's default.
pub const ANIMALS_MIN: i32 = 256;
/// The menu's usable animal slots.
pub const ANIMALS_MAX: i32 = 1014;

fn path() -> PathBuf {
    crate::config::data_dir().join("c2rs.cfg")
}

/// Instance `id`'s own settings file, beside its saves.
fn instance_path(id: &str) -> PathBuf {
    crate::config::instance_data_dir(id).join(c2_core::user_data::INSTANCE_SETTINGS)
}

/// The name `key` was saved under before it was renamed, read when the
/// file has no `key` and dropped when `key` is written.
fn legacy_key(key: &str) -> Option<&'static str> {
    (key == RT_MODE).then_some(RT_MODE_LEGACY)
}

/// The value of `key` in the file's text (`key = value` lines), or else of
/// its former name.
pub fn value(text: &str, key: &str) -> Option<i32> {
    line_value(text, key).or_else(|| line_value(text, legacy_key(key)?))
}

fn line_value(text: &str, key: &str) -> Option<i32> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().parse().unwrap_or(0))
    })
}

/// The text with `key` set to `v` (added at the end when missing).
pub fn with_value(text: &str, key: &str, v: i32) -> String {
    let mut found = false;
    let legacy = legacy_key(key);
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| {
            l.split_once('=')
                .is_none_or(|(k, _)| Some(k.trim()) != legacy)
        })
        .map(|l| match l.split_once('=') {
            Some((k, _)) if k.trim() == key => {
                found = true;
                format!("{key} = {v}")
            }
            _ => l.to_string(),
        })
        .collect();
    if !found {
        out.push(format!("{key} = {v}"));
    }
    out.join("\n") + "\n"
}

/// Overhauled graphics (`overhauled_graphics`): the opt-in lighting preset,
/// set only here (the game's own menus do not offer it).
pub const RT_MODE: &str = "overhauled_graphics";
/// The former name of [`RT_MODE`]'s key.
const RT_MODE_LEGACY: &str = "rt_mode";

/// Overhauled graphics' quality tier (`rt_tier`): 0 low, 1 standard (the default), 2 high.
pub const RT_TIER: &str = "rt_tier";
pub const RT_TIER_DEFAULT: i32 = 1;

/// Each switch read once, then kept until the launcher changes it or the game
/// closes (the game's own options may have changed it).
type Cache = std::collections::HashMap<String, bool>;
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Whether the switch `key` is on (missing file or key: off).
pub fn flag(key: &str) -> bool {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *c.get_or_insert_with(Cache::new)
        .entry(key.to_string())
        .or_insert_with(|| {
            std::fs::read_to_string(path())
                .ok()
                .and_then(|t| value(&t, key))
                .is_some_and(|v| v != 0)
        })
}

/// The terminal's switch as each instance's own file has it (none: the
/// settings file's value stands), kept as [`CACHE`] is.
static TERMINALS: Mutex<BTreeMap<String, Option<bool>>> = Mutex::new(BTreeMap::new());

/// Whether instance `id` plays with the DHC OS terminal: its own choice,
/// else the game's settings file's.
pub fn terminal(id: &str) -> bool {
    let own = *TERMINALS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(id.to_string())
        .or_insert_with(|| {
            std::fs::read_to_string(instance_path(id))
                .ok()
                .and_then(|t| value(&t, DHC_TERMINAL))
                .map(|v| v != 0)
        });
    own.unwrap_or_else(|| flag(DHC_TERMINAL))
}

/// Sets the DHC OS terminal's switch for instance `id` alone (see
/// [`set_flag`] for how an unreadable file is handled).
pub fn set_terminal(id: &str, on: bool) -> Result<(), String> {
    set_key_in(&instance_path(id), DHC_TERMINAL, i32::from(on))?;
    TERMINALS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id.to_string(), Some(on));
    Ok(())
}

/// Sets the switch `key` in the game's settings file. A file that is there
/// and can't be read is left as it is: writing the one key over it would
/// lose every other setting.
pub fn set_flag(key: &str, on: bool) -> Result<(), String> {
    set_key(key, i32::from(on))?;
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Cache::new)
        .insert(key.to_string(), on);
    Ok(())
}

fn set_key(key: &str, v: i32) -> Result<(), String> {
    set_key_in(&path(), key, v)
}

fn set_key_in(p: &Path, key: &str, v: i32) -> Result<(), String> {
    let text = match std::fs::read_to_string(p) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => {
            return Err(format!(
                "{} can't be read ({e}), so it was left as it is. Correct it or move it away, \
                 then set it again.",
                p.display()
            ))
        }
    };
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(p, with_value(&text, key, v)).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(())
}

/// The animals per hunt now in the file (missing: the default, 256).
pub fn animals_per_hunt() -> i32 {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|t| value(&t, ANIMALS_PER_HUNT))
        .unwrap_or(ANIMALS_MIN)
        .clamp(ANIMALS_MIN, ANIMALS_MAX)
}

/// Sets the animals per hunt in the game's settings file (see [`set_flag`]
/// for how an unreadable file is handled).
pub fn set_animals_per_hunt(n: i32) -> Result<(), String> {
    set_key(ANIMALS_PER_HUNT, n.clamp(ANIMALS_MIN, ANIMALS_MAX))
}

/// RT MODE's tier now in the file (missing: standard).
pub fn rt_tier() -> i32 {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|t| value(&t, RT_TIER))
        .unwrap_or(RT_TIER_DEFAULT)
        .clamp(0, 2)
}

/// Sets RT MODE's tier in the game's settings file (see [`set_flag`]).
pub fn set_rt_tier(tier: i32) -> Result<(), String> {
    set_key(RT_TIER, tier.clamp(0, 2))
}

/// Forgets the cached values (the game may have changed the files).
pub fn refresh() {
    TERMINALS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_read_and_set_without_touching_the_rest() {
        let text = "render_distance = 40\nfog = 1\ndhc_terminal = 0\nblood = 1\n";
        assert_eq!(value(text, DHC_TERMINAL), Some(0));
        let on = with_value(text, DHC_TERMINAL, 1);
        assert_eq!(
            on,
            "render_distance = 40\nfog = 1\ndhc_terminal = 1\nblood = 1\n"
        );
        assert_eq!(value(&on, "render_distance"), Some(40));
    }

    #[test]
    fn rt_mode_is_its_own_key() {
        let text = "fog = 1\ndhc_terminal = 1\n";
        assert_eq!(value(text, RT_MODE), None);
        let on = with_value(text, RT_MODE, 1);
        assert_eq!(on, "fog = 1\ndhc_terminal = 1\noverhauled_graphics = 1\n");
        assert_eq!(value(&on, DHC_TERMINAL), Some(1));
        assert_eq!(value(&with_value(&on, RT_MODE, 0), RT_MODE), Some(0));
    }

    #[test]
    fn rt_tier_is_a_number_key_beside_rt_mode() {
        let text = with_value("overhauled_graphics = 1\n", RT_TIER, 2);
        assert_eq!(text, "overhauled_graphics = 1\nrt_tier = 2\n");
        assert_eq!(value(&text, RT_MODE), Some(1));
        assert_eq!(value("overhauled_graphics = 1\n", RT_TIER), None);
    }

    #[test]
    fn the_former_rt_mode_key_is_read_until_the_new_one_is_written() {
        assert_eq!(value("rt_mode = 1\n", RT_MODE), Some(1));
        assert_eq!(value("overhauled_graphics = 1\n", RT_MODE), Some(1));
        // The new key wins, wherever it stands.
        let both = "overhauled_graphics = 0\nrt_mode = 1\n";
        assert_eq!(value(both, RT_MODE), Some(0));
        // Saving the switch replaces the former key.
        assert_eq!(
            with_value("fog = 1\nrt_mode = 1\nrt_tier = 2\n", RT_MODE, 0),
            "fog = 1\nrt_tier = 2\noverhauled_graphics = 0\n"
        );
        // Saving another key leaves it, so the mode stays on.
        let other = with_value("rt_mode = 1\n", RT_TIER, 2);
        assert_eq!(value(&other, RT_MODE), Some(1));
    }

    #[test]
    fn animals_per_hunt_is_a_number_key() {
        let text = "fog = 1\nanimals_per_hunt = 600\n";
        assert_eq!(value(text, ANIMALS_PER_HUNT), Some(600));
        assert_eq!(
            with_value(text, ANIMALS_PER_HUNT, 300),
            "fog = 1\nanimals_per_hunt = 300\n"
        );
        assert_eq!(value("fog = 1\n", ANIMALS_PER_HUNT), None);
    }

    #[test]
    fn a_missing_key_or_file_is_off_and_is_added_when_set() {
        assert_eq!(value("fog = 1\n", DHC_TERMINAL), None);
        assert_eq!(
            with_value("fog = 1", DHC_TERMINAL, 1),
            "fog = 1\ndhc_terminal = 1\n"
        );
        assert_eq!(with_value("", DHC_TERMINAL, 1), "dhc_terminal = 1\n");
    }
}
