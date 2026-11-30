//! Keys, pad, mouse and fingers as the DHC OS hunt screens' [`Nav`]s.

use c2_core::dhc::hunt_end::{Choice, Nav};
use c2_pad::Action as Pad;
use winit::keyboard::KeyCode;

use super::layout::{inside, Layout, Shape, ROWS, ROW_H};
use crate::input::{Finger, Input};

/// A finger or the mouse button that went down on the screen.
#[derive(Debug, Clone, Copy)]
struct Press {
    /// `None`: the mouse.
    finger: Option<u64>,
    start: (f32, f32),
    /// The height the list has been scrolled to.
    from: f32,
    target: Option<Choice>,
    dragged: bool,
}

#[derive(Debug, Default)]
pub(in crate::hunt_view) struct Pointer {
    press: Option<Press>,
    cursor: Option<(f32, f32)>,
    /// The left stick's direction last frame.
    stick: [i8; 2],
    /// The right stick's and the wheel's rows not yet scrolled.
    scroll: f32,
}

/// A finger or mouse has to travel this far, in design units, to drag.
const SLOP: f32 = 12.0;
/// Rows a second the right stick scrolls, pushed all the way.
const STICK_ROWS: f32 = 10.0;

/// Whether any key, button or finger is down.
pub(in crate::hunt_view) fn held(input: &Input) -> bool {
    input.any_key_held() || input.mouse_down || !input.fingers.is_empty() || input.pad.any_held()
}

impl Pointer {
    /// This frame's input for the screen laid out as `lay`. A tap or click
    /// counts only if it began on the armed screen (`armed`), on the button
    /// it ends on, without dragging.
    pub fn navs(&mut self, input: &Input, lay: &Layout, armed: bool, dt: f32) -> Vec<Nav> {
        let mut out = Vec::new();
        self.keys(input, lay.shape, &mut out);
        self.pad(input, lay.shape, dt, &mut out);
        // Fingers while there are any (Android's first finger acts as the
        // mouse too, but the hunt owns that pointer); else the mouse.
        let touching = !input.fingers.is_empty()
            || !input.lifted.is_empty()
            || self.press.is_some_and(|p| p.finger.is_some());
        if touching {
            self.fingers(input, lay, armed, &mut out);
        } else if !input.grabbed && !input.pad.active() {
            self.mouse(input, lay, armed, &mut out);
        } else {
            self.press = None;
        }
        out
    }

    fn keys(&mut self, input: &Input, shape: Shape, out: &mut Vec<Nav>) {
        let p = |k| input.pressed(k);
        let shift = input.held(KeyCode::ShiftLeft) || input.held(KeyCode::ShiftRight);
        let tab = if shift { Nav::Previous } else { Nav::Next };
        for (k, nav) in [
            (KeyCode::ArrowUp, Nav::Up),
            (KeyCode::ArrowDown, Nav::Down),
            (KeyCode::ArrowLeft, Nav::Left),
            (KeyCode::ArrowRight, Nav::Right),
            (KeyCode::Tab, tab),
            (KeyCode::PageUp, Nav::Scroll(-(ROWS as i32))),
            (KeyCode::PageDown, Nav::Scroll(ROWS as i32)),
            (KeyCode::Escape, Nav::Back),
            (KeyCode::KeyY, Nav::Leave),
            (KeyCode::KeyR, Nav::Again),
            (KeyCode::Enter, Nav::Activate),
            (KeyCode::NumpadEnter, Nav::Activate),
            (KeyCode::Space, Nav::Activate),
        ] {
            if p(k) {
                out.push(nav);
            }
        }
        // N: the original prompt's "no".
        if p(KeyCode::KeyN) && shape != Shape::Recap {
            out.push(Nav::Back);
        }
    }

    fn pad(&mut self, input: &Input, shape: Shape, dt: f32, out: &mut Vec<Nav>) {
        let pad = &input.pad;
        for (a, nav) in [
            (Pad::Crouch, Nav::Up),
            (Pad::NextCall, Nav::Down),
            (Pad::Reload, Nav::Left),
            (Pad::Rack, Nav::Right),
            (Pad::Binoculars, Nav::Previous),
            (Pad::Map, Nav::Next),
            (Pad::Jump, Nav::Activate),
            (Pad::FireMode, Nav::Back),
        ] {
            if pad.pressed(a) {
                out.push(nav);
            }
        }
        // Y retries on the recap only: it is the next-weapon button.
        if shape == Shape::Recap && pad.pressed(Pad::NextWeapon) {
            out.push(Nav::Again);
        }
        // Select opened the live menu; it closes it too.
        if shape == Shape::Menu && pad.pressed(Pad::Exit) {
            out.push(Nav::Back);
        }
        let way = |v: f32| (v.abs() > 0.6) as i8 * v.signum() as i8;
        let stick = [way(pad.walk[0]), way(pad.walk[1])];
        if stick[0] != self.stick[0] && stick[0] != 0 {
            out.push(if stick[0] < 0 { Nav::Left } else { Nav::Right });
        }
        if stick[1] != self.stick[1] && stick[1] != 0 {
            out.push(if stick[1] > 0 { Nav::Up } else { Nav::Down });
        }
        self.stick = stick;
        self.scroll -= input.scroll + pad.look[1] * STICK_ROWS * dt;
        let rows = self.scroll.trunc();
        if rows != 0.0 {
            self.scroll -= rows;
            out.push(Nav::Scroll(rows as i32));
        }
    }

    fn down(&mut self, finger: Option<u64>, at: (f32, f32), lay: &Layout, armed: bool) {
        if armed && self.press.is_none() {
            self.press = Some(Press {
                finger,
                start: at,
                from: at.1,
                target: lay.hit(at),
                dragged: false,
            });
        }
    }

    fn moved(&mut self, at: (f32, f32), lay: &Layout, out: &mut Vec<Nav>) {
        let Some(p) = &mut self.press else {
            return;
        };
        if (at.0 - p.start.0).hypot(at.1 - p.start.1) > SLOP * lay.k {
            p.dragged = true;
        }
        if p.dragged && lay.list.is_some_and(|l| inside(p.start, l)) {
            let row = ROW_H * lay.k;
            let rows = ((p.from - at.1) / row).trunc();
            if rows != 0.0 {
                p.from -= rows * row;
                out.push(Nav::Scroll(rows as i32));
            }
        }
    }

    fn up(&mut self, at: (f32, f32), lay: &Layout, out: &mut Vec<Nav>) {
        if let Some(p) = self.press.take() {
            if let Some(c) = p.target.filter(|&c| !p.dragged && lay.hit(at) == Some(c)) {
                out.push(Nav::Focus(c));
                out.push(Nav::Press(c));
            }
        }
    }

    fn fingers(&mut self, input: &Input, lay: &Layout, armed: bool, out: &mut Vec<Nav>) {
        let all = |f: &&Finger| f.new;
        for f in input.fingers.iter().chain(&input.lifted).filter(all) {
            self.down(Some(f.id), f.start, lay, armed);
        }
        let Some(id) = self.press.and_then(|p| p.finger) else {
            self.press = None;
            return;
        };
        if let Some(f) = input.lifted.iter().find(|f| f.id == id) {
            self.moved(f.at, lay, out);
            self.up(f.at, lay, out);
        } else if let Some(f) = input.fingers.iter().find(|f| f.id == id) {
            self.moved(f.at, lay, out);
        } else {
            self.press = None;
        }
    }

    fn mouse(&mut self, input: &Input, lay: &Layout, armed: bool, out: &mut Vec<Nav>) {
        let Some(at) = input.cursor else {
            return;
        };
        // Hovering moves the focus; a pointer merely resting where the screen
        // opened doesn't (the safe answer stays focused).
        if self.cursor.replace(at).is_some_and(|was| was != at) {
            out.extend(lay.hit(at).map(Nav::Focus));
        }
        if input.clicked {
            self.down(None, at, lay, armed);
        }
        if self.press.is_some_and(|p| p.finger.is_none()) {
            self.moved(at, lay, out);
            if !input.mouse_down {
                self.up(at, lay, out);
            }
        }
    }
}
