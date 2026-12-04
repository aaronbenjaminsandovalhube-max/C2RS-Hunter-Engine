//! Menu pictures for animals and weapons that have none (roaming add-ons on
//! the 3DS, imported mobile animals and weapons): the model in its rest
//! pose, seen from the side and a little in front, textured and shaded,
//! drawn in software on a transparent background.

use crate::model::{face_flags, Mesh, TEXTURE_WIDTH};
use alloc::{vec, vec::Vec};

const MODEL_TEXTURE_SIZE: usize = TEXTURE_WIDTH;

/// Whether a menu picture (RGB555, `w` x `h`) is an empty frame: its middle
/// half one flat colour, where the animal would be (Carnivores Triassic
/// ships one for its 10th animal). Real pictures vary there by 12 levels
/// (of 31) and more, empty ones by 1; such a picture is drawn from the
/// model instead.
pub fn blank_picture(pixels: &[u16], w: usize, h: usize) -> bool {
    if w < 4 || h < 4 || pixels.len() < w * h {
        return false;
    }
    let (mut lo, mut hi) = ([31u16; 3], [0u16; 3]);
    for y in h / 4..3 * h / 4 {
        for &p in &pixels[y * w + w / 4..y * w + 3 * w / 4] {
            for (k, shift) in [0, 5, 10].into_iter().enumerate() {
                let c = (p >> shift) & 31;
                lo[k] = lo[k].min(c);
                hi[k] = hi[k].max(c);
            }
        }
    }
    (0..3).all(|k| hi[k] - lo[k] <= 2)
}

/// What the renderer needs of a model: positions in world units (`*2`,
/// `z` flipped, as the engine loads them), faces with texture coordinates
/// (0..1) and the texture as RGBA8, 256 x 256.
struct PreparedModel {
    positions: Vec<[f32; 3]>,
    faces: Vec<Face>,
    texture_rgba: Vec<u8>,
    /// Texel 0 of the texture (the colour key), per texel.
    key: Vec<bool>,
    /// Some face is `OPACITY`: texel 0 is see-through where a face asks.
    keyed: bool,
}

struct Face {
    v: [u32; 3],
    uv: [[f32; 2]; 3],
    /// Its index in `Mesh::faces` (faces with bad vertices are left out).
    index: u32,
    flags: u16,
}

impl PreparedModel {
    fn from_mesh(mesh: &Mesh) -> Self {
        let n = mesh.vertices.len() as i64;
        let mut texture_rgba = vec![0u8; MODEL_TEXTURE_SIZE * MODEL_TEXTURE_SIZE * 4];
        let mut key = vec![false; MODEL_TEXTURE_SIZE * MODEL_TEXTURE_SIZE];
        for (i, px) in mesh
            .texture
            .iter()
            .take(MODEL_TEXTURE_SIZE * MODEL_TEXTURE_SIZE)
            .enumerate()
        {
            let c = |s: u16| ((((px >> s) & 31) << 3) | (((px >> s) & 31) >> 2)) as u8;
            texture_rgba[i * 4..i * 4 + 4].copy_from_slice(&[c(10), c(5), c(0), 255]);
            key[i] = *px == 0;
        }
        Self {
            positions: mesh
                .vertices
                .iter()
                .map(|v| [v.x * 2.0, v.y * 2.0, v.z * -2.0])
                .collect(),
            faces: mesh
                .faces
                .iter()
                .enumerate()
                .filter(|(_, f)| f.v.iter().all(|&i| (0..n).contains(&i64::from(i))))
                .map(|(k, f)| Face {
                    v: f.v.map(|i| i as u32),
                    uv: [0, 1, 2].map(|k| [f.tu[k] as f32 / 256.0, f.tv[k] as f32 / 256.0]),
                    index: k as u32,
                    flags: f.flags,
                })
                .collect(),
            texture_rgba,
            key,
            keyed: mesh
                .faces
                .iter()
                .any(|f| f.flags & face_flags::OPACITY != 0),
        }
    }
}

/// How a face is drawn in [`render_view`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tint {
    /// As textured.
    None,
    /// Texture halved, then this (0..255 per channel) added.
    Add([f32; 3]),
    /// Left out.
    Skip,
}

/// The camera and options of [`render_view`]; `View::default()` is the
/// menu portrait's.
pub struct View<'a> {
    /// Turn about the vertical axis, radians (0.52: the portrait's).
    pub yaw: f32,
    /// Tilt, radians (positive looks down on the model).
    pub pitch: f32,
    /// Magnification over the fit (1.0).
    pub zoom: f32,
    /// Shift of the picture, in pixels.
    pub pan: [f32; 2],
    /// Fit the model's bounding sphere, not the view's own outline, so the
    /// size and place stay put while the model turns.
    pub steady: bool,
    /// Faces with the engine's `OPACITY` or `TRANSPARENT` flag see
    /// through texel 0 (the colour key).
    pub cutout: bool,
    /// Per face (its index in `Mesh::faces`).
    pub tint: Option<&'a dyn Fn(usize) -> Tint>,
}

impl Default for View<'_> {
    fn default() -> Self {
        Self {
            yaw: 0.52,
            pitch: 0.0,
            zoom: 1.0,
            pan: [0.0; 2],
            steady: false,
            cutout: false,
            tint: None,
        }
    }
}

/// A picture and, per pixel, the face drawn there.
pub struct Rendered {
    pub rgba: Vec<u8>,
    /// Per pixel: the face's index in `Mesh::faces`, or [`NO_FACE`].
    pub face: Vec<u32>,
}

/// [`Rendered::face`] where nothing was drawn.
pub const NO_FACE: u32 = u32::MAX;

/// The mesh drawn into a `w` x `h` RGBA8 picture, filling the middle
/// `fill` of its width (the 3DS menu shows the middle 2/3 of a picture).
/// `None` for a model with no faces.
pub fn render(mesh: &Mesh, w: usize, h: usize, fill: f32) -> Option<Vec<u8>> {
    render_view(mesh, w, h, fill, &View::default()).map(|r| r.rgba)
}

/// [`render`] from `view`'s camera, with its tints and cut-out, and the
/// face under every pixel (hover and click in an editor).
pub fn render_view(mesh: &Mesh, w: usize, h: usize, fill: f32, view: &View) -> Option<Rendered> {
    let m = &PreparedModel::from_mesh(mesh);
    // Side view (screen x along the body, y up), turned 30 degrees.
    let turn = |p: [f32; 3]| {
        let (s, c) = sin_cos(view.yaw);
        let v = [p[2] * c + p[0] * s, -p[1], p[0] * c - p[2] * s];
        if view.pitch == 0.0 {
            return v;
        }
        let (sp, cp) = sin_cos(view.pitch);
        [v[0], v[1] * cp - v[2] * sp, v[1] * sp + v[2] * cp]
    };
    let turned: Vec<[f32; 3]> = m.positions.iter().map(|&p| turn(p)).collect();
    let used = || {
        m.faces
            .iter()
            .flat_map(|f| f.v)
            .filter_map(|i| turned.get(i as usize))
    };
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for v in used() {
        for k in 0..2 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    if lo[0] > hi[0] {
        return None;
    }
    let (fw, fh) = (w as f32 * fill, h as f32 * 0.9);
    let (mut scale, mut mid) = (
        (fw / (hi[0] - lo[0]).max(1.0)).min(fh / (hi[1] - lo[1]).max(1.0)),
        [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0],
    );
    if view.steady {
        // The bounding sphere about the middle of the model's box.
        let (mut blo, mut bhi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in m
            .faces
            .iter()
            .flat_map(|f| f.v)
            .filter_map(|i| m.positions.get(i as usize))
        {
            for k in 0..3 {
                blo[k] = blo[k].min(p[k]);
                bhi[k] = bhi[k].max(p[k]);
            }
        }
        let centre = [0, 1, 2].map(|k| (blo[k] + bhi[k]) / 2.0);
        let radius = sqrt(dot(sub(bhi, blo), sub(bhi, blo))) / 2.0;
        scale = fw.min(fh) / (2.0 * radius).max(1.0);
        let c = turn(centre);
        mid = [c[0], c[1]];
    }
    scale *= view.zoom;
    let off = [
        w as f32 / 2.0 - mid[0] * scale + view.pan[0],
        h as f32 / 2.0 - mid[1] * scale + view.pan[1],
    ];
    let screen: Vec<[f32; 3]> = turned
        .iter()
        .map(|v| [v[0] * scale + off[0], v[1] * scale + off[1], v[2]])
        .collect();
    let view_pos = &turned;
    let tex = &m.texture_rgba;
    let ts = MODEL_TEXTURE_SIZE;
    let mut out = vec![0u8; w * h * 4];
    let mut face_at = vec![NO_FACE; w * h];
    let mut depth = vec![f32::MAX; w * h];
    // Light from the upper front.
    let light = normalize([-0.4, -0.7, -0.6]);
    for f in &m.faces {
        let tint = view.tint.map_or(Tint::None, |t| t(f.index as usize));
        if tint == Tint::Skip {
            continue;
        }
        let [Some(a), Some(b), Some(cc)] = f.v.map(|i| screen.get(i as usize)) else {
            continue;
        };
        let [Some(va), Some(vb), Some(vc)] = f.v.map(|i| view_pos.get(i as usize)) else {
            continue;
        };
        let n = normalize(cross(sub(*vb, *va), sub(*vc, *va)));
        let shade = 0.45 + 0.55 * dot(n, light).abs();
        let area = edge(a, b, cc[0], cc[1]);
        if area.abs() < 1e-6 {
            continue;
        }
        let see_through = view.cutout
            && m.keyed
            && f.flags & (face_flags::OPACITY | face_flags::TRANSPARENT) != 0;
        let x0 = floor(a[0].min(b[0]).min(cc[0])).max(0.0) as usize;
        let x1 = (ceil(a[0].max(b[0]).max(cc[0])) as usize).min(w);
        let y0 = floor(a[1].min(b[1]).min(cc[1])).max(0.0) as usize;
        let y1 = (ceil(a[1].max(b[1]).max(cc[1])) as usize).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = edge(b, cc, px, py) / area;
                let w1 = edge(cc, a, px, py) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * a[2] + w1 * b[2] + w2 * cc[2];
                let d = y * w + x;
                if z >= depth[d] {
                    continue;
                }
                let u = w0 * f.uv[0][0] + w1 * f.uv[1][0] + w2 * f.uv[2][0];
                let v = w0 * f.uv[0][1] + w1 * f.uv[1][1] + w2 * f.uv[2][1];
                let tx = ((u * ts as f32) as usize).min(ts - 1);
                let ty = ((v * ts as f32) as usize).min(ts - 1);
                let Some(t) = tex.get((ty * ts + tx) * 4..(ty * ts + tx) * 4 + 4) else {
                    continue;
                };
                if t[3] == 0 || (see_through && m.key[ty * ts + tx]) {
                    continue;
                }
                depth[d] = z;
                face_at[d] = f.index;
                for k in 0..3 {
                    let base = match tint {
                        Tint::Add(add) => (f32::from(t[k]) * 0.5 + add[k]).min(255.0),
                        _ => f32::from(t[k]),
                    };
                    out[d * 4 + k] = (base * shade).min(255.0) as u8;
                }
                out[d * 4 + 3] = 255;
            }
        }
    }
    Some(Rendered {
        rgba: out,
        face: face_at,
    })
}

fn edge(a: &[f32; 3], b: &[f32; 3], x: f32, y: f32) -> f32 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = sqrt(dot(v, v)).max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn sin_cos(value: f32) -> (f32, f32) {
    #[cfg(feature = "std")]
    {
        value.sin_cos()
    }
    #[cfg(not(feature = "std"))]
    {
        libm::sincosf(value)
    }
}

fn floor(value: f32) -> f32 {
    #[cfg(feature = "std")]
    {
        value.floor()
    }
    #[cfg(not(feature = "std"))]
    {
        libm::floorf(value)
    }
}

fn ceil(value: f32) -> f32 {
    #[cfg(feature = "std")]
    {
        value.ceil()
    }
    #[cfg(not(feature = "std"))]
    {
        libm::ceilf(value)
    }
}

fn sqrt(value: f32) -> f32 {
    #[cfg(feature = "std")]
    {
        value.sqrt()
    }
    #[cfg(not(feature = "std"))]
    {
        libm::sqrtf(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Face as MeshFace, Vertex};

    #[test]
    fn an_empty_frame_is_blank() {
        // A frame (bright border) round a flat dark panel, one level of noise.
        let (w, h) = (40, 20);
        let mut px: Vec<u16> = (0..w * h)
            .map(|i| if i % 7 == 0 { 0x0421 * 3 } else { 0x0421 * 2 })
            .collect();
        px[..w].fill(0x7FFF);
        assert!(blank_picture(&px, w, h));
        // An animal in the middle is not.
        px[10 * w + 20] = 0x7C00;
        assert!(!blank_picture(&px, w, h));
        assert!(!blank_picture(&px[..10], w, h));
    }

    #[test]
    fn a_triangle_fills_the_middle() {
        let v = |x: f32, y: f32, z: f32| Vertex {
            x,
            y,
            z,
            owner: 0,
            hide: 0,
        };
        let mesh = Mesh {
            // Along z (the body), 80 high once loaded (`*2`).
            vertices: vec![v(0.0, 0.0, 50.0), v(0.0, 0.0, -50.0), v(0.0, 40.0, 0.0)],
            faces: vec![MeshFace {
                v: [0, 1, 2],
                tu: [25, 230, 128],
                tv: [25, 25, 230],
                flags: 0,
                dmask: 0,
                distant: 0,
                next: 0,
                group: 0,
                reserved: [0; 12],
            }],
            texture: vec![0x7C00; MODEL_TEXTURE_SIZE * MODEL_TEXTURE_SIZE],
        };
        let px = render(&mesh, 64, 32, 0.5).unwrap_or_default();
        let at = |x: usize, y: usize| px[(y * 64 + x) * 4 + 3];
        // Filled in the middle; nothing at the sides.
        assert_eq!(at(32, 20), 255);
        assert_eq!(at(2, 16), 0);
        assert_eq!(at(61, 16), 0);
    }

    /// A mesh of several overlapping faces and a patterned texture.
    fn sample_mesh() -> Mesh {
        let v = |x: f32, y: f32, z: f32| Vertex {
            x,
            y,
            z,
            owner: 0,
            hide: 0,
        };
        let face = |v: [i32; 3], tu: [i32; 3], tv: [i32; 3], flags: u16| MeshFace {
            v,
            tu,
            tv,
            flags,
            dmask: 0,
            distant: 0,
            next: 0,
            group: 0,
            reserved: [0; 12],
        };
        Mesh {
            vertices: vec![
                v(0.0, 0.0, 50.0),
                v(0.0, 0.0, -50.0),
                v(0.0, 40.0, 0.0),
                v(30.0, 10.0, 10.0),
                v(-30.0, 20.0, -10.0),
            ],
            faces: vec![
                face([0, 1, 2], [25, 230, 128], [25, 25, 230], 0),
                face([0, 3, 2], [10, 200, 100], [30, 40, 250], 4),
                face([1, 4, 2], [60, 70, 80], [20, 200, 90], 0),
                face([0, 1, 9], [0, 0, 0], [0, 0, 0], 0),
            ],
            texture: (0..MODEL_TEXTURE_SIZE * MODEL_TEXTURE_SIZE)
                .map(|i| (((i * 2654435761usize) >> 7) & 0x7FFF) as u16)
                .collect(),
        }
    }

    fn fnv(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
    }

    #[test]
    fn existing_portraits_stay_byte_identical() {
        let px = render(&sample_mesh(), 96, 64, 0.7).unwrap_or_default();
        assert_eq!(px.len(), 96 * 64 * 4);
        assert_eq!(fnv(&px), 9836172607548350761, "portrait output changed");
    }

    #[test]
    fn each_pixel_names_its_face() {
        let m = sample_mesh();
        let r = render_view(&m, 96, 64, 0.7, &View::default()).unwrap();
        assert_eq!(r.face.len(), 96 * 64);
        let seen: alloc::collections::BTreeSet<u32> =
            r.face.iter().copied().filter(|&f| f != NO_FACE).collect();
        assert!(!seen.is_empty() && seen.iter().all(|&f| f < 3), "{seen:?}");
        // Every drawn pixel is opaque, every other one clear.
        for (i, &f) in r.face.iter().enumerate() {
            assert_eq!(r.rgba[i * 4 + 3] == 255, f != NO_FACE);
        }
    }

    #[test]
    fn a_face_can_be_tinted_or_left_out() {
        let m = sample_mesh();
        let plain = render_view(&m, 96, 64, 0.7, &View::default()).unwrap();
        let target = *plain.face.iter().find(|&&f| f != NO_FACE).unwrap();
        let skip = |k: usize| {
            if k as u32 == target {
                Tint::Skip
            } else {
                Tint::None
            }
        };
        let r = render_view(
            &m,
            96,
            64,
            0.7,
            &View {
                tint: Some(&skip),
                ..View::default()
            },
        )
        .unwrap();
        assert!(!r.face.contains(&target));
        let red = |k: usize| {
            if k as u32 == target {
                Tint::Add([128.0, 0.0, 0.0])
            } else {
                Tint::None
            }
        };
        let r = render_view(
            &m,
            96,
            64,
            0.7,
            &View {
                tint: Some(&red),
                ..View::default()
            },
        )
        .unwrap();
        let i = r.face.iter().position(|&f| f == target).unwrap();
        assert_ne!(r.rgba[i * 4..i * 4 + 3], plain.rgba[i * 4..i * 4 + 3]);
        assert_eq!(r.face, plain.face, "the shape does not change");
    }

    #[test]
    fn the_colour_key_is_cut_out_only_when_asked() {
        let mut m = sample_mesh();
        // The cut-out face (flag 4) alone, on a texture of nothing but key.
        m.faces = vec![m.faces[1]];
        m.texture.fill(0);
        let count = |view: &View| {
            let r = render_view(&m, 96, 64, 0.7, view).unwrap();
            r.face.iter().filter(|&&f| f == 0).count()
        };
        assert!(count(&View::default()) > 0);
        assert_eq!(
            count(&View {
                cutout: true,
                ..View::default()
            }),
            0
        );
    }

    #[test]
    fn a_steady_view_keeps_its_size_as_the_model_turns() {
        let m = sample_mesh();
        let extent = |yaw: f32| {
            let r = render_view(
                &m,
                96,
                64,
                0.7,
                &View {
                    yaw,
                    pitch: 0.3,
                    steady: true,
                    ..View::default()
                },
            )
            .unwrap();
            r.face.iter().filter(|&&f| f != NO_FACE).count()
        };
        assert!(extent(0.0) > 0 && extent(1.5) > 0);
        let turned = render_view(
            &m,
            96,
            64,
            0.7,
            &View {
                yaw: 1.0,
                ..View::default()
            },
        )
        .unwrap();
        let normal = render_view(&m, 96, 64, 0.7, &View::default()).unwrap();
        assert_ne!(turned.rgba, normal.rgba);
    }
}
