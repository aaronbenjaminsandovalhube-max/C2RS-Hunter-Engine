//! The warning for a hunter's save that is on the card but cannot be read,
//! shown before the menu opens (`c2_core::save_file::damaged`). Nothing is
//! saved over it: the player deletes it after a confirmation (A, A), or
//! exits (B) to copy it off the card. The test scripts' START and A reach
//! this screen only with a damaged save.

use c2_core::save_file::StdDisk;
use c2_core::save_file::damaged::{Input, Outcome, Prompt};
use ctru::prelude::KeyPad;

use crate::Io;
use crate::draw2d::{Canvas, Rgba, WHITE};
use crate::gpu::Gpu;
use crate::ui;

const AMBER: Rgba = [255, 184, 102, 255];
const GREY: Rgba = [150, 150, 150, 255];

/// Asks about the save at `path` until it is deleted (`true`: go on) or the
/// player exits or the app closes (`false`).
pub fn ask(vfs: &c2_vfs::Vfs, gpu: &mut Gpu, io: &mut Io, path: &str) -> bool {
    let mut prompt = Prompt::new(path);
    let mut c = Canvas::new(ui::load(vfs, "C2RS/FONT.TX"));
    while io.apt.main_loop() {
        let (_, down) = io.keys();
        let input = if down.contains(KeyPad::A) {
            Some(Input::Accept)
        } else if down.intersects(KeyPad::B | KeyPad::START) {
            Some(Input::Back)
        } else {
            None
        };
        if let Some(input) = input {
            match prompt.press(input, &mut StdDisk, path) {
                Outcome::Open => {}
                Outcome::Deleted => return true,
                Outcome::Exit => return false,
            }
        }
        c.new_frame();
        gpu.begin([0, 0, 0]);
        gpu.begin_2d(None);
        let (title, lines) = prompt.lines();
        c.text_c(gpu, 200.0, 40.0, 2.0, AMBER, title);
        for (k, line) in lines.iter().enumerate() {
            c.text_c(gpu, 200.0, 84.0 + 14.0 * k as f32, 1.0, WHITE, line);
        }
        c.flush(gpu);
        gpu.begin_2d(Some([0, 0, 0]));
        let (a, b) = prompt.hints();
        c.text_c(gpu, 160.0, 90.0, 1.0, WHITE, a);
        c.text_c(gpu, 160.0, 110.0, 1.0, GREY, b);
        c.flush(gpu);
        gpu.end();
        io.frame += 1;
    }
    false
}
