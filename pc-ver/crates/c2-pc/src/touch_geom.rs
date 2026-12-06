//! Where the phone game's hunt controls sit, as one set of numbers for what
//! is drawn and what answers a touch (`hunt_kit`, `hunt_view::touch`).
//!
//! The reference is the mobile game's own hunt screen (its Help picture
//! `hud_control.jpg` and two in-hunt screenshots; the PC kit's `GUI` atlas
//! has the pictures). Positions are fractions of the screen's height, read
//! off those pictures to a few pixels, so they match the game's layout and
//! not its exact pixels; its own layout code is not recoverable from the
//! APK's data files. What the pictures settle:
//!
//! - the translucent back (`game_buttons_back`, 180 x 320 in the PC kit's
//!   atlas) is two hexagons, a large one over a small one, opaque at the
//!   edge it is meant for and fading away from it: drawn as it is on the
//!   screen's left edge, mirrored on the right. The left one sits behind the
//!   compass (large) and the fire or binoculars button (small), the right
//!   one behind the call (large) and the weapon (small); the small hexagon
//!   is set towards its panel's edge, which is why the weapon button sits
//!   nearer the edge than the call;
//! - drawn at 1.15 times its atlas size on a 720-pixel-high screen, it
//!   covers the two screenshots' panels.
//!
//! Lefty mode swaps the two sides (the compass and fire panel to the right,
//! the call and weapon panel to the left, the stick to the right); nothing
//! here is drawn, so the mirrored places are the same numbers.

/// A rectangle (x, y, w, h) in screen pixels.
pub type Rect = (f32, f32, f32, f32);

/// A circle (centre x, y, diameter) in screen pixels.
pub type Circle = (f32, f32, f32);

/// Which edge of the screen a panel stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
}

/// The back picture's size in the kit's atlas.
pub const BACK_W: f32 = 180.0;
pub const BACK_H: f32 = 320.0;

/// The back's drawn size against the atlas picture, on a screen 720 high.
const BACK_SCALE: f32 = 1.15;

/// The hexagons' extents in the picture (columns and rows measured from its
/// alpha): the large one up to row 140, the small one from row 125, set in
/// from the far edge.
const UPPER_ROWS: f32 = 140.0;
const LOWER_ROWS: (f32, f32) = (125.0, 295.0);
const LOWER_COLS: (f32, f32) = (18.0, 122.0);

/// The places for a `screen` and a layout (`lefty`).
#[derive(Clone, Copy, Debug)]
pub struct Geom {
    pub sw: f32,
    pub sh: f32,
    /// The compass and fire panel on the right edge, the call and weapon
    /// panel on the left, the stick on the right.
    pub lefty: bool,
}

impl Geom {
    pub fn new(screen: (u32, u32), lefty: bool) -> Self {
        Self {
            sw: screen.0 as f32,
            sh: screen.1 as f32,
            lefty,
        }
    }

    /// The edge that hosts the compass and the fire button.
    pub fn compass_edge(&self) -> Edge {
        if self.lefty {
            Edge::Right
        } else {
            Edge::Left
        }
    }

    /// The edge that hosts the call and the weapon.
    pub fn call_edge(&self) -> Edge {
        if self.lefty {
            Edge::Left
        } else {
            Edge::Right
        }
    }

    /// One back-picture pixel in screen pixels.
    fn k(&self) -> f32 {
        BACK_SCALE * self.sh / 720.0
    }

    /// Screen x for `d` pixels in from `edge`.
    pub fn from_edge(&self, edge: Edge, d: f32) -> f32 {
        match edge {
            Edge::Left => d,
            Edge::Right => self.sw - d,
        }
    }

    /// A rectangle `d0..d1` in from `edge`, rows `y0..y1`.
    fn band(&self, edge: Edge, (d0, d1): (f32, f32), (y0, y1): (f32, f32)) -> Rect {
        let (a, b) = (self.from_edge(edge, d0), self.from_edge(edge, d1));
        (a.min(b), y0, (a - b).abs(), y1 - y0)
    }

    /// The whole back picture's place on `edge`.
    pub fn back(&self, edge: Edge) -> Rect {
        let k = self.k();
        self.band(edge, (0.0, BACK_W * k), (0.0, BACK_H * k))
    }

    /// The large hexagon's touch box (the compass's or the call's): from
    /// the edge to the picture's width, the top to where the small one
    /// starts.
    pub fn upper_box(&self, edge: Edge) -> Rect {
        let k = self.k();
        self.band(
            edge,
            (0.0, BACK_W * k),
            (0.0, (UPPER_ROWS + LOWER_ROWS.0) / 2.0 * k),
        )
    }

    /// The small hexagon's touch box (the fire, binoculars or weapon
    /// button's).
    pub fn lower_box(&self, edge: Edge) -> Rect {
        let k = self.k();
        self.band(
            edge,
            (0.0, (LOWER_COLS.1 + 8.0) * k),
            (
                (UPPER_ROWS + LOWER_ROWS.0) / 2.0 * k,
                (LOWER_ROWS.1 + 5.0) * k,
            ),
        )
    }

    /// The round buttons' diameter.
    pub fn button(&self) -> f32 {
        self.sh * 0.14
    }

    /// The compass's face (the art's place): 0.22 of the height wide,
    /// squashed as the phone's oblique view of it; the large hexagon's
    /// middle.
    pub fn compass(&self) -> Rect {
        let (w, h) = (self.sh * 0.22, self.sh * 0.22 * 0.594);
        let cx = self.from_edge(self.compass_edge(), self.sh * 0.139);
        (cx - w / 2.0, self.sh * 0.115 - h / 2.0, w, h)
    }

    /// The "AREA MAP" label's centre, over the compass.
    pub fn compass_label(&self) -> (f32, f32) {
        let c = self.compass();
        (c.0 + c.2 / 2.0, self.sh * 0.03)
    }

    /// The fire (or binoculars) button, on the small hexagon.
    pub fn fire(&self) -> Circle {
        let x = self.from_edge(self.compass_edge(), self.sh * 0.105);
        (x, self.sh * 0.345, self.button())
    }

    /// The call button, on the large hexagon.
    pub fn call(&self) -> Circle {
        let x = self.from_edge(self.call_edge(), self.sh * 0.135);
        (x, self.sh * 0.12, self.button())
    }

    /// The weapon button, on the small hexagon (nearer the edge than the
    /// call).
    pub fn weapon(&self) -> Circle {
        let x = self.from_edge(self.call_edge(), self.sh * 0.105);
        (x, self.sh * 0.345, self.button())
    }

    /// The move stick's ring picture (fixed: it does not follow the
    /// touch): 0.384 of the height across, which shows the arrows 0.32 of
    /// the height apart, as the game's (the picture has a margin); the
    /// touch circle is larger (`STICK_REACH`).
    pub fn stick(&self) -> Circle {
        let edge = self.compass_edge();
        (
            self.from_edge(edge, self.sh * 0.22),
            self.sh * 0.70,
            self.sh * 0.384,
        )
    }

    /// How far the knob moves from the stick's centre: the arrows' ring.
    pub fn stick_travel(&self) -> f32 {
        self.sh * 0.16
    }

    /// The fire button attached to the weapon, in the middle of the screen
    /// near the bottom, where the weapon's picture is.
    pub fn attached_fire(&self) -> Circle {
        (self.sw / 2.0, self.sh * 0.80, self.sh * 0.15)
    }

    /// Where a tap fires in the quick-tap mode: the screen below this row.
    pub fn quick_tap_top(&self) -> f32 {
        self.sh * 0.55
    }

    /// The "menu" tab at the top middle, a trapezoid: this is its bounding
    /// box (wider at the top).
    pub fn tab(&self) -> Rect {
        let (tw, th) = (self.sh * 0.16, self.sh * 0.044);
        ((self.sw - tw) / 2.0, 0.0, tw, th)
    }

    /// Where the light buttons start: under the call and weapon panel.
    pub fn light_top(&self) -> f32 {
        BACK_H * self.k() * 0.93 + self.sh * 0.01
    }

    /// The edge the light buttons stand on (the call and weapon panel's).
    pub fn light_edge(&self) -> Edge {
        self.call_edge()
    }
}

/// Whether `p` is in `r` (edges included).
pub fn in_rect((px, py): (f32, f32), (x, y, w, h): Rect) -> bool {
    px >= x && px <= x + w && py >= y && py <= y + h
}

/// How far past the stick picture's edge its touches still count (the
/// finger starts near it, and a thumb is far wider than a pixel): 1.4 times
/// the ring the arrows draw.
pub const STICK_REACH: f32 = 1.15;

/// Whether `p` is in the circle, its radius `slack` times the drawn one.
pub fn in_circle((px, py): (f32, f32), (x, y, d): Circle, slack: f32) -> bool {
    (px - x).hypot(py - y) <= d / 2.0 * slack
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(u32, u32); 3] = [(1280, 720), (1920, 1080), (2400, 1080)];

    fn corners(r: Rect) -> [(f32, f32); 4] {
        [
            (r.0, r.1),
            (r.0 + r.2, r.1),
            (r.0, r.1 + r.3),
            (r.0 + r.2, r.1 + r.3),
        ]
    }

    #[test]
    fn the_buttons_sit_on_their_hexagons_boxes() {
        for screen in SIZES {
            for lefty in [false, true] {
                let g = Geom::new(screen, lefty);
                for (c, b) in [
                    (g.call(), g.upper_box(g.call_edge())),
                    (g.weapon(), g.lower_box(g.call_edge())),
                    (g.fire(), g.lower_box(g.compass_edge())),
                ] {
                    assert!(in_rect((c.0, c.1), b), "{screen:?} {lefty}");
                    assert!(
                        in_rect((c.0 - c.2 * 0.5, c.1), b) && in_rect((c.0 + c.2 * 0.5, c.1), b),
                        "the disc's sides are on the box"
                    );
                }
            }
        }
    }

    #[test]
    fn the_sides_mirror_in_lefty_mode() {
        let (n, l) = (
            Geom::new((1920, 1080), false),
            Geom::new((1920, 1080), true),
        );
        for (a, b) in [
            (n.fire(), l.fire()),
            (n.call(), l.call()),
            (n.weapon(), l.weapon()),
            (n.stick(), l.stick()),
        ] {
            assert!((a.0 + b.0 - 1920.0).abs() < 1e-3);
            assert_eq!((a.1, a.2), (b.1, b.2));
        }
        // The call and weapon panel and the compass panel swap edges.
        assert_eq!(n.call_edge(), l.compass_edge());
        assert_eq!(n.compass_edge(), l.call_edge());
        // The stick is under the thumb of the hand that is not firing.
        assert!(n.stick().0 < 960.0 && l.stick().0 > 960.0);
    }

    #[test]
    fn the_compass_art_is_inside_its_touch_box() {
        for screen in SIZES {
            for lefty in [false, true] {
                let g = Geom::new(screen, lefty);
                let art = g.compass();
                let hit = g.upper_box(g.compass_edge());
                for p in corners(art) {
                    assert!(in_rect(p, hit), "{screen:?} {lefty}: {p:?} not in {hit:?}");
                }
                let (lx, ly) = g.compass_label();
                assert!(in_rect((lx, ly), hit));
                // 0.22 of the height wide, as in the game.
                assert!((art.2 / g.sh - 0.22).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn the_back_hugs_its_edge() {
        let g = Geom::new((1280, 720), false);
        let l = g.back(Edge::Left);
        let r = g.back(Edge::Right);
        assert_eq!((l.0, l.1), (0.0, 0.0));
        assert!((r.0 + r.2 - 1280.0).abs() < 1e-3);
        assert!((l.2 - 207.0).abs() < 0.5 && (l.3 - 368.0).abs() < 0.5);
    }

    #[test]
    fn the_light_buttons_start_under_the_weapon() {
        for screen in SIZES {
            let g = Geom::new(screen, false);
            let w = g.weapon();
            assert!(g.light_top() > w.1 + w.2 / 2.0);
        }
    }
}
