//! What a device remembers about the PC: its own random name, the key
//! pairing agreed on, and the address that last worked. A small text file;
//! the key in it is a secret, so it is never shown or logged.

use alloc::{format, string::String, vec::Vec};
use core::fmt::{self, Write as _};

use c2_formats::net::lan::{ClientId, Key, PORT};

use super::{Card, Kind};

/// An IPv4 address and port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Address {
    pub ip: [u8; 4],
    pub port: u16,
}

impl Address {
    /// `a.b.c.d`, or `a.b.c.d:port`.
    pub fn parse(text: &str) -> Option<Self> {
        let (host, port) = match text.trim().split_once(':') {
            Some((host, port)) => (host, number(port, u16::MAX.into())? as u16),
            None => (text.trim(), PORT),
        };
        let mut parts = host.split('.');
        let mut ip = [0; 4];
        for b in &mut ip {
            *b = number(parts.next()?, 255)? as u8;
        }
        (parts.next().is_none() && port != 0 && ip != [0; 4]).then_some(Self { ip, port })
    }

    /// The address as it is typed: without the usual port.
    pub fn short(&self) -> String {
        let [a, b, c, d] = self.ip;
        if self.port == PORT {
            format!("{a}.{b}.{c}.{d}")
        } else {
            format!("{self}")
        }
    }
}

fn number(text: &str, max: u32) -> Option<u32> {
    let digits = !text.is_empty() && text.len() <= 5 && text.bytes().all(|b| b.is_ascii_digit());
    text.parse().ok().filter(|&n| digits && n <= max)
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d] = self.ip;
        write!(f, "{a}.{b}.{c}.{d}:{}", self.port)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pairing {
    /// Made once, on first use.
    pub client: ClientId,
    /// `None`: not paired.
    pub key: Option<Key>,
    pub address: Option<Address>,
}

/// Longer than the file this writes.
const MAX_FILE: usize = 512;

impl Pairing {
    fn parse(text: &str) -> Option<Self> {
        let value = |key: &str| {
            text.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == key).then(|| v.trim())
            })
        };
        Some(Self {
            client: unhex(value("client")?)?,
            key: value("key").and_then(unhex),
            address: value("address").and_then(Address::parse),
        })
    }

    fn text(&self) -> String {
        let mut out = String::from("client = ");
        hex(&mut out, &self.client);
        if let Some(k) = &self.key {
            out.push_str("\nkey = ");
            hex(&mut out, k);
        }
        if let Some(a) = self.address {
            let _ = write!(out, "\naddress = {a}");
        }
        out.push('\n');
        out
    }

    /// The stored pairing, or a new one with a random client ID.
    pub fn load(card: &mut dyn Card, path: &str, random: impl FnOnce(&mut [u8])) -> Self {
        // The temporary file is all there is if a save stopped half way.
        let stored = read_small(card, path, MAX_FILE)
            .or_else(|| read_small(card, &format!("{path}.new"), MAX_FILE))
            .and_then(|t| Self::parse(&t));
        stored.unwrap_or_else(|| {
            let mut client = ClientId::default();
            random(&mut client);
            Self {
                client,
                key: None,
                address: None,
            }
        })
    }

    pub fn save(&self, card: &mut dyn Card, path: &str) -> Result<(), String> {
        let temp = format!("{path}.new");
        if let Some((folder, _)) = path.rsplit_once('/') {
            card.make_dir(folder)?;
        }
        card.create(&temp, false)?;
        let written = card.write(self.text().as_bytes());
        card.close().and(written)?;
        card.remove(path)?;
        card.rename(&temp, path)
    }
}

/// A whole text file of at most `max` bytes.
pub(crate) fn read_small(card: &mut dyn Card, path: &str, max: usize) -> Option<String> {
    let Ok(Kind::File(size)) = card.kind(path) else {
        return None;
    };
    let size = usize::try_from(size).ok().filter(|&s| s <= max)?;
    let mut data: Vec<u8> = alloc::vec![0; size];
    read_exact(card, path, 0, &mut data).ok()?;
    String::from_utf8(data).ok()
}

pub(crate) fn read_exact(
    card: &mut dyn Card,
    path: &str,
    offset: u64,
    out: &mut [u8],
) -> Result<(), String> {
    let mut at = 0;
    while at < out.len() {
        match card.read_at(path, offset + at as u64, &mut out[at..])? {
            0 => return Err(format!("{path} is shorter than expected")),
            n => at += n.min(out.len() - at),
        }
    }
    Ok(())
}

pub(crate) fn hex(out: &mut String, bytes: &[u8]) {
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let digits = text.as_bytes();
    if digits.len() != 2 * N {
        return None;
    }
    let digit = |c: u8| char::from(c).to_digit(16);
    let mut out = [0; N];
    for (byte, pair) in out.iter_mut().zip(digits.as_chunks::<2>().0) {
        *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_four_numbers_and_maybe_a_port() {
        let a = Address::parse("192.168.1.20").unwrap_or(Address {
            ip: [0; 4],
            port: 0,
        });
        assert_eq!((a.ip, a.port), ([192, 168, 1, 20], PORT));
        assert_eq!(a.short(), "192.168.1.20");
        assert_eq!(Address::parse("10.0.0.2:7").map(|a| a.port), Some(7));
        for bad in [
            "",
            "1.2.3",
            "1.2.3.4.5",
            "1.2.3.256",
            "1..2.3",
            "a.b.c.d",
            "1.2.3.4:0",
            "1.2.3.4:70000",
            "+1.2.3.4",
            "0.0.0.0",
        ] {
            assert_eq!(Address::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_pairing_reads_back() {
        let p = Pairing {
            client: [0xab; 16],
            key: Some([7; 32]),
            address: Address::parse("10.1.2.3"),
        };
        assert_eq!(Pairing::parse(&p.text()), Some(p));
        let unpaired = Pairing {
            key: None,
            address: None,
            ..p
        };
        assert_eq!(Pairing::parse(&unpaired.text()), Some(unpaired));
        assert_eq!(Pairing::parse("client = 12\n"), None);
        assert_eq!(Pairing::parse("key = 00\n"), None);
    }
}
