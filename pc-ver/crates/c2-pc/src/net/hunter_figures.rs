//! Remote hunters drawn as the game's own hunter model.
//!
//! The model is `HUNTER1.CAR` from the player's install, read when the hunt
//! loads and never copied anywhere. It is skinned at load by
//! [`c2_multiplayer::rig`] and posed from each hunter's figure clip. When
//! the file is missing, does not load or is not shaped like a person, no
//! figure is drawn and the caller keeps its small marker.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use c2_core::model::PreparedModel;
use c2_multiplayer::hunter::RemoteHunter;
use c2_multiplayer::rig::HunterRig;
use glam::Vec3;

use crate::area_view::find_file;
use crate::gpu::Gpu;
use crate::render::{Frustum, Globals, GpuModel, Instance, ModelRenderer};

/// Hunters farther than this (ground distance, world units) keep the marker.
const FIGURE_RANGE: f32 = 3000.0;
/// Object light, as the characters' (`RenderCharacterPost`).
const LIGHT: f32 = 210.0 / 255.0;

/// The skinned hunter model and what draws it.
pub struct HunterFigures {
    rig: HunterRig,
    prepared: PreparedModel,
    /// Built on the first frame that has hunters to draw.
    gpu: Option<GpuParts>,
    pose: Vec<[f32; 3]>,
    /// (player, reason) pairs already logged, so each is said once.
    noted: BTreeSet<(u8, &'static str)>,
}

struct GpuParts {
    renderer: ModelRenderer,
    /// One vertex buffer per hunter, since each has its own pose.
    models: BTreeMap<u8, GpuModel>,
}

impl HunterFigures {
    /// Reads `HUNTER1.CAR` from `huntdat`; `None` (with a log line) if it
    /// cannot be used.
    pub fn load(huntdat: &Path) -> Option<Self> {
        let Some(path) = find_file(huntdat, "HUNTER1.CAR") else {
            tracing::warn!(
                "hunter model: HUNTER1.CAR not found under {}, keeping the marker",
                huntdat.display()
            );
            return None;
        };
        tracing::info!("hunter model: reading {}", path.display());
        let car = match std::fs::read(&path)
            .map_err(anyhow::Error::from)
            .and_then(|d| Ok(c2_formats::car::parse(&d)?))
        {
            Ok(car) => car,
            Err(e) => {
                tracing::warn!("hunter model: {}: {e:#}", path.display());
                return None;
            }
        };
        let Some(rig) = HunterRig::from_mesh(&car.mesh) else {
            tracing::warn!("hunter model: not shaped like a person, keeping the marker");
            return None;
        };
        let prepared = PreparedModel::from_mesh(&car.mesh);
        Some(Self::new(rig, prepared))
    }

    fn new(rig: HunterRig, prepared: PreparedModel) -> Self {
        Self {
            rig,
            prepared,
            gpu: None,
            pose: Vec::new(),
            noted: BTreeSet::new(),
        }
    }

    /// Draws every hunter in range and sight that has a figure; returns the
    /// players it drew, so the caller leaves their markers out.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        hunters: &[RemoteHunter],
        eye: [f32; 3],
        frustum: &Frustum,
    ) -> Vec<u8> {
        let reach = self.rig.height();
        let mut drawn = Vec::new();
        let mut insts: Vec<(u8, [Instance; 1])> = Vec::new();
        let parts = self.gpu.get_or_insert_with(|| GpuParts {
            renderer: ModelRenderer::new(gpu, globals, &[self.prepared.texture_rgba.as_slice()]),
            models: BTreeMap::new(),
        });
        parts
            .models
            .retain(|p, _| hunters.iter().any(|h| h.player == *p));
        for h in hunters {
            let Some(figure) = h.figure else {
                if self.noted.insert((h.player, "no pose")) {
                    tracing::warn!(
                        "hunter model: player {} has no figure pose from the host, drawing the marker",
                        h.player
                    );
                }
                continue;
            };
            let [x, y, z] = h.pos;
            let (dx, dz) = (x - eye[0], z - eye[2]);
            if dx * dx + dz * dz > FIGURE_RANGE * FIGURE_RANGE {
                if self.noted.insert((h.player, "range")) {
                    tracing::info!(
                        "hunter model: player {} is {:.0} units away, beyond {FIGURE_RANGE}, drawing the marker",
                        h.player,
                        (dx * dx + dz * dz).sqrt()
                    );
                }
                continue;
            }
            self.noted.remove(&(h.player, "range"));
            // Counted as drawn once in range, so a turn of the camera does
            // not flash the marker.
            drawn.push(h.player);
            let r = Vec3::splat(reach);
            if !frustum.sees_box(Vec3::new(x, y, z) - r, Vec3::new(x, y, z) + r) {
                continue;
            }
            self.rig.pose_into(figure.clip, figure.time, &mut self.pose);
            let prepared = &self.prepared;
            let model = parts
                .models
                .entry(h.player)
                .or_insert_with(|| GpuModel::new(gpu, prepared, Vec::new()));
            model.set_pose(gpu, &self.pose);
            insts.push((
                h.player,
                [Instance {
                    dither: 0.0,
                    offset: h.pos,
                    turns: quarter_turns(h.alpha),
                    light: LIGHT,
                    layer: 0,
                }],
            ));
        }
        let batches: Vec<(&GpuModel, &[Instance])> = insts
            .iter()
            .filter_map(|(p, i)| Some((parts.models.get(p)?, i.as_slice())))
            .collect();
        if !batches.is_empty() {
            parts.renderer.draw(gpu, pass, globals, &batches);
        }
        drawn
    }
}

/// The renderer's rotation for a heading (`-alpha + pi/2`, in quarter
/// turns), as the characters'.
fn quarter_turns(alpha: f32) -> f32 {
    1.0 - alpha * 2.0 / std::f32::consts::PI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_install_keeps_the_marker() {
        let dir = std::env::temp_dir().join("c2-hunter-figures-missing");
        assert!(HunterFigures::load(&dir).is_none());
    }

    #[test]
    fn heading_zero_is_a_quarter_turn() {
        assert!((quarter_turns(0.0) - 1.0).abs() < 1e-6);
        assert!((quarter_turns(std::f32::consts::FRAC_PI_2)).abs() < 1e-6);
    }
}
