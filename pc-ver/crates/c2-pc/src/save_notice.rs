//! The original screens' notice of a hunt that could not be saved: a line in
//! the bottom left corner, over the hunt and the menus alike, while the write
//! waits (`save::pending`), tried again every few seconds. It takes no input
//! and holds nothing up. The technical detail is printed and logged. DHC OS
//! hunts show their own screen instead.

use c2_core::save_queue::{NOTICE as TEXT, RETRY_MS};

use crate::gpu::Gpu;
use crate::hud::{Hud, Sprite};
use crate::save::pending::{lock, queue, Queue};

/// Seconds between tries.
const RETRY_S: f32 = RETRY_MS as f32 / 1000.0;

/// The clock of the retries.
#[derive(Debug, Default)]
pub struct Retry {
    since: f32,
}

impl Retry {
    /// `dt` seconds pass: now and then what waits in `queue` is tried again.
    pub fn tick(&mut self, dt: f32, queue: &Queue) {
        self.since += dt;
        if self.since < RETRY_S {
            return;
        }
        self.since = 0.0;
        // A failure is reported by the queue.
        let _ = lock(queue).flush(false);
    }
}

pub struct SaveNotice {
    hud: Hud,
    retry: Retry,
}

impl SaveNotice {
    pub fn new(gpu: &Gpu) -> Self {
        SaveNotice {
            hud: Hud::new(gpu),
            retry: Retry::default(),
        }
    }

    pub fn tick(&mut self, dt: f32) {
        self.retry.tick(dt, queue());
    }

    /// Over the scene, in its pass.
    pub fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        if !lock(queue()).failing() {
            return;
        }
        let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
        let px = 8.0 * scale;
        let (x, y) = (6.0 * scale, screen.1 as f32 - px - 6.0 * scale);
        let width = self.hud.label_width(px, TEXT);
        let mut sprites: Vec<Sprite> = self
            .hud
            .rect(
                x - 3.0 * scale,
                y - 3.0 * scale,
                width + 6.0 * scale,
                px + 6.0 * scale,
                [0.0, 0.0, 0.0, 0.6],
            )
            .into_iter()
            .collect();
        sprites.extend(self.hud.label(x, y, px, [1.0, 0.72, 0.4, 0.95], TEXT));
        self.hud.draw(gpu, pass, screen, &sprites);
    }
}
