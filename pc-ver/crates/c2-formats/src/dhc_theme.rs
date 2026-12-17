//! The DHC OS menu's colour slots: the theme API shared by the game, the
//! recipe (`[settings.dhc.theme]`) and the launcher's live viewer.
//!
//! Every colour of the terminal is a named [`Slot`] with a default (the green
//! phosphor). A recipe overrides any slots; the built game stores them as
//! `theme <key> #rrggbb` lines in `HUNTDAT/_DHC.TXT` ([`crate::dhc`]), and the
//! menus draw a slot's override instead of its default. A slot left unset
//! keeps following the player's own colour theme (Options > Game).

#[cfg(not(feature = "std"))]
use alloc::{format, string::String};

use crate::dhc::{color_text, parse_color};

/// What a slot colours, for grouping in an editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// The phosphor greens: background, panels, text and highlights.
    Base,
    /// Names, totals and warnings (the colour language of the hunt setup).
    Language,
    /// The buttons and the probe bar.
    Controls,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Base, Group::Language, Group::Controls];

    pub fn label(self) -> &'static str {
        match self {
            Group::Base => "Screen and text",
            Group::Language => "Names, points and warnings",
            Group::Controls => "Buttons and bars",
        }
    }
}

/// One themable colour.
#[derive(Debug, Clone, Copy)]
pub struct Slot {
    /// The key in the recipe and `_DHC.TXT`.
    pub key: &'static str,
    /// The editor's name for it.
    pub label: &'static str,
    /// Where it shows.
    pub about: &'static str,
    pub group: Group,
    /// The colour when no override is set.
    pub default: [u8; 3],
}

const fn slot(
    key: &'static str,
    label: &'static str,
    about: &'static str,
    group: Group,
    default: [u8; 3],
) -> Slot {
    Slot {
        key,
        label,
        about,
        group,
        default,
    }
}

/// How many slots there are.
pub const COUNT: usize = 19;

/// Every slot, in the order the editor lists them. A slot's index is its
/// place here ([`Slot::index`]).
pub const SLOTS: [Slot; COUNT] = [
    slot(
        "bg",
        "Background",
        "The whole screen",
        Group::Base,
        [1, 6, 3],
    ),
    slot(
        "panel",
        "Panel",
        "Boxes and the carousel's panels",
        Group::Base,
        [5, 24, 13],
    ),
    slot(
        "line",
        "Lines",
        "Rules, frames and bars' outlines",
        Group::Base,
        [18, 64, 31],
    ),
    slot(
        "hi",
        "Bright text",
        "Titles, the lit stage, the hunter",
        Group::Base,
        [148, 255, 191],
    ),
    slot(
        "md",
        "Text",
        "Menu rows and most text",
        Group::Base,
        [84, 217, 138],
    ),
    slot(
        "lo",
        "Dim text",
        "Captions, hints and counters",
        Group::Base,
        [43, 148, 87],
    ),
    slot(
        "faint",
        "Faint text",
        "Stages not shown yet, empty slots",
        Group::Base,
        [23, 99, 59],
    ),
    slot(
        "inv",
        "Text on selection",
        "The text of the highlighted menu row",
        Group::Base,
        [2, 20, 10],
    ),
    slot(
        "amber",
        "Notice",
        "Rules in force and cautions",
        Group::Language,
        [255, 194, 71],
    ),
    slot(
        "red",
        "Warning",
        "Not enough points, remove marks",
        Group::Language,
        [255, 94, 94],
    ),
    slot(
        "blue",
        "Dinosaur names",
        "Dinosaurs in the carousel and the record",
        Group::Language,
        [115, 184, 255],
    ),
    slot(
        "white",
        "Item names",
        "Maps and guns in the carousel and the record",
        Group::Language,
        [237, 245, 240],
    ),
    slot(
        "yellow",
        "Total points",
        "The account, top right",
        Group::Language,
        [255, 219, 77],
    ),
    slot(
        "orange",
        "Points left",
        "Points remaining while the balance is whole",
        Group::Language,
        [255, 158, 51],
    ),
    slot(
        "ok",
        "Confirmed",
        "Good readings in the equipment sheet",
        Group::Language,
        [64, 230, 102],
    ),
    slot(
        "button",
        "Button",
        "Next, Begin hunt",
        Group::Controls,
        [158, 33, 33],
    ),
    slot(
        "button_hi",
        "Button, hovered",
        "A button under the pointer",
        Group::Controls,
        [199, 51, 51],
    ),
    slot(
        "probe",
        "Probe bar",
        "The probe bar",
        Group::Controls,
        [140, 107, 20],
    ),
    slot(
        "probe_hi",
        "Probe bar, hovered",
        "The probe bar under the pointer",
        Group::Controls,
        [184, 140, 31],
    ),
];

impl Slot {
    /// This slot's place in [`SLOTS`].
    pub fn index(&self) -> usize {
        SLOTS
            .iter()
            .position(|s| s.key == self.key)
            .unwrap_or_default()
    }
}

/// The slot called `key` (case ignored).
pub fn find(key: &str) -> Option<usize> {
    let key = key.trim();
    SLOTS.iter().position(|s| s.key.eq_ignore_ascii_case(key))
}

/// The overrides of a menu's colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    colors: [Option<[u8; 3]>; COUNT],
}

impl Default for Theme {
    fn default() -> Self {
        Self::new()
    }
}

impl Theme {
    /// No overrides.
    pub const fn new() -> Self {
        Self {
            colors: [None; COUNT],
        }
    }

    /// Overrides slot `i` (none: back to its default). Out of range: ignored.
    pub fn set(&mut self, i: usize, color: Option<[u8; 3]>) {
        if let Some(c) = self.colors.get_mut(i) {
            *c = color;
        }
    }

    /// Slot `i`'s override.
    pub fn get(&self, i: usize) -> Option<[u8; 3]> {
        self.colors.get(i).copied().flatten()
    }

    /// Slot `i`'s colour: the override, or the default.
    pub fn color(&self, i: usize) -> [u8; 3] {
        self.get(i)
            .or_else(|| SLOTS.get(i).map(|s| s.default))
            .unwrap_or_default()
    }

    /// No slot is overridden.
    pub fn is_empty(&self) -> bool {
        self.colors.iter().all(Option::is_none)
    }

    /// Reads one `theme` line's `key #rrggbb`; unknown keys and bad colours
    /// are skipped (a newer file still loads).
    pub fn read_line(&mut self, rest: &str) {
        if let Some((key, color)) = rest.split_once(char::is_whitespace) {
            if let (Some(i), Some(c)) = (find(key), parse_color(color)) {
                self.colors[i] = Some(c);
            }
        }
    }

    /// The file's `theme` lines.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for (slot, c) in SLOTS.iter().zip(&self.colors) {
            if let Some(c) = c {
                s += &format!("theme {} {}\n", slot.key, color_text(*c));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_indexes_match() {
        for (i, s) in SLOTS.iter().enumerate() {
            assert_eq!(s.index(), i);
            assert_eq!(find(s.key), Some(i), "{}", s.key);
        }
        assert_eq!(find(" HI "), find("hi"));
        assert_eq!(find("nope"), None);
    }

    #[test]
    fn overrides_round_trip_and_unknown_lines_are_skipped() {
        let mut t = Theme::default();
        assert!(t.is_empty());
        let hi = find("hi").unwrap_or(usize::MAX);
        t.set(hi, Some([1, 2, 3]));
        t.set(999, Some([9, 9, 9]));
        assert_eq!(t.color(hi), [1, 2, 3]);
        assert_eq!(t.color(find("bg").unwrap_or(0)), SLOTS[0].default);
        let mut back = Theme::default();
        for l in t.to_text().lines() {
            back.read_line(l.trim_start_matches("theme "));
        }
        assert_eq!(back, t);
        back.read_line("nope #ffffff");
        back.read_line("md nothex");
        assert_eq!(back, t);
        t.set(hi, None);
        assert!(t.is_empty());
    }
}
