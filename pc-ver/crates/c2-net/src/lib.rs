#![cfg_attr(not(feature = "std"), no_std)]

//! What two devices compare before they play together: the network protocol
//! version and the content fingerprint of the game each one has
//! (`docs/FORMATS.md`, "Pack identity").
//!
//! The builders compute the fingerprint (`c2_mods::fingerprint`) and write
//! both values into the build's `INFO.TXT`; a client only reads them, so this
//! crate needs no `std` and no hashing without the `lan` feature.

extern crate alloc;

pub mod app;
#[cfg(feature = "lan")]
pub mod lan;

#[cfg(not(feature = "std"))]
use alloc::{format, string::String};
use core::fmt;

/// The version of the network protocol this build speaks. Raise it when the
/// messages between devices change, or when the rules for what goes into the
/// fingerprint do (so an old pack is reported as old, not as another modset).
pub const PROTOCOL_VERSION: u32 = 1;

/// Where a build keeps its `INFO.TXT`, from the top of a 3DS pack and of a
/// PC or Android game folder. A Wii U install has it at its top (`INFO.TXT`).
pub const INFO_PATH: &str = "C2RS/INFO.TXT";

const PROTOCOL_KEY: &str = "protocol";
const FINGERPRINT_KEY: &str = "fingerprint";

/// A SHA-256 over a game's merged content, written as 64 lower-case hex
/// digits.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint(pub [u8; 32]);

impl Fingerprint {
    /// Reads the 64 hex digits (either case).
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.trim().as_bytes();
        if digits.len() != 64 {
            return None;
        }
        let digit = |c: u8| char::from(c).to_digit(16);
        let mut out = [0u8; 32];
        for (byte, pair) in out.iter_mut().zip(digits.as_chunks::<2>().0) {
            *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
        }
        Some(Self(out))
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({self})")
    }
}

/// A build's identity on the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackIdentity {
    pub protocol: u32,
    pub fingerprint: Fingerprint,
}

/// How another device's [`PackIdentity`] compares with this one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compatibility {
    Same,
    /// One of the two needs an update; the fingerprints are not compared.
    OtherProtocol,
    /// The same protocol, another modset.
    OtherContent,
}

impl PackIdentity {
    /// The identity of a build made now.
    pub fn new(fingerprint: Fingerprint) -> Self {
        Self {
            protocol: PROTOCOL_VERSION,
            fingerprint,
        }
    }

    /// The `INFO.TXT` lines, each ending in a newline.
    pub fn info_lines(&self) -> String {
        format!(
            "{PROTOCOL_KEY} = {}\n{FINGERPRINT_KEY} = {}\n",
            self.protocol, self.fingerprint
        )
    }

    /// Reads an `INFO.TXT`; `None` when either line is missing or unreadable,
    /// as in a pack built before the fingerprint.
    pub fn parse(info: &str) -> Option<Self> {
        let value = |key: &str| {
            info.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == key).then(|| v.trim())
            })
        };
        Some(Self {
            protocol: value(PROTOCOL_KEY)?.parse().ok()?,
            fingerprint: Fingerprint::parse(value(FINGERPRINT_KEY)?)?,
        })
    }

    pub fn compare(&self, other: &Self) -> Compatibility {
        if self.protocol != other.protocol {
            Compatibility::OtherProtocol
        } else if self.fingerprint != other.fingerprint {
            Compatibility::OtherContent
        } else {
            Compatibility::Same
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Fingerprint {
        Fingerprint(core::array::from_fn(|i| i as u8 * 7))
    }

    #[test]
    fn an_identity_reads_back_from_info_among_other_lines() {
        let id = PackIdentity::new(sample());
        let info = format!("pack = 5\nname = A = B\n{}snow = AREA2\n", id.info_lines());
        assert_eq!(PackIdentity::parse(&info), Some(id));
        // CRLF, and upper-case digits.
        let crlf = format!(
            "protocol = 1\r\nfingerprint = {}\r\n",
            format!("{}", sample()).to_uppercase()
        );
        assert_eq!(PackIdentity::parse(&crlf), Some(id));
    }

    #[test]
    fn a_missing_or_broken_line_is_no_identity() {
        let hex = format!("{}", sample());
        for info in [
            String::new(),
            format!("fingerprint = {hex}\n"),
            String::from("protocol = 1\n"),
            format!("protocol = x\nfingerprint = {hex}\n"),
            format!("protocol = 1\nfingerprint = {}\n", &hex[..62]),
            format!("protocol = 1\nfingerprint = {}zz\n", &hex[..62]),
        ] {
            assert_eq!(PackIdentity::parse(&info), None, "{info:?}");
        }
        // Not 64 bytes of hex, but 64 bytes with a multi-byte character.
        assert_eq!(Fingerprint::parse(&format!("é{}", &hex[..62])), None);
    }

    #[test]
    fn the_protocol_is_compared_before_the_content() {
        let a = PackIdentity::new(sample());
        let mut b = a;
        assert_eq!(a.compare(&b), Compatibility::Same);
        b.fingerprint.0[31] ^= 1;
        assert_eq!(a.compare(&b), Compatibility::OtherContent);
        b.protocol += 1;
        assert_eq!(a.compare(&b), Compatibility::OtherProtocol);
    }
}
