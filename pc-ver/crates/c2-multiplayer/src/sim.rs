//! Deterministic virtual clock and in-memory datagram link for tests.
//!
//! Implements [`hnet::clock::Clock`] and [`hnet::socket::DatagramSocket`] so an
//! in-process [`hnet::Host`] and [`crate::observer::ObserverClient`] can run in
//! explicit virtual time over a virtual link without real UDP sockets or wall-clock
//! drift.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use hnet::clock::Clock;
use hnet::socket::DatagramSocket;

/// Explicit-time monotonic clock in microseconds.
#[derive(Clone, Debug, Default)]
pub struct SimClock(Arc<AtomicU64>);

impl SimClock {
    /// Creates a virtual clock starting at `0` microseconds.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a virtual clock starting at `us` microseconds.
    pub fn starting_at(us: u64) -> Self {
        Self(Arc::new(AtomicU64::new(us)))
    }

    /// Advances the clock by `us` microseconds.
    pub fn advance_us(&self, us: u64) {
        self.0.fetch_add(us, Ordering::Relaxed);
    }

    /// Advances the clock by `ms` milliseconds.
    pub fn advance_ms(&self, ms: u64) {
        self.advance_us(ms.saturating_mul(1_000));
    }

    /// Sets the clock to `us` microseconds.
    pub fn set_us(&self, us: u64) {
        self.0.store(us, Ordering::Relaxed);
    }

    /// Returns the current clock value in microseconds.
    pub fn get_us(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

impl Clock for SimClock {
    fn now_us(&self) -> u64 {
        self.get_us()
    }
}

type Queues = BTreeMap<SocketAddr, VecDeque<(SocketAddr, Vec<u8>)>>;

/// In-memory virtual datagram network connecting [`VirtualSocket`] endpoints.
#[derive(Clone, Debug, Default)]
pub struct VirtualNet {
    queues: Arc<Mutex<Queues>>,
}

impl VirtualNet {
    /// Creates an empty virtual network.
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds a non-blocking virtual socket at `addr`.
    pub fn bind(&self, addr: SocketAddr) -> io::Result<VirtualSocket> {
        let mut guard = self
            .queues
            .lock()
            .map_err(|_| io::Error::other("virtual net lock poisoned"))?;
        if guard.contains_key(&addr) {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "virtual address already bound",
            ));
        }
        guard.insert(addr, VecDeque::new());
        Ok(VirtualSocket {
            addr,
            queues: Arc::clone(&self.queues),
        })
    }
}

/// Non-blocking in-memory datagram socket bound on a [`VirtualNet`].
#[derive(Clone, Debug)]
pub struct VirtualSocket {
    addr: SocketAddr,
    queues: Arc<Mutex<Queues>>,
}

impl DatagramSocket for VirtualSocket {
    fn send_to(&self, data: &[u8], to: SocketAddr) -> io::Result<usize> {
        let mut guard = self
            .queues
            .lock()
            .map_err(|_| io::Error::other("virtual net lock poisoned"))?;
        if let Some(queue) = guard.get_mut(&to) {
            queue.push_back((self.addr, data.to_vec()));
        }
        Ok(data.len())
    }

    fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let mut guard = self
            .queues
            .lock()
            .map_err(|_| io::Error::other("virtual net lock poisoned"))?;
        let Some(queue) = guard.get_mut(&self.addr) else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "virtual socket unbound",
            ));
        };
        let Some((from, pkt)) = queue.pop_front() else {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        };
        let n = pkt.len().min(buf.len());
        buf[..n].copy_from_slice(&pkt[..n]);
        Ok((n, from))
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok(self.addr)
    }
}
