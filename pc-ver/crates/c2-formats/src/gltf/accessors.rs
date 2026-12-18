//! Typed reads of accessors from the `BIN` chunk. Every offset, stride and
//! count is checked against the chunk, and the count against a caller cap,
//! before anything is allocated.

use super::bad;
use crate::error::FormatError;
use serde_json::Value;

pub(crate) fn uint(v: &Value, key: &str) -> Option<usize> {
    v.get(key)?.as_u64().and_then(|n| usize::try_from(n).ok())
}

/// `doc[array][index]`, or an error naming the array.
pub(crate) fn item<'a>(
    doc: &'a Value,
    array: &str,
    index: usize,
) -> Result<&'a Value, FormatError> {
    doc.get(array)
        .and_then(Value::as_array)
        .and_then(|a| a.get(index))
        .ok_or_else(|| bad(0, array, format!("index {index} is out of range")))
}

/// Where an accessor's elements sit in the `BIN` chunk.
struct Layout {
    start: usize,
    stride: usize,
    count: usize,
    comp_type: usize,
}

const FLOAT: usize = 5126;
const COMP_BYTES: [(usize, usize); 3] = [(5121, 1), (5123, 2), (5125, 4)];

/// The byte range of a buffer view inside the `BIN` chunk (buffer 0 only,
/// no `uri`), as `(start, length, stride)`.
pub(crate) fn view_bytes(
    doc: &Value,
    bin: &[u8],
    view: usize,
) -> Result<(usize, usize, Option<usize>), FormatError> {
    let v = item(doc, "bufferViews", view)?;
    let buffer = uint(v, "buffer").unwrap_or(usize::MAX);
    let b = item(doc, "buffers", buffer)?;
    if buffer != 0 || b.get("uri").is_some() {
        return Err(bad(
            0,
            "buffer",
            "only the .glb's own binary chunk is supported (no external buffer files)",
        ));
    }
    let off = uint(v, "byteOffset").unwrap_or(0);
    let len = uint(v, "byteLength").ok_or_else(|| bad(0, "bufferView", "no byteLength"))?;
    let end = off.checked_add(len).filter(|&e| e <= bin.len());
    if end.is_none() {
        return Err(bad(0, "bufferView", "runs past the binary chunk"));
    }
    Ok((off, len, uint(v, "byteStride")))
}

fn layout(
    doc: &Value,
    bin: &[u8],
    index: usize,
    comps: usize,
    ctype_ok: &[usize],
    max_count: usize,
    what: &str,
) -> Result<Layout, FormatError> {
    let a = item(doc, "accessors", index)?;
    if a.get("sparse").is_some() {
        return Err(bad(0, what, "sparse accessors are not supported"));
    }
    if a.get("normalized").and_then(Value::as_bool) == Some(true) {
        return Err(bad(0, what, "normalized accessors are not supported"));
    }
    let comp_type = uint(a, "componentType").unwrap_or(0);
    if !ctype_ok.contains(&comp_type) {
        return Err(bad(
            0,
            what,
            format!("component type {comp_type} is not supported"),
        ));
    }
    let ty = a.get("type").and_then(Value::as_str).unwrap_or("");
    let expect = match comps {
        1 => "SCALAR",
        2 => "VEC2",
        _ => "VEC3",
    };
    if ty != expect {
        return Err(bad(0, what, format!("type {ty:?}, need {expect}")));
    }
    let count = uint(a, "count").ok_or_else(|| bad(0, what, "no count"))?;
    if count > max_count {
        return Err(bad(
            0,
            what,
            format!("{count} elements is past the {max_count} limit"),
        ));
    }
    let comp_size = if comp_type == FLOAT {
        4
    } else {
        COMP_BYTES
            .iter()
            .find(|c| c.0 == comp_type)
            .map_or(4, |c| c.1)
    };
    let elem = comp_size * comps;
    let view = uint(a, "bufferView").ok_or_else(|| bad(0, what, "no bufferView"))?;
    let (v_off, v_len, v_stride) = view_bytes(doc, bin, view)?;
    let stride = v_stride.unwrap_or(elem);
    if stride < elem || stride > 252 {
        return Err(bad(0, what, format!("byte stride {stride} is not valid")));
    }
    let a_off = uint(a, "byteOffset").unwrap_or(0);
    // The last element ends at a_off + (count - 1) * stride + elem, inside the view.
    let used = count
        .checked_sub(1)
        .and_then(|n| n.checked_mul(stride))
        .and_then(|n| n.checked_add(elem))
        .unwrap_or(0);
    if count > 0 && a_off.checked_add(used).is_none_or(|e| e > v_len) {
        return Err(bad(0, what, "accessor runs past its buffer view"));
    }
    Ok(Layout {
        start: v_off + a_off,
        stride,
        count,
        comp_type,
    })
}

/// `count * comps` floats (`FLOAT`, `comps` of 2 or 3), finite.
pub(crate) fn floats(
    doc: &Value,
    bin: &[u8],
    index: usize,
    comps: usize,
    max_count: usize,
    what: &str,
) -> Result<Vec<f32>, FormatError> {
    let l = layout(doc, bin, index, comps, &[FLOAT], max_count, what)?;
    let mut out = Vec::with_capacity(l.count * comps);
    for i in 0..l.count {
        for c in 0..comps {
            let at = l.start + i * l.stride + c * 4;
            let b = bin
                .get(at..at + 4)
                .ok_or_else(|| bad(at, what, "read past the binary chunk"))?;
            let f = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            if !f.is_finite() {
                return Err(bad(at, what, "not a finite number"));
            }
            out.push(f);
        }
    }
    Ok(out)
}

/// Scalar indices of 1, 2 or 4 bytes.
pub(crate) fn indices(
    doc: &Value,
    bin: &[u8],
    index: usize,
    max_count: usize,
) -> Result<Vec<u32>, FormatError> {
    let what = "primitive.indices";
    let l = layout(doc, bin, index, 1, &[5121, 5123, 5125], max_count, what)?;
    let size = COMP_BYTES
        .iter()
        .find(|c| c.0 == l.comp_type)
        .map_or(4, |c| c.1);
    let mut out = Vec::with_capacity(l.count);
    for i in 0..l.count {
        let at = l.start + i * l.stride;
        let b = bin
            .get(at..at + size)
            .ok_or_else(|| bad(at, what, "read past the binary chunk"))?;
        out.push(match size {
            1 => u32::from(b[0]),
            2 => u32::from(u16::from_le_bytes([b[0], b[1]])),
            _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        });
    }
    Ok(out)
}
