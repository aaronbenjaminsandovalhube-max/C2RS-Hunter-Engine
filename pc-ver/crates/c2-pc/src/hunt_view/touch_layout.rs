//! What a touch on the phone's hunt screen lands on: the controls' places
//! (`touch_geom`, shared with what is drawn) and the order they answer in.
//! Hit areas follow the pictures: the call, weapon, compass and fire or
//! binoculars answer over their whole hexagon's box (a thumb is wider than
//! the button), the stick over a circle larger than its ring.

use crate::touch_geom::{in_circle, in_rect, Circle, Geom, Rect, STICK_REACH};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Control {
    Stick,
    /// Binoculars, or fire with a weapon in hand.
    Left,
    Call,
    Weapon,
    Compass,
    Tab,
    /// The light buttons (read by `lights`).
    Light,
    /// The fire button attached to the weapon (the fire mode's).
    Fire,
}

/// How far past the attached fire button's edge a touch still counts.
const ATTACHED_REACH: f32 = 1.25;

/// How far past a light button's edge a touch still counts.
const LIGHT_REACH: f32 = 1.1;

/// Places in screen pixels.
pub(super) struct Layout {
    pub(super) geom: Geom,
    pub(super) stick: Circle,
    /// The fire or binoculars button, and its touch box.
    pub(super) left: Circle,
    left_box: Rect,
    pub(super) call: Circle,
    call_box: Rect,
    pub(super) weapon: Circle,
    weapon_box: Rect,
    /// The compass's art, and its touch box (the large hexagon's).
    pub(super) compass: Rect,
    compass_box: Rect,
    pub(super) tab: Rect,
    lights: Vec<Circle>,
    /// The fire button at the weapon, when the player chose that place and
    /// a weapon is out.
    pub(super) attached: Option<Circle>,
}

impl Layout {
    pub(super) fn new(
        screen: (u32, u32),
        lefty: bool,
        attached: bool,
        lights: Vec<Circle>,
    ) -> Self {
        let g = Geom::new(screen, lefty);
        let (a, b) = (g.compass_edge(), g.call_edge());
        Self {
            geom: g,
            stick: g.stick(),
            left: g.fire(),
            left_box: g.lower_box(a),
            call: g.call(),
            call_box: g.upper_box(b),
            weapon: g.weapon(),
            weapon_box: g.lower_box(b),
            compass: g.compass(),
            compass_box: g.upper_box(a),
            tab: g.tab(),
            lights,
            attached: attached.then(|| g.attached_fire()),
        }
    }

    /// The control under `p`; in the map only the compass and the tab.
    /// `full`: the whole set (weapons, calls), not just walking and looking.
    pub(super) fn hit(&self, p: (f32, f32), map: bool, full: bool) -> Option<Control> {
        if in_rect(p, self.compass_box) {
            return Some(Control::Compass);
        }
        if in_rect(p, self.tab) {
            return Some(Control::Tab);
        }
        if map {
            return None;
        }
        if self.lights.iter().any(|&b| in_circle(p, b, LIGHT_REACH)) {
            return Some(Control::Light);
        }
        if in_circle(p, self.stick, STICK_REACH) {
            return Some(Control::Stick);
        }
        if !full {
            return None;
        }
        if self
            .attached
            .is_some_and(|c| in_circle(p, c, ATTACHED_REACH))
        {
            return Some(Control::Fire);
        }
        [
            (self.left_box, Control::Left),
            (self.call_box, Control::Call),
            (self.weapon_box, Control::Weapon),
        ]
        .into_iter()
        .find(|&(b, _)| in_rect(p, b))
        .map(|(_, c)| c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(u32, u32); 3] = [(1280, 720), (1920, 1080), (2400, 1080)];

    fn rect_points((x, y, w, h): Rect) -> Vec<(f32, f32)> {
        vec![
            (x + 1.0, y + 1.0),
            (x + w - 1.0, y + 1.0),
            (x + 1.0, y + h - 1.0),
            (x + w - 1.0, y + h - 1.0),
            (x + w / 2.0, y + h / 2.0),
        ]
    }

    fn disc_points((x, y, d): Circle) -> Vec<(f32, f32)> {
        let r = d / 2.0 * 0.95;
        vec![(x, y), (x - r, y), (x + r, y), (x, y - r), (x, y + r)]
    }

    /// Every drawn control's centre and its art's edge answer as that
    /// control, in both layouts and on wide and narrow screens.
    #[test]
    fn every_drawn_control_answers_over_its_whole_art() {
        for screen in SIZES {
            for lefty in [false, true] {
                let lay = Layout::new(screen, lefty, false, Vec::new());
                let name = format!("{screen:?} lefty {lefty}");
                for (c, control) in [
                    (lay.stick, Control::Stick),
                    (lay.left, Control::Left),
                    (lay.call, Control::Call),
                    (lay.weapon, Control::Weapon),
                ] {
                    for p in disc_points(c) {
                        assert_eq!(lay.hit(p, false, true), Some(control), "{name} {p:?}");
                    }
                }
                // The compass art's corners and centre, the tab's.
                for p in rect_points(lay.compass) {
                    assert_eq!(lay.hit(p, false, true), Some(Control::Compass), "{name}");
                    assert_eq!(lay.hit(p, true, true), Some(Control::Compass), "{name} map");
                }
                for p in rect_points(lay.tab) {
                    assert_eq!(lay.hit(p, false, true), Some(Control::Tab), "{name}");
                }
            }
        }
    }

    /// The hexagons' whole panels answer, not just the discs: the box
    /// reaches past the button towards the screen's edge and the next one.
    #[test]
    fn the_panels_answer_beyond_their_buttons() {
        let lay = Layout::new((1920, 1080), false, false, Vec::new());
        let g = lay.geom;
        for (b, control) in [
            (g.upper_box(g.call_edge()), Control::Call),
            (g.lower_box(g.call_edge()), Control::Weapon),
            (g.lower_box(g.compass_edge()), Control::Left),
        ] {
            for p in rect_points(b) {
                assert_eq!(lay.hit(p, false, true), Some(control), "{p:?}");
            }
        }
        // The stick answers past its ring.
        let (x, y, d) = lay.stick;
        assert_eq!(
            lay.hit((x + d / 2.0 * 1.1, y), false, true),
            Some(Control::Stick)
        );
    }

    #[test]
    fn the_middle_looks_and_the_buttons_do_not_overlap() {
        for screen in SIZES {
            for lefty in [false, true] {
                let lay = Layout::new(screen, lefty, false, Vec::new());
                let (sw, sh) = (screen.0 as f32, screen.1 as f32);
                assert_eq!(lay.hit((sw / 2.0, sh / 2.0), false, true), None);
                // Under the call and weapon panel, up to the lights' place,
                // is the look area again.
                let below = lay.geom.light_top();
                let x = lay.call.0;
                assert_eq!(lay.hit((x, below + 4.0), false, true), None);
                // The boxes are apart, so one touch is one control.
                let boxes = [lay.left_box, lay.call_box, lay.weapon_box, lay.compass_box];
                for (i, a) in boxes.iter().enumerate() {
                    for b in &boxes[i + 1..] {
                        let apart = a.0 + a.2 <= b.0
                            || b.0 + b.2 <= a.0
                            || a.1 + a.3 <= b.1
                            || b.1 + b.3 <= a.1;
                        assert!(apart || a == b, "{a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_map_takes_only_the_compass_and_the_tab() {
        let lay = Layout::new((1920, 1080), false, false, Vec::new());
        assert_eq!(lay.hit((lay.stick.0, lay.stick.1), true, true), None);
        assert_eq!(lay.hit((lay.call.0, lay.call.1), true, true), None);
        let (x, y, w, h) = lay.compass;
        assert_eq!(
            lay.hit((x + w / 2.0, y + h / 2.0), true, true),
            Some(Control::Compass)
        );
    }

    /// Walking and looking only (the trophy room, observing): no buttons.
    #[test]
    fn without_the_full_set_only_the_stick_the_compass_and_the_tab_answer() {
        let lay = Layout::new((1920, 1080), false, false, Vec::new());
        for c in [lay.left, lay.call, lay.weapon] {
            assert_eq!(lay.hit((c.0, c.1), false, false), None);
        }
        assert_eq!(
            lay.hit((lay.stick.0, lay.stick.1), false, false),
            Some(Control::Stick)
        );
    }

    /// The attached fire button answers over the look area, in both
    /// layouts, and is the middle's only control.
    #[test]
    fn the_attached_fire_button_answers_where_it_is_drawn() {
        for screen in SIZES {
            for lefty in [false, true] {
                let lay = Layout::new(screen, lefty, true, Vec::new());
                let c = lay.attached.expect("attached");
                for p in disc_points(c) {
                    assert_eq!(lay.hit(p, false, true), Some(Control::Fire), "{p:?}");
                }
                assert_eq!(lay.hit(p_above(c), false, true), None);
                assert_eq!(lay.hit((c.0, c.1), true, true), None, "not in the map");
                // Not attached: the middle looks.
                let plain = Layout::new(screen, lefty, false, Vec::new());
                assert_eq!(plain.hit((c.0, c.1), false, true), None);
                // Clear of the stick and of the hexagons' boxes.
                let (x, y, d) = c;
                for q in [(x - d, y), (x + d, y)] {
                    assert_ne!(lay.hit(q, false, true), Some(Control::Fire));
                }
            }
        }
    }

    fn p_above((x, y, d): Circle) -> (f32, f32) {
        (x, y - d)
    }

    #[test]
    fn a_light_button_answers_first() {
        let lay = Layout::new((1920, 1080), false, false, vec![(1800.0, 620.0, 90.0)]);
        assert_eq!(lay.hit((1800.0, 620.0), false, true), Some(Control::Light));
    }
}
