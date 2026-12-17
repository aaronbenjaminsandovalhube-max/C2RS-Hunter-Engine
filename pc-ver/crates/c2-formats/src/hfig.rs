//! Hunter figure skin-map format (`HFIG`, `skinmap_*.bin`).
//!
//! Stores a mesh-content gate (`mesh_hash`, `vertex_count`, `face_count`),
//! per-face UV (and optional face-flag) overrides, and an optional RGB555
//! replacement texture so a skin map can be applied to a base hunter `.CAR`
//! without redistributing the base model.

use crate::error::{FormatError, FormatErrorKind};
use crate::reader::{c_str, Reader, WriteLe};
use alloc::{format, string::String, vec::Vec};

/// File magic bytes (`"HFIG"`).
pub const MAGIC: [u8; 4] = *b"HFIG";

/// Current binary format version.
pub const VERSION: u16 = 1;

/// Per-face UV (and optional flag) override in a skin map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UvRemap {
    pub face_index: u32,
    pub tu: [i32; 3],
    pub tv: [i32; 3],
    pub flags: Option<u16>,
}

impl UvRemap {
    const ENCODED_SIZE: usize = 4 + 12 + 12 + 1 + 2;
}

/// Parsed hunter figure skin map (`skinmap_*.bin`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hfig {
    pub version: u16,
    pub name_raw: [u8; 32],
    /// Mesh-content FNV-1a hash gate (`0` = unpinned).
    pub mesh_hash: u64,
    pub vertex_count: u32,
    pub face_count: u32,
    pub uv_remaps: Vec<UvRemap>,
    /// Optional 256-wide RGB555 texture texels; empty keeps the base texture.
    pub texture: Vec<u16>,
}

impl Hfig {
    /// Returns the NUL-terminated skin-map name from [`Self::name_raw`].
    pub fn name(&self) -> String {
        c_str(&self.name_raw)
    }
}

fn read_u8(r: &mut Reader<'_>, ctx: &str) -> Result<u8, FormatError> {
    Ok(r.array::<1>(ctx)?[0])
}

fn read_u32(r: &mut Reader<'_>, ctx: &str) -> Result<u32, FormatError> {
    Ok(u32::from_le_bytes(r.array(ctx)?))
}

fn read_u64(r: &mut Reader<'_>, ctx: &str) -> Result<u64, FormatError> {
    Ok(u64::from_le_bytes(r.array(ctx)?))
}

fn read_i3(r: &mut Reader<'_>, ctx: &str) -> Result<[i32; 3], FormatError> {
    Ok([r.i32(ctx)?, r.i32(ctx)?, r.i32(ctx)?])
}

/// Parses an `HFIG` binary skin map.
pub fn parse(data: &[u8]) -> Result<Hfig, FormatError> {
    let mut r = Reader::new(data);
    let magic = r.array::<4>("hfig.magic")?;
    if magic != MAGIC {
        return Err(r.err(
            "hfig.magic",
            FormatErrorKind::Syntax("bad magic, expected HFIG".into()),
        ));
    }
    let version = r.u16("hfig.version")?;
    if version != VERSION {
        return Err(r.err(
            "hfig.version",
            FormatErrorKind::Syntax(format!("unsupported hfig version {version}")),
        ));
    }
    let name_raw = r.array("hfig.name")?;
    let mesh_hash = read_u64(&mut r, "hfig.mesh_hash")?;
    let vertex_count = read_u32(&mut r, "hfig.vertex_count")?;
    let face_count = read_u32(&mut r, "hfig.face_count")?;

    let remap_count = r.count_of(UvRemap::ENCODED_SIZE, "hfig.remap_count")?;
    let tex_len = r.count_of(2, "hfig.texture_len")?;

    let mut uv_remaps = Vec::with_capacity(remap_count);
    for _ in 0..remap_count {
        let face_index = read_u32(&mut r, "hfig.remap.face_index")?;
        let tu = read_i3(&mut r, "hfig.remap.tu")?;
        let tv = read_i3(&mut r, "hfig.remap.tv")?;
        let has_flags = read_u8(&mut r, "hfig.remap.has_flags")?;
        let raw_flags = r.u16("hfig.remap.flags")?;
        let flags = match has_flags {
            0 => None,
            1 => Some(raw_flags),
            other => {
                return Err(r.err(
                    "hfig.remap.has_flags",
                    FormatErrorKind::Syntax(format!("invalid flags presence tag {other}")),
                ));
            }
        };
        uv_remaps.push(UvRemap {
            face_index,
            tu,
            tv,
            flags,
        });
    }

    let texture = r.u16_vec(tex_len, "hfig.texture")?;
    r.finish("hfig.trailing")?;

    Ok(Hfig {
        version,
        name_raw,
        mesh_hash,
        vertex_count,
        face_count,
        uv_remaps,
        texture,
    })
}

/// Serializes an [`Hfig`] skin map into its little-endian binary representation.
pub fn write(hfig: &Hfig) -> Vec<u8> {
    let mut w = Vec::new();
    w.extend_from_slice(&MAGIC);
    w.extend_from_slice(&hfig.version.to_le_bytes());
    w.extend_from_slice(&hfig.name_raw);
    w.extend_from_slice(&hfig.mesh_hash.to_le_bytes());
    w.extend_from_slice(&hfig.vertex_count.to_le_bytes());
    w.extend_from_slice(&hfig.face_count.to_le_bytes());
    w.put_len(hfig.uv_remaps.len());
    w.put_len(hfig.texture.len());
    for remap in &hfig.uv_remaps {
        w.extend_from_slice(&remap.face_index.to_le_bytes());
        for u in remap.tu {
            w.put_i32(u);
        }
        for v in remap.tv {
            w.put_i32(v);
        }
        match remap.flags {
            Some(f) => {
                w.push(1);
                w.extend_from_slice(&f.to_le_bytes());
            }
            None => {
                w.push(0);
                w.extend_from_slice(&0u16.to_le_bytes());
            }
        }
    }
    w.put_u16s(&hfig.texture);
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn synthetic_hfig() -> Hfig {
        let mut name_raw = [0u8; 32];
        name_raw[..11].copy_from_slice(b"hunter_camo");
        Hfig {
            version: VERSION,
            name_raw,
            mesh_hash: 0x1234_5678_9abc_def0,
            vertex_count: 475,
            face_count: 800,
            uv_remaps: vec![
                UvRemap {
                    face_index: 0,
                    tu: [1, 2, 3],
                    tv: [4, 5, 6],
                    flags: Some(0x0005),
                },
                UvRemap {
                    face_index: 42,
                    tu: [10, 20, 30],
                    tv: [40, 50, 60],
                    flags: None,
                },
            ],
            texture: vec![0x7fff, 0x03e0, 0x001f, 0x7c00],
        }
    }

    #[test]
    fn round_trip_synthetic_fixture() {
        let fig = synthetic_hfig();
        let bytes = write(&fig);
        let parsed = parse(&bytes).expect("synthetic hfig parses");
        assert_eq!(parsed, fig);
        assert_eq!(parsed.name(), "hunter_camo");
    }

    #[test]
    fn empty_remaps_and_texture_round_trip() {
        let fig = Hfig {
            version: VERSION,
            name_raw: [0u8; 32],
            mesh_hash: 0,
            vertex_count: 4,
            face_count: 2,
            uv_remaps: Vec::new(),
            texture: Vec::new(),
        };
        let bytes = write(&fig);
        let parsed = parse(&bytes).expect("empty hfig parses");
        assert_eq!(parsed, fig);
        assert_eq!(parsed.name(), "");
    }

    #[test]
    fn rejects_bad_magic_and_version() {
        let mut bytes = write(&synthetic_hfig());
        bytes[0] = b'X';
        assert!(matches!(
            parse(&bytes).expect_err("bad magic").kind,
            FormatErrorKind::Syntax(_)
        ));

        let mut bytes = write(&synthetic_hfig());
        bytes[4..6].copy_from_slice(&99u16.to_le_bytes());
        assert!(matches!(
            parse(&bytes).expect_err("bad version").kind,
            FormatErrorKind::Syntax(_)
        ));
    }

    #[test]
    fn rejects_truncated_and_trailing_data() {
        let bytes = write(&synthetic_hfig());
        for cut in 0..bytes.len() {
            assert!(
                parse(&bytes[..cut]).is_err(),
                "truncated at {cut} should fail"
            );
        }

        let mut with_trailing = bytes;
        with_trailing.push(0);
        assert_eq!(
            parse(&with_trailing).expect_err("trailing").kind,
            FormatErrorKind::TrailingData(1)
        );
    }

    #[test]
    fn rejects_bad_counts_and_invalid_flag_tag() {
        let mut bytes = write(&synthetic_hfig());
        // Corrupt remap_count (offset: 4 + 2 + 32 + 8 + 4 + 4 = 54) to a huge value.
        bytes[54..58].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(matches!(
            parse(&bytes).expect_err("huge remap count").kind,
            FormatErrorKind::BadCount(_)
        ));

        let mut bytes = write(&synthetic_hfig());
        // First remap's has_flags byte is at header(62) + 4 + 12 + 12 = 90.
        bytes[90] = 2;
        assert!(matches!(
            parse(&bytes).expect_err("invalid flag tag").kind,
            FormatErrorKind::Syntax(_)
        ));
    }
}
