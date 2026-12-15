//! Drawing the DHC OS hunt screens (`debrief::scene`) in the terminal's
//! colours.

use super::*;
use crate::debrief::scene::{self, Ink, Item};
use crate::dhc_look;

fn colour(ink: Ink) -> Rgba {
    match ink {
        Ink::Back => dhc_look::BG(),
        Ink::Line => dhc_look::LINE(),
        Ink::Bright => dhc_look::HI(),
        Ink::Mid => dhc_look::MD(),
        Ink::Low => dhc_look::LO(),
        Ink::Amber => dhc_look::AMBER,
        // About two thirds as bright.
        Ink::AmberDim => [168, 128, 47, 255],
        Ink::Red => dhc_look::RED,
    }
}

impl Ui {
    /// `items` on the screen the GPU is drawing.
    pub(super) fn draw_items(&mut self, gpu: &mut Gpu, items: &[Item]) {
        let c = &mut self.c;
        for item in items {
            match item {
                Item::Fill(r, ink) => c.rect(*r, colour(*ink)),
                Item::Frame(r, fill, line) => {
                    dhc_look::frame(c, *r, colour(*fill), colour(*line));
                }
                Item::Text {
                    x,
                    y,
                    scale,
                    ink,
                    text,
                } => c.text(gpu, *x, *y, f32::from(*scale), colour(*ink), text),
            }
        }
        c.flush(gpu);
    }

    /// The trophy room's leave button, in place of the line naming START.
    pub(super) fn draw_leave_room(&mut self, gpu: &mut Gpu) {
        let [x, y, w, h] = scene::LEAVE_ROOM;
        dhc_look::frame(&mut self.c, [x, y, w, h], dhc_look::BG(), dhc_look::LINE());
        self.c.text_c(
            gpu,
            x + w / 2.0,
            y + 10.0,
            1.0,
            dhc_look::HI(),
            "LEAVE (START)",
        );
    }
}
