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
use c2_multiplayer::hnet_proto::types::Ref;
use c2_multiplayer::hunter::RemoteHunter;
use c2_multiplayer::rig::HunterRig;
use glam::Vec3;

use super::held_weapons::{HeldAt, HeldWeapons};
use super::local_legs::{dither, legs_model, LegClock, BACK_NUDGE};
use crate::area_view::find_file;
use crate::gpu::Gpu;
use crate::render::{Frustum, Globals, GpuModel, Instance, ModelRenderer};

/// Hunters farther than this (ground distance, world units) keep the marker,
/// unless the view draws farther (see [`figure_range`]).
const MIN_FIGURE_RANGE: f32 = 3000.0;

/// How far a hunter is drawn as the model: at least [`MIN_FIGURE_RANGE`], and
/// as far as the view draws (`radius` cells), so a visible hunter is a model.
pub fn figure_range(view_radius_cells: u32) -> f32 {
    (view_radius_cells as f32 * c2_core::CELL).max(MIN_FIGURE_RANGE)
}
/// Object light, as the characters' (`RenderCharacterPost`).
const LIGHT: f32 = 210.0 / 255.0;

/// The skinned hunter model and what draws it.
pub struct HunterFigures {
    rig: HunterRig,
    /// Ground distance within which a hunter is the model.
    range: f32,
    prepared: PreparedModel,
    /// Built on the first frame that has hunters to draw.
    gpu: Option<GpuParts>,
    pose: Vec<[f32; 3]>,
    /// The weapon in each drawn hunter's hand, if the weapon models load.
    held: Option<HeldWeapons>,
    /// The local hunter's own legs, for looking down.
    legs: Option<LegParts>,
    /// (player, reason) pairs already logged, so each is said once.
    noted: BTreeSet<(u8, &'static str)>,
}

/// The leg faces of the model, and what draws them.
struct LegParts {
    prepared: PreparedModel,
    clock: LegClock,
    renderer: Option<ModelRenderer>,
    model: Option<GpuModel>,
}

impl LegParts {
    fn new(rig: &HunterRig, whole: &PreparedModel) -> Option<Self> {
        Some(Self {
            prepared: legs_model(whole, &rig.leg_vertices())?,
            clock: LegClock::default(),
            renderer: None,
            model: None,
        })
    }
}

struct GpuParts {
    renderer: ModelRenderer,
    /// One vertex buffer per hunter, since each has its own pose.
    models: BTreeMap<u8, GpuModel>,
}

impl HunterFigures {
    /// Reads the hunter model from `huntdat`: the file `_RES.TXT` gives the
    /// hunter (the AI 0 character; packs name it `MODELS\hunter.car`), else
    /// `HUNTER1.CAR`. `None` (with a log line) if it cannot be used.
    pub fn load(huntdat: &Path, res: &c2_formats::res_txt::ResData) -> Option<Self> {
        let (rig, prepared) = load_rig(huntdat, res)?;
        let legs = LegParts::new(&rig, &prepared);
        let mut figures = Self::new(rig, prepared);
        figures.legs = legs;
        figures.held = HeldWeapons::load(huntdat, &res.weapons);
        Some(figures)
    }

    /// Follows the view distance (see [`figure_range`]).
    pub fn set_range(&mut self, range: f32) {
        self.range = range;
    }

    fn new(rig: HunterRig, prepared: PreparedModel) -> Self {
        Self {
            rig,
            range: MIN_FIGURE_RANGE,
            prepared,
            gpu: None,
            pose: Vec::new(),
            held: None,
            legs: None,
            noted: BTreeSet::new(),
        }
    }

    /// Draws every hunter in range and sight that has a figure; returns the
    /// players it drew, so the caller leaves their markers out.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        hunters: &[RemoteHunter],
        weapon_refs: &[Ref],
        eye: [f32; 3],
        frustum: &Frustum,
    ) -> Vec<u8> {
        let (reach, range) = (self.rig.height(), self.range);
        let mut drawn = Vec::new();
        let mut insts: Vec<(u8, [Instance; 1])> = Vec::new();
        let mut held: Vec<HeldAt> = Vec::new();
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
            if dx * dx + dz * dz > range * range {
                if self.noted.insert((h.player, "range")) {
                    tracing::info!(
                        "hunter model: player {} is {:.0} units away, beyond {range}, drawing the marker",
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
            let hand = self
                .rig
                .pose_look_into(figure.clip, figure.time, h.beta, &mut self.pose);
            held.push(HeldAt {
                player: h.player,
                weapon: h.weapon,
                state: h.weapon_state,
                hand,
                offset: h.pos,
                turns: quarter_turns(h.alpha),
            });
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
        if let Some(w) = self.held.as_mut() {
            w.draw(gpu, pass, globals, weapon_refs, &held);
        }
        drawn
    }
}

/// What the local legs need to be drawn.
pub struct LocalLegs<'a> {
    pub player: &'a c2_core::player::Player,
    /// Where the feet are: camera x and z (interpolated) and the ground y.
    pub feet: [f32; 3],
    /// The camera pitch, positive looking down.
    pub beta: f32,
}

impl HunterFigures {
    /// Draws the local hunter's legs when the view is tipped down. Nothing
    /// when the model has no legs to draw.
    pub fn draw_legs(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        legs: LocalLegs<'_>,
    ) {
        let Some(fade) = dither(legs.beta) else {
            return;
        };
        let Some(parts) = self.legs.as_mut() else {
            return;
        };
        let stance = c2_multiplayer::hunter::local_stance(legs.player);
        let pose = parts.clock.pose(legs.player, stance, legs.player.time_ms);
        self.rig
            .pose_hand_into(pose.clip, pose.time, &mut self.pose);
        let (sa, ca) = legs.player.alpha.sin_cos();
        let [x, y, z] = legs.feet;
        let model = parts
            .model
            .get_or_insert_with(|| GpuModel::new(gpu, &parts.prepared, Vec::new()));
        model.set_pose(gpu, &self.pose);
        let renderer = parts.renderer.get_or_insert_with(|| {
            ModelRenderer::new(gpu, globals, &[parts.prepared.texture_rgba.as_slice()])
        });
        let inst = [Instance {
            dither: fade,
            // Back along the heading (forward is `(sin a, -cos a)`).
            offset: [x - sa * BACK_NUDGE, y, z + ca * BACK_NUDGE],
            turns: quarter_turns(legs.player.alpha),
            light: LIGHT,
            layer: 0,
        }];
        renderer.draw(gpu, pass, globals, &[(&*model, &inst[..])]);
    }
}

/// Reads and skins the hunter model from `huntdat`: the file `_RES.TXT`
/// gives (the AI 0 character; packs name it `MODELS\hunter.car`), else
/// `HUNTER1.CAR`.
fn load_rig(
    huntdat: &Path,
    res: &c2_formats::res_txt::ResData,
) -> Option<(HunterRig, PreparedModel)> {
    let names = hunter_files(res);
    let Some(path) = names.iter().find_map(|n| find_file(huntdat, n)) else {
        tracing::warn!(
            "hunter model: none of {names:?} found under {}, keeping the marker",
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
    Some((rig, PreparedModel::from_mesh(&car.mesh)))
}

/// Files that can hold the hunter, best first: the `_RES.TXT` hunter (the
/// first AI 0 character), then the base game's `HUNTER1.CAR`.
fn hunter_files(res: &c2_formats::res_txt::ResData) -> Vec<String> {
    let mut v: Vec<String> = res
        .characters
        .iter()
        .find(|c| c.ai == Some(0))
        .and_then(|c| c.file.clone())
        .into_iter()
        .collect();
    v.push("HUNTER1.CAR".to_owned());
    v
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
        assert!(HunterFigures::load(&dir, &Default::default()).is_none());
    }

    #[test]
    fn the_res_hunter_comes_before_hunter1() {
        let res = c2_formats::res_txt::ResTxt::parse(
            "characters {\n{\n name = 'Hunter'\n file = 'MODELS\\hunter.car'\n ai = 0\n}\n{\n name = 'Rex'\n file = 'rex.car'\n ai = 3\n}\n}\n",
        )
        .unwrap()
        .to_data();
        assert_eq!(hunter_files(&res), ["MODELS\\hunter.car", "HUNTER1.CAR"]);
        assert_eq!(hunter_files(&Default::default()), ["HUNTER1.CAR"]);
    }

    #[test]
    fn the_figure_range_follows_the_view() {
        assert_eq!(figure_range(4), 3000.0);
        assert_eq!(figure_range(40), 40.0 * c2_core::CELL);
    }

    #[test]
    fn heading_zero_is_a_quarter_turn() {
        assert!((quarter_turns(0.0) - 1.0).abs() < 1e-6);
        assert!((quarter_turns(std::f32::consts::FRAC_PI_2)).abs() < 1e-6);
    }
}
