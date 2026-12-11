//! Proving who is on the other end, once a device and the launcher share the
//! key pairing gave them ([`pake`](super::pake)).
//!
//! The key is never sent. Each connection starts with a random number from
//! each side; the launcher answers with a proof that it holds the key, and
//! both derive a key for this connection only. After that every request and
//! every reply ends in a tag over the message and its place in the
//! conversation, so none can be forged, changed, repeated or reordered. File
//! bytes carry no tag: their SHA-256 comes in a reply that does.
//!
//! Nothing is encrypted.

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::{ClientId, HEADER_LEN};

pub const KEY_LEN: usize = 32;
pub const TAG_LEN: usize = 32;
pub const NONCE_LEN: usize = 16;

/// What pairing leaves on both ends. It is a secret: store it with the
/// device's settings, and never send or log it.
pub type Key = [u8; KEY_LEN];
pub type Tag = [u8; TAG_LEN];
/// A random number used for one connection.
pub type Nonce = [u8; NONCE_LEN];

/// HMAC-SHA256 (RFC 2104) of `parts` joined.
pub(super) fn hmac(key: &[u8], parts: &[&[u8]]) -> Tag {
    const BLOCK: usize = 64;
    let mut block = [0; BLOCK];
    if key.len() > BLOCK {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(block.map(|b| b ^ 0x36));
    for part in parts {
        inner.update(part);
    }
    let mut outer = Sha256::new();
    outer.update(block.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// Compares two secrets in a time that does not depend on where they differ.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    bool::from(a.ct_eq(b))
}

/// What the launcher sends to show it holds the key.
pub fn launcher_proof(key: &Key, client: &ClientId, device: &Nonce, launcher: &Nonce) -> Tag {
    hmac(key, &[b"c2rs-lan-2 launcher", client, device, launcher])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Device,
    Launcher,
}

/// One connection's tags.
#[derive(Clone)]
pub struct Session {
    key: Key,
    side: Side,
    sent: u64,
    received: u64,
}

impl Session {
    pub fn new(key: &Key, client: &ClientId, device: &Nonce, launcher: &Nonce, side: Side) -> Self {
        Self {
            key: hmac(key, &[b"c2rs-lan-2 session", client, device, launcher]),
            side,
            sent: 0,
            received: 0,
        }
    }

    fn tag(&self, from: Side, number: u64, head: &[u8], body: &[u8]) -> Tag {
        let from: &[u8] = match from {
            Side::Device => b"request",
            Side::Launcher => b"reply",
        };
        hmac(&self.key, &[from, &number.to_le_bytes(), head, body])
    }

    /// Adds the tag to the message in `buf[..len]`: the new length. `None` if
    /// there is no room for it.
    pub fn seal(&mut self, buf: &mut [u8], len: usize) -> Option<usize> {
        let end = len.checked_add(TAG_LEN)?;
        let body = u16::try_from(end.checked_sub(HEADER_LEN)?).ok()?;
        if len < HEADER_LEN || end > buf.len() {
            return None;
        }
        buf[6..HEADER_LEN].copy_from_slice(&body.to_le_bytes());
        let (message, rest) = buf.split_at_mut(len);
        let (head, body) = message.split_at(HEADER_LEN);
        rest[..TAG_LEN].copy_from_slice(&self.tag(self.side, self.sent, head, body));
        self.sent += 1;
        Some(end)
    }

    /// Checks a received message's tag: the length of its body without it.
    /// `None`: the message is not from the other end of this connection, or
    /// not the next one.
    pub fn open(&mut self, head: &[u8; HEADER_LEN], body: &[u8]) -> Option<usize> {
        let (body, tag) = body.split_at_checked(body.len().checked_sub(TAG_LEN)?)?;
        let other = match self.side {
            Side::Device => Side::Launcher,
            Side::Launcher => Side::Device,
        };
        if !same(&self.tag(other, self.received, head, body), tag) {
            return None;
        }
        self.received += 1;
        Some(body.len())
    }
}

/// Random numbers for a console without a generator of its own: feed it
/// whatever the hardware does unpredictably (the clock at the moment of a
/// button press, sensor noise), then draw from it.
#[derive(Clone, Default)]
pub struct Entropy {
    pool: [u8; 32],
    drawn: u64,
}

impl Entropy {
    pub fn stir(&mut self, sample: &[u8]) {
        self.pool = hmac(&self.pool, &[b"stir", sample]);
    }

    pub fn fill(&mut self, out: &mut [u8]) {
        for chunk in out.chunks_mut(32) {
            self.drawn += 1;
            let block = hmac(&self.pool, &[b"draw", &self.drawn.to_le_bytes()]);
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
        // What was drawn cannot be worked out from the pool afterwards.
        self.pool = hmac(&self.pool, &[b"after"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes<const N: usize>(hex: &str) -> [u8; N] {
        let mut out = [0; N];
        for (i, b) in out.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or(0);
        }
        out
    }

    #[test]
    fn hmac_matches_rfc_4231() {
        let case = |key: &[u8], data: &[&[u8]], want: &str| {
            assert_eq!(hmac(key, data), bytes::<32>(want));
        };
        case(
            &[0x0b; 20],
            &[b"Hi There"],
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
        );
        // In two parts.
        case(
            b"Jefe",
            &[b"what do ya want ", b"for nothing?"],
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        );
        // A key longer than a block.
        case(
            &[0xaa; 131],
            &[b"Test Using Larger Than Block-Size Key - Hash Key First"],
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        );
    }

    fn pair_of(key: Key) -> (Session, Session) {
        let make = |side| Session::new(&key, &[1; 16], &[2; 16], &[3; 16], side);
        (make(Side::Device), make(Side::Launcher))
    }

    /// A message with a 5-byte body, sealed; its length.
    fn message(s: &mut Session, buf: &mut [u8; 64]) -> usize {
        buf[..HEADER_LEN].copy_from_slice(b"C2LN\x02\x03\x05\x00");
        buf[HEADER_LEN..HEADER_LEN + 5].copy_from_slice(b"hello");
        s.seal(buf, HEADER_LEN + 5).unwrap_or(0)
    }

    fn open(s: &mut Session, m: &[u8]) -> Option<usize> {
        let head = m.first_chunk()?;
        s.open(head, &m[HEADER_LEN..])
    }

    #[test]
    fn a_sealed_message_opens_once_at_the_other_end_only() {
        let (mut device, mut launcher) = pair_of([9; 32]);
        let mut buf = [0; 64];
        let n = message(&mut device, &mut buf);
        assert_eq!(n, HEADER_LEN + 5 + TAG_LEN);
        assert_eq!(usize::from(u16::from_le_bytes([buf[6], buf[7]])), 5 + 32);
        // Sent back to its sender.
        assert_eq!(open(&mut device.clone(), &buf[..n]), None);
        assert_eq!(open(&mut launcher, &buf[..n]), Some(5));
        // Sent a second time.
        assert_eq!(open(&mut launcher, &buf[..n]), None);
    }

    #[test]
    fn any_change_or_another_key_is_noticed() {
        let (mut device, launcher) = pair_of([9; 32]);
        let mut buf = [0; 64];
        let n = message(&mut device, &mut buf);
        for at in 0..n {
            let mut changed = buf;
            changed[at] ^= 1;
            assert_eq!(open(&mut launcher.clone(), &changed[..n]), None, "{at}");
        }
        assert_eq!(open(&mut pair_of([8; 32]).1, &buf[..n]), None);
        assert_eq!(open(&mut launcher.clone(), &buf[..HEADER_LEN + 3]), None);
        // No room for a tag.
        assert_eq!(device.seal(&mut buf[..20], 13), None);
    }

    #[test]
    fn entropy_depends_on_what_went_in_and_does_not_repeat() {
        let draw = |sample: &[u8]| {
            let mut e = Entropy::default();
            e.stir(sample);
            let (mut a, mut b) = ([0; 48], [0; 48]);
            e.fill(&mut a);
            e.fill(&mut b);
            assert_ne!(a, b);
            a
        };
        assert_eq!(draw(b"one"), draw(b"one"));
        assert_ne!(draw(b"one"), draw(b"two"));
    }
}
