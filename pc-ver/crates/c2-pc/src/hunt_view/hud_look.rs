//! Script mods' HUD (`crate::look::Look::hud`): after a part draws its
//! sprites, they are hidden, moved or scaled as a script asked. A part no
//! script changed is left exactly as drawn.

use std::collections::HashMap;

use crate::hud::{Hud, Sprite};
use crate::look::HudLook;

/// The parts scripts changed, by name (`crate::look::HUD_PARTS`).
pub(super) type Parts = HashMap<String, HudLook>;

/// This frame's changed parts (usually none).
pub(super) fn parts() -> Parts {
    crate::look::with(|l| l.hud.clone())
}

/// Places the parts of a HUD drawn in order: each is what was drawn since
/// the one before.
pub(super) struct Placer {
    parts: Parts,
    screen: (u32, u32),
    at: usize,
}

impl Placer {
    pub(super) fn new(screen: (u32, u32), out: &[Sprite]) -> Self {
        Self {
            parts: parts(),
            screen,
            at: out.len(),
        }
    }

    pub(super) fn parts(&self) -> &Parts {
        &self.parts
    }

    /// What was drawn since the last part is part `name` ([`place`]).
    pub(super) fn part(&mut self, name: &str, hud: &Hud, out: &mut Vec<Sprite>) {
        place(&self.parts, name, hud, self.screen, out, self.at);
        self.at = out.len();
    }

    /// What was drawn since the last part is none (or placed itself).
    pub(super) fn skip(&mut self, out: &[Sprite]) {
        self.at = out.len();
    }
}

/// Part `name`'s look, if a script changed it.
fn get(parts: &Parts, name: &str) -> Option<HudLook> {
    parts
        .get(name)
        .copied()
        .filter(|l| *l != HudLook::default())
}

/// Applies part `name`'s look to `out[start..]`, what it has just drawn:
/// hidden, or scaled about where it sits ([`anchor`]) and moved.
pub(super) fn place(
    parts: &Parts,
    name: &str,
    hud: &Hud,
    screen: (u32, u32),
    out: &mut Vec<Sprite>,
    start: usize,
) {
    debug_assert!(
        crate::look::HUD_PARTS.iter().any(|p| p.0 == name),
        "a HUD part scripts do not know: {name}"
    );
    let Some(l) = get(parts, name) else {
        return;
    };
    if start >= out.len() {
        return;
    }
    if !l.shown {
        out.truncate(start);
        return;
    }
    let size = |s: &Sprite| sprite_size(hud, s);
    let (lo, hi) = out[start..].iter().fold(
        ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]),
        |(lo, hi), s| {
            let [w, h] = size(s);
            (
                [lo[0].min(s.x), lo[1].min(s.y)],
                [hi[0].max(s.x + w), hi[1].max(s.y + h)],
            )
        },
    );
    let at = anchor(lo, hi, screen);
    let k = l.scale.clamp(0.25, 4.0);
    for s in &mut out[start..] {
        let [w, h] = size(s);
        s.x = at[0] + (s.x - at[0]) * k + l.dx;
        s.y = at[1] + (s.y - at[1]) * k + l.dy;
        s.size = Some([w * k, h * k]);
    }
}

/// A sprite's size on the screen, as `Hud::draw` takes it.
pub(super) fn sprite_size(hud: &Hud, s: &Sprite) -> [f32; 2] {
    s.size.unwrap_or_else(|| {
        let [u0, v0, u1, v1] = s.uv;
        hud.image(s.image).map_or([0.0; 2], |im| {
            [
                im.w as f32 * (u1 - u0) * s.scale,
                im.h as f32 * (v1 - v0) * s.scale,
            ]
        })
    })
}

/// Where a part spanning `lo` to `hi` grows from as it is scaled: on each
/// axis its edge nearer the screen's edge, or its middle when it sits in
/// the middle third (a corner's part grows away from its corner).
pub(super) fn anchor(lo: [f32; 2], hi: [f32; 2], screen: (u32, u32)) -> [f32; 2] {
    let axis = |lo: f32, hi: f32, size: u32| {
        let (mid, size) = ((lo + hi) / 2.0, size as f32);
        if mid < size / 3.0 {
            lo
        } else if mid > size * 2.0 / 3.0 {
            hi
        } else {
            mid
        }
    };
    [axis(lo[0], hi[0], screen.0), axis(lo[1], hi[1], screen.1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_the_hunt_places_is_one_scripts_know() {
        let placed = [
            "breath",
            "binoculars",
            "ammo",
            "kill",
            "survive",
            "evacuation",
            "hardcore",
            "map",
            "call",
            "trophy",
            "touch",
            "keyhints",
            "lights",
            "health",
            "crosshair",
            "menu",
            "compass",
            "wind",
        ];
        for name in placed {
            assert!(crate::look::HUD_PARTS.iter().any(|p| p.0 == name), "{name}");
        }
        // The HD edition's ten come first, as they were.
        let first: Vec<_> = crate::look::HUD_PARTS[..10].iter().map(|p| p.0).collect();
        assert_eq!(
            first,
            [
                "menu",
                "health",
                "ammo",
                "credits",
                "compass",
                "trophy",
                "survive",
                "evacuation",
                "keyhints",
                "binoculars"
            ]
        );
    }

    #[test]
    fn a_corners_part_grows_away_from_its_corner() {
        let screen = (900, 600);
        // Bottom right.
        assert_eq!(
            anchor([800.0, 500.0], [880.0, 580.0], screen),
            [880.0, 580.0]
        );
        // Top left.
        assert_eq!(anchor([10.0, 10.0], [90.0, 40.0], screen), [10.0, 10.0]);
        // The middle: about its middle.
        assert_eq!(
            anchor([440.0, 290.0], [460.0, 310.0], screen),
            [450.0, 300.0]
        );
    }
}
