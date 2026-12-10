//! The health bar (`c2_core::game::HealthBar`, the original's
//! `RenderHealthBar`): what warns of poisonous fog. Under water the breath
//! bar (`draw_breath`) already shows the same health, so only that one is
//! drawn there. Part of the HUD: the hidden HUD has neither.

use super::*;
use c2_core::game::{HealthBar, HealthBarRects, HEALTH_BAR_ALPHA, HEALTH_BAR_BACK};

impl HuntView {
    pub(super) fn draw_health_bar(&self, screen: (u32, u32), out: &mut Vec<Sprite>) {
        let Some(bar) = out_of_water(self.hunt.player.underwater, self.hunt.health_bar()) else {
            return;
        };
        let touch = self.touch.on && self.kit.is_some();
        let at = place(bar, screen, touch);
        let colour = |[r, g, b]: [u8; 3]| [r, g, b, HEALTH_BAR_ALPHA].map(|c| f32::from(c) / 255.0);
        for ([x, y, w, h], rgb) in [(at.back, HEALTH_BAR_BACK), (at.fill, bar.rgb())] {
            out.extend(self.hud.rect(x, y, w, h, colour(rgb)));
        }
    }
}

/// The bar, unless the breath bar stands in for it.
fn out_of_water(underwater: bool, bar: Option<HealthBar>) -> Option<HealthBar> {
    bar.filter(|_| !underwater)
}

/// Top right as the original. The phone's touch layout has a panel in both
/// top corners, so there it goes in the middle, under the menu tab.
fn place(bar: HealthBar, screen: (u32, u32), touch: bool) -> HealthBarRects {
    let (w, h) = (screen.0 as f32, screen.1 as f32);
    if touch {
        let length = w / 4.0;
        bar.rects_at((w - length) / 2.0, h * 0.065, length, h)
    } else {
        bar.rects(w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::touch_geom::{Edge, Geom};

    fn bar() -> HealthBar {
        HealthBar::for_health(99_999).expect("a bar")
    }

    #[test]
    fn the_breath_bar_stands_in_under_water() {
        assert_eq!(out_of_water(true, Some(bar())), None);
        assert_eq!(out_of_water(false, Some(bar())), Some(bar()));
        assert_eq!(out_of_water(false, None), None);
    }

    #[test]
    fn the_touch_layouts_bar_clears_the_corner_panels_and_the_tab() {
        for screen in [(1280, 720), (2400, 1080), (1024, 768)] {
            for lefty in [false, true] {
                let g = Geom::new(screen, lefty);
                let [x, y, w, _] = place(bar(), screen, true).back;
                let (left, right) = (g.back(Edge::Left), g.back(Edge::Right));
                assert!(x > left.0 + left.2 && x + w < right.0, "{screen:?}");
                let tab = g.tab();
                assert!(y > tab.1 + tab.3, "{screen:?}");
            }
        }
    }

    #[test]
    fn otherwise_it_is_top_right() {
        let [x, y, w, _] = place(bar(), (1920, 1080), false).back;
        assert!(x > 960.0 && x + w < 1920.0 && y < 108.0);
    }
}
