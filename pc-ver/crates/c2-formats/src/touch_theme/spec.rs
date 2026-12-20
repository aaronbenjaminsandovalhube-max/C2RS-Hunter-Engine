//! Sheet spec v1: where each touch control's picture sits on a theme's
//! sprite sheet.
//!
//! The normal row follows the phone game's own `GUI` atlas (the regions a
//! creator who has extracted their own APK's atlas will recognise); the
//! pressed row is ours and sits below it. Coordinates are for a 1024 x 1024
//! sheet; a 2048 x 2048 sheet doubles every number.

/// A touch control with a picture of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ctl {
    /// The move stick's ring.
    Stick,
    /// The stick's knob.
    Knob,
    /// The round fire button.
    Fire,
    Binoculars,
    Call,
    /// The ring that spreads from the call button when calling (no pressed
    /// picture).
    CallCircle,
    /// The weapon button (one picture for every weapon; its number is drawn
    /// over it).
    Weapon,
    /// The translucent back of the buttons at the left screen edge (the
    /// right edge draws it mirrored; no pressed picture).
    Back,
}

impl Ctl {
    /// Every control, in the order of [`REGIONS`].
    pub const ALL: [Ctl; 8] = [
        Ctl::Stick,
        Ctl::Knob,
        Ctl::Back,
        Ctl::Binoculars,
        Ctl::Call,
        Ctl::Weapon,
        Ctl::CallCircle,
        Ctl::Fire,
    ];

    /// The control's place in [`Ctl::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&c| c == self).unwrap_or(0)
    }
}

/// A region (x, y, width, height) of a 1024 x 1024 sheet.
pub type Px = (u32, u32, u32, u32);

/// One control's place on the sheet.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub ctl: Ctl,
    /// The name the template's guide and the errors use.
    pub name: &'static str,
    pub rect: Px,
    /// The pressed picture's place, for the controls that have one.
    pub pressed: Option<Px>,
}

/// The sheet's format version in `theme.toml`.
pub const FORMAT: u32 = 1;
/// The sheet sizes accepted (the base and its double).
pub const SIZES: [u32; 2] = [1024, 2048];
pub const BASE: u32 = 1024;

const fn r(ctl: Ctl, name: &'static str, rect: Px, pressed: Option<Px>) -> Region {
    Region {
        ctl,
        name,
        rect,
        pressed,
    }
}

pub const REGIONS: [Region; 8] = [
    r(
        Ctl::Stick,
        "stick",
        (2, 2, 252, 252),
        Some((2, 576, 252, 252)),
    ),
    r(
        Ctl::Knob,
        "knob",
        (0, 256, 108, 108),
        Some((256, 576, 108, 108)),
    ),
    r(Ctl::Back, "back", (256, 0, 180, 320), None),
    r(
        Ctl::Binoculars,
        "binoculars",
        (472, 0, 104, 104),
        Some((576, 576, 104, 104)),
    ),
    r(
        Ctl::Call,
        "call",
        (576, 0, 104, 104),
        Some((680, 576, 104, 104)),
    ),
    r(
        Ctl::Weapon,
        "weapon",
        (680, 0, 104, 104),
        Some((784, 576, 104, 104)),
    ),
    r(Ctl::CallCircle, "call_circle", (0, 456, 104, 104), None),
    r(
        Ctl::Fire,
        "fire",
        (472, 456, 104, 104),
        Some((472, 576, 104, 104)),
    ),
];

impl Region {
    /// The place of the normal picture, or the pressed one, on a sheet
    /// `scale` times the base size.
    pub fn at(&self, pressed: bool, scale: u32) -> Option<Px> {
        let (x, y, w, h) = if pressed { self.pressed? } else { self.rect };
        Some((x * scale, y * scale, w * scale, h * scale))
    }
}

/// The region of a control.
pub fn region(ctl: Ctl) -> &'static Region {
    REGIONS.iter().find(|r| r.ctl == ctl).unwrap_or(&REGIONS[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: Px, b: Px) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    #[test]
    fn regions_fit_the_base_sheet_and_do_not_overlap() {
        let mut all = Vec::new();
        for r in &REGIONS {
            all.push((r.name, r.rect));
            if let Some(p) = r.pressed {
                assert_eq!((p.2, p.3), (r.rect.2, r.rect.3), "{} pressed size", r.name);
                all.push((r.name, p));
            }
        }
        for (n, p) in &all {
            assert!(
                p.0 + p.2 <= BASE && p.1 + p.3 <= BASE,
                "{n} outside the sheet"
            );
        }
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(!overlap(a.1, b.1), "{} overlaps {}", a.0, b.0);
            }
        }
    }

    #[test]
    fn every_control_has_a_region() {
        for ctl in [
            Ctl::Stick,
            Ctl::Knob,
            Ctl::Fire,
            Ctl::Binoculars,
            Ctl::Call,
            Ctl::CallCircle,
            Ctl::Weapon,
            Ctl::Back,
        ] {
            assert_eq!(region(ctl).ctl, ctl);
        }
    }
}
