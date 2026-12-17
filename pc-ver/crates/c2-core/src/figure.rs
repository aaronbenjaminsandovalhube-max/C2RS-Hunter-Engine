//! Hunter figure baking, mesh-content gate, clip timing, and heading helpers.

use alloc::vec::Vec;
use core::fmt;

use c2_formats::car::Car;
use c2_formats::hfig::Hfig;
use c2_formats::model::Mesh;

use crate::model::{Passes, PreparedModel};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv_bytes(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

fn fnv_f32(h: u64, v: f32) -> u64 {
    let bits = if v == 0.0 {
        0.0f32.to_bits()
    } else {
        v.to_bits()
    };
    fnv_bytes(h, &bits.to_le_bytes())
}

/// Errors returned by [`check_mesh_gate`], [`bake_mesh`], and [`bake_figure`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FigureError {
    VertexCountMismatch { expected: u32, actual: usize },
    FaceCountMismatch { expected: u32, actual: usize },
    MeshHashMismatch { expected: u64, actual: u64 },
    InvalidFaceIndex { index: u32, face_count: usize },
}

impl fmt::Display for FigureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VertexCountMismatch { expected, actual } => {
                write!(
                    f,
                    "vertex count mismatch: expected {expected}, got {actual}"
                )
            }
            Self::FaceCountMismatch { expected, actual } => {
                write!(f, "face count mismatch: expected {expected}, got {actual}")
            }
            Self::MeshHashMismatch { expected, actual } => write!(
                f,
                "mesh content hash mismatch: expected {expected:#018x}, got {actual:#018x}"
            ),
            Self::InvalidFaceIndex { index, face_count } => write!(
                f,
                "uv remap face index {index} out of range (face count {face_count})"
            ),
        }
    }
}

/// A baked hunter figure ready for rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct BakedFigure {
    pub model: PreparedModel,
    pub passes: Passes,
    pub mesh: Mesh,
    pub mesh_hash: u64,
}

/// Computes the mesh-content FNV-1a hash over vertices and face topology/UVs/flags.
///
/// Texture texels, `.CAR` animations, sounds, header names, and trailing bytes
/// are excluded so compatible meshes (such as PC `HUNTER1.CAR` and mobile
/// `hunter1.3dn`) share the same gate hash.
pub fn mesh_content_hash(mesh: &Mesh) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    h = fnv_bytes(h, &(mesh.vertices.len() as u64).to_le_bytes());
    for v in &mesh.vertices {
        h = fnv_f32(h, v.x);
        h = fnv_f32(h, v.y);
        h = fnv_f32(h, v.z);
        h = fnv_bytes(h, &v.owner.to_le_bytes());
        h = fnv_bytes(h, &v.hide.to_le_bytes());
    }
    h = fnv_bytes(h, &(mesh.faces.len() as u64).to_le_bytes());
    for f in &mesh.faces {
        for idx in f.v {
            h = fnv_bytes(h, &idx.to_le_bytes());
        }
        for u in f.tu {
            h = fnv_bytes(h, &u.to_le_bytes());
        }
        for v in f.tv {
            h = fnv_bytes(h, &v.to_le_bytes());
        }
        h = fnv_bytes(h, &f.flags.to_le_bytes());
    }
    h
}

/// Verifies that `mesh` matches `hfig`'s vertex/face counts and mesh-content hash gate.
pub fn check_mesh_gate(mesh: &Mesh, hfig: &Hfig) -> Result<(), FigureError> {
    if mesh.vertices.len() != hfig.vertex_count as usize {
        return Err(FigureError::VertexCountMismatch {
            expected: hfig.vertex_count,
            actual: mesh.vertices.len(),
        });
    }
    if mesh.faces.len() != hfig.face_count as usize {
        return Err(FigureError::FaceCountMismatch {
            expected: hfig.face_count,
            actual: mesh.faces.len(),
        });
    }
    if hfig.mesh_hash != 0 {
        let actual = mesh_content_hash(mesh);
        if actual != hfig.mesh_hash {
            return Err(FigureError::MeshHashMismatch {
                expected: hfig.mesh_hash,
                actual,
            });
        }
    }
    Ok(())
}

/// Applies `hfig`'s UV remaps and optional texture to a base `mesh` after checking the gate.
pub fn bake_mesh(mesh: &Mesh, hfig: &Hfig) -> Result<Mesh, FigureError> {
    check_mesh_gate(mesh, hfig)?;
    let mut baked = mesh.clone();
    let face_count = baked.faces.len();
    for remap in &hfig.uv_remaps {
        let face = baked.faces.get_mut(remap.face_index as usize).ok_or(
            FigureError::InvalidFaceIndex {
                index: remap.face_index,
                face_count,
            },
        )?;
        face.tu = remap.tu;
        face.tv = remap.tv;
        if let Some(flags) = remap.flags {
            face.flags = flags;
        }
    }
    if !hfig.texture.is_empty() {
        baked.texture = hfig.texture.clone();
    }
    Ok(baked)
}

/// Bakes a hunter figure from a base [`Car`] and [`Hfig`] skin map into a render-ready [`PreparedModel`].
pub fn bake_figure(car: &Car, hfig: &Hfig) -> Result<BakedFigure, FigureError> {
    let mesh_hash = mesh_content_hash(&car.mesh);
    let mesh = bake_mesh(&car.mesh, hfig)?;
    let mut model = PreparedModel::from_mesh(&mesh);
    let passes = model.sort_by_pass();
    Ok(BakedFigure {
        model,
        passes,
        mesh,
        mesh_hash,
    })
}

/// `.CAR` clip timing factor `frames / (frames - 1)`.
///
/// `.CAR` playback computes clip duration as `frames * 1000 / kps`, whereas
/// keyframe interpolation spans `frames - 1` intervals. Scaling `fps` by
/// `frames / (frames - 1)` keeps the resulting `.CAR` duration aligned with
/// `(frames - 1) / fps`.
pub fn clip_timing_scale(frames: usize) -> f32 {
    if frames > 1 {
        frames as f32 / (frames - 1) as f32
    } else {
        1.0
    }
}

/// Converts a source clip rate `fps` to `.CAR` `kps` using `frames / (frames - 1)`.
pub fn adjusted_kps(fps: f32, frames: usize) -> i32 {
    if fps <= 0.0 || !fps.is_finite() {
        return 0;
    }
    let scaled = fps * clip_timing_scale(frames);
    (libm::roundf(scaled) as i32).max(1)
}

/// Real-world span of `frames` keyframes at `fps` in milliseconds: `(frames - 1) * 1000 / fps`.
pub fn clip_span_ms(frames: usize, fps: f32) -> u32 {
    if frames <= 1 || fps <= 0.0 || !fps.is_finite() {
        return 0;
    }
    libm::roundf(((frames - 1) as f32) * 1000.0 / fps) as u32
}

/// Converts a shared yaw in degrees to a creature heading in radians (`yaw.to_radians()`).
pub fn creature_alpha(yaw: f64) -> f32 {
    yaw.to_radians() as f32
}

/// Builds a copy of `car` with its mesh replaced by `bake_mesh(&car.mesh, hfig)`.
pub fn bake_car(car: &Car, hfig: &Hfig) -> Result<Car, FigureError> {
    let mesh = bake_mesh(&car.mesh, hfig)?;
    Ok(Car {
        name_raw: car.name_raw,
        mesh,
        animations: car.animations.clone(),
        sounds: car.sounds.clone(),
        anim_sounds: car.anim_sounds,
        trailing: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use c2_formats::car::{Animation, Sound, ANIFX_SLOTS};
    use c2_formats::hfig::{UvRemap, VERSION};
    use c2_formats::model::{face_flags, Face, Vertex};

    use crate::model::car_anim_duration_ms;

    fn sample_mesh() -> Mesh {
        Mesh {
            vertices: vec![
                Vertex {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    owner: 0,
                    hide: 0,
                },
                Vertex {
                    x: -1.0,
                    y: 0.0,
                    z: 1.0,
                    owner: 0,
                    hide: 0,
                },
                Vertex {
                    x: 0.0,
                    y: 4.0,
                    z: -2.0,
                    owner: 1,
                    hide: 0,
                },
            ],
            faces: vec![Face {
                v: [0, 1, 2],
                tu: [0, 64, 128],
                tv: [0, 64, 0],
                flags: 0,
                dmask: 0,
                distant: 0,
                next: 0,
                group: 0,
                reserved: [0; 12],
            }],
            texture: vec![0x1234; 4],
        }
    }

    fn sample_car(mesh: Mesh) -> Car {
        Car {
            name_raw: [0u8; 32],
            mesh,
            animations: Vec::new(),
            sounds: Vec::new(),
            anim_sounds: Some([-1; ANIFX_SLOTS]),
            trailing: Vec::new(),
        }
    }

    #[test]
    fn mesh_content_hash_ignores_animations_sounds_and_texture() {
        let m1 = sample_mesh();
        let mut m2 = m1.clone();
        m2.texture = vec![0x7fff; 16];

        let c1 = sample_car(m1);
        let mut c2 = sample_car(m2);
        c2.name_raw[..4].copy_from_slice(b"test");
        c2.animations.push(Animation {
            name_raw: [0u8; 32],
            kps: 15,
            frames: 2,
            data: vec![0; 18],
        });
        c2.sounds.push(Sound {
            name_raw: [0u8; 32],
            pcm: vec![1, 2, 3, 4],
        });
        c2.trailing = vec![9, 8, 7];

        assert_eq!(mesh_content_hash(&c1.mesh), mesh_content_hash(&c2.mesh));

        let mut m3 = c1.mesh.clone();
        m3.vertices[0].x += 0.5;
        assert_ne!(mesh_content_hash(&c1.mesh), mesh_content_hash(&m3));
    }

    #[test]
    fn bake_figure_applies_remaps_and_enforces_gate() {
        let car = sample_car(sample_mesh());
        let expected_hash = mesh_content_hash(&car.mesh);
        let hfig = Hfig {
            version: VERSION,
            name_raw: [0u8; 32],
            mesh_hash: expected_hash,
            vertex_count: 3,
            face_count: 1,
            uv_remaps: vec![UvRemap {
                face_index: 0,
                tu: [16, 32, 48],
                tv: [8, 16, 24],
                flags: Some(face_flags::OPACITY),
            }],
            texture: vec![0x03e0; 8],
        };

        let baked = bake_figure(&car, &hfig).expect("matching gate bakes");
        assert_eq!(baked.mesh_hash, expected_hash);
        assert_eq!(baked.mesh.faces[0].tu, [16, 32, 48]);
        assert_eq!(baked.mesh.faces[0].tv, [8, 16, 24]);
        assert_eq!(baked.mesh.faces[0].flags, face_flags::OPACITY);
        assert_eq!(baked.mesh.texture, vec![0x03e0; 8]);
        assert_eq!(baked.passes.solid, 0);
        assert_eq!(baked.passes.opaque, 1);

        let mut bad_hash = hfig.clone();
        bad_hash.mesh_hash ^= 1;
        assert!(matches!(
            bake_figure(&car, &bad_hash),
            Err(FigureError::MeshHashMismatch { .. })
        ));

        let mut bad_vcount = hfig.clone();
        bad_vcount.vertex_count = 475;
        assert!(matches!(
            bake_figure(&car, &bad_vcount),
            Err(FigureError::VertexCountMismatch {
                expected: 475,
                actual: 3
            })
        ));

        let mut bad_face = hfig;
        bad_face.uv_remaps[0].face_index = 9;
        assert!(matches!(
            bake_figure(&car, &bad_face),
            Err(FigureError::InvalidFaceIndex {
                index: 9,
                face_count: 1
            })
        ));
    }

    #[test]
    fn clip_timing_uses_frames_over_frames_minus_one() {
        assert!((clip_timing_scale(1) - 1.0).abs() < f32::EPSILON);
        assert!((clip_timing_scale(11) - 1.1).abs() < 1e-6);

        // 11 frames at 10 fps = 10 intervals = 1000 ms.
        // Adjusted kps = 10 * 11 / 10 = 11 -> car_anim_duration_ms = 11 * 1000 / 11 = 1000 ms.
        let kps = adjusted_kps(10.0, 11);
        assert_eq!(kps, 11);
        let anim = Animation {
            name_raw: [0u8; 32],
            kps,
            frames: 11,
            data: Vec::new(),
        };
        assert_eq!(car_anim_duration_ms(&anim), clip_span_ms(11, 10.0));
        assert_eq!(clip_span_ms(1, 10.0), 0);
        assert_eq!(adjusted_kps(0.0, 11), 0);
    }

    #[test]
    fn creature_alpha_matches_radians() {
        assert!((creature_alpha(0.0) - 0.0).abs() < 1e-6);
        assert!((creature_alpha(90.0) - core::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((creature_alpha(180.0) - core::f32::consts::PI).abs() < 1e-6);
        #[cfg(feature = "std")]
        for yaw in [0.0, 45.0, 90.0, 180.0, 270.0, -30.0] {
            assert_eq!(creature_alpha(yaw), crate::frame::creature_alpha(yaw));
        }
    }
}
