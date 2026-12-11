//! What identifies a console app's build, for updating it from the PC
//! launcher (`docs/LAN.md`, "App updates").
//!
//! Each console app holds a stamp, `C2RS-APP:<platform>:<version>;`, which
//! the launcher reads out of the app file it is about to put in an install.

/// This release. The console apps and the launcher are built from the same
/// version number.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const MARK: &[u8] = b"C2RS-APP:";
/// The longest version, in bytes.
pub const MAX_VERSION: usize = 16;

/// The 3DS app's stamp.
pub const STAMP_3DS: &str = concat!("C2RS-APP:3ds:", env!("CARGO_PKG_VERSION"), ";");
/// The Wii U app's stamp.
pub const STAMP_WIIU: &str = concat!("C2RS-APP:wiiu:", env!("CARGO_PKG_VERSION"), ";");

/// The kinds of app file an install can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppForm {
    /// A 3DS `.3dsx`, started from the Homebrew Launcher.
    Threedsx,
    /// A 3DS title installed from a `.cia`.
    Cia,
    /// A Wii U `.wuhb`, on the Wii U Menu.
    Wuhb,
    /// A Wii U `.rpx`, started from the Homebrew Launcher.
    Rpx,
}

impl AppForm {
    pub const ALL: [Self; 4] = [Self::Threedsx, Self::Cia, Self::Wuhb, Self::Rpx];

    /// The file's extension, which is also the package's `target`.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Threedsx => "3dsx",
            Self::Cia => "cia",
            Self::Wuhb => "wuhb",
            Self::Rpx => "rpx",
        }
    }

    /// The platform in the stamp of the app this form is made of.
    pub fn platform(self) -> &'static str {
        match self {
            Self::Threedsx | Self::Cia => "3ds",
            Self::Wuhb | Self::Rpx => "wiiu",
        }
    }

    /// What every file of this form starts with.
    pub fn magic(self) -> &'static [u8] {
        match self {
            Self::Threedsx => b"3DSX",
            // The header's own length, 0x2020.
            Self::Cia => &[0x20, 0x20, 0, 0],
            Self::Wuhb => b"WUHB",
            Self::Rpx => b"\x7fELF",
        }
    }
}

/// The version in the first stamp for `platform` in `data`.
pub fn find_stamp<'a>(data: &'a [u8], platform: &str) -> Option<&'a str> {
    let mut rest = data;
    loop {
        let at = rest.windows(MARK.len()).position(|w| w == MARK)?;
        rest = &rest[at + MARK.len()..];
        let version = rest
            .strip_prefix(platform.as_bytes())
            .and_then(|r| r.strip_prefix(b":"))
            .and_then(|r| {
                let end = r.iter().take(MAX_VERSION + 1).position(|&c| c == b';')?;
                core::str::from_utf8(&r[..end]).ok()
            })
            .filter(|v| parse_version(v).is_some());
        if version.is_some() {
            return version;
        }
    }
}

/// `major.minor.patch`, ignoring any `-suffix`.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    if text.len() > MAX_VERSION {
        return None;
    }
    let numbers = text.split(['-', '+']).next()?;
    let mut parts = numbers.split('.').map(|p| p.parse().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// The length of a `.cia` header that [`cia_tmd_offset`] reads.
pub const CIA_HEADER_LEN: usize = 0x20;
/// The length of a TMD's start that [`tmd_title_id`] reads.
pub const TMD_LEN: usize = 0x200 + 0x40 + 0x54;

/// Where a `.cia`'s title metadata starts, from the file's first bytes.
pub fn cia_tmd_offset(header: &[u8; CIA_HEADER_LEN]) -> Option<u64> {
    let word = |at: usize| {
        header
            .get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(|b| u64::from(u32::from_le_bytes(b)))
    };
    let (len, certificates, ticket) = (word(0)?, word(8)?, word(12)?);
    // Each section starts on a 64-byte boundary.
    let aligned = |n: u64| (n + 63) & !63;
    (len == 0x2020).then(|| aligned(len) + aligned(certificates) + aligned(ticket))
}

/// The title ID in a TMD.
pub fn tmd_title_id(tmd: &[u8]) -> Option<u64> {
    let kind = u32::from_be_bytes(tmd.get(..4)?.try_into().ok()?);
    // The signature and its padding, by its type.
    let signature = match kind {
        0x0001_0000 | 0x0001_0003 => 0x200 + 0x3c,
        0x0001_0001 | 0x0001_0004 => 0x100 + 0x3c,
        0x0001_0002 | 0x0001_0005 => 0x3c + 0x40,
        _ => return None,
    };
    let at = 4 + signature + 0x4c;
    Some(u64::from_be_bytes(tmd.get(at..at + 8)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_is_found_among_other_bytes() {
        let mut app = [0u8; 200];
        // The scanner's own mark, a stamp with no version, then a real one.
        app[3..12].copy_from_slice(MARK);
        app[20..33].copy_from_slice(b"C2RS-APP:3ds:");
        app[60..79].copy_from_slice(b"C2RS-APP:3ds:1.2.3;");
        assert_eq!(find_stamp(&app, "3ds"), Some("1.2.3"));
        assert_eq!(find_stamp(&app, "wiiu"), None);
        assert_eq!(find_stamp(b"C2RS-APP:3ds:1.2.3", "3ds"), None);
        assert_eq!(find_stamp(STAMP_3DS.as_bytes(), "3ds"), Some(APP_VERSION));
        assert_eq!(find_stamp(STAMP_WIIU.as_bytes(), "wiiu"), Some(APP_VERSION));
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        assert_eq!(parse_version("1.0.0-rc1"), Some((1, 0, 0)));
        for bad in ["", "1", "1.2", "1.2.3.4", "a.b.c", "1.2.-3"] {
            assert_eq!(parse_version(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_cia_says_which_title_it_is() {
        let mut header = [0u8; CIA_HEADER_LEN];
        header[..4].copy_from_slice(&0x2020u32.to_le_bytes());
        header[8..12].copy_from_slice(&0xa00u32.to_le_bytes());
        header[12..16].copy_from_slice(&0x350u32.to_le_bytes());
        assert_eq!(cia_tmd_offset(&header), Some(0x2040 + 0xa00 + 0x380));
        header[0] = 0;
        assert_eq!(cia_tmd_offset(&header), None);

        let mut tmd = [0u8; TMD_LEN];
        tmd[..4].copy_from_slice(&0x0001_0004u32.to_be_bytes());
        let at = 4 + 0x13c + 0x4c;
        tmd[at..at + 8].copy_from_slice(&0x0004_0000_0f12_3400u64.to_be_bytes());
        assert_eq!(tmd_title_id(&tmd), Some(0x0004_0000_0f12_3400));
        assert_eq!(tmd_title_id(&tmd[..at]), None);
        tmd[3] = 9;
        assert_eq!(tmd_title_id(&tmd), None);
    }
}
