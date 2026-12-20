//! GPU time of the frame's main pass, where the adapter has timestamp
//! queries. The pass writes its start and end; the result is read back a
//! frame or two later without waiting for it, so the run's pacing is not
//! disturbed. Passes before it (the water's mirror) are not in the figure.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use crate::gpu::Gpu;

const IDLE: u8 = 0;
/// The pass wrote its times and the copy is queued.
const RECORDED: u8 = 1;
/// The read-back buffer is being mapped.
const MAPPING: u8 = 2;
const READY: u8 = 3;

/// Cheap to clone: the handles are shared.
#[derive(Clone)]
pub struct GpuTimer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Nanoseconds a tick.
    period: f32,
    state: Arc<AtomicU8>,
}

impl GpuTimer {
    /// `None` when the device cannot write timestamps in a pass.
    pub fn new(gpu: &Gpu) -> Option<Self> {
        if !gpu
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            return None;
        }
        let buffer = |label, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(GpuTimer {
            set: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("bench frame"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: buffer(
                "bench resolve",
                wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            ),
            read: buffer(
                "bench read",
                wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            ),
            period: gpu.queue.get_timestamp_period(),
            state: Arc::new(AtomicU8::new(IDLE)),
        })
    }

    /// The pass's timestamp writes, while the last reading is done with.
    pub fn writes(&self) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        (self.state.load(Ordering::Acquire) == IDLE).then_some(wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: Some(1),
        })
    }

    /// After a pass that used [`GpuTimer::writes`]: copies the times out.
    pub fn resolve(&self, enc: &mut wgpu::CommandEncoder) {
        enc.resolve_query_set(&self.set, 0..2, &self.resolve, 0);
        enc.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, 16);
        self.state.store(RECORDED, Ordering::Release);
    }

    /// After the submit: asks for the copy to be mapped.
    pub fn submitted(&self) {
        if self
            .state
            .compare_exchange(RECORDED, MAPPING, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let state = self.state.clone();
        self.read
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                state.store(if r.is_ok() { READY } else { IDLE }, Ordering::Release);
            });
    }

    /// The last finished reading, in ms (once per reading).
    pub fn take(&self, gpu: &Gpu) -> Option<f64> {
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        if self.state.load(Ordering::Acquire) != READY {
            return None;
        }
        let ticks = {
            let data = self.read.slice(..).get_mapped_range().ok()?;
            let t: [u64; 2] = [
                u64::from_le_bytes(data[0..8].try_into().ok()?),
                u64::from_le_bytes(data[8..16].try_into().ok()?),
            ];
            t
        };
        self.read.unmap();
        self.state.store(IDLE, Ordering::Release);
        let ms = ticks[1].saturating_sub(ticks[0]) as f64 * f64::from(self.period) / 1e6;
        (ms > 0.0).then_some(ms)
    }
}
