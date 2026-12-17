//! Pairing: turning the 4-digit code into a long random key that only the
//! device and the launcher showing the code end up with.
//!
//! This is SPAKE2 (RFC 9382) on edwards25519 with SHA-256, HKDF and HMAC.
//! The curve arithmetic is `curve25519-dalek`'s. Someone who records the
//! whole exchange learns nothing about the code or the key, and someone who
//! takes part without the code gets one guess per attempt, which the launcher
//! counts.
//!
//! The order matters: each side sends its share, then the **device** sends its
//! confirmation first. The launcher shows nothing that a guess could be
//! checked against until it has seen, and counted, that confirmation.

use curve25519_dalek::edwards::{CompressedEdwardsY, EdwardsPoint};
use curve25519_dalek::scalar::Scalar;
use curve25519_dalek::traits::IsIdentity;
use sha2::{Digest, Sha256, Sha512};

use super::auth::{hmac, Key, Side, Tag};
use super::{ClientId, CODE_LEN, MAX_NAME};

/// Random bytes one attempt needs. Never use them twice.
pub const RANDOM_LEN: usize = 64;
/// A compressed point.
pub const SHARE_LEN: usize = 32;
pub type Share = [u8; SHARE_LEN];

/// RFC 9382's fixed points for edwards25519.
const M: Share = [
    0xd0, 0x48, 0x03, 0x2c, 0x6e, 0xa0, 0xb6, 0xd6, 0x97, 0xdd, 0xc2, 0xe8, 0x6b, 0xda, 0x85, 0xa3,
    0x3a, 0xda, 0xc9, 0x20, 0xf1, 0xbf, 0x18, 0xe1, 0xb0, 0xc6, 0xd1, 0x66, 0xa5, 0xce, 0xcd, 0xaf,
];
const N: Share = [
    0xd3, 0xbf, 0xb5, 0x18, 0xf4, 0x4f, 0x34, 0x30, 0xf2, 0x9d, 0x0c, 0x92, 0xaf, 0x50, 0x38, 0x65,
    0xa1, 0xed, 0x32, 0x81, 0xdc, 0x69, 0xb3, 0x5d, 0xd8, 0x68, 0xba, 0x85, 0xf8, 0x86, 0xc4, 0xab,
];

const DEVICE: &[u8] = b"c2rs-lan-2 device";
const LAUNCHER: &[u8] = b"c2rs-lan-2 launcher";
/// Six fields, each behind its 8-byte length.
const MAX_TRANSCRIPT: usize = 6 * 8 + DEVICE.len() + 16 + MAX_NAME + LAUNCHER.len() + 4 * SHARE_LEN;

/// One side of an attempt, between sending its share and getting the other's.
pub struct Pairing {
    side: Side,
    secret: Scalar,
    password: Scalar,
    share: Share,
}

/// What an attempt comes to. It means nothing until the other side's
/// confirmation has matched: with a wrong code the two sides get different
/// values.
pub struct Agreed {
    /// What the device sends, and the launcher expects.
    pub device_confirm: Tag,
    /// What the launcher sends back, and the device expects.
    pub launcher_confirm: Tag,
    pub key: Key,
}

/// The fixed point `side` hides its share behind.
fn blind(side: Side) -> Option<EdwardsPoint> {
    let bytes = match side {
        Side::Device => M,
        Side::Launcher => N,
    };
    CompressedEdwardsY(bytes).decompress()
}

impl Pairing {
    /// `random` must come from a secure generator: with a guessable one, a
    /// recording of the exchange gives the key away.
    pub fn start(
        side: Side,
        code: [u8; CODE_LEN],
        client: &ClientId,
        random: &[u8; RANDOM_LEN],
    ) -> Option<Self> {
        let hashed: [u8; 64] = Sha512::new()
            .chain_update(b"c2rs-lan-2 code")
            .chain_update(client)
            .chain_update(code)
            .finalize()
            .into();
        let password = Scalar::from_bytes_mod_order_wide(&hashed);
        let secret = Scalar::from_bytes_mod_order_wide(random);
        let share = (EdwardsPoint::mul_base(&secret) + blind(side)? * password)
            .compress()
            .to_bytes();
        Some(Self {
            side,
            secret,
            password,
            share,
        })
    }

    /// What to send to the other side.
    pub fn share(&self) -> Share {
        self.share
    }

    /// With the other side's share, and the device's ID and name as both
    /// sides know them. `None` for a share that is not a usable point.
    pub fn finish(self, theirs: &Share, client: &ClientId, name: &str) -> Option<Agreed> {
        let other = match self.side {
            Side::Device => Side::Launcher,
            Side::Launcher => Side::Device,
        };
        let point = CompressedEdwardsY(*theirs).decompress()?;
        // The cofactor clears any small-order part a hostile share carries.
        let shared = ((point - blind(other)? * self.password) * self.secret).mul_by_cofactor();
        if shared.is_identity() {
            return None;
        }
        let (device, launcher) = match self.side {
            Side::Device => (&self.share, theirs),
            Side::Launcher => (theirs, &self.share),
        };
        let mut password = self.password.to_bytes();
        password.reverse();
        let name = name.as_bytes();
        if name.len() > MAX_NAME {
            return None;
        }
        let mut transcript = Transcript::default();
        transcript.field(&[DEVICE, client, name])?;
        transcript.field(&[LAUNCHER])?;
        transcript.field(&[device])?;
        transcript.field(&[launcher])?;
        transcript.field(&[shared.compress().as_bytes()])?;
        transcript.field(&[&password])?;
        Some(agree(transcript.bytes()))
    }
}

/// RFC 9382 section 4.
fn agree(transcript: &[u8]) -> Agreed {
    let hash: [u8; 32] = Sha256::digest(transcript).into();
    let (secret, confirm) = hash.split_at(16);
    // HKDF with no salt, one block.
    let extracted = hmac(&[0; 32], &[confirm]);
    let keys = hmac(&extracted, &[b"ConfirmationKeys", &[1]]);
    let (device, launcher) = keys.split_at(16);
    Agreed {
        device_confirm: hmac(device, &[transcript]),
        launcher_confirm: hmac(launcher, &[transcript]),
        key: hmac(secret, &[b"c2rs-lan-2 pairing key"]),
    }
}

/// The transcript, in a fixed buffer.
struct Transcript {
    buf: [u8; MAX_TRANSCRIPT],
    len: usize,
}

impl Default for Transcript {
    fn default() -> Self {
        Self {
            buf: [0; MAX_TRANSCRIPT],
            len: 0,
        }
    }
}

impl Transcript {
    fn push(&mut self, data: &[u8]) -> Option<()> {
        self.buf
            .get_mut(self.len..self.len + data.len())?
            .copy_from_slice(data);
        self.len += data.len();
        Some(())
    }

    /// `parts` joined, behind their length.
    fn field(&mut self, parts: &[&[u8]]) -> Option<()> {
        let len: usize = parts.iter().map(|p| p.len()).sum();
        self.push(&(len as u64).to_le_bytes())?;
        parts.iter().try_for_each(|p| self.push(p))
    }

    fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT: ClientId = [4; 16];

    fn start(side: Side, code: &[u8; 4], seed: u8) -> Option<Pairing> {
        Pairing::start(side, *code, &CLIENT, &[seed; RANDOM_LEN])
    }

    fn run(device_code: &[u8; 4], launcher_code: &[u8; 4]) -> Option<(Agreed, Agreed)> {
        let device = start(Side::Device, device_code, 1)?;
        let launcher = start(Side::Launcher, launcher_code, 2)?;
        let (a, b) = (device.share(), launcher.share());
        Some((
            device.finish(&b, &CLIENT, "My 3DS")?,
            launcher.finish(&a, &CLIENT, "My 3DS")?,
        ))
    }

    #[test]
    fn the_same_code_gives_both_sides_the_same_key() {
        let Some((device, launcher)) = run(b"1234", b"1234") else {
            panic!("did not run");
        };
        assert_eq!(device.key, launcher.key);
        assert_eq!(device.device_confirm, launcher.device_confirm);
        assert_eq!(device.launcher_confirm, launcher.launcher_confirm);
        assert_ne!(device.device_confirm, device.launcher_confirm);
    }

    #[test]
    fn another_code_gives_nothing_in_common() {
        let Some((device, launcher)) = run(b"1234", b"1235") else {
            panic!("did not run");
        };
        assert_ne!(device.key, launcher.key);
        assert_ne!(device.device_confirm, launcher.device_confirm);
        assert_ne!(device.launcher_confirm, launcher.launcher_confirm);
    }

    #[test]
    fn a_different_name_does_not_confirm() {
        let (Some(device), Some(launcher)) = (
            start(Side::Device, b"1234", 1),
            start(Side::Launcher, b"1234", 2),
        ) else {
            panic!("did not start");
        };
        let (a, b) = (device.share(), launcher.share());
        let device = device.finish(&b, &CLIENT, "My 3DS");
        let launcher = launcher.finish(&a, &CLIENT, "Someone else's");
        assert_ne!(
            device.map(|d| d.device_confirm),
            launcher.map(|l| l.device_confirm)
        );
    }

    #[test]
    fn the_same_code_never_sends_the_same_bytes() {
        let share = |seed| start(Side::Device, b"0000", seed).map(|p| p.share());
        assert_ne!(share(1), share(2));
    }

    #[test]
    fn a_share_that_is_not_a_usable_point_is_refused() {
        let finish = |theirs: &Share| {
            start(Side::Device, b"1234", 1)?
                .finish(theirs, &CLIENT, "x")
                .map(|_| ())
        };
        // No point has this y coordinate.
        let mut off_curve = [0; 32];
        off_curve[0] = 2;
        assert!(CompressedEdwardsY(off_curve).decompress().is_none());
        assert_eq!(finish(&off_curve), None);
        // The launcher's fixed point times the code cancels out, leaving the
        // shared value at the identity.
        let Some(device) = start(Side::Device, b"1234", 1) else {
            panic!("did not start");
        };
        let cancel = blind(Side::Launcher).map(|n| (n * device.password).compress().to_bytes());
        assert_eq!(finish(&cancel.unwrap_or_default()), None);
    }
}
