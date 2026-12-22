//! Interpolation buffer turning 20 Hz remote hunter snapshots into smooth
//! high-frame-rate (e.g. 166 FPS) poses and velocity-driven stride playback.

use std::collections::{BTreeMap, VecDeque};

use core::f32::consts::{PI, TAU};
use hnet_proto::figure::{FigureClip, FIGURE_LENGTHS};

/// Delay behind the newest received packet time, ms (75-100 ms window).
pub const INTERP_DELAY_MS: f32 = 85.0;
/// History kept per player, ms.
const HISTORY_MS: f64 = 1000.0;
/// Exponential velocity smoothing time constant, s.
const SPEED_SMOOTH_TAU_S: f32 = 0.08;
/// Horizontal speed below which a locomotion clip counts as idle (world units/s).
const IDLE_SPEED: f32 = 15.0;
/// Nominal walk speed (world units/s) for stride playback rate 1.0.
const WALK_SPEED: f32 = 160.0;
/// Nominal run speed (world units/s) for full run blend and playback rate 1.0.
const RUN_SPEED: f32 = 340.0;

/// One timestamped snapshot of a remote hunter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemoteSnapshot {
    pub time_ms: f64,
    pub pos: [f32; 3],
    pub alpha: f32,
    pub beta: f32,
    pub speed: f32,
    pub clip: FigureClip,
    pub clip_time_ms: u16,
}

/// Interpolated pose and locomotion state at render time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothedHunter {
    pub pos: [f32; 3],
    pub alpha: f32,
    pub beta: f32,
    pub smoothed_speed: f32,
    /// `0.0` at idle/walk, `1.0` at full run speed.
    pub walk_run_blend: f32,
    pub clip: FigureClip,
    pub clip_time_ms: u16,
    /// True when moving opposite the facing heading (`alpha`).
    pub backward: bool,
}

struct Track {
    snaps: VecDeque<RemoteSnapshot>,
    smoothed_speed: f32,
    seeded: bool,
    stride_phase_ms: f32,
    last_clip: FigureClip,
    backward: bool,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            snaps: VecDeque::new(),
            smoothed_speed: 0.0,
            seeded: false,
            stride_phase_ms: 0.0,
            last_clip: FigureClip::Idle,
            backward: false,
        }
    }
}

/// Per-player snapshot buffer for smooth remote hunter rendering.
#[derive(Default)]
pub struct RemoteInterpolator {
    tracks: BTreeMap<u8, Track>,
}

impl RemoteInterpolator {
    /// Records a snapshot for `player`, deduplicating identical timestamps and
    /// keeping samples ordered by `time_ms`.
    pub fn push(&mut self, player: u8, snap: RemoteSnapshot) {
        let track = self.tracks.entry(player).or_default();
        if let Some(back) = track.snaps.back_mut() {
            if (back.time_ms - snap.time_ms).abs() < 1e-3 {
                *back = snap;
                return;
            }
            if snap.time_ms < back.time_ms {
                // Insert in sorted order if slightly out of order.
                let pos = track
                    .snaps
                    .iter()
                    .position(|s| s.time_ms >= snap.time_ms)
                    .unwrap_or(track.snaps.len());
                if track
                    .snaps
                    .get(pos)
                    .is_some_and(|s| (s.time_ms - snap.time_ms).abs() < 1e-3)
                {
                    track.snaps[pos] = snap;
                } else {
                    track.snaps.insert(pos, snap);
                }
            } else {
                track.snaps.push_back(snap);
            }
        } else {
            track.snaps.push_back(snap);
        }
        let cutoff = snap.time_ms - HISTORY_MS;
        while track.snaps.len() > 2 {
            if track.snaps.front().is_some_and(|s| s.time_ms < cutoff) {
                track.snaps.pop_front();
            } else {
                break;
            }
        }
    }

    /// Samples `player` at `now_ms - INTERP_DELAY_MS`, advancing its smoothed
    /// velocity and stride playback phase by `dt_s` seconds.
    pub fn sample(&mut self, player: u8, now_ms: f64, dt_s: f32) -> Option<SmoothedHunter> {
        let track = self.tracks.get_mut(&player)?;
        if track.snaps.is_empty() {
            return None;
        }
        let render_ms = now_ms - f64::from(INTERP_DELAY_MS);
        let (pos, alpha, beta, horiz_speed, moving_backward, base_clip, base_time) =
            interpolate_snaps(&track.snaps, render_ms);
        if let Some(b) = moving_backward {
            track.backward = b;
        }

        let dt = dt_s.clamp(0.0, 0.25);
        let k = if dt > 0.0 {
            1.0 - (-dt / SPEED_SMOOTH_TAU_S).exp()
        } else {
            1.0
        };
        if !track.seeded {
            track.smoothed_speed = horiz_speed;
            track.seeded = true;
        } else {
            track.smoothed_speed += (horiz_speed - track.smoothed_speed) * k;
        }

        let walk_run_blend =
            ((track.smoothed_speed - WALK_SPEED) / (RUN_SPEED - WALK_SPEED)).clamp(0.0, 1.0);

        let locomotion = matches!(
            base_clip,
            FigureClip::Idle | FigureClip::Walk | FigureClip::Run
        );
        let (clip, clip_time_ms) = if locomotion {
            let chosen = if track.smoothed_speed < IDLE_SPEED {
                FigureClip::Idle
            } else if walk_run_blend >= 0.5 {
                FigureClip::Run
            } else {
                FigureClip::Walk
            };
            let nominal = if chosen == FigureClip::Run {
                RUN_SPEED
            } else {
                WALK_SPEED
            };
            let len = f32::from(FIGURE_LENGTHS[chosen as usize].max(1));
            let rate = if chosen == FigureClip::Idle {
                1.0
            } else {
                (track.smoothed_speed / nominal).clamp(0.35, 2.0)
            };
            if chosen != track.last_clip && chosen == FigureClip::Idle {
                track.stride_phase_ms = f32::from(base_time);
            } else {
                let delta = dt * 1000.0 * rate;
                let signed = if track.backward { -delta } else { delta };
                track.stride_phase_ms = (track.stride_phase_ms + signed).rem_euclid(len);
            }
            track.last_clip = chosen;
            (chosen, track.stride_phase_ms as u16)
        } else {
            track.last_clip = base_clip;
            (base_clip, base_time)
        };

        Some(SmoothedHunter {
            pos,
            alpha,
            beta,
            smoothed_speed: track.smoothed_speed,
            walk_run_blend,
            clip,
            clip_time_ms,
            backward: track.backward,
        })
    }

    /// Removes interpolation state for players not listed in `keep`.
    pub fn retain(&mut self, keep: &[u8]) {
        self.tracks.retain(|p, _| keep.contains(p));
    }
}

fn interpolate_snaps(
    snaps: &VecDeque<RemoteSnapshot>,
    render_ms: f64,
) -> ([f32; 3], f32, f32, f32, Option<bool>, FigureClip, u16) {
    let first = snaps[0];
    let last = snaps[snaps.len() - 1];
    if snaps.len() == 1 || render_ms <= first.time_ms {
        return (
            first.pos,
            first.alpha,
            first.beta,
            first.speed.max(0.0),
            None,
            first.clip,
            first.clip_time_ms,
        );
    }
    if render_ms >= last.time_ms {
        return (
            last.pos,
            last.alpha,
            last.beta,
            last.speed.max(0.0),
            None,
            last.clip,
            last.clip_time_ms,
        );
    }
    let mut a = first;
    let mut b = last;
    for i in 0..snaps.len() - 1 {
        if snaps[i].time_ms <= render_ms && render_ms <= snaps[i + 1].time_ms {
            a = snaps[i];
            b = snaps[i + 1];
            break;
        }
    }
    let dt_ms = (b.time_ms - a.time_ms).max(1e-3);
    let t = ((render_ms - a.time_ms) / dt_ms).clamp(0.0, 1.0) as f32;
    let pos = [
        lerp(a.pos[0], b.pos[0], t),
        lerp(a.pos[1], b.pos[1], t),
        lerp(a.pos[2], b.pos[2], t),
    ];
    let alpha = lerp_angle(a.alpha, b.alpha, t);
    let beta = lerp_angle(a.beta, b.beta, t);
    let dx = b.pos[0] - a.pos[0];
    let dz = b.pos[2] - a.pos[2];
    let disp = dx.hypot(dz);
    let disp_speed = disp / (dt_ms as f32 / 1000.0);
    let speed = if disp_speed.is_finite() && disp_speed > 0.5 {
        disp_speed
    } else {
        lerp(a.speed.max(0.0), b.speed.max(0.0), t)
    };
    let moving_backward = if disp > 0.5 {
        let forward_dot = dx * alpha.sin() + dz * (-alpha.cos());
        Some(forward_dot < -0.25 * disp)
    } else {
        None
    };
    let clip_time = if a.clip == b.clip {
        lerp(f32::from(a.clip_time_ms), f32::from(b.clip_time_ms), t) as u16
    } else if t < 0.5 {
        a.clip_time_ms
    } else {
        b.clip_time_ms
    };
    let clip = if t < 0.5 { a.clip } else { b.clip };
    (pos, alpha, beta, speed, moving_backward, clip, clip_time)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut d = (b - a).rem_euclid(TAU);
    if d > PI {
        d -= TAU;
    }
    a + d * t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(time_ms: f64, x: f32, alpha: f32, speed: f32, clip: FigureClip) -> RemoteSnapshot {
        RemoteSnapshot {
            time_ms,
            pos: [x, 0.0, 0.0],
            alpha,
            beta: 0.0,
            speed,
            clip,
            clip_time_ms: 0,
        }
    }

    #[test]
    fn buffers_20hz_snapshots_and_samples_smoothly_at_166fps() {
        let mut interp = RemoteInterpolator::default();
        // 20 Hz packets (every 50 ms), moving 10 units per packet (200 units/s).
        for k in 0..8 {
            let t = f64::from(k) * 50.0;
            interp.push(1, snap(t, k as f32 * 10.0, 0.0, 200.0, FigureClip::Walk));
        }
        let dt_s = 1.0 / 166.0;
        let mut prev_x = -1.0;
        for f in 0..20 {
            let now_ms = 200.0 + f as f64 * (dt_s as f64 * 1000.0);
            let s = interp.sample(1, now_ms, dt_s).expect("sampled");
            assert!(
                s.pos[0] > prev_x,
                "x must increase monotonically: {prev_x} -> {}",
                s.pos[0]
            );
            prev_x = s.pos[0];
            assert_eq!(s.clip, FigureClip::Walk);
            assert!(s.smoothed_speed > 100.0);
        }
    }

    #[test]
    fn shortest_arc_yaw_wraps_across_pi() {
        let mut interp = RemoteInterpolator::default();
        interp.push(1, snap(0.0, 0.0, PI - 0.1, 0.0, FigureClip::Idle));
        interp.push(1, snap(50.0, 0.0, -PI + 0.1, 0.0, FigureClip::Idle));
        // At render_ms = 25 (midpoint), angle should be near ±PI, not 0.
        let s = interp
            .sample(1, 25.0 + f64::from(INTERP_DELAY_MS), 0.006)
            .expect("sample");
        assert!(
            s.alpha.abs() > 3.0,
            "expected wrap near +-PI, got {}",
            s.alpha
        );
    }

    #[test]
    fn velocity_drives_walk_run_blend_and_preserves_dead_clip() {
        let mut interp = RemoteInterpolator::default();
        // Fast run: 400 units/s (20 units per 50 ms packet).
        for k in 0..10 {
            interp.push(
                1,
                snap(
                    f64::from(k) * 50.0,
                    k as f32 * 20.0,
                    0.0,
                    400.0,
                    FigureClip::Walk,
                ),
            );
        }
        let mut last = None;
        for f in 0..30 {
            last = interp.sample(1, 250.0 + f as f64 * 6.0, 0.006);
        }
        let s = last.expect("run sample");
        assert_eq!(s.clip, FigureClip::Run);
        assert!(s.walk_run_blend > 0.8, "blend={}", s.walk_run_blend);

        // Dead clip must never be overridden by locomotion logic.
        interp.push(2, snap(0.0, 0.0, 0.0, 0.0, FigureClip::Dead));
        interp.push(2, snap(50.0, 50.0, 0.0, 500.0, FigureClip::Dead));
        let d = interp.sample(2, 110.0, 0.006).expect("dead sample");
        assert_eq!(d.clip, FigureClip::Dead);
    }

    #[test]
    fn backwards_walking_reverses_stride_and_sets_backward_flag() {
        let mut interp = RemoteInterpolator::default();
        // Facing alpha = 0 -> forward is (0, -1) in (x, z). Moving along +z is backwards.
        for k in 0..8 {
            interp.push(
                1,
                RemoteSnapshot {
                    time_ms: f64::from(k) * 50.0,
                    pos: [0.0, 0.0, k as f32 * 10.0],
                    alpha: 0.0,
                    beta: 0.0,
                    speed: 200.0,
                    clip: FigureClip::Walk,
                    clip_time_ms: 0,
                },
            );
        }
        let s1 = interp.sample(1, 200.0, 0.006).expect("first");
        let s2 = interp.sample(1, 206.0, 0.006).expect("second");
        assert!(s1.backward && s2.backward, "expected backward flag");
        let len = FIGURE_LENGTHS[FigureClip::Walk as usize];
        let step = (s1.clip_time_ms + len - s2.clip_time_ms) % len;
        assert!(
            step > 0 && step < 40,
            "expected reverse phase step, got {step}"
        );
    }
}
