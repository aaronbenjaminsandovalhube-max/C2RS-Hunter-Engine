//! Teleporting from the open map by touch: a tap chooses the spot (the
//! radar circle's silhouette shows where the hunter would stand) and the
//! RELOCATE button at the map's bottom confirms. The mouse and the pad keep
//! the marker, click and Enter.
use super::*;

/// What a tap on the open map means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MapTap {
    /// The RELOCATE button.
    Relocate,
    /// A spot on the map, as its share of the map rect (0..1, 0..1).
    Spot([f32; 2]),
}

/// The RELOCATE button over the map's bottom edge: (x, y, w, h), for the map
/// rect (x, y, side).
pub(super) fn relocate_button((x, y, side): (f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (w, h) = (side * 0.42, (side * 0.1).max(36.0).min(side * 0.25));
    (x + (side - w) / 2.0, y + side - h - side * 0.02, w, h)
}

/// The first tap of `taps` on the map, if any; the button wins over the map
/// beneath it.
pub(super) fn map_tap(
    taps: &[(f32, f32)],
    rect: (f32, f32, f32),
    point_at: impl Fn((f32, f32)) -> Option<[f32; 2]>,
) -> Option<MapTap> {
    let (bx, by, bw, bh) = relocate_button(rect);
    taps.iter().find_map(|&(px, py)| {
        if px >= bx && px <= bx + bw && py >= by && py <= by + bh {
            Some(MapTap::Relocate)
        } else {
            point_at((px, py)).map(MapTap::Spot)
        }
    })
}

impl HuntView {
    /// The map is open to teleport and the last input was a touch.
    pub(super) fn map_touch_mode(&self) -> bool {
        self.touch_last && self.hunt.map_mode && self.hunt.can_teleport()
    }

    /// The button (a pale plate, the label on it); dimmed until a spot is
    /// chosen.
    pub(super) fn draw_relocate(
        &self,
        rect: (f32, f32, f32),
        screen: (u32, u32),
        out: &mut Vec<Sprite>,
    ) {
        let (x, y, w, h) = relocate_button(rect);
        let a = if self.teleport_pick.is_some() {
            0.95
        } else {
            0.45
        };
        out.extend(
            self.hud
                .rect(x - 2.0, y - 2.0, w + 4.0, h + 4.0, [0.0, 0.0, 0.0, a * 0.8]),
        );
        out.extend(self.hud.rect(x, y, w, h, [0.95, 0.86, 0.25, a]));
        let px = (8.0 * (screen.1 as f32 / 480.0).max(1.0).round()).min(h * 0.6);
        let tw = self.hud.label_width(px, "RELOCATE");
        out.extend(self.hud.label(
            x + (w - tw) / 2.0,
            y + (h - px) / 2.0,
            px,
            [0.1, 0.1, 0.1, 1.0],
            "RELOCATE",
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: (f32, f32, f32) = (100.0, 50.0, 400.0);

    fn spot(p: (f32, f32)) -> Option<[f32; 2]> {
        Some([(p.0 - RECT.0) / RECT.2, (p.1 - RECT.1) / RECT.2])
    }

    #[test]
    fn the_button_sits_inside_the_map_bottom_centre() {
        let (x, y, w, h) = relocate_button(RECT);
        assert!(x > RECT.0 && x + w < RECT.0 + RECT.2);
        assert!(y > RECT.1 && y + h <= RECT.1 + RECT.2);
        assert!((x + w / 2.0 - (RECT.0 + RECT.2 / 2.0)).abs() < 0.01);
    }

    #[test]
    fn a_tap_on_the_button_relocates_and_elsewhere_marks_a_spot() {
        let (x, y, w, h) = relocate_button(RECT);
        assert_eq!(
            map_tap(&[(x + w / 2.0, y + h / 2.0)], RECT, spot),
            Some(MapTap::Relocate)
        );
        assert_eq!(
            map_tap(&[(300.0, 250.0)], RECT, spot),
            Some(MapTap::Spot([0.5, 0.5]))
        );
        assert_eq!(map_tap(&[], RECT, spot), None);
        // Off the map: nothing.
        assert_eq!(map_tap(&[(5.0, 5.0)], RECT, |_| None), None);
    }
}
