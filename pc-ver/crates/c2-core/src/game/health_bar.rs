//! The health bar (`renderd3d.cpp: RenderHealthBar`): top right whenever the
//! hunter is hurt and alive, so poisonous fog and drowning give a warning
//! before they kill. It shortens with the health left and turns from green
//! to red. This is the rule and the original's look; each front end draws it.

use super::Hunt;

/// The health the bar counts as full, below [`super::MAX_HEALTH`]: at or
/// above it no bar shows, so a little recovered damage clears it. Poisonous
/// fog caps health here, so the bar shows as soon as the hunter is in it.
pub const HEALTH_BAR_FULL: i32 = 100_000;

/// The bar's opacity, backing and fill alike (`0xF0......`).
pub const HEALTH_BAR_ALPHA: u8 = 0xF0;

/// The colour behind and around the fill (`0xF0000010`).
pub const HEALTH_BAR_BACK: [u8; 3] = [0, 0, 0x10];

/// A health bar to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealthBar {
    /// In `1..HEALTH_BAR_FULL`.
    health: i32,
}

/// Where a bar goes, in pixels, each `[x, y, width, height]` with y down:
/// `back` first, `fill` over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HealthBarRects {
    pub back: [f32; 4],
    pub fill: [f32; 4],
}

impl HealthBar {
    /// The bar for `health`; none when dead or not hurt enough to show.
    pub fn for_health(health: i32) -> Option<Self> {
        (health > 0 && health < HEALTH_BAR_FULL).then_some(Self { health })
    }

    /// How full it is, between 0 and 1.
    pub fn fraction(self) -> f32 {
        self.health as f32 / HEALTH_BAR_FULL as f32
    }

    /// The fill's colour: green, through olive, to red.
    pub fn rgb(self) -> [u8; 3] {
        let channel = |part: i32| (part * 240 / HEALTH_BAR_FULL).min(160) as u8;
        [
            channel(HEALTH_BAR_FULL - self.health),
            channel(self.health),
            0,
        ]
    }

    /// The original's place on a `width` x `height` screen: a quarter of the
    /// width long when full, a twentieth in from the right, a fortieth down.
    pub fn rects(self, width: f32, height: f32) -> HealthBarRects {
        let length = width / 4.0;
        self.rects_at(width - width / 20.0 - length, height / 40.0, length, height)
    }

    /// The bar with its full length `length` starting at (`x`, `y`). The
    /// original is 4 pixels thick with a 1 pixel edge; those pixels grow
    /// with a screen taller than 480.
    pub fn rects_at(self, x: f32, y: f32, length: f32, height: f32) -> HealthBarRects {
        let px = (height / 480.0).max(1.0);
        let filled = length * self.fraction();
        HealthBarRects {
            back: [x - px, y, filled + 2.0 * px, 4.0 * px],
            fill: [x, y + px, filled, 2.0 * px],
        }
    }
}

impl Hunt {
    /// The health bar to show now. An observer and a visitor to the trophy
    /// room are kept at full health, so they have none.
    pub fn health_bar(&self) -> Option<HealthBar> {
        HealthBar::for_health(self.health)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::MAX_HEALTH;

    #[test]
    fn it_shows_only_while_hurt_and_alive() {
        for hidden in [MAX_HEALTH, HEALTH_BAR_FULL, 0, -640] {
            assert_eq!(HealthBar::for_health(hidden), None, "{hidden}");
        }
        for shown in [HEALTH_BAR_FULL - 1, 50_000, 1] {
            assert!(HealthBar::for_health(shown).is_some(), "{shown}");
        }
    }

    #[test]
    fn it_shortens_and_turns_from_green_to_red() {
        let at = |h| HealthBar::for_health(h).expect("a bar");
        assert_eq!(at(25_000).fraction(), 0.25);
        assert_eq!(at(99_999).rgb(), [0, 160, 0]);
        // Both channels are capped at 160 and cross at half.
        assert_eq!(at(50_000).rgb(), [120, 120, 0]);
        assert_eq!(at(25_000).rgb(), [160, 60, 0]);
        assert_eq!(at(1).rgb(), [160, 0, 0]);
    }

    #[test]
    fn it_sits_top_right_as_the_original() {
        let half = HealthBar::for_health(50_000).expect("a bar");
        // 640x480: 160 long, from x 448, y 12.
        let r = half.rects(640.0, 480.0);
        assert_eq!(r.back, [447.0, 12.0, 82.0, 4.0]);
        assert_eq!(r.fill, [448.0, 13.0, 80.0, 2.0]);
        // Twice the lines: twice as thick.
        let r = half.rects(1280.0, 960.0);
        assert_eq!(r.fill, [896.0, 26.0, 160.0, 4.0]);
        // Smaller screens keep the original's pixels.
        assert_eq!(half.rects(400.0, 240.0).back[3], 4.0);
    }
}
