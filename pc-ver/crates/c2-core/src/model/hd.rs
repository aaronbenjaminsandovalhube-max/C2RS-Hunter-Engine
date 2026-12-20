//! HD model skins in a [`PreparedModel`], and how a renderer fits them to a
//! device (HDTEX). A skin is a square picture of 512 or 1024 pixels
//! ([`c2_formats::hd_skin`]); a model without one keeps its 256x256 texture,
//! byte for byte as [`PreparedModel::from_mesh`] makes it.

use alloc::vec::Vec;

use c2_formats::hd_skin::{resample_square, HdSkin, HD_BUCKETS};
use c2_formats::model::Mesh;

use super::{PreparedFace, PreparedModel};

impl PreparedModel {
    /// [`PreparedModel::from_mesh`] with `skin` as the texture and its UVs on
    /// the faces. A skin that does not fit the mesh (see [`HdSkin::fits`])
    /// is ignored: the model is the 256x256 one.
    pub fn from_mesh_hd(mesh: &Mesh, skin: &HdSkin) -> Self {
        let base = Self::from_mesh(mesh);
        if !skin.fits(mesh.faces.len()) {
            return base;
        }
        let n = mesh.vertices.len() as i64;
        let faces = mesh
            .faces
            .iter()
            .zip(&skin.uvs)
            .filter(|(f, _)| f.v.iter().all(|&i| (0..n).contains(&i64::from(i))))
            .map(|(f, &uv)| PreparedFace {
                v: f.v.map(|i| i as u32),
                uv,
                flags: f.flags,
            })
            .collect();
        Self {
            faces,
            texture_rgba: skin.rgba.clone(),
            ..base
        }
    }

    /// The side of the square texture: 256 for a model of the games, 512 or
    /// 1024 for an HD skin; 0 for a model with no texture.
    pub fn texture_side(&self) -> usize {
        square_side(self.texture_rgba.len())
    }

    /// The texture at `side` (a bucket no larger than it is now) so a device
    /// that cannot hold the full size still draws the model. UVs are
    /// normalised, so they stay as they are.
    pub fn reduce_texture(&mut self, side: usize) {
        let now = self.texture_side();
        if side > 0 && side < now {
            self.texture_rgba = resample_square(&self.texture_rgba, now, now, side);
        }
    }
}

/// The side of a square RGBA8 picture of `bytes` bytes (0 when it is not one).
pub fn square_side(bytes: usize) -> usize {
    let px = bytes / 4;
    let mut side = 0;
    while (side + 1) * (side + 1) <= px {
        side += 1;
    }
    if side * side * 4 == bytes {
        side
    } else {
        0
    }
}

/// What a device can hold for model textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureLimits {
    /// Largest texture side (`max_texture_dimension_2d`).
    pub max_dimension: u32,
    /// Layers of one texture array (`max_texture_array_layers`).
    pub max_layers: u32,
    /// Bytes all model textures may take, mip levels included.
    pub budget_bytes: usize,
    /// Whether the textures get a mip chain (a third more memory).
    pub mips: bool,
}

/// The largest bucket a device takes, at least the 256 of the games.
fn top_bucket(max_dimension: u32) -> usize {
    HD_BUCKETS
        .iter()
        .copied()
        .rfind(|&b| b <= max_dimension as usize)
        .unwrap_or(HD_BUCKETS[0])
}

fn cost(side: usize, mips: bool) -> usize {
    let base = side * side * 4;
    if mips {
        base + base / 3
    } else {
        base
    }
}

/// Where each texture of `sides` is drawn: the side it has, or a smaller
/// bucket when the device cannot take it, and how many were reduced. The
/// sides are the buckets of [`HD_BUCKETS`] (or 0 for none).
///
/// A texture past `max_dimension` drops to the largest bucket that fits.
/// A bucket with more textures than `max_layers` sends the later ones one
/// bucket down. Past `budget_bytes` the last-listed of the largest textures
/// drop a bucket at a time until the rest fits or all are 256.
pub fn plan_texture_sides(sides: &[usize], limits: TextureLimits) -> (Vec<usize>, usize) {
    let top = top_bucket(limits.max_dimension);
    let mut plan: Vec<usize> = sides.iter().map(|&s| s.min(top)).collect();
    let step_down = |s: usize| {
        HD_BUCKETS
            .iter()
            .copied()
            .rfind(|&b| b < s)
            .unwrap_or(HD_BUCKETS[0])
    };
    for &bucket in HD_BUCKETS[1..].iter().rev() {
        let mut seen = 0u32;
        for s in plan.iter_mut().filter(|s| **s == bucket) {
            seen += 1;
            if seen > limits.max_layers {
                *s = step_down(*s);
            }
        }
    }
    let total = |plan: &[usize]| plan.iter().map(|&s| cost(s, limits.mips)).sum::<usize>();
    while total(&plan) > limits.budget_bytes {
        let largest = plan.iter().copied().max().unwrap_or(0);
        if largest <= HD_BUCKETS[0] {
            break;
        }
        if let Some(s) = plan.iter_mut().rfind(|s| **s == largest) {
            *s = step_down(*s);
        }
    }
    let reduced = plan.iter().zip(sides).filter(|(p, s)| p < s).count();
    (plan, reduced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use c2_formats::model::{Face, Vertex};

    fn limits() -> TextureLimits {
        TextureLimits {
            max_dimension: 8192,
            max_layers: 2048,
            budget_bytes: usize::MAX,
            mips: false,
        }
    }

    fn mesh(faces: usize) -> Mesh {
        let v = |x| Vertex {
            x,
            y: 0.0,
            z: 0.0,
            owner: 0,
            hide: 0,
        };
        let face = |bad| Face {
            v: [0, 1, if bad { 9 } else { 2 }],
            tu: [0, 255, 0],
            tv: [0, 0, 255],
            flags: 0,
            dmask: 0,
            distant: 0,
            next: 0,
            group: 0,
            reserved: [0; 12],
        };
        Mesh {
            vertices: vec![v(0.0), v(1.0), v(2.0)],
            faces: (0..faces).map(|i| face(i == 1)).collect(),
            texture: vec![0x7fff; 256 * 256],
        }
    }

    fn skin(side: usize, faces: usize) -> HdSkin {
        HdSkin {
            side,
            rgba: vec![200; side * side * 4],
            uvs: (0..faces)
                .map(|i| [[0.25, 0.5], [0.75, 0.5], [i as f32 / 8.0, 1.0]])
                .collect(),
        }
    }

    #[test]
    fn a_skin_is_the_texture_and_its_uvs_follow_the_kept_faces() {
        let m = mesh(3);
        let p = PreparedModel::from_mesh_hd(&m, &skin(1024, 3));
        assert_eq!(p.texture_side(), 1024);
        assert_eq!(p.texture_rgba.len(), 1024 * 1024 * 4);
        // Face 1 has a bad vertex index and is dropped; the others keep their own UVs.
        assert_eq!(p.faces.len(), 2);
        assert_eq!(p.faces[0].uv[2], [0.0, 1.0]);
        assert_eq!(p.faces[1].uv[2], [0.25, 1.0]);
        assert_eq!(p.positions, PreparedModel::from_mesh(&m).positions);
    }

    #[test]
    fn a_skin_that_does_not_fit_leaves_the_256_model() {
        let m = mesh(3);
        let base = PreparedModel::from_mesh(&m);
        assert_eq!(PreparedModel::from_mesh_hd(&m, &skin(512, 2)), base);
        assert_eq!(PreparedModel::from_mesh_hd(&m, &skin(256, 3)), base);
        assert_eq!(base.texture_side(), 256);
    }

    #[test]
    fn uvs_at_256_and_at_1024_address_the_same_place() {
        // A texel position t of 256 and its centre in a 1024 picture.
        let m = mesh(1);
        let base = PreparedModel::from_mesh(&m);
        let hd = PreparedModel::from_mesh_hd(&m, &skin(1024, 1));
        // The 256 model's UV of the second corner is 255/256; the same
        // normalised UV reads texel 1020 of 1024: the same relative spot.
        let u = base.faces[0].uv[1][0];
        assert_eq!(u * 1024.0, 1020.0);
        assert_eq!(hd.faces[0].uv[1][0], 0.75);
    }

    #[test]
    fn reducing_keeps_the_picture_and_never_enlarges() {
        let mut p = PreparedModel::from_mesh_hd(&mesh(1), &skin(1024, 1));
        p.reduce_texture(512);
        assert_eq!(p.texture_side(), 512);
        assert!(p.texture_rgba.iter().all(|&c| c == 200));
        p.reduce_texture(1024);
        assert_eq!(p.texture_side(), 512, "not enlarged");
    }

    #[test]
    fn square_side_reads_only_squares() {
        assert_eq!(square_side(256 * 256 * 4), 256);
        assert_eq!(square_side(0), 0);
        assert_eq!(square_side(10), 0);
        assert_eq!(square_side(5 * 5 * 4 + 4), 0);
    }

    #[test]
    fn nothing_over_a_limit_means_nothing_changes() {
        let sides = [256, 1024, 512, 256];
        assert_eq!(plan_texture_sides(&sides, limits()), (sides.to_vec(), 0));
    }

    #[test]
    fn a_small_device_takes_the_largest_bucket_it_has() {
        let l = TextureLimits {
            max_dimension: 600,
            ..limits()
        };
        assert_eq!(
            plan_texture_sides(&[1024, 512, 256], l),
            (vec![512, 512, 256], 1)
        );
        let tiny = TextureLimits {
            max_dimension: 128,
            ..limits()
        };
        assert_eq!(plan_texture_sides(&[1024], tiny).0, vec![256]);
    }

    #[test]
    fn a_full_bucket_sends_the_later_textures_down() {
        let l = TextureLimits {
            max_layers: 2,
            ..limits()
        };
        // Two 1024 fit; the third drops to 512, where one fits, so the next
        // 1024 and the 512 after it cascade.
        let (plan, reduced) = plan_texture_sides(&[1024, 1024, 1024, 1024, 512], l);
        assert_eq!(plan, vec![1024, 1024, 512, 512, 256]);
        assert_eq!(reduced, 3);
    }

    #[test]
    fn the_memory_budget_reduces_the_last_of_the_largest_first() {
        let mb = 1 << 20;
        let l = TextureLimits {
            budget_bytes: 9 * mb,
            ..limits()
        };
        // 4 + 4 MiB of 1024s and 1 MiB of 512: 9 MiB fits as it is.
        assert_eq!(plan_texture_sides(&[1024, 1024, 512], l).1, 0);
        let l = TextureLimits {
            budget_bytes: 6 * mb,
            ..limits()
        };
        // The second 1024 drops to 512 (1 MiB): 4 + 1 + 1 = 6.
        let (plan, reduced) = plan_texture_sides(&[1024, 1024, 512], l);
        assert_eq!(plan, vec![1024, 512, 512]);
        assert_eq!(reduced, 1);
        // Nothing fits: everything ends at 256, never below.
        let none = TextureLimits {
            budget_bytes: 1,
            ..limits()
        };
        assert_eq!(plan_texture_sides(&[1024, 512], none).0, vec![256, 256]);
    }

    #[test]
    fn mips_count_against_the_budget() {
        let mb = 1 << 20;
        let l = TextureLimits {
            budget_bytes: 4 * mb,
            mips: true,
            ..limits()
        };
        assert_eq!(
            plan_texture_sides(&[1024], l).0,
            vec![512],
            "4 MiB + mips is over"
        );
    }
}
