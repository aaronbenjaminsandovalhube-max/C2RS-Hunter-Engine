//! An animal's model drawn by index: its pose is written once per distinct
//! corner each frame, and the GPU follows indices written at load.

use c2_core::model::{Corner, IndexedFaces, PreparedModel};

use crate::gpu::{IndexBuf, Vertex};
use crate::world::corner_vertex;

pub struct Indexed {
    corners: Vec<Corner>,
    pub indices: IndexBuf,
}

impl Indexed {
    /// `None` if the model has too many corners for the indices or linear
    /// memory is short: it is then drawn corner by corner.
    pub fn new(p: &PreparedModel) -> Option<Self> {
        let f = IndexedFaces::new(&p.faces)?;
        Some(Self {
            indices: IndexBuf::new(&f.indices)?,
            corners: f.corners,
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
}
