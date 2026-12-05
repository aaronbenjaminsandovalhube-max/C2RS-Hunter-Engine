//! Where the DHC OS hunt screens go, on a 640 x 480 design scaled to fit the
//! window. Buttons are tall enough for a finger (58 of 480 units).

use c2_core::dhc::hunt_end::{Button, Choice, Page};

pub(in crate::hunt_view) type Rect = (f32, f32, f32, f32);

/// The height of a button.
pub(super) const BUTTON_H: f32 = 58.0;
/// A row of the recap's list, and how many show.
pub(super) const ROW_H: f32 = 20.0;
pub(super) const ROWS: usize = 9;
/// The recap's list, down from the panel's top.
pub(super) const LIST_Y: f32 = 118.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::hunt_view) enum Shape {
    /// The field menu: buttons in rows.
    Menu,
    /// A question or a failed save: two buttons side by side.
    Question,
    Recap,
}

#[derive(Debug, Clone)]
pub(in crate::hunt_view) struct Layout {
    pub shape: Shape,
    /// Screen pixels per design unit.
    pub k: f32,
    pub panel: Rect,
    pub buttons: Vec<(Choice, Rect)>,
    /// The recap's list.
    pub list: Option<Rect>,
}

impl Layout {
    /// A rectangle in design units from the panel's corner, in pixels.
    pub fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        (
            self.panel.0 + x * self.k,
            self.panel.1 + y * self.k,
            w * self.k,
            h * self.k,
        )
    }

    /// The button under `p`.
    pub fn hit(&self, p: (f32, f32)) -> Option<Choice> {
        self.buttons
            .iter()
            .find(|(_, r)| inside(p, *r))
            .map(|(c, _)| *c)
    }
}

pub(in crate::hunt_view) fn inside((px, py): (f32, f32), (x, y, w, h): Rect) -> bool {
    px >= x && py >= y && px < x + w && py < y + h
}

/// Screen pixels per design unit.
pub(in crate::hunt_view) fn unit(screen: (u32, u32)) -> f32 {
    (screen.0 as f32 / 640.0)
        .min(screen.1 as f32 / 480.0)
        .max(0.25)
}

/// The tab that opens the field menu by touch, top centre.
pub(in crate::hunt_view) fn menu_tab(screen: (u32, u32)) -> Rect {
    let k = unit(screen);
    let (w, h) = (120.0 * k, BUTTON_H * k);
    ((screen.0 as f32 - w) / 2.0, 4.0 * k, w, h)
}

pub(in crate::hunt_view) fn layout(screen: (u32, u32), page: &Page, buttons: &[Button]) -> Layout {
    let shape = match page {
        Page::Menu => Shape::Menu,
        Page::Recap { .. } => Shape::Recap,
        Page::Confirm(_) | Page::SaveFailed { .. } | Page::ConfirmDrop { .. } => Shape::Question,
    };
    let k = unit(screen);
    let (w, h) = match shape {
        Shape::Menu => (520.0, 96.0 + buttons.len() as f32 * (BUTTON_H + 6.0) + 26.0),
        Shape::Question => (520.0, 250.0),
        Shape::Recap => (600.0, 466.0),
    };
    let panel = (
        (screen.0 as f32 - w * k) / 2.0,
        (screen.1 as f32 - h * k) / 2.0,
        w * k,
        h * k,
    );
    let mut lay = Layout {
        shape,
        k,
        panel,
        buttons: Vec::new(),
        list: None,
    };
    lay.buttons = buttons
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let i = i as f32;
            let r = match shape {
                Shape::Menu => lay.at(16.0, 96.0 + i * (BUTTON_H + 6.0), w - 32.0, BUTTON_H),
                Shape::Question => lay.at(16.0 + i * 252.0, 160.0, 236.0, BUTTON_H),
                Shape::Recap => lay.at(60.0 + i * 250.0, 358.0, 230.0, BUTTON_H),
            };
            (b.choice, r)
        })
        .collect();
    if shape == Shape::Recap {
        lay.list = Some(lay.at(12.0, LIST_Y, w - 24.0, ROWS as f32 * ROW_H));
    }
    lay
}
