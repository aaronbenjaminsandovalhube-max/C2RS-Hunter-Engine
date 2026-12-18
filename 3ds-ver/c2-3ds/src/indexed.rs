//! An animal's model drawn by index: its pose is written once per distinct
//! corner each frame, and the GPU follows indices written at load.

use c2_core::model::{Corner, IndexedFaces, PreparedModel};

use crate::gpu::{Attr, IndexBuf, LinearBuf, Vertex};
use crate::world::corner_vertex;

pub struct Indexed {
    corners: Vec<Corner>,
    pub indices: IndexBuf,
    /// Each corner's texture coordinate and light, written at load, when
    /// the world was loaded with `perf_ab::split_animals()` on.
    attrs: Option<LinearBuf<Attr>>,
}

impl Indexed {
    /// `None` if the model has too many corners for the indices or linear
    /// memory is short: it is then drawn corner by corner.
    pub fn new(p: &PreparedModel) -> Option<Self> {
        let f = IndexedFaces::new(&p.faces)?;
        let attrs = if crate::perf_ab::split_animals() {
            let a: Vec<Attr> = f
                .corners
                .iter()
                .map(|c| {
                    let v = corner_vertex(&[], &[], c.v, c.uv);
                    Attr {
                        uv: v.uv,
                        lit: v.lit,
                    }
                })
                .collect();
            // Short of memory: drawn the usual way.
            LinearBuf::from_slice(&a).inspect(LinearBuf::flush)
        } else {
            None
        };
        Some(Self {
            indices: IndexBuf::new(&f.indices)?,
            corners: f.corners,
            attrs,
        })
    }

    pub fn vertex_count(&self) -> usize {
        self.corners.len()
    }

    /// The vertices the indices refer to, posed at `pos`. Unlit, as animals
    /// are.
    pub fn vertices<'a>(&'a self, pos: &'a [[f32; 3]]) -> impl Iterator<Item = Vertex> + 'a {
        self.corners
            .iter()
            .map(move |c| corner_vertex(pos, &[], c.v, c.uv))
    }

    /// The split buffers' static half, if the world was loaded with them.
    pub fn attrs(&self) -> Option<&LinearBuf<Attr>> {
        self.attrs.as_ref()
    }

    /// The positions the indices refer to, posed at `pos`: the per-frame
    /// half of [`vertices`](Self::vertices).
    pub fn positions<'a>(&'a self, pos: &'a [[f32; 3]]) -> impl Iterator<Item = [f32; 3]> + 'a {
        self.corners
            .iter()
            .map(move |c| pos.get(c.v as usize).copied().unwrap_or([0.0; 3]))
    }
}
