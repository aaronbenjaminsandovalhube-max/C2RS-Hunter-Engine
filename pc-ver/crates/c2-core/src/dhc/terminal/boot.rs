//! The terminal's boot log: the lines the platform draws while the terminal
//! starts, and the pause after the last. [`Terminal::step`] leaves the boot
//! screen once they have all shown.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::dhc::{Catalog, Rules};

/// Seconds between boot log lines, and the pause after the last.
pub const BOOT_LINE_S: f32 = 0.12;
pub const BOOT_HOLD_S: f32 = 0.5;

/// The boot log for a catalog and its rules (each platform draws it).
pub fn boot_log(cat: &Catalog, rules: &Rules) -> Vec<String> {
    let restricted = rules
        .dhc
        .as_ref()
        .map_or(0, |d| d.islands.iter().filter(|i| !i.is_open()).count());
    let mut v = vec![
        "DHC-OS FIELD TERMINAL // DINOHUNT CORP".into(),
        "SECURE LINK ........... OK".into(),
        format!("AREA SURVEYS .......... {}", cat.areas.len()),
        format!("SPECIMEN INDEX ........ {}", cat.animals.len()),
        format!("ARMOURY ............... {}", cat.weapons.len()),
        format!("FIELD EQUIPMENT ....... {}", cat.equipment.len()),
    ];
    match &rules.dhc {
        Some(d) => {
            v.push(format!("RESTRICTED ISLANDS .... {restricted}"));
            v.push(format!("LICENCE FEE ........... {} PTS", d.licence_cost));
        }
        None => v.push("CORPORATE RULES ....... STANDARD".into()),
    }
    v.push("READY.".into());
    v
}
