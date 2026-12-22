//! Data types of the world renderer: the pack settings, the GPU-resident
//! models and their posed variants, chunk and culling records, and the
//! `.CAR` poser. Re-exported from `world`.

use std::rc::Rc;

use c2_core::model::{pose_car, Passes, PreparedModel};
use c2_formats::car::Car;
use c2_formats::model::Mesh;
use c2_vfs::Vfs;
use glam::Vec3;

use super::{corners, load_texture, TRANSPARENT_ALPHA};
use crate::gpu::{Blend, Gpu, LinearBuf, Lit, Texture, Vertex, TOP_H, TOP_W};

/// Pack settings that affect drawing (`C2RS/INFO.TXT`).
#[derive(Debug, Clone)]
pub struct DrawInfo {
    /// `AREA1`..: where its files are (`C2RS/AREAn/`).
    pub area: String,
    pub tile: usize,
    pub cols: usize,
    pub view: u32,
    /// Ground at full detail up to this many cells (`view` in older packs).
    pub detail: u32,
    pub object_view: u32,
    /// Terrain textures in the atlas (the pack's RSC no longer has them).
    pub terrain_count: usize,
    /// Hunt option "Trees as sprites": every object with a far sprite drawn
    /// as it, near ones too (performance, for dense standalones).
    pub all_sprites: bool,
    /// Setting "Show shadows": a basic shadow under each animal.
    pub shadows: bool,
}

/// A model in GPU memory: solid faces first, then cut-out, then
/// transparent ones. `solid` and `opaque` (solid + cut-out) count vertices.
pub(super) struct Model {
    buf: LinearBuf<Vertex>,
    solid: usize,
    opaque: usize,
    total: usize,
    tex: Option<Texture>,
}

impl Model {
    /// Rewrites the vertices for a new pose (same faces, same order).
    pub(super) fn repose(&mut self, p: &PreparedModel, pos: &[[f32; 3]], lights: &[[f32; 4]]) {
        let v = corners(p, Some(pos), lights);
        if v.len() == self.total {
            self.buf.write(&v);
        }
    }

    /// `passes`: from sorting `p`'s faces ([`PreparedModel::sort_by_pass`]).
    pub(super) fn new(
        p: &PreparedModel,
        passes: Passes,
        lights: &[[f32; 4]],
        tex: Option<Texture>,
    ) -> Option<Self> {
        let v = corners(p, None, lights);
        Some(Self {
            total: v.len(),
            buf: LinearBuf::from_slice(&v)?,
            solid: passes.solid * 3,
            opaque: passes.opaque * 3,
            tex,
        })
    }

    /// With every face cut out by the key: the sun and moon, which are added
    /// and have no flagged faces; the cut trims their texture's corners.
    pub(super) fn all_keyed(mut self) -> Self {
        self.solid = 0;
        self
    }

    pub(super) fn draw(&self, gpu: &mut Gpu, lit: Lit) {
        let Some(t) = &self.tex else { return };
        t.bind();
        gpu.draw_faces(&self.buf, lit, self.solid, self.opaque);
        if self.total > self.opaque {
            gpu.blend(Blend::Alpha);
            gpu.texenv(Some(TRANSPARENT_ALPHA));
            gpu.depth(false, false);
            gpu.draw(&self.buf, lit, self.opaque, self.total - self.opaque);
            gpu.blend(Blend::Cutout);
            gpu.texenv(None);
            gpu.depth(true, false);
        }
    }
}

/// An animated model whose vertices are rewritten every frame.
pub(super) struct Posed {
    /// Its faces sorted into `passes`.
    pub(super) prepared: PreparedModel,
    pub(super) passes: Passes,
    pub(super) tex: Option<Texture>,
}

impl Posed {
    pub(super) fn new(mesh: &Mesh, tex: Option<Texture>) -> Self {
        let mut prepared = PreparedModel::from_mesh(mesh);
        // The texture is on the GPU (from the .TX).
        prepared.texture_rgba = Vec::new();
        let passes = prepared.sort_by_pass();
        Self {
            prepared,
            passes,
            tex,
        }
    }
}

/// A `.CAR` drawn outside the herd (the ship, the water ring), with its own
/// buffers.
pub(super) struct Extra {
    car: Car,
    posed: Posed,
    bufs: Vec<Option<LinearBuf<Vertex>>>,
}

impl Extra {
    pub(super) fn load(vfs: &Vfs, car: &str, tex: &str) -> Option<Self> {
        let car = c2_formats::car::parse(&vfs.read(car).ok()?).ok()?;
        Some(Self {
            posed: Posed::new(&car.mesh, load_texture(vfs, tex)),
            car,
            bufs: Vec::new(),
        })
    }

    /// Animation 0 at `ms`, scaled, into buffer `slot`; then drawn.
    pub(super) fn draw(&mut self, gpu: &mut Gpu, slot: usize, ms: i32, scale: f32) {
        let Some(anim) = self.car.animations.first() else {
            return;
        };
        let Some(pos) = pose_car(anim, self.car.mesh.vertices.len(), ms.max(0) as u32) else {
            return;
        };
        let pos: Vec<[f32; 3]> = pos.iter().map(|p| p.map(|c| c * scale)).collect();
        let v = corners(&self.posed.prepared, Some(&pos), &[]);
        if self.bufs.len() <= slot {
            self.bufs.resize_with(slot + 1, || None);
        }
        let b = &mut self.bufs[slot];
        if b.as_ref().is_none_or(|b| b.cap() < v.len()) {
            *b = LinearBuf::new(v.len());
        }
        let (Some(b), Some(t)) = (b.as_mut(), &self.posed.tex) else {
            return;
        };
        b.write(&v);
        t.bind();
        let solid = self.posed.passes.solid * 3;
        gpu.draw_faces(b, Lit::Signed, solid, v.len());
    }
}

pub(super) struct Chunk {
    pub(super) ground: Option<LinearBuf<Vertex>>,
    /// Water quads by water type: (type, first, count).
    pub(super) water: Option<LinearBuf<Vertex>>,
    pub(super) water_ranges: Vec<(usize, usize, usize)>,
    pub(super) used: u32,
}

/// A chunk's extent, for culling: its lowest and highest point (ground,
/// water, the tops of its objects) and how far its objects reach past its
/// sides.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bounds {
    pub(super) lo: f32,
    pub(super) hi: f32,
    pub(super) out: f32,
}

/// The sides of the view, for culling chunks and animals: inward normals of
/// the left, right, bottom and top planes through the eye.
pub(super) struct Frustum {
    eye: Vec3,
    sides: [Vec3; 4],
}

impl Frustum {
    pub(super) fn new(eye: Vec3, fwd: Vec3, fovy: f32) -> Self {
        let fwd = fwd.normalize_or(Vec3::Z);
        let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = right.cross(fwd);
        // A little wider than the screen, so nothing at its edges pops.
        let tv = (fovy / 2.0).tan() * 1.15;
        let th = tv * TOP_W as f32 / TOP_H as f32;
        Self {
            eye,
            sides: [
                fwd * th + right,
                fwd * th - right,
                fwd * tv + up,
                fwd * tv - up,
            ],
        }
    }

    /// Whether any of the box `lo..hi` is inside every side.
    pub(super) fn sees(&self, lo: Vec3, hi: Vec3) -> bool {
        self.sides.iter().all(|n| {
            let c = Vec3::select(n.cmpge(Vec3::ZERO), hi, lo);
            n.dot(c - self.eye) >= 0.0
        })
    }
}

/// The `.CAR`s the animals and view models are posed from.
pub struct Poser<'a> {
    pub cars: &'a [Option<Rc<Car>>],
    pub weapon_cars: &'a [Option<Car>],
}
