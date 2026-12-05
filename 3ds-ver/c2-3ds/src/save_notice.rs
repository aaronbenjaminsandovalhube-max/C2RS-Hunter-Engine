//! The original screens' notice of a save that waits
//! (`c2_core::save_queue`): a line in the top screen's bottom left corner,
//! over the menu and the hunt, while the write is tried again. It takes no
//! input and holds nothing up. The file and the reason are logged. DHC OS
//! hunts show their own screen instead.

use c2_core::save_queue::NOTICE;

use crate::draw2d::{Canvas, Rgba};
use crate::gpu::Gpu;

const AMBER: Rgba = [255, 184, 102, 255];

/// Over the frame drawn so far, its lower edge at `bottom`.
pub fn draw(c: &mut Canvas, gpu: &mut Gpu, bottom: f32) {
    if !crate::save::failing() {
        return;
    }
    gpu.top_again();
    let w = 8.0 * NOTICE.len() as f32;
    c.rect([2.0, bottom - 14.0, w + 6.0, 12.0], [0, 0, 0, 190]);
    c.text(gpu, 5.0, bottom - 12.0, 1.0, AMBER, NOTICE);
    c.flush(gpu);
}
