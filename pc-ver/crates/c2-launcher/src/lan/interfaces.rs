//! Which networks may be shared on: wired and wireless LANs with a private
//! IPv4 address. VPNs are left out, so a build never leaves the local
//! network: Tailscale by its address range (outside the private ones) and
//! others by what the system says about the interface, and by name.

use std::net::{IpAddr, Ipv4Addr};

/// A network: an address and its mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subnet {
    pub address: Ipv4Addr,
    pub mask: Ipv4Addr,
}

impl Subnet {
    pub fn contains(&self, ip: IpAddr) -> bool {
        let IpAddr::V4(ip) = ip else {
            return false;
        };
        let mask = u32::from(self.mask);
        u32::from(ip) & mask == u32::from(self.address) & mask
    }
}

/// A local network this PC is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lan {
    /// The interface's name, as the system calls it.
    pub name: String,
    pub address: Ipv4Addr,
    pub netmask: Ipv4Addr,
}

impl Lan {
    pub fn subnet(&self) -> Subnet {
        Subnet {
            address: self.address,
            mask: self.netmask,
        }
    }
}

/// What Linux says about an interface (`/sys/class/net/<name>/`).
#[derive(Debug, Clone, Copy)]
struct LinuxLink {
    /// `type`: 1 is Ethernet, which Wi-Fi also reports. WireGuard, `tun` and
    /// PPP report others.
    kind: u32,
    /// It has `tun_flags`: a `tap` device, which looks like Ethernet.
    tun: bool,
    /// It has `device`: real hardware.
    hardware: bool,
}

struct Candidate<'a> {
    name: &'a str,
    address: Ipv4Addr,
    netmask: Ipv4Addr,
    point_to_point: bool,
    down: bool,
    linux: Option<LinuxLink>,
}

/// Name beginnings of VPN, tunnel and virtual machine interfaces.
const PREFIXES: [&str; 15] = [
    "tun", "tap", "wg", "ppp", "zt", "utun", "ipsec", "docker", "veth", "virbr", "vmnet",
    "vboxnet", "br-", "cni", "podman",
];
/// Words in the names Windows and VPN programs give them.
const WORDS: [&str; 16] = [
    "tailscale",
    "wireguard",
    "wintun",
    "vpn",
    "zerotier",
    "hamachi",
    "tap-windows",
    "nordlynx",
    "mullvad",
    "wsl",
    "virtualbox",
    "vmware",
    "default switch",
    "loopback",
    "warp",
    "netbird",
];

fn is_lan(c: &Candidate) -> bool {
    let name = c.name.to_ascii_lowercase();
    c.address.is_private()
        // A /31 or /32 has no neighbours: a tunnel's end.
        && u32::from(c.netmask).leading_ones() <= 30
        // A mask wider than the private ranges would let others in.
        && u32::from(c.netmask).leading_ones() >= 8
        && !c.point_to_point
        && !c.down
        && !PREFIXES.iter().any(|p| name.starts_with(p))
        && !WORDS.iter().any(|w| name.contains(w))
        && c.linux.is_none_or(|l| l.kind == 1 && !l.tun)
}

fn linux_link(name: &str) -> Option<LinuxLink> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let dir = std::path::Path::new("/sys/class/net").join(name);
    let kind = std::fs::read_to_string(dir.join("type")).ok()?;
    Some(LinuxLink {
        kind: kind.trim().parse().ok()?,
        tun: dir.join("tun_flags").exists(),
        hardware: dir.join("device").exists(),
    })
}

/// The networks that can be shared on, real hardware first.
pub fn lans() -> Vec<Lan> {
    use if_addrs::{IfAddr, IfOperStatus};
    let mut out: Vec<(bool, Lan)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| {
            let IfAddr::V4(v4) = &i.addr else {
                return None;
            };
            let linux = linux_link(&i.name);
            let c = Candidate {
                name: &i.name,
                address: v4.ip,
                netmask: v4.netmask,
                point_to_point: i.is_p2p,
                down: matches!(
                    i.oper_status,
                    IfOperStatus::Down | IfOperStatus::NotPresent | IfOperStatus::LowerLayerDown
                ),
                linux,
            };
            is_lan(&c).then(|| {
                let virtual_one = linux.is_some_and(|l| !l.hardware);
                let lan = Lan {
                    name: i.name.clone(),
                    address: v4.ip,
                    netmask: v4.netmask,
                };
                (virtual_one, lan)
            })
        })
        .collect();
    out.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
    out.into_iter().map(|(_, lan)| lan).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ETHERNET: LinuxLink = LinuxLink {
        kind: 1,
        tun: false,
        hardware: true,
    };

    fn candidate(name: &str, address: [u8; 4], bits: u32) -> Candidate<'_> {
        Candidate {
            name,
            address: address.into(),
            netmask: Ipv4Addr::from(u32::MAX.checked_shl(32 - bits).unwrap_or(0)),
            point_to_point: false,
            down: false,
            linux: None,
        }
    }

    #[test]
    fn home_networks_are_offered() {
        for (name, address, bits) in [
            ("eth0", [192, 168, 1, 20], 24),
            ("wlan0", [10, 0, 0, 5], 8),
            ("enp3s0", [172, 16, 4, 2], 20),
            ("Wi-Fi", [192, 168, 0, 7], 24),
            ("Ethernet 2", [192, 168, 50, 7], 24),
            ("br0", [192, 168, 1, 3], 24),
        ] {
            assert!(is_lan(&candidate(name, address, bits)), "{name}");
        }
    }

    #[test]
    fn vpns_and_the_outside_world_are_not() {
        for (name, address, bits) in [
            // Tailscale's range, under any name.
            ("eth0", [100, 101, 102, 103], 10),
            ("Ethernet", [100, 64, 0, 1], 24),
            ("tailscale0", [192, 168, 1, 20], 24),
            ("Tailscale", [10, 0, 0, 2], 24),
            ("wg0", [10, 8, 0, 2], 24),
            ("tun0", [10, 8, 0, 2], 24),
            ("ztabcdef", [192, 168, 191, 5], 24),
            ("NordLynx", [10, 5, 0, 2], 16),
            ("OpenVPN TAP-Windows6", [10, 8, 0, 6], 24),
            ("docker0", [172, 17, 0, 1], 16),
            ("vEthernet (WSL)", [172, 20, 0, 1], 20),
            // A public address, link-local, loopback, a point-to-point mask.
            ("eth0", [8, 8, 8, 8], 24),
            ("eth0", [169, 254, 3, 4], 16),
            ("lo", [127, 0, 0, 1], 8),
            ("eth1", [10, 2, 0, 2], 32),
            ("eth1", [10, 2, 0, 2], 0),
        ] {
            assert!(
                !is_lan(&candidate(name, address, bits)),
                "{name} {address:?}/{bits}"
            );
        }
        let mut c = candidate("eth0", [192, 168, 1, 20], 24);
        c.point_to_point = true;
        assert!(!is_lan(&c));
        c.point_to_point = false;
        c.down = true;
        assert!(!is_lan(&c));
    }

    #[test]
    fn linux_tunnels_are_told_by_their_type_whatever_their_name() {
        let mut c = candidate("homelink", [10, 8, 0, 2], 24);
        c.linux = Some(ETHERNET);
        assert!(is_lan(&c));
        // WireGuard.
        c.linux = Some(LinuxLink {
            kind: 65_534,
            ..ETHERNET
        });
        assert!(!is_lan(&c));
        // A tap device.
        c.linux = Some(LinuxLink {
            tun: true,
            ..ETHERNET
        });
        assert!(!is_lan(&c));
    }

    #[test]
    fn only_the_networks_own_addresses_are_inside() {
        let s = Subnet {
            address: [192, 168, 1, 20].into(),
            mask: [255, 255, 255, 0].into(),
        };
        assert!(s.contains([192, 168, 1, 99].into()));
        for out in [[192, 168, 2, 99], [100, 64, 0, 1], [8, 8, 8, 8]] {
            assert!(!s.contains(out.into()), "{out:?}");
        }
        assert!(!s.contains(std::net::Ipv6Addr::LOCALHOST.into()));
    }
}
