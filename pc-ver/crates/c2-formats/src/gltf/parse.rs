//! The GLB container: a 12-byte header, then a JSON chunk and an optional
//! `BIN` chunk, each `length, type, data` padded to 4 bytes.

use super::{bad, short};
use crate::error::FormatError;
use crate::limits::MAX_GLB_BYTES;
use serde_json::Value;

const MAGIC: &[u8; 4] = b"glTF";
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

/// A parsed container: the JSON document and the `BIN` chunk, if any.
pub(crate) struct Glb<'a> {
    pub json: Value,
    pub bin: &'a [u8],
}

fn u32_at(data: &[u8], at: usize, ctx: &str) -> Result<u32, FormatError> {
    let end = at.checked_add(4).ok_or_else(|| short(at, ctx, 4))?;
    let b = data
        .get(at..end)
        .ok_or_else(|| short(at, ctx, end.saturating_sub(data.len())))?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub(crate) fn parse_glb(data: &[u8]) -> Result<Glb<'_>, FormatError> {
    if data.len() > MAX_GLB_BYTES {
        return Err(bad(0, "glb", "file is too large"));
    }
    if data.get(..4) != Some(MAGIC) {
        return Err(bad(
            0,
            "glb.magic",
            "not a binary glTF (.glb); external .gltf files are not supported",
        ));
    }
    let version = u32_at(data, 4, "glb.version")?;
    if version != 2 {
        return Err(bad(4, "glb.version", format!("version {version}, need 2")));
    }
    let total = u32_at(data, 8, "glb.length")? as usize;
    if total > data.len() {
        return Err(short(8, "glb.length", total - data.len()));
    }
    let data = &data[..total];
    let (mut pos, mut json, mut bin) = (12usize, None, None);
    while pos < data.len() {
        let len = u32_at(data, pos, "glb.chunk.length")? as usize;
        let kind = u32_at(data, pos + 4, "glb.chunk.type")?;
        let start = pos + 8;
        let end = start
            .checked_add(len)
            .filter(|&e| e <= data.len())
            .ok_or_else(|| short(start, "glb.chunk", len.saturating_sub(data.len() - start)))?;
        let body = &data[start..end];
        match kind {
            CHUNK_JSON if json.is_none() => json = Some(body),
            CHUNK_BIN if bin.is_none() => bin = Some(body),
            // Unknown chunk types are skipped, as the format allows.
            _ => {}
        }
        // Chunks are padded to 4 bytes; a missing final pad is tolerated.
        pos = end.saturating_add((4 - len % 4) % 4);
    }
    let json = json.ok_or_else(|| bad(12, "glb.json", "no JSON chunk"))?;
    let json: Value = serde_json::from_slice(json)
        .map_err(|e| bad(12, "glb.json", format!("not valid JSON ({e})")))?;
    Ok(Glb {
        json,
        bin: bin.unwrap_or(&[]),
    })
}
