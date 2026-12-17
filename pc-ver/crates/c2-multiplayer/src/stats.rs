//! Network diagnostics and statistics snapshots for multiplayer sessions.

use hnet::session::{ClientSession, HostSession};

/// Client-side network and interpolation diagnostics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientNetStats {
    /// Smoothed round-trip time in milliseconds.
    pub rtt_ms: f32,
    /// Round-trip time variation in milliseconds.
    pub rttvar_ms: f32,
    /// Transport datagram loss in percent (`0.0..=100.0`).
    pub loss_pct: f32,
    /// Outgoing bandwidth in kilobits per second.
    pub tx_kbps: f32,
    /// Incoming bandwidth in kilobits per second.
    pub rx_kbps: f32,
    /// Current interpolation delay `D` in milliseconds.
    pub interp_delay_ms: f32,
    /// Estimated snapshot arrival jitter `J` in milliseconds.
    pub jitter_ms: f32,
    /// Snapshot loss rate over the interpolation window in percent (`0.0..=100.0`).
    pub snap_loss_pct: f32,
    /// Observed snapshot interval `I` in milliseconds.
    pub snap_interval_ms: f32,
    /// Number of creatures currently tracked by the snapshot decoder.
    pub tracked_creatures: usize,
    /// Whether the transport is currently experiencing a connection problem.
    pub connection_problem: bool,
    /// Whether the host's newest snapshot reported overload.
    pub host_overloaded: bool,
}

/// Per-peer diagnostics from the authoritative host's perspective.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PeerNetStats {
    /// Wire player id (`0..15`).
    pub player: u8,
    /// Player display name from the roster.
    pub name: String,
    /// Smoothed round-trip time in milliseconds.
    pub rtt_ms: f32,
    /// Transport datagram loss in percent (`0.0..=100.0`).
    pub loss_pct: f32,
    /// Current snapshot loss budget in bytes.
    pub budget_bytes: usize,
    /// Count of snapshots sent without a baseline (resyncs / initial).
    pub resyncs: u64,
}

/// Host-side network and upload-cap diagnostics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostNetStats {
    /// Current snapshot broadcast rate in Hz (`20`, `15`, or `10`).
    pub snapshot_rate_hz: u32,
    /// Current upload rate counted against the cap in bytes per second.
    pub upload_bps: usize,
    /// Configured upload cap in bytes per second.
    pub upload_cap_bps: u32,
    /// Whether the host has flagged itself as overloaded.
    pub overloaded: bool,
    /// Diagnostics for each connected remote peer.
    pub peers: Vec<PeerNetStats>,
}

/// Unified network diagnostics for either a host or a client session.
#[derive(Clone, Debug, PartialEq)]
pub enum NetStats {
    /// Authoritative host statistics.
    Host(HostNetStats),
    /// Active hunter or observer client statistics.
    Client(ClientNetStats),
}

/// Sliding-window bandwidth estimator for `tx_kbps` and `rx_kbps`.
#[derive(Clone, Debug, Default)]
pub(crate) struct BandwidthMeter {
    window_start_us: Option<u64>,
    last_bytes_sent: u64,
    last_bytes_received: u64,
    tx_kbps: f32,
    rx_kbps: f32,
}

impl BandwidthMeter {
    const WINDOW_US: u64 = 500_000;

    pub fn update(&mut self, now_us: u64, bytes_sent: u64, bytes_received: u64) {
        let Some(start) = self.window_start_us else {
            self.window_start_us = Some(now_us);
            self.last_bytes_sent = bytes_sent;
            self.last_bytes_received = bytes_received;
            return;
        };
        let dt_us = now_us.saturating_sub(start);
        if dt_us >= Self::WINDOW_US {
            let dt_ms = dt_us as f64 / 1000.0;
            self.tx_kbps =
                ((bytes_sent.saturating_sub(self.last_bytes_sent) as f64 * 8.0) / dt_ms) as f32;
            self.rx_kbps = ((bytes_received.saturating_sub(self.last_bytes_received) as f64 * 8.0)
                / dt_ms) as f32;
            self.window_start_us = Some(now_us);
            self.last_bytes_sent = bytes_sent;
            self.last_bytes_received = bytes_received;
        }
    }

    pub fn tx_kbps(&self) -> f32 {
        self.tx_kbps
    }

    pub fn rx_kbps(&self) -> f32 {
        self.rx_kbps
    }
}

/// Collects [`ClientNetStats`] from an `hnet` [`ClientSession`].
pub(crate) fn client_net_stats(
    session: &ClientSession,
    bw: &BandwidthMeter,
    event_problem: bool,
) -> ClientNetStats {
    let conn = session.stats();
    let sync = session.sync();
    ClientNetStats {
        rtt_ms: conn.map_or(0.0, |c| c.rtt_us as f32 / 1000.0),
        rttvar_ms: conn.map_or(0.0, |c| c.rttvar_us as f32 / 1000.0),
        loss_pct: conn.map_or(0.0, |c| c.loss * 100.0),
        tx_kbps: bw.tx_kbps(),
        rx_kbps: bw.rx_kbps(),
        interp_delay_ms: sync.map_or(0.0, |s| s.delay().delay_ms() as f32),
        jitter_ms: sync.map_or(0.0, |s| s.delay().jitter_ms() as f32),
        snap_loss_pct: sync.map_or(0.0, |s| (s.delay().loss() * 100.0) as f32),
        snap_interval_ms: sync.map_or(0.0, |s| s.decoder().interval_ms() as f32),
        tracked_creatures: sync.map_or(0, |s| s.decoder().tracked_creatures()),
        connection_problem: event_problem || session.endpoint().has_problem(),
        host_overloaded: session.host_overloaded(),
    }
}

/// Collects [`HostNetStats`] from an `hnet` [`HostSession`].
pub fn host_net_stats(session: &HostSession) -> HostNetStats {
    let sync = session.sync();
    let now = session.session_time();
    let peers = session
        .roster()
        .into_iter()
        .filter(|p| p.player != crate::host::HOST_PLAYER_ID)
        .map(|p| {
            let conn = session.player_stats(p.player);
            let enc = sync.and_then(|s| s.client(p.player));
            PeerNetStats {
                player: p.player,
                name: p.name,
                rtt_ms: conn.map_or(0.0, |c| c.rtt_us as f32 / 1000.0),
                loss_pct: conn.map_or(0.0, |c| c.loss * 100.0),
                budget_bytes: enc.map_or(0, |e| e.budget()),
                resyncs: enc.map_or(0, |e| e.stats().without_baseline),
            }
        })
        .collect();
    HostNetStats {
        snapshot_rate_hz: sync.map_or(0, |s| s.snapshot_rate()),
        upload_bps: sync.map_or(0, |s| s.upload_per_second(now)),
        upload_cap_bps: sync.map_or(0, |s| s.upload_cap().cap()),
        overloaded: session.overloaded(),
        peers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bandwidth_meter_computes_kbps_after_window() {
        let mut bw = BandwidthMeter::default();
        bw.update(1_000_000, 100, 200);
        assert_eq!(bw.tx_kbps(), 0.0);
        assert_eq!(bw.rx_kbps(), 0.0);

        // Before 500ms window elapses, rates stay unchanged.
        bw.update(1_250_000, 1_100, 2_200);
        assert_eq!(bw.tx_kbps(), 0.0);

        // After 500ms (0.5s): +1000 bytes tx => 16 kbps, +2000 bytes rx => 32 kbps.
        bw.update(1_500_000, 1_100, 2_200);
        assert!((bw.tx_kbps() - 16.0).abs() < 0.01);
        assert!((bw.rx_kbps() - 32.0).abs() < 0.01);
    }

    #[test]
    fn net_stats_enum_wraps_host_and_client() {
        let c = NetStats::Client(ClientNetStats {
            rtt_ms: 42.0,
            connection_problem: true,
            ..Default::default()
        });
        assert!(matches!(c, NetStats::Client(ref s) if s.rtt_ms == 42.0 && s.connection_problem));

        let h = NetStats::Host(HostNetStats {
            snapshot_rate_hz: 20,
            overloaded: false,
            peers: vec![PeerNetStats {
                player: 1,
                name: "Alice".to_owned(),
                rtt_ms: 15.0,
                loss_pct: 0.5,
                budget_bytes: 1200,
                resyncs: 1,
            }],
            ..Default::default()
        });
        assert!(
            matches!(h, NetStats::Host(ref s) if s.snapshot_rate_hz == 20 && s.peers.len() == 1)
        );
    }
}
