//! A model's face corners with the repeats removed, for indexed drawing: a
//! renderer that rewrites a posed model every frame writes each distinct
//! vertex once and draws the faces through indices that never change.

use alloc::{collections::BTreeMap, vec::Vec};

use super::PreparedFace;

/// What tells one drawn vertex from another. Position and light follow from
/// `v` whatever the pose; the texture coordinate is the corner's own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// Index into the model's positions.
    pub v: u32,
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndexedFaces {
    /// Each distinct corner once, in the order the faces first use them.
    pub corners: Vec<Corner>,
    /// Three per face, in face order, into `corners`: a face range (a draw
    /// pass) is the same range of faces here.
    pub indices: Vec<u16>,
}

impl IndexedFaces {
    /// `None` if there are more distinct corners than `u16` indices reach.
    pub fn new(faces: &[PreparedFace]) -> Option<Self> {
        let mut seen = BTreeMap::new();
        let mut corners = Vec::new();
        let mut indices = Vec::with_capacity(faces.len() * 3);
        for f in faces {
            for (v, uv) in f.v.into_iter().zip(f.uv) {
                // By bits, so only identical coordinates merge.
                let key = (v, uv.map(f32::to_bits));
                let i = match seen.get(&key) {
                    Some(&i) => i,
                    None => {
                        let i = u16::try_from(corners.len()).ok()?;
                        corners.push(Corner { v, uv });
                        seen.insert(key, i);
                        i
                    }
                };
                indices.push(i);
            }
        }
        Some(Self { corners, indices })
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    fn face(v: [u32; 3], uv: [[f32; 2]; 3]) -> PreparedFace {
        PreparedFace { v, uv, flags: 0 }
    }

    /// A corner as the bits that reach the GPU.
    fn bits(v: u32, uv: [f32; 2]) -> (u32, [u32; 2]) {
        (v, uv.map(f32::to_bits))
    }

    /// Following the indices gives back every face corner, in order.
    fn assert_expands(faces: &[PreparedFace], ix: &IndexedFaces) {
        let want: Vec<_> = faces
            .iter()
            .flat_map(|f| [0, 1, 2].map(|k| bits(f.v[k], f.uv[k])))
            .collect();
        let got: Vec<_> = ix
            .indices
            .iter()
            .map(|&i| ix.corners[usize::from(i)])
            .map(|c| bits(c.v, c.uv))
            .collect();
        assert_eq!(got, want);
    }

    #[test]
    fn shared_corners_are_stored_once() {
        let (a, b, c, d) = ([0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]);
        let faces = [
            face([0, 1, 2], [a, b, c]),
            face([0, 2, 3], [a, c, d]),
            // A texture seam: the same positions with other coordinates.
            face([0, 1, 2], [d, b, c]),
            // Only bit-identical coordinates merge.
            face([0, 1, 2], [[-0.0, 0.0], b, c]),
        ];
        let ix = IndexedFaces::new(&faces).unwrap();
        assert_expands(&faces, &ix);
        assert_eq!(ix.corners.len(), 6);
        assert_eq!(ix.indices, [0, 1, 2, 0, 2, 3, 4, 1, 2, 5, 1, 2]);
    }

    #[test]
    fn a_large_mixed_model_expands_exactly() {
        // As large as the biggest animals: vertices shared between faces,
        // some with several texture coordinates.
        let faces: Vec<_> = (0..1000u32)
            .map(|n| {
                let v = [0, 1, 2].map(|k| (n * 7 + k * 13) % 461);
                let uv = v.map(|v| [(v % 256) as f32 / 256.0, ((v + n / 300) % 3) as f32 / 256.0]);
                face(v, uv)
            })
            .collect();
        let ix = IndexedFaces::new(&faces).unwrap();
        assert_expands(&faces, &ix);
        assert!(ix.corners.len() < faces.len() * 3);
    }

    #[test]
    fn empty() {
        let ix = IndexedFaces::new(&[]).unwrap();
        assert!(ix.corners.is_empty() && ix.indices.is_empty());
    }

    #[test]
    fn too_many_corners_for_u16() {
        // Distinct corners only: three to a face.
        let distinct = |faces: u32| -> Vec<_> {
            (0..faces)
                .map(|n| face([n * 3, n * 3 + 1, n * 3 + 2], [[0.0; 2]; 3]))
                .collect()
        };
        // 65535 corners fit; 65538 do not.
        let most = distinct(21845);
        let ix = IndexedFaces::new(&most).unwrap();
        assert_eq!(ix.corners.len(), 65535);
        assert_expands(&most, &ix);
        assert_eq!(IndexedFaces::new(&distinct(21846)), None);
    }
}
