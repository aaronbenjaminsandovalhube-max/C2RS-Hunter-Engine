//! Two Old 3DS performance changes under test, each behind a setting so one
//! benchmark run can compare them (`benchmark.rs` plays every scene with
//! them off and on). Both are off by default.
//!
//! - `fast_frame_flush`: at a frame's end, flush from the CPU cache only the
//!   GPU buffers written since the last one, instead of the whole linear
//!   heap (`C3D_FrameEnd(0)`). The Old 3DS has no L2 cache, and the
//!   OoT 3DS port measured that whole-heap flush at a large share of the
//!   frame there.
//! - `split_animal_buffers`: an animal drawn by index keeps its texture
//!   coordinates and light in one buffer per species, written at load, and
//!   writes only its posed positions each frame (12 bytes a corner, not 24).

use std::sync::atomic::{AtomicBool, Ordering};

static FRAME_FLUSH: AtomicBool = AtomicBool::new(false);
static SPLIT_ANIMALS: AtomicBool = AtomicBool::new(false);

pub fn frame_flush() -> bool {
    FRAME_FLUSH.load(Ordering::Relaxed)
}

pub fn split_animals() -> bool {
    SPLIT_ANIMALS.load(Ordering::Relaxed)
}

/// Sets both. Takes effect at the next frame end (the flush) and the next
/// world load (the split buffers).
pub fn set(frame_flush: bool, split_animals: bool) {
    let was = FRAME_FLUSH.swap(frame_flush, Ordering::Relaxed);
    if frame_flush != was {
        // Writes made before this were not recorded: the next frame end
        // flushes the whole heap once.
        crate::gpu::forget_writes();
    }
    SPLIT_ANIMALS.store(split_animals, Ordering::Relaxed);
}
