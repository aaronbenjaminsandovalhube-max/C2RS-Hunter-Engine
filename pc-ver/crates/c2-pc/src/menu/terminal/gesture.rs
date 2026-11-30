//! One tap-and-drag recogniser for the terminal's screens, over the first
//! finger or the left mouse button. A press acts when it lifts, inside what
//! it came down on, having moved no further than [`SLOP`]; moved further it
//! is a drag, which scrolls lists. A press held still is a long press. A
//! press does not outlive the page it came down on.

use super::*;

/// How far a press may move (canvas units) and still be a tap.
pub(in crate::menu) const SLOP: f32 = 12.0;
/// How long a still press takes to be a long press.
pub(in crate::menu) const HOLD_S: f32 = 0.5;

/// A press that lifted where it may act.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::menu) struct Tap {
    pub start: (f32, f32),
    pub end: (f32, f32),
    /// A finger, not the mouse.
    pub touch: bool,
}

/// A press moving as a drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::menu) struct Drag {
    /// Where it came down, and where it is.
    pub start: (f32, f32),
    pub at: (f32, f32),
    /// It set off more down or up than across.
    pub vertical: bool,
    pub touch: bool,
}

/// The pointer this frame, as the recogniser follows it.
#[derive(Debug, Clone, Copy)]
pub(in crate::menu) struct Sample {
    /// The finger's id (none: the mouse).
    pub finger: Option<u64>,
    pub at: (f32, f32),
    pub start: (f32, f32),
    /// It lifted this frame.
    pub up: bool,
}

#[derive(Debug, Clone, Copy)]
struct Track {
    finger: Option<u64>,
    start: (f32, f32),
    at: (f32, f32),
    /// It lifted this frame (it is dropped at the next).
    up: bool,
    /// Set once it has moved past the slop: whether mostly vertically.
    dragging: Option<bool>,
    held: f32,
    /// Drag distance down not yet turned into rows, and where it was last
    /// counted from.
    scroll: f32,
    counted: f32,
}

/// The recogniser; `P` tells pages apart.
#[derive(Debug, Clone)]
pub(in crate::menu) struct Gesture<P> {
    track: Option<Track>,
    page: Option<P>,
    /// This frame's tap, drag and long press (where it came down).
    pub tap: Option<Tap>,
    pub drag: Option<Drag>,
    pub hold: Option<(f32, f32)>,
}

impl<P> Default for Gesture<P> {
    fn default() -> Self {
        Self {
            track: None,
            page: None,
            tap: None,
            drag: None,
            hold: None,
        }
    }
}

impl<P: PartialEq> Gesture<P> {
    /// The press being followed: its finger (none: the mouse).
    pub(in crate::menu) fn followed(&self) -> Option<Option<u64>> {
        self.track.filter(|t| !t.up).map(|t| t.finger)
    }

    /// Where the press followed is now.
    pub(in crate::menu) fn position(&self) -> Option<(f32, f32)> {
        self.track.map(|t| t.at)
    }

    /// Follows this frame on page `page`. `held`: the pointer followed
    /// (none: it is gone); `new`: one that came down this frame, used when
    /// none is followed. `still` is false when the press can no longer be a
    /// tap (a second finger).
    pub(in crate::menu) fn step(
        &mut self,
        page: P,
        held: Option<Sample>,
        new: Option<Sample>,
        still: bool,
        dt: f32,
    ) {
        (self.tap, self.drag, self.hold) = (None, None, None);
        if self.track.is_some_and(|t| t.up) {
            self.track = None;
        }
        if self.page.as_ref() != Some(&page) {
            self.track = None;
            self.page = Some(page);
        }
        let sample = match &mut self.track {
            Some(_) => held,
            None => {
                let Some(s) = new else { return };
                self.track = Some(Track {
                    finger: s.finger,
                    start: s.start,
                    at: s.start,
                    up: false,
                    dragging: None,
                    held: 0.0,
                    scroll: 0.0,
                    counted: s.start.1,
                });
                Some(s)
            }
        };
        let (Some(s), Some(t)) = (sample, self.track.as_mut()) else {
            self.track = None;
            return;
        };
        t.at = s.at;
        t.up = s.up;
        let (dx, dy) = (t.at.0 - t.start.0, t.at.1 - t.start.1);
        if t.dragging.is_none() && (dx.hypot(dy) > SLOP || !still) {
            t.dragging = Some(dy.abs() >= dx.abs());
        }
        match t.dragging {
            Some(vertical) => {
                t.scroll += t.at.1 - t.counted;
                t.counted = t.at.1;
                self.drag = Some(Drag {
                    start: t.start,
                    at: t.at,
                    vertical,
                    touch: t.finger.is_some(),
                });
            }
            None => {
                let before = t.held;
                t.held += dt.max(0.0);
                if before < HOLD_S && t.held >= HOLD_S {
                    self.hold = Some(t.start);
                }
                if s.up {
                    self.tap = Some(Tap {
                        start: t.start,
                        end: t.at,
                        touch: t.finger.is_some(),
                    });
                }
            }
        }
    }

    /// Whole rows of `row` units the drag has moved since last asked, if it
    /// came down in `area` and set off vertically: positive scrolls on (the
    /// finger went up).
    pub(in crate::menu) fn rows(&mut self, area: Rect, row: f32) -> isize {
        let Some(t) = self.track_of(area) else {
            return 0;
        };
        let rows = (t.scroll / row).trunc();
        t.scroll -= rows * row;
        -rows as isize
    }

    /// The vertical drag's track that came down in `area` (also on the frame
    /// it lifts).
    fn track_of(&mut self, area: Rect) -> Option<&mut Track> {
        let drag = self.drag?;
        let inside = inside(Some(drag.start), area);
        match &mut self.track {
            Some(t) if drag.vertical && inside => Some(t),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = (0.0, 0.0, 400.0, 400.0);

    fn at(finger: bool, start: (f32, f32), at: (f32, f32), up: bool) -> Sample {
        Sample {
            finger: finger.then_some(1),
            at,
            start,
            up,
        }
    }

    /// Presses at `from`, moves to `to`, lifts there; the last frame's tap.
    fn press(g: &mut Gesture<u8>, from: (f32, f32), to: (f32, f32)) -> Option<Tap> {
        g.step(0, None, Some(at(true, from, from, false)), true, 0.01);
        assert_eq!(g.tap, None, "nothing on the way down");
        g.step(0, Some(at(true, from, to, false)), None, true, 0.01);
        g.step(0, Some(at(true, from, to, true)), None, true, 0.01);
        g.tap
    }

    #[test]
    fn a_tap_is_a_press_that_stayed_within_the_slop() {
        let mut g = Gesture::default();
        let tap = press(&mut g, (10.0, 10.0), (10.0, 10.0 + SLOP));
        assert_eq!(tap.map(|t| (t.start, t.touch)), Some(((10.0, 10.0), true)));
        assert_eq!(press(&mut g, (10.0, 10.0), (10.0, 11.0 + SLOP)), None);
        assert_eq!(g.followed(), None);
    }

    #[test]
    fn a_press_and_lift_in_one_frame_taps() {
        let mut g = Gesture::<u8>::default();
        g.step(
            0,
            None,
            Some(at(false, (5.0, 5.0), (5.0, 5.0), true)),
            true,
            0.0,
        );
        assert_eq!(g.tap.map(|t| t.touch), Some(false));
        assert_eq!(g.followed(), None);
    }

    #[test]
    fn a_press_does_not_outlive_its_page() {
        let mut g = Gesture::default();
        g.step(
            0,
            None,
            Some(at(true, (5.0, 5.0), (5.0, 5.0), false)),
            true,
            0.0,
        );
        g.step(
            1,
            Some(at(true, (5.0, 5.0), (5.0, 5.0), true)),
            None,
            true,
            0.0,
        );
        assert_eq!(g.tap, None);
    }

    #[test]
    fn a_second_finger_spoils_the_tap() {
        let mut g = Gesture::default();
        g.step(
            0,
            None,
            Some(at(true, (5.0, 5.0), (5.0, 5.0), false)),
            true,
            0.0,
        );
        g.step(
            0,
            Some(at(true, (5.0, 5.0), (5.0, 5.0), false)),
            None,
            false,
            0.0,
        );
        g.step(
            0,
            Some(at(true, (5.0, 5.0), (5.0, 5.0), true)),
            None,
            true,
            0.0,
        );
        assert_eq!(g.tap, None);
    }

    #[test]
    fn a_vertical_drag_counts_whole_rows_and_keeps_the_rest() {
        let mut g = Gesture::default();
        let start = (50.0, 300.0);
        g.step(0, None, Some(at(true, start, start, false)), true, 0.0);
        let mut total = 0;
        for y in [292.0, 270.0, 250.0, 235.0, 230.0] {
            g.step(0, Some(at(true, start, (52.0, y), false)), None, true, 0.0);
            total += g.rows(AREA, 20.0);
        }
        // 70 units up: three rows of 20 on.
        assert_eq!(total, 3);
        // Back down scrolls back.
        g.step(
            0,
            Some(at(true, start, (52.0, 300.0), false)),
            None,
            true,
            0.0,
        );
        assert_eq!(g.rows(AREA, 20.0), -3);
        // A drag from elsewhere, or across, scrolls nothing.
        assert_eq!(g.rows((500.0, 0.0, 10.0, 10.0), 20.0), 0);
        let mut across = Gesture::default();
        across.step(0, None, Some(at(true, start, start, false)), true, 0.0);
        across.step(
            0,
            Some(at(true, start, (200.0, 250.0), false)),
            None,
            true,
            0.0,
        );
        assert_eq!(across.rows(AREA, 20.0), 0);
        assert_eq!(across.drag.map(|d| d.vertical), Some(false));
    }

    #[test]
    fn a_still_press_is_a_long_press_once() {
        let mut g = Gesture::default();
        let p = (5.0, 5.0);
        g.step(0, None, Some(at(true, p, p, false)), true, 0.0);
        let mut held = 0;
        for _ in 0..100 {
            g.step(0, Some(at(true, p, p, false)), None, true, 0.016);
            held += usize::from(g.hold.is_some());
        }
        assert_eq!(held, 1);
    }
}
