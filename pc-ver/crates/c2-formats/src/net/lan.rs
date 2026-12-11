//! The LAN transfer protocol: how a console or phone finds the PC launcher,
//! pairs with it and downloads a build (`docs/LAN.md`).
//!
//! Nothing here allocates or does I/O of its own, so the same code serves the
//! launcher, the `no_std` Wii U app, the 3DS and Android. [`Client`] drives a
//! connection over a [`Link`] the platform provides, in buffers the caller
//! owns; the launcher decodes [`Request`]s and encodes the replies.
//!
//! Everything read from the network is treated as hostile on both ends: a
//! client cannot tell the real launcher from another host that answered its
//! discovery, so file and folder names are checked here
//! ([`is_safe_path`], [`is_safe_name`]) before a client ever sees them.

mod client;
mod wire;

#[cfg(feature = "std")]
pub use client::StdLink;
pub use client::{Client, ClientError, Download, FileCheck, Link};
pub use wire::{
    decode_announce, encode_discover, is_discover, FileEntry, FileList, Package, PackageList,
    PageWriter, Reply, Request, ServerInfo,
};

/// The version of this transfer protocol, in every message's header. It is
/// separate from [`PROTOCOL_VERSION`](super::PROTOCOL_VERSION) (gameplay and
/// fingerprint rules) on purpose: an out-of-date console app has to be able
/// to talk to a newer launcher to receive the update.
pub const VERSION: u8 = 1;

/// The launcher's TCP port, which a manually entered address uses.
pub const PORT: u16 = 47_624;
/// The UDP port discovery datagrams are broadcast to.
pub const DISCOVERY_PORT: u16 = 47_625;

pub const MAGIC: [u8; 4] = *b"C2LN";
/// Magic, version, kind, body length (`u16`, little-endian).
pub const HEADER_LEN: usize = 8;
/// The longest request body; the launcher reads no more.
pub const MAX_REQUEST: usize = 128;
/// The longest reply, header included: the size of a client's message buffer.
pub const MAX_REPLY: usize = 4096;
/// A discovery datagram's length. It is padded so that it is no shorter than
/// the reply, which keeps the launcher useless for traffic amplification.
pub const DISCOVER_LEN: usize = 64;

pub const CODE_LEN: usize = 4;
pub const TOKEN_LEN: usize = 32;
pub const CLIENT_ID_LEN: usize = 16;
pub const PACKAGE_ID_LEN: usize = 8;

/// The longest device or launcher name, in bytes.
pub const MAX_NAME: usize = 32;
/// The longest install folder name, in bytes (the Wii U app's limit).
pub const MAX_FOLDER: usize = 63;
pub const MAX_TITLE: usize = 64;
pub const MAX_AREAS: usize = 1024;
pub const MAX_TARGET: usize = 8;
/// The longest file path within a build, in bytes.
pub const MAX_PATH: usize = 200;

/// What a paired device sends with every request. It is a secret: store it
/// with the device's settings and send it only to the launcher.
pub type Token = [u8; TOKEN_LEN];
/// A device's own random name for itself, made once and stored, so the
/// launcher can recognise it when its address changes.
pub type ClientId = [u8; CLIENT_ID_LEN];
pub type PackageId = [u8; PACKAGE_ID_LEN];

/// What a build is, which says where it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    /// A 3DS pack: one `.c2pk` file for `3ds/<folder>/`.
    N3dsPack,
    /// A Wii U install: the files of `wiiu/apps/<folder>/`, `INFO.TXT` last.
    WiiUInstall,
    /// An Android game: the files of the app's files folder (`game/`, with
    /// `balance.toml` and `offer-survival` if the build has them).
    AndroidGame,
    /// The app of a console install, to update it: one file, `<folder>.` and
    /// the package's `target` ([`AppForm`](super::app::AppForm)).
    ConsoleApp,
    /// A kind from a newer launcher; leave it alone.
    Other(u8),
}

impl PackageKind {
    pub fn code(self) -> u8 {
        match self {
            Self::N3dsPack => 1,
            Self::WiiUInstall => 2,
            Self::AndroidGame => 3,
            Self::ConsoleApp => 4,
            Self::Other(n) => n,
        }
    }

    pub fn from_code(n: u8) -> Self {
        match n {
            1 => Self::N3dsPack,
            2 => Self::WiiUInstall,
            3 => Self::AndroidGame,
            4 => Self::ConsoleApp,
            n => Self::Other(n),
        }
    }
}

/// Why the launcher refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// The launcher speaks another [`VERSION`].
    Version,
    Malformed,
    /// Not paired, or the pairing was removed: pair again.
    Unauthorized,
    /// Five wrong codes. Only the person at the launcher can lift it.
    Banned,
    /// No code is being shown: ask the person to start pairing.
    PairingClosed,
    /// The code was wrong; [`ClientError::Refused`] says how many tries are
    /// left.
    WrongCode,
    /// No such build or file (it was removed or renamed): list again.
    NotFound,
    /// The file is not the one that was listed (rebuilt since): list again.
    Changed,
    /// The launcher could not read the file.
    Failed,
    Other(u8),
}

impl ErrorCode {
    pub fn code(self) -> u8 {
        match self {
            Self::Version => 1,
            Self::Malformed => 2,
            Self::Unauthorized => 3,
            Self::Banned => 4,
            Self::PairingClosed => 5,
            Self::WrongCode => 6,
            Self::NotFound => 7,
            Self::Changed => 8,
            Self::Failed => 9,
            Self::Other(n) => n,
        }
    }

    pub fn from_code(n: u8) -> Self {
        match n {
            1 => Self::Version,
            2 => Self::Malformed,
            3 => Self::Unauthorized,
            4 => Self::Banned,
            5 => Self::PairingClosed,
            6 => Self::WrongCode,
            7 => Self::NotFound,
            8 => Self::Changed,
            9 => Self::Failed,
            n => Self::Other(n),
        }
    }
}

/// Whether `name` is one file or folder name that is safe to create on an SD
/// card (FAT) and on a PC: no separators, no `.` or `..`, no characters FAT
/// or Windows reserve, no trailing dot or space, no device name.
pub fn is_safe_name(name: &str) -> bool {
    const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
    let stem = name.split('.').next().unwrap_or("").trim_end().as_bytes();
    let numbered = stem.len() == 4
        && (stem[..3].eq_ignore_ascii_case(b"COM") || stem[..3].eq_ignore_ascii_case(b"LPT"))
        && stem[3].is_ascii_digit();
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
        && !numbered
        && !DEVICES
            .iter()
            .any(|d| stem.eq_ignore_ascii_case(d.as_bytes()))
}

/// Whether `path` is a safe `/`-separated relative path of at most
/// [`MAX_PATH`] bytes: every part passes [`is_safe_name`].
pub fn is_safe_path(path: &str) -> bool {
    path.len() <= MAX_PATH && path.split('/').all(is_safe_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_relative_paths_are_safe() {
        for good in [
            "INFO.TXT",
            "HUNTDAT/AREAS/AREA1.MAP",
            "triassic.c2pk",
            "My Pack (2).c2pk",
            "COMPASS.TGA",
        ] {
            assert!(is_safe_path(good), "{good:?}");
        }
        for bad in [
            "",
            "/etc/passwd",
            "../x",
            "a/../x",
            "a/./x",
            "a//x",
            "a/",
            "..",
            ".",
            "a\\..\\x",
            "C:/x",
            "sd:x",
            "a\0b",
            "a\nb",
            "x.",
            "x ",
            "CON",
            "nul.txt",
            "a/COM1",
            "lpt9.c2pk",
            "a*b",
        ] {
            assert!(!is_safe_path(bad), "{bad:?}");
        }
        assert!(!is_safe_path(&"a/".repeat(101)));
        assert!(!is_safe_name("a/b"));
    }

    #[test]
    fn codes_survive_the_trip() {
        for n in 0..=255u8 {
            assert_eq!(ErrorCode::from_code(n).code(), n);
            assert_eq!(PackageKind::from_code(n).code(), n);
        }
    }
}
