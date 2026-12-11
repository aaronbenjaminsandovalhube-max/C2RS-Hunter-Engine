//! Message layouts (`docs/LAN.md`). Decoding borrows from the caller's
//! buffer and returns `None` for anything that is short, too long, has bytes
//! left over or breaks a rule; it never panics and never allocates.

use super::auth::{Nonce, Tag};
use super::pake::Share;
use super::{
    is_safe_name, is_safe_path, ClientId, ErrorCode, PackageId, PackageKind, DISCOVER_LEN,
    HEADER_LEN, MAGIC, MAX_AREAS, MAX_FOLDER, MAX_NAME, MAX_PATH, MAX_TARGET, MAX_TITLE, VERSION,
};
use crate::net::app::MAX_VERSION;
use crate::net::{Fingerprint, PackIdentity};

const HELLO: u8 = 0x01;
const PAIR: u8 = 0x02;
const LIST: u8 = 0x03;
const FILES: u8 = 0x04;
const GET: u8 = 0x05;
const CONFIRM: u8 = 0x06;
const AUTH: u8 = 0x07;
const DISCOVER: u8 = 0x10;
const SERVER: u8 = 0x81;
const PAIR_SHARE: u8 = 0x82;
const PACKAGES: u8 = 0x83;
const FILE_LIST: u8 = 0x84;
const DATA: u8 = 0x85;
const PAIRED: u8 = 0x86;
const CHALLENGE: u8 = 0x87;
const ANNOUNCE: u8 = 0x90;
const ERROR: u8 = 0xFF;

const PAIRING_OPEN: u8 = 1;
const HAS_IDENTITY: u8 = 1;
/// A page's `total`, `start` and `count`.
const PAGE_HEAD: usize = 10;

/// A message header's `(version, kind, body length)`; `None` without the
/// magic.
pub(super) fn parse_header(h: &[u8; HEADER_LEN]) -> Option<(u8, u8, usize)> {
    (h[..4] == MAGIC).then(|| (h[4], h[5], usize::from(u16::from_le_bytes([h[6], h[7]]))))
}

/// Writes into a caller's buffer; `finish` reports whether it all fitted.
struct Writer<'a> {
    out: &'a mut [u8],
    at: usize,
    ok: bool,
}

impl<'a> Writer<'a> {
    fn new(out: &'a mut [u8]) -> Self {
        Self {
            out,
            at: 0,
            ok: true,
        }
    }

    fn bytes(&mut self, b: &[u8]) {
        match self.out.get_mut(self.at..self.at + b.len()) {
            Some(to) if self.ok => {
                to.copy_from_slice(b);
                self.at += b.len();
            }
            _ => self.ok = false,
        }
    }

    fn u8(&mut self, v: u8) {
        self.bytes(&[v]);
    }

    fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }

    /// A `u8` length and the text, which must be at most `max` bytes.
    fn str(&mut self, s: &str, max: usize) {
        self.ok &= s.len() <= max.min(255);
        self.u8(s.len() as u8);
        self.bytes(s.as_bytes());
    }

    /// The same with a `u16` length.
    fn long_str(&mut self, s: &str, max: usize) {
        self.ok &= s.len() <= max;
        self.u16(s.len() as u16);
        self.bytes(s.as_bytes());
    }

    fn finish(self) -> Option<usize> {
        self.ok.then_some(self.at)
    }
}

/// A whole message into `out`; its length.
fn frame(out: &mut [u8], kind: u8, body: impl FnOnce(&mut Writer)) -> Option<usize> {
    let (head, rest) = out.split_at_mut_checked(HEADER_LEN)?;
    let mut w = Writer::new(rest);
    body(&mut w);
    let n = w.finish()?;
    head[..4].copy_from_slice(&MAGIC);
    head[4] = VERSION;
    head[5] = kind;
    head[6..].copy_from_slice(&u16::try_from(n).ok()?.to_le_bytes());
    Some(HEADER_LEN + n)
}

#[derive(Clone, Copy)]
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }

    fn text(&mut self, n: usize, max: usize) -> Option<&'a str> {
        if n > max {
            return None;
        }
        core::str::from_utf8(self.bytes(n)?).ok()
    }

    fn str(&mut self, max: usize) -> Option<&'a str> {
        let n = usize::from(self.u8()?);
        self.text(n, max)
    }

    fn long_str(&mut self, max: usize) -> Option<&'a str> {
        let n = usize::from(self.u16()?);
        self.text(n, max)
    }

    fn end<T>(self, value: T) -> Option<T> {
        self.0.is_empty().then_some(value)
    }
}

/// A request from a device. [`List`](Self::List), [`Files`](Self::Files) and
/// [`Get`](Self::Get) are only answered on a connection that has sent
/// [`Auth`](Self::Auth), and end in a tag ([`Session`](super::auth::Session))
/// which is added after encoding and taken off before decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request<'a> {
    /// Who is this? Needs no pairing.
    Hello,
    /// The first half of pairing.
    Pair {
        client: ClientId,
        share: Share,
        /// What the launcher calls the device.
        name: &'a str,
    },
    /// The second half, on the same connection: the device shows it used the
    /// right code.
    Confirm { confirm: Tag },
    /// A paired device starting a connection.
    Auth { client: ClientId, nonce: Nonce },
    /// The builds, from number `start`.
    List { start: u32 },
    /// One build's files, from number `start`.
    Files { package: PackageId, start: u32 },
    /// One file's bytes from `offset`. `sha256` is the listed file's, so a
    /// rebuilt file is refused rather than appended to a part of the old one.
    Get {
        package: PackageId,
        file: u32,
        offset: u64,
        sha256: [u8; 32],
    },
}

impl<'a> Request<'a> {
    /// Whether a request of this kind carries a tag.
    pub fn is_tagged(kind: u8) -> bool {
        matches!(kind, LIST | FILES | GET)
    }

    /// The whole message into `out`, without a tag; its length. `None` if
    /// `out` is short or the name is longer than [`MAX_NAME`].
    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        match *self {
            Self::Hello => frame(out, HELLO, |_| {}),
            Self::Pair {
                client,
                share,
                name,
            } => frame(out, PAIR, |w| {
                w.bytes(&client);
                w.bytes(&share);
                w.str(name, MAX_NAME);
            }),
            Self::Confirm { confirm } => frame(out, CONFIRM, |w| w.bytes(&confirm)),
            Self::Auth { client, nonce } => frame(out, AUTH, |w| {
                w.bytes(&client);
                w.bytes(&nonce);
            }),
            Self::List { start } => frame(out, LIST, |w| w.u32(start)),
            Self::Files { package, start } => frame(out, FILES, |w| {
                w.bytes(&package);
                w.u32(start);
            }),
            Self::Get {
                package,
                file,
                offset,
                sha256,
            } => frame(out, GET, |w| {
                w.bytes(&package);
                w.u32(file);
                w.u64(offset);
                w.bytes(&sha256);
            }),
        }
    }

    /// A request from its header's kind and its body, without the tag.
    pub fn decode(kind: u8, body: &'a [u8]) -> Option<Self> {
        let mut c = Cursor(body);
        let request = match kind {
            HELLO => Self::Hello,
            PAIR => Self::Pair {
                client: c.array()?,
                share: c.array()?,
                name: c.str(MAX_NAME)?,
            },
            CONFIRM => Self::Confirm {
                confirm: c.array()?,
            },
            AUTH => Self::Auth {
                client: c.array()?,
                nonce: c.array()?,
            },
            LIST => Self::List { start: c.u32()? },
            FILES => Self::Files {
                package: c.array()?,
                start: c.u32()?,
            },
            GET => Self::Get {
                package: c.array()?,
                file: c.u32()?,
                offset: c.u64()?,
                sha256: c.array()?,
            },
            _ => return None,
        };
        c.end(request)
    }

    /// A message header's `(version, kind, body length)`, for the launcher.
    pub fn header(h: &[u8; HEADER_LEN]) -> Option<(u8, u8, usize)> {
        parse_header(h)
    }
}

/// What a launcher says about itself, to discovery and to `Hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerInfo<'a> {
    /// The launcher's [`PROTOCOL_VERSION`](crate::net::PROTOCOL_VERSION):
    /// higher than the app's means the app needs an update.
    pub protocol: u32,
    /// The TCP port to connect to.
    pub port: u16,
    /// A pairing code is being shown now.
    pub pairing_open: bool,
    pub name: &'a str,
}

impl<'a> ServerInfo<'a> {
    fn write(&self, w: &mut Writer) {
        w.u32(self.protocol);
        w.u16(self.port);
        w.u8(if self.pairing_open { PAIRING_OPEN } else { 0 });
        w.str(self.name, MAX_NAME);
    }

    fn read(mut c: Cursor<'a>) -> Option<Self> {
        let info = Self {
            protocol: c.u32()?,
            port: c.u16()?,
            pairing_open: c.u8()? & PAIRING_OPEN != 0,
            name: c.str(MAX_NAME)?,
        };
        c.end(info)
    }

    /// The discovery reply datagram.
    pub fn encode_announce(&self, out: &mut [u8]) -> Option<usize> {
        frame(out, ANNOUNCE, |w| self.write(w))
    }
}

/// The discovery datagram a device broadcasts.
pub fn encode_discover(out: &mut [u8]) -> Option<usize> {
    frame(out, DISCOVER, |w| w.bytes(&[0; DISCOVER_LEN - HEADER_LEN]))
}

/// Whether a datagram is a discovery request.
pub fn is_discover(datagram: &[u8]) -> bool {
    datagram.len() == DISCOVER_LEN
        && datagram
            .first_chunk()
            .and_then(parse_header)
            .is_some_and(|h| h == (VERSION, DISCOVER, DISCOVER_LEN - HEADER_LEN))
}

/// A discovery reply; `None` for any other datagram. The launcher's address
/// is the one the datagram came from.
pub fn decode_announce(datagram: &[u8]) -> Option<ServerInfo<'_>> {
    let (version, kind, len) = parse_header(datagram.first_chunk()?)?;
    let body = &datagram[HEADER_LEN..];
    (version == VERSION && kind == ANNOUNCE && body.len() == len)
        .then(|| ServerInfo::read(Cursor(body)))?
}

/// One build the launcher offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Package<'a> {
    pub id: PackageId,
    pub kind: PackageKind,
    /// How many files, and their size together.
    pub files: u32,
    pub bytes: u64,
    /// From the build's `INFO.TXT`; `None` for a build older than the
    /// fingerprint.
    pub identity: Option<PackIdentity>,
    /// The folder the build goes in (passes [`is_safe_name`]).
    pub folder: &'a str,
    pub title: &'a str,
    /// `INFO.TXT`'s `areas` line: a matching fingerprint does not mean a
    /// pack was cooked with every area.
    pub areas: &'a str,
    /// A 3DS pack's `target` (`o3ds`, `n3ds`) or a console app's form
    /// (`3dsx`, `cia`, `wuhb`, `rpx`); empty otherwise.
    pub target: &'a str,
    /// A console app's version; empty otherwise, and from an older launcher.
    pub version: &'a str,
}

impl<'a> Package<'a> {
    fn write(&self, w: &mut Writer) {
        w.bytes(&self.id);
        w.u8(self.kind.code());
        w.u8(if self.identity.is_some() {
            HAS_IDENTITY
        } else {
            0
        });
        w.u32(self.files);
        w.u64(self.bytes);
        let (protocol, fingerprint) = self
            .identity
            .map_or((0, [0; 32]), |i| (i.protocol, i.fingerprint.0));
        w.u32(protocol);
        w.bytes(&fingerprint);
        w.str(self.folder, MAX_FOLDER);
        w.str(self.title, MAX_TITLE);
        w.long_str(self.areas, MAX_AREAS);
        w.str(self.target, MAX_TARGET);
        w.str(self.version, MAX_VERSION);
    }

    fn read(c: &mut Cursor<'a>) -> Option<Self> {
        let id = c.array()?;
        let kind = PackageKind::from_code(c.u8()?);
        let flags = c.u8()?;
        let files = c.u32()?;
        let bytes = c.u64()?;
        let protocol = c.u32()?;
        let fingerprint = Fingerprint(c.array()?);
        let folder = c.str(MAX_FOLDER).filter(|f| is_safe_name(f))?;
        Some(Self {
            id,
            kind,
            files,
            bytes,
            identity: (flags & HAS_IDENTITY != 0).then_some(PackIdentity {
                protocol,
                fingerprint,
            }),
            folder,
            title: c.str(MAX_TITLE)?,
            areas: c.long_str(MAX_AREAS)?,
            target: c.str(MAX_TARGET)?,
            // Added after the first launchers: absent from theirs.
            version: if c.0.is_empty() {
                ""
            } else {
                c.str(MAX_VERSION)?
            },
        })
    }
}

/// One file of a build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileEntry<'a> {
    pub size: u64,
    pub sha256: [u8; 32],
    /// Relative to the build's folder (passes [`is_safe_path`]).
    pub path: &'a str,
}

impl<'a> FileEntry<'a> {
    fn write(&self, w: &mut Writer) {
        w.u64(self.size);
        w.bytes(&self.sha256);
        w.str(self.path, MAX_PATH);
    }

    fn read(c: &mut Cursor<'a>) -> Option<Self> {
        Some(Self {
            size: c.u64()?,
            sha256: c.array()?,
            path: c.str(MAX_PATH).filter(|p| is_safe_path(p))?,
        })
    }
}

/// A page of a list: entries `start..start + len()` of `total`.
#[derive(Clone, Copy)]
pub struct Page<'a, T> {
    pub total: u32,
    pub start: u32,
    count: u16,
    entries: &'a [u8],
    read: fn(&mut Cursor<'a>) -> Option<T>,
}

pub type PackageList<'a> = Page<'a, Package<'a>>;
pub type FileList<'a> = Page<'a, FileEntry<'a>>;

impl<'a, T: 'a> Page<'a, T> {
    pub fn len(&self) -> usize {
        usize::from(self.count)
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Where the next page starts, if there is more.
    pub fn next_start(&self) -> Option<u32> {
        let next = self.start.checked_add(u32::from(self.count))?;
        (self.count > 0 && next < self.total).then_some(next)
    }

    pub fn iter(&self) -> impl Iterator<Item = T> + 'a {
        let read = self.read;
        let mut c = Cursor(self.entries);
        (0..self.count).map_while(move |_| entry(&mut c, read))
    }

    fn decode(body: &'a [u8], read: fn(&mut Cursor<'a>) -> Option<T>) -> Option<Self> {
        let mut c = Cursor(body);
        let (total, start, count) = (c.u32()?, c.u32()?, c.u16()?);
        if u64::from(start) + u64::from(count) > u64::from(total) {
            return None;
        }
        // Every entry is checked now, so `iter` yields all `count` of them.
        let entries = c.0;
        for _ in 0..count {
            entry(&mut c, read)?;
        }
        c.end(Self {
            total,
            start,
            count,
            entries,
            read,
        })
    }
}

/// An entry behind its `u16` length. Bytes a newer launcher appends to an
/// entry are skipped.
fn entry<'a, T>(c: &mut Cursor<'a>, read: fn(&mut Cursor<'a>) -> Option<T>) -> Option<T> {
    let n = usize::from(c.u16()?);
    read(&mut Cursor(c.bytes(n)?))
}

/// Builds a page reply in the launcher: push entries until one does not fit.
pub struct PageWriter<'a> {
    out: &'a mut [u8],
    at: usize,
    count: u16,
    kind: u8,
}

impl<'a> PageWriter<'a> {
    pub fn packages(out: &'a mut [u8], total: u32, start: u32) -> Option<Self> {
        Self::new(out, PACKAGES, total, start)
    }

    pub fn files(out: &'a mut [u8], total: u32, start: u32) -> Option<Self> {
        Self::new(out, FILE_LIST, total, start)
    }

    fn new(out: &'a mut [u8], kind: u8, total: u32, start: u32) -> Option<Self> {
        let mut w = Writer::new(out.get_mut(HEADER_LEN..HEADER_LEN + PAGE_HEAD)?);
        w.u32(total);
        w.u32(start);
        w.u16(0);
        w.finish()?;
        Some(Self {
            out,
            at: HEADER_LEN + PAGE_HEAD,
            count: 0,
            kind,
        })
    }

    /// Whether it fitted; a page that took nothing more is complete.
    pub fn package(&mut self, p: &Package) -> bool {
        self.kind == PACKAGES && self.push(|w| p.write(w))
    }

    pub fn file(&mut self, f: &FileEntry) -> bool {
        self.kind == FILE_LIST && self.push(|w| f.write(w))
    }

    fn push(&mut self, write: impl FnOnce(&mut Writer)) -> bool {
        let Some(room) = self.out.get_mut(self.at + 2..) else {
            return false;
        };
        let mut w = Writer::new(room);
        write(&mut w);
        let Some(n) = w.finish() else {
            return false;
        };
        let (Ok(len), Some(count)) = (u16::try_from(n), self.count.checked_add(1)) else {
            return false;
        };
        if self.at + 2 + n - HEADER_LEN > usize::from(u16::MAX) {
            return false;
        }
        self.out[self.at..self.at + 2].copy_from_slice(&len.to_le_bytes());
        self.at += 2 + n;
        self.count = count;
        true
    }

    /// The message's length in the buffer.
    pub fn finish(self) -> usize {
        let body = (self.at - HEADER_LEN) as u16;
        self.out[..4].copy_from_slice(&MAGIC);
        self.out[4] = VERSION;
        self.out[5] = self.kind;
        self.out[6..HEADER_LEN].copy_from_slice(&body.to_le_bytes());
        self.out[HEADER_LEN + 8..HEADER_LEN + PAGE_HEAD].copy_from_slice(&self.count.to_le_bytes());
        self.at
    }
}

/// A reply from the launcher. Pages are built with [`PageWriter`].
#[derive(Clone, Copy)]
pub enum Reply<'a> {
    Server(ServerInfo<'a>),
    /// The launcher's half of pairing.
    PairShare(Share),
    /// Pairing done: the launcher shows it used the same code.
    Paired(Tag),
    /// The launcher's number for this connection, and its proof that it holds
    /// the device's key.
    Challenge {
        nonce: Nonce,
        proof: Tag,
    },
    Packages(PackageList<'a>),
    Files(FileList<'a>),
    /// `length` bytes of the file, from `offset`, follow this message.
    Data {
        offset: u64,
        length: u64,
    },
    Error {
        code: ErrorCode,
        /// With [`ErrorCode::WrongCode`]: tries left before a ban.
        attempts_left: u8,
    },
}

impl<'a> Reply<'a> {
    /// The whole message into `out`; its length. `None` for a page.
    pub fn encode(&self, out: &mut [u8]) -> Option<usize> {
        match *self {
            Self::Server(info) => frame(out, SERVER, |w| info.write(w)),
            Self::PairShare(share) => frame(out, PAIR_SHARE, |w| w.bytes(&share)),
            Self::Paired(confirm) => frame(out, PAIRED, |w| w.bytes(&confirm)),
            Self::Challenge { nonce, proof } => frame(out, CHALLENGE, |w| {
                w.bytes(&nonce);
                w.bytes(&proof);
            }),
            Self::Data { offset, length } => frame(out, DATA, |w| {
                w.u64(offset);
                w.u64(length);
            }),
            Self::Error {
                code,
                attempts_left,
            } => frame(out, ERROR, |w| {
                w.u8(code.code());
                w.u8(attempts_left);
            }),
            Self::Packages(_) | Self::Files(_) => None,
        }
    }

    /// Whether a header's kind is a refusal, which carries no tag.
    pub fn is_error(kind: u8) -> bool {
        kind == ERROR
    }

    /// A reply from its header's kind and its body, without the tag.
    pub fn decode(kind: u8, body: &'a [u8]) -> Option<Self> {
        let mut c = Cursor(body);
        match kind {
            SERVER => ServerInfo::read(c).map(Self::Server),
            PAIR_SHARE => {
                let share = c.array()?;
                c.end(Self::PairShare(share))
            }
            PAIRED => {
                let confirm = c.array()?;
                c.end(Self::Paired(confirm))
            }
            CHALLENGE => {
                let (nonce, proof) = (c.array()?, c.array()?);
                c.end(Self::Challenge { nonce, proof })
            }
            PACKAGES => Page::decode(body, Package::read).map(Self::Packages),
            FILE_LIST => Page::decode(body, FileEntry::read).map(Self::Files),
            DATA => {
                let (offset, length) = (c.u64()?, c.u64()?);
                c.end(Self::Data { offset, length })
            }
            ERROR => {
                let (code, attempts_left) = (ErrorCode::from_code(c.u8()?), c.u8()?);
                c.end(Self::Error {
                    code,
                    attempts_left,
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
