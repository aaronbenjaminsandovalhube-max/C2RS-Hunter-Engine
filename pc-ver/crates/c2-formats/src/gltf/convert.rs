//! A parsed `.glb` into a [`Car`]: node transforms applied, `z` flipped,
//! primitives merged into one mesh, the base-colour PNG resampled to the
//! `.CAR` texture.

use super::accessors::{floats, indices, item, uint, view_bytes};
use super::bad;
use super::image::decode_png;
use super::parse::parse_glb;
use crate::car::{Car, ANIFX_SLOTS};
use crate::error::FormatError;
use crate::hd_skin::{bucket_side, resample_square, HdSkin};
use crate::limits::{MAX_GLTF_FACES, MAX_GLTF_VERTICES};
use crate::mobile::car_texture;
use crate::model::{Face, Mesh, Vertex, TEXTURE_WIDTH};
use serde_json::Value;

/// Conversion settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Multiplier from glTF metres to model units, applied before the `z` flip.
    pub scale: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self { scale: 1.0 }
    }
}

type Mat = [f32; 16];

const IDENTITY: Mat = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];
const MAX_NODES: usize = 10_000;
const MAX_DEPTH: usize = 64;

/// Column-major `a * b`.
fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

fn nums<const N: usize>(v: Option<&Value>) -> Option<[f32; N]> {
    let a = v?.as_array()?;
    if a.len() != N {
        return None;
    }
    let mut o = [0.0; N];
    for (d, s) in o.iter_mut().zip(a) {
        *d = s.as_f64().filter(|f| f.is_finite())? as f32;
    }
    Some(o)
}

/// A node's local matrix: `matrix`, or translation * rotation * scale.
fn local(node: &Value) -> Result<Mat, FormatError> {
    let err = || bad(0, "node", "transform is not a list of finite numbers");
    if node.get("matrix").is_some() {
        return nums::<16>(node.get("matrix")).ok_or_else(err);
    }
    let t = match node.get("translation") {
        Some(_) => nums::<3>(node.get("translation")).ok_or_else(err)?,
        None => [0.0; 3],
    };
    let q = match node.get("rotation") {
        Some(_) => nums::<4>(node.get("rotation")).ok_or_else(err)?,
        None => [0.0, 0.0, 0.0, 1.0],
    };
    let s = match node.get("scale") {
        Some(_) => nums::<3>(node.get("scale")).ok_or_else(err)?,
        None => [1.0; 3],
    };
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let [x, y, z, w] = if n > 1e-6 {
        q.map(|c| c / n)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    #[rustfmt::skip]
    let m = [
        (1.0 - 2.0 * (y * y + z * z)) * s[0], (2.0 * (x * y + z * w)) * s[0], (2.0 * (x * z - y * w)) * s[0], 0.0,
        (2.0 * (x * y - z * w)) * s[1], (1.0 - 2.0 * (x * x + z * z)) * s[1], (2.0 * (y * z + x * w)) * s[1], 0.0,
        (2.0 * (x * z + y * w)) * s[2], (2.0 * (y * z - x * w)) * s[2], (1.0 - 2.0 * (x * x + y * y)) * s[2], 0.0,
        t[0], t[1], t[2], 1.0,
    ];
    Ok(m)
}

/// Every `(mesh index, world matrix)` of the default scene, depth first.
fn mesh_instances(doc: &Value) -> Result<Vec<(usize, Mat)>, FormatError> {
    let nodes = doc
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| bad(0, "nodes", "the file has no nodes"))?;
    let roots: Vec<usize> = match doc.get("scenes").and_then(Value::as_array) {
        Some(scenes) if !scenes.is_empty() => {
            let s = item(doc, "scenes", uint(doc, "scene").unwrap_or(0))?;
            s.get("nodes")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|n| n.as_u64())
                        .map(|n| n as usize)
                        .collect()
                })
                .unwrap_or_default()
        }
        _ => {
            let mut child = vec![false; nodes.len()];
            for n in nodes {
                for c in n
                    .get("children")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(f) = c.as_u64().and_then(|c| child.get_mut(c as usize)) {
                        *f = true;
                    }
                }
            }
            (0..nodes.len()).filter(|&i| !child[i]).collect()
        }
    };
    let mut out = Vec::new();
    let mut stack: Vec<(usize, Mat, usize)> =
        roots.iter().rev().map(|&r| (r, IDENTITY, 0)).collect();
    let mut visited = 0usize;
    while let Some((i, parent, depth)) = stack.pop() {
        visited += 1;
        if visited > MAX_NODES || depth > MAX_DEPTH {
            return Err(bad(0, "nodes", "the node tree is too large or deep"));
        }
        let node = item(doc, "nodes", i)?;
        let world = mul(&parent, &local(node)?);
        if let Some(m) = uint(node, "mesh") {
            out.push((m, world));
        }
        for c in node
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .rev()
        {
            let c = c.as_u64().and_then(|c| usize::try_from(c).ok());
            stack.push((
                c.ok_or_else(|| bad(0, "node.children", "bad child index"))?,
                world,
                depth + 1,
            ));
        }
    }
    Ok(out)
}

/// The embedded PNG a primitive's material uses, as `(image index, bytes)`.
fn primitive_image(doc: &Value, bin: &[u8], prim: &Value) -> Result<usize, FormatError> {
    let mat = uint(prim, "material").ok_or_else(|| {
        bad(
            0,
            "primitive.material",
            "a primitive has no material, so no texture",
        )
    })?;
    let tex = item(doc, "materials", mat)?
        .get("pbrMetallicRoughness")
        .and_then(|p| p.get("baseColorTexture"))
        .ok_or_else(|| bad(0, "material", "no base-colour texture"))?;
    if uint(tex, "texCoord").unwrap_or(0) != 0 {
        return Err(bad(0, "material", "only TEXCOORD_0 is supported"));
    }
    let t = item(doc, "textures", uint(tex, "index").unwrap_or(usize::MAX))?;
    let src = uint(t, "source").ok_or_else(|| {
        bad(
            0,
            "texture",
            "no image source (KTX2, Basis and other extensions are not supported)",
        )
    })?;
    let img = item(doc, "images", src)?;
    if img.get("uri").is_some() {
        return Err(bad(
            0,
            "image",
            "external or data-URI images are not supported; embed a PNG",
        ));
    }
    if img
        .get("mimeType")
        .and_then(Value::as_str)
        .is_some_and(|m| m != "image/png")
    {
        return Err(bad(0, "image", "only image/png textures are supported"));
    }
    let view = uint(img, "bufferView").ok_or_else(|| bad(0, "image", "no bufferView"))?;
    view_bytes(doc, bin, view)?;
    Ok(src)
}

/// Converts a `.glb` into a [`Car`] with no animations. The texture is the
/// `.CAR`'s 256 columns, whatever the PNG's size.
pub fn car_from_glb(data: &[u8], opts: &Options) -> Result<Car, FormatError> {
    car_from_glb_hd(data, opts).map(|(car, _)| car)
}

/// [`car_from_glb`], and the PNG kept at its own size (reduced to 1024 at
/// most) as an [`HdSkin`] when it is larger than 256 either way. The car is
/// the same as [`car_from_glb`]'s, byte for byte; the skin is what the PC and
/// Android renderer draws instead of its 256-wide texture, for the models
/// `c2-pc` reads through its `model_file` (VR and the cooker read none).
pub fn car_from_glb_hd(data: &[u8], opts: &Options) -> Result<(Car, Option<HdSkin>), FormatError> {
    let glb = parse_glb(data)?;
    let (doc, bin) = (&glb.json, glb.bin);
    if let Some(req) = doc.get("extensionsRequired").and_then(Value::as_array) {
        if let Some(name) = req.first() {
            return Err(bad(
                0,
                "extensionsRequired",
                format!("extension {name} is not supported"),
            ));
        }
    }
    if !opts.scale.is_finite() || opts.scale == 0.0 {
        return Err(bad(0, "options.scale", "scale must be finite and not zero"));
    }
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    let mut image: Option<usize> = None;
    for (mesh_i, m) in mesh_instances(doc)? {
        let mesh = item(doc, "meshes", mesh_i)?;
        let prims = mesh.get("primitives").and_then(Value::as_array);
        for prim in prims.into_iter().flatten() {
            if uint(prim, "mode").unwrap_or(4) != 4 {
                return Err(bad(
                    0,
                    "primitive.mode",
                    "only triangle lists are supported",
                ));
            }
            let attrs = prim.get("attributes");
            let attr = |n: &str| attrs.and_then(|a| uint(a, n));
            let pos_i = attr("POSITION").ok_or_else(|| bad(0, "primitive", "no POSITION"))?;
            let uv_i = attr("TEXCOORD_0").ok_or_else(|| bad(0, "primitive", "no TEXCOORD_0"))?;
            let room = MAX_GLTF_VERTICES - vertices.len();
            let pos = floats(doc, bin, pos_i, 3, room, "primitive.POSITION")?;
            let uv = floats(doc, bin, uv_i, 2, room, "primitive.TEXCOORD_0")?;
            let n = pos.len() / 3;
            if uv.len() / 2 != n {
                return Err(bad(0, "primitive", "POSITION and TEXCOORD_0 counts differ"));
            }
            let img = primitive_image(doc, bin, prim)?;
            if *image.get_or_insert(img) != img {
                return Err(bad(
                    0,
                    "primitive",
                    "more than one texture is not supported",
                ));
            }
            let idx: Vec<u32> = match uint(prim, "indices") {
                Some(i) => indices(doc, bin, i, MAX_GLTF_FACES * 3)?,
                None => (0..n as u32).collect(),
            };
            if !idx.len().is_multiple_of(3) {
                return Err(bad(0, "primitive.indices", "count is not a multiple of 3"));
            }
            if tris.len() + idx.len() / 3 > MAX_GLTF_FACES {
                return Err(bad(0, "primitive", "the model has too many triangles"));
            }
            let base = vertices.len();
            for p in pos.as_chunks::<3>().0 {
                let (x, y, z) = (p[0], p[1], p[2]);
                let w = |r: usize| m[r] * x + m[4 + r] * y + m[8 + r] * z + m[12 + r];
                vertices.push(Vertex {
                    x: w(0) * opts.scale,
                    y: w(1) * opts.scale,
                    z: -(w(2) * opts.scale),
                    owner: 0,
                    hide: 0,
                });
            }
            uvs.extend(uv.as_chunks::<2>().0.iter().copied());
            for t in idx.as_chunks::<3>().0 {
                let mut f = [0usize; 3];
                for (d, &s) in f.iter_mut().zip(t) {
                    if s as usize >= n {
                        return Err(bad(
                            0,
                            "primitive.indices",
                            format!("index {s} is past {n} vertices"),
                        ));
                    }
                    *d = base + s as usize;
                }
                // The z flip mirrors the model; swapping two corners keeps front faces front.
                tris.push([f[0], f[2], f[1]]);
            }
        }
    }
    let image = image.ok_or_else(|| bad(0, "meshes", "the file has no triangles"))?;
    let img_json = item(doc, "images", image)?;
    let view = uint(img_json, "bufferView").unwrap_or(usize::MAX);
    let (off, len, _) = view_bytes(doc, bin, view)?;
    let rgba = decode_png(&bin[off..off + len])?;
    let texture = car_texture(&rgba)?;
    let rows = texture.len() / TEXTURE_WIDTH;
    let texel = |t: [f32; 2]| {
        let u = (t[0] * TEXTURE_WIDTH as f32)
            .floor()
            .clamp(0.0, (TEXTURE_WIDTH - 1) as f32);
        let v = (t[1] * rows as f32)
            .floor()
            .clamp(0.0, rows.saturating_sub(1) as f32);
        (u as i32, v as i32)
    };
    let faces = tris
        .iter()
        .map(|t| {
            let c = t.map(|i| texel(uvs[i]));
            Face {
                v: t.map(|i| i as i32),
                tu: c.map(|p| p.0),
                tv: c.map(|p| p.1),
                flags: 0,
                dmask: 0,
                distant: 0,
                next: 0,
                group: 0,
                reserved: [0; 12],
            }
        })
        .collect();
    let mut name_raw = [0u8; 32];
    for (d, s) in name_raw.iter_mut().zip(b"glTF model") {
        *d = *s;
    }
    let skin = (rgba.width.max(rgba.height) > TEXTURE_WIDTH).then(|| {
        let side = bucket_side(rgba.width, rgba.height);
        let mut pixels = resample_square(&rgba.pixels, rgba.width, rgba.height, side);
        // The faces are not cut out, so the picture's alpha is not read.
        for px in pixels.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let uv = |i: usize| uvs[i].map(|c| c.clamp(0.0, 1.0));
        HdSkin {
            side,
            rgba: pixels,
            uvs: tris.iter().map(|t| t.map(uv)).collect(),
        }
    });
    Ok((
        Car {
            name_raw,
            mesh: Mesh {
                vertices,
                faces,
                texture,
            },
            animations: Vec::new(),
            sounds: Vec::new(),
            anim_sounds: Some([-1; ANIFX_SLOTS]),
            trailing: Vec::new(),
        },
        skin,
    ))
}
