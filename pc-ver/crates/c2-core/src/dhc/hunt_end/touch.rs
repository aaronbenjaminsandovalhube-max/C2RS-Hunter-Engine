//! A console's buttons and touch screen as the screens' [`Nav`]s.

use alloc::vec::Vec;

use super::{Choice, Nav, Page};

/// The buttons newly pressed this frame, by what they do. A button a console
/// doesn't have stays false.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Buttons {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub previous: bool,
    pub next: bool,
    /// A.
    pub activate: bool,
    /// B.
    pub back: bool,
    /// The button that opens the live field menu (START, +): in the menu and
    /// its questions it goes back, as B.
    pub menu: bool,
    /// Y: retry or try again, on the recap only (it moves or turns the
    /// hunter in the field).
    pub again: bool,
    /// The pause button: freezes and resumes under the field menu and its
    /// questions.
    pub pause: bool,
}

impl Buttons {
    /// These presses for `page`, the pause button aside.
    pub fn navs(&self, page: &Page) -> Vec<Nav> {
        let field = field(page);
        let recap = matches!(page, Page::Recap { .. });
        [
            (self.up, Nav::Up),
            (self.down, Nav::Down),
            (self.left, Nav::Left),
            (self.right, Nav::Right),
            (self.previous, Nav::Previous),
            (self.next, Nav::Next),
            (self.activate, Nav::Activate),
            (self.back || (self.menu && field), Nav::Back),
            (self.again && recap, Nav::Again),
        ]
        .into_iter()
        .filter_map(|(on, nav)| on.then_some(nav))
        .collect()
    }
}

/// The field menu or one of its questions: the hunt isn't over.
pub fn field(page: &Page) -> bool {
    matches!(page, Page::Menu | Page::Confirm(_))
}

/// A screen's touch targets, as `[x, y, width, height]` in the platform's
/// touch coordinates.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Targets {
    pub buttons: Vec<(Choice, [f32; 4])>,
    /// The recap's list, which drags.
    pub list: Option<[f32; 4]>,
    /// The height of one of its rows.
    pub row: f32,
    /// A finger has to travel this far to drag.
    pub slop: f32,
}

fn inside([x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> bool {
    px >= x && py >= y && px < x + w && py < y + h
}

impl Targets {
    /// The button under `at`.
    pub fn hit(&self, at: (f32, f32)) -> Option<Choice> {
        self.buttons
            .iter()
            .find(|(_, r)| inside(*r, at))
            .map(|(c, _)| *c)
    }
}

#[derive(Debug, Clone, Copy)]
struct Press {
    start: (f32, f32),
    /// The height the list has been scrolled to.
    from: f32,
    target: Option<Choice>,
    dragged: bool,
}

/// One touch screen, followed from frame to frame.
#[derive(Debug, Clone, Default)]
pub struct Touch {
    /// A finger was down last frame, and where.
    last: Option<(f32, f32)>,
    press: Option<Press>,
}

impl Touch {
    /// This frame's finger (`None`: lifted). A tap counts only if it began
    /// on the armed screen (`armed`), on the button it ends on, without
    /// dragging.
    pub fn frame(&mut self, at: Option<(f32, f32)>, targets: &Targets, armed: bool) -> Vec<Nav> {
        let mut out = Vec::new();
        match (self.last, at) {
            (None, Some(p)) if armed => {
                self.press = Some(Press {
                    start: p,
                    from: p.1,
                    target: targets.hit(p),
                    dragged: false,
                });
            }
            (Some(_), Some(p)) => self.moved(p, targets, &mut out),
            (Some(end), None) => {
                if let Some(press) = self.press.take() {
                    let c = press
                        .target
                        .filter(|&c| !press.dragged && targets.hit(end) == Some(c));
                    if let Some(c) = c {
                        out.extend([Nav::Focus(c), Nav::Press(c)]);
                    }
                }
            }
            _ => self.press = None,
        }
        self.last = at;
        out
    }

    fn moved(&mut self, at: (f32, f32), targets: &Targets, out: &mut Vec<Nav>) {
        let Some(p) = &mut self.press else {
            return;
        };
        let (dx, dy) = (at.0 - p.start.0, at.1 - p.start.1);
        if dx * dx + dy * dy > targets.slop * targets.slop {
            p.dragged = true;
        }
        let list = targets.list.is_some_and(|l| inside(l, p.start));
        if p.dragged && list && targets.row > 0.0 {
            // Whole rows; the rest waits for the finger to go on.
            let rows = ((p.from - at.1) / targets.row) as i32;
            if rows != 0 {
                p.from -= rows as f32 * targets.row;
                out.push(Nav::Scroll(rows));
            }
        }
    }

    /// Forgets the press in progress (the screen changed under it): the
    /// finger has to come up before it can tap again.
    pub fn reset(&mut self) {
        self.press = None;
    }
}
