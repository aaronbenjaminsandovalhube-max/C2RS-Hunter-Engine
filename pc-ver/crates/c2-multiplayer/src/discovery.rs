//! LAN host discovery wrapper over [`hnet::transport::Discovery`].
//!
//! Never logs peer IP addresses.

use std::io;
use std::net::{IpAddr, SocketAddr, UdpSocket};

use hnet::clock::{Clock, RealClock};
pub use hnet::transport::{Discovery, LanEntry};
use hnet::transport::{Driver, Entropy};

/// Drives [`Discovery`] over an IPv4 broadcast-capable UDP socket.
pub struct LanDiscovery {
    driver: Driver<Discovery, UdpSocket, RealClock>,
}

impl LanDiscovery {
    /// Opens a non-blocking IPv4 UDP socket with `SO_BROADCAST` enabled and
    /// immediately triggers an initial discovery refresh.
    pub fn open() -> io::Result<Self> {
        let udp = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0)))?;
        udp.set_nonblocking(true)?;
        udp.set_broadcast(true)?;
        let clock = RealClock::new();
        let now_us = clock.now_us();
        let mut discovery = Discovery::new(Entropy::System)?;
        discovery.refresh(now_us);
        let mut driver = Driver::new(discovery, udp, clock);
        driver.flush();
        Ok(Self { driver })
    }

    /// Overrides the target IP addresses to probe (in addition to or replacing defaults).
    pub fn set_targets(&mut self, targets: Vec<IpAddr>) {
        self.driver.machine_mut().set_targets(targets);
    }

    /// Triggers a fresh discovery broadcast burst.
    pub fn refresh(&mut self) {
        let now_us = self.driver.now_us();
        self.driver.machine_mut().refresh(now_us);
        self.driver.flush();
    }

    /// Polls incoming `HOST_INFO` replies and flushes scheduled discovery probes.
    pub fn step(&mut self) -> io::Result<()> {
        self.driver.update()?;
        self.driver.flush();
        Ok(())
    }

    /// Currently known LAN hosts that answered within the discovery window.
    pub fn entries(&self) -> &[LanEntry] {
        self.driver.machine().entries()
    }
}
