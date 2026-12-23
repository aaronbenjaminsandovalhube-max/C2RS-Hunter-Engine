//! Remote hunters drawn as the game's own hunter model.
//!
//! The model is `HUNTER1.CAR` from the player's install, read when the hunt
//! loads and never copied anywhere. It is skinned at load by
//! [`c2_multiplayer::rig`] and posed from each hunter's figure clip. When
//! the file is missing, does not load or is not shaped like a person, no
//! figure is drawn and the caller keeps its small marker.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use c2_core::area::Area;
use c2_core::model::{PreparedFace, PreparedModel};
use c2_formats::model::face_flags;
use c2_multiplayer::hnet_proto::figure::FigureClip;
use c2_multiplayer::hnet_proto::types::Ref;
use c2_multiplayer::hunter::RemoteHunter;
use c2_multiplayer::rig::{hand_basis, HunterRig, RemoteInterpolator, RemoteSnapshot, WeaponGrip};
use glam::Vec3;

use super::held_weapons::{holds, should_hold_weapon, BlobShadowTarget, HeldAt, HeldWeapons};
use super::local_legs::{dither, legs_model, legs_offset, plain_legs_model, LegClock};
use crate::area_view::find_file;
use crate::gpu::Gpu;
use crate::render::{Frustum, Globals, GpuModel, Instance, ModelRenderer, ShadowRenderer, Streak};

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
/// Maximum height above the rendered terrain triangle at which a remote hunter
/// is still treated as grounded and snapped to the slope.
pub const GROUND_SNAP_TOLERANCE: f32 = 32.0;

/// Snaps a grounded remote hunter's `y` to the rendered terrain triangle height
/// minus the mesh's rest-pose boot-sole `boot_min_y`. Preserves standing on
/// solid objects when `obj_support_y` is above `support_y`. Jumping (above
/// `support_y + GROUND_SNAP_TOLERANCE`), falling, and swimming hunters keep
/// their raw interpolated `y`.
pub fn grounded_hunter_y(
    raw_y: f32,
    ground_y: f32,
    support_y: f32,
    obj_support_y: f32,
    clip: FigureClip,
    boot_min_y: f32,
) -> f32 {
    if matches!(
        clip,
        FigureClip::Swim | FigureClip::SwimIdle | FigureClip::Dive | FigureClip::Fall
    ) {
        return raw_y;
    }
    if !raw_y.is_finite() || !ground_y.is_finite() {
        return raw_y;
    }
    let sole = if boot_min_y.is_finite() {
        boot_min_y
    } else {
        0.0
    };
    let terrain_support = if support_y.is_finite() {
        support_y.max(ground_y)
    } else {
        ground_y
    };
    if obj_support_y.is_finite()
        && obj_support_y > terrain_support + 4.0
        && (raw_y - obj_support_y).abs() <= GROUND_SNAP_TOLERANCE
    {
        return obj_support_y - sole;
    }
    if raw_y > terrain_support + GROUND_SNAP_TOLERANCE {
        return raw_y;
    }
    ground_y - sole
}

/// Projects a posed model-space vertex `v` onto the terrain plane for a classic
/// blob shadow. Height above ground is measured from the vertex's world height
/// relative to the terrain underneath it so grounded boot soles (`wy == ground`)
/// cast with zero offset and posed arms/weapons project accurately.
pub fn project_blob_shadow_vertex(
    v: [f32; 3],
    pos: [f32; 3],
    turns: f32,
    sun_k: f32,
    ground: impl Fn(f32, f32) -> f32,
) -> [f32; 3] {
    let (sin, cos) = (turns * std::f32::consts::FRAC_PI_2).sin_cos();
    let wx = pos[0] + (v[0] * cos + v[2] * sin);
    let wy = pos[1] + v[1];
    let wz = pos[2] + (v[2] * cos - v[0] * sin);
    let h_above = (wy - ground(wx, wz)).max(0.0);
    let px = wx + h_above * sun_k;
    let pz = wz + h_above * sun_k;
    [px, ground(px, pz), pz]
}

/// Per-frame environment options for [`HunterFigures::draw`].
#[derive(Clone, Copy)]
pub struct HunterDrawEnv<'a> {
    /// Area for terrain-baked light modulation and classic blob shadows.
    pub area: Option<&'a Area>,
    /// Sun position for per-vertex directional shading (`None` in shadow-caster passes).
    pub sun_pos: Option<[f32; 3]>,
    /// Whether to draw flattened blob shadows (classic mode, off under RT shadows).
    pub blob_shadows: bool,
    /// Maximum shadow distance (same as `dinos.draw`).
    pub shadow_max: f32,
    /// `true` in the main world pass; `false` in reflection/shadow-caster passes so
    /// interpolation state and debug anchors are not mutated multiple times per frame.
    pub update_state: bool,
}

impl HunterDrawEnv<'_> {
    /// The sun shading and blob shadows belong to Overhauled graphics' look:
    /// without it figures are lit evenly and cast no shadow.
    fn for_look(self, overhauled: bool) -> Self {
        Self {
            sun_pos: self.sun_pos.filter(|_| overhauled),
            blob_shadows: self.blob_shadows && overhauled,
            ..self
        }
    }
}

/// Computes continuous-heading per-vertex sun shading in `c2_core::model::vertex_lights`
/// units (`0..255` scale, dot product * 64) for a posed model rotated by `turns`
/// quarter-turns around Y. Every rotation slot receives the exact value so `model.wgsl`'s
/// `v.vlight[vt]` stays smooth at any heading.
pub(super) fn posed_vertex_lights(
    positions: &[[f32; 3]],
    faces: &[PreparedFace],
    turns: f32,
    sun_pos: [f32; 3],
) -> Vec<[f32; 4]> {
    let norm = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if l > 0.0 {
            [v[0] / l, v[1] / l, v[2] / l]
        } else {
            v
        }
    };
    let slight = norm([-sun_pos[0], -sun_pos[1] * 0.5, -sun_pos[2]]);
    let a = turns * std::f32::consts::FRAC_PI_2;
    let (s, c) = a.sin_cos();
    // Inverse of model.wgsl's Y-rotation (x*c + z*s, y, -x*s + z*c).
    let s_local = [
        slight[0] * c - slight[2] * s,
        slight[1],
        slight[0] * s + slight[2] * c,
    ];
    let n = positions.len();
    let mut sums = vec![[0.0f32; 3]; n];
    let mut used = vec![false; n];
    for f in faces {
        if f.flags & face_flags::DOUBLE_SIDE != 0 {
            continue;
        }
        let (Some(&a), Some(&b), Some(&c_pt)) = (
            positions.get(f.v[0] as usize),
            positions.get(f.v[1] as usize),
            positions.get(f.v[2] as usize),
        ) else {
            continue;
        };
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let w = [c_pt[0] - a[0], c_pt[1] - a[1], c_pt[2] - a[2]];
        let nv = norm([
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ]);
        for &idx in &f.v {
            let i = idx as usize;
            if let Some(sum) = sums.get_mut(i) {
                sum[0] += nv[0];
                sum[1] += nv[1];
                sum[2] += nv[2];
                used[i] = true;
            }
        }
    }
    (0..n)
        .map(|i| {
            if !used[i] {
                return [0.0; 4];
            }
            let nv = norm(sums[i]);
            let dot = (nv[0] * s_local[0] + nv[1] * s_local[1] + nv[2] * s_local[2]) * 64.0;
            [dot; 4]
        })
        .collect()
}

/// [`LIGHT`] without `area` (Overhauled graphics off); with it, the
/// ground-modulated base light matching dino brightness in sunlit areas while
/// dimming inside baked terrain shadows.
fn hunter_light(area: Option<&Area>, pos: [f32; 3]) -> f32 {
    match area {
        Some(a) => {
            let land = (a.land_light(pos[0], pos[2]) / 255.0).clamp(0.0, 1.0);
            LIGHT * (0.55 + 0.45 * land)
        }
        None => LIGHT,
    }
}

/// Pre-posed remote hunter snapshot for the current frame, shared identically
/// across the reflection, shadow-caster, and main world render passes.
struct FrameHunter {
    player: u8,
    pos: [f32; 3],
    turns: f32,
    light: f32,
    pose: Vec<[f32; 3]>,
    held: Option<HeldAt>,
    in_range: bool,
}

/// Three world-space axis directions.
type Axes = ([f32; 3], [f32; 3], [f32; 3]);

/// World-space RGB axis anchors for a drawn remote hunter.
#[derive(Clone, Copy, Debug)]
struct HunterAnchors {
    head: [f32; 3],
    head_axes: ([f32; 3], [f32; 3], [f32; 3]),
    hand: [f32; 3],
    hand_axes: ([f32; 3], [f32; 3], [f32; 3]),
    weapon_grip: Option<([f32; 3], Axes)>,
}

/// Transforms a model-space point into world space using the same Y-rotation
/// and translation as `shaders/model.wgsl:82-85`.
pub fn model_to_world(p: [f32; 3], offset: [f32; 3], turns: f32) -> [f32; 3] {
    let a = turns * std::f32::consts::FRAC_PI_2;
    let (s, c) = a.sin_cos();
    [
        p[0] * c + p[2] * s + offset[0],
        p[1] + offset[1],
        -p[0] * s + p[2] * c + offset[2],
    ]
}

/// Rotates a model-space direction into world space (no translation).
pub fn model_dir_to_world(d: [f32; 3], turns: f32) -> [f32; 3] {
    let a = turns * std::f32::consts::FRAC_PI_2;
    let (s, c) = a.sin_cos();
    [d[0] * c + d[2] * s, d[1], -d[0] * s + d[2] * c]
}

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
    /// Per-player posed world-space anchors (head, hand, weapon grip).
    anchors: BTreeMap<u8, HunterAnchors>,
    /// Overhauled graphics' look is on ([`Self::set_view`]).
    overhauled: bool,
    /// Per-frame pre-posed remote hunters shared identically across mirror, shadow, and world passes.
    frame_hunters: Vec<FrameHunter>,
    /// Whether [`Self::prepare_frame`] has already run for the current frame.
    frame_prepared: bool,
    /// Snapshot buffer interpolating 20 Hz remote updates to render frame rate.
    interpolator: RemoteInterpolator,
    /// Last seen raw state per player, so snapshots are only pushed on change.
    last_raw: BTreeMap<u8, ([f32; 3], f32, f32, u16)>,
    /// Monotonic clock origin for interpolation timestamps.
    clock_start: Instant,
    /// Timestamp of the last `draw` call, ms from `clock_start`.
    last_draw_ms: f64,
}

/// The leg faces of the model, and what draws them.
struct LegParts {
    /// As the model has them.
    plain: LegMesh,
    /// Overhauled graphics' look: wound outward and back-face culled.
    overhauled: LegMesh,
    clock: LegClock,
}

impl LegParts {
    /// The faces of `whole` within the vertices `keep`.
    fn new(whole: &PreparedModel, keep: &[bool]) -> Option<Self> {
        Some(Self {
            plain: LegMesh::new(plain_legs_model(whole, keep)?, false),
            overhauled: LegMesh::new(legs_model(whole, keep)?, true),
            clock: LegClock::default(),
        })
    }

    fn mesh(&mut self, overhauled: bool) -> &mut LegMesh {
        if overhauled {
            &mut self.overhauled
        } else {
            &mut self.plain
        }
    }
}

/// One leg mesh; its GPU side is made when it is first drawn.
struct LegMesh {
    prepared: PreparedModel,
    culled: bool,
    renderer: Option<ModelRenderer>,
    model: Option<GpuModel>,
}

impl LegMesh {
    fn new(prepared: PreparedModel, culled: bool) -> Self {
        Self {
            prepared,
            culled,
            renderer: None,
            model: None,
        }
    }
}

struct GpuParts {
    renderer: ModelRenderer,
    shadows: ShadowRenderer,
    /// One vertex buffer per hunter, since each has its own pose.
    models: BTreeMap<u8, GpuModel>,
}

impl HunterFigures {
    /// Reads the hunter model from `huntdat`: the file `_RES.TXT` gives the
    /// hunter (the AI 0 character; packs name it `MODELS\hunter.car`), else
    /// `HUNTER1.CAR`. `None` (with a log line) if it cannot be used.
    pub fn load(huntdat: &Path, res: &c2_formats::res_txt::ResData) -> Option<Self> {
        let (rig, prepared) = load_rig(huntdat, res)?;
        let legs = LegParts::new(&prepared, &rig.leg_vertices());
        let mut figures = Self::new(rig, prepared);
        figures.legs = legs;
        figures.held = HeldWeapons::load(huntdat, &res.weapons, figures.rig.height());
        Some(figures)
    }

    /// Reads only the hunter rig and first-person legs mesh (skipping remote
    /// held weapon models) for single-player hunts.
    pub fn load_local_legs(huntdat: &Path, res: &c2_formats::res_txt::ResData) -> Option<Self> {
        let (rig, prepared) = load_rig(huntdat, res)?;
        let legs = LegParts::new(&prepared, &rig.leg_vertices())?;
        let mut figures = Self::new(rig, prepared);
        figures.legs = Some(legs);
        Some(figures)
    }

    /// Follows the view: how far figures are drawn (see [`figure_range`]),
    /// and whether they take Overhauled graphics' look (`rt::figures_look`).
    pub fn set_view(&mut self, range: f32, overhauled: bool) {
        self.range = range;
        self.overhauled = overhauled;
    }

    /// World-space position of `player`'s posed head bone (`CarBone_3`), if
    /// drawn during the last frame.
    pub fn head_world(&self, player: u8) -> Option<[f32; 3]> {
        self.anchors.get(&player).map(|a| a.head)
    }

    /// RGB axis gizmo streaks (X/right=red, Y/up=green, Z/forward=blue) at the
    /// right hand (`CarBone_10`), head (`CarBone_3`), and weapon grip origin
    /// for each drawn remote hunter.
    pub fn debug_gizmo_streaks(&self) -> Vec<Streak> {
        const AXIS_LEN: f32 = 30.0;
        const AXIS_W: f32 = 0.008;
        let mut out = Vec::with_capacity(self.anchors.len() * 9);
        let push_axes =
            |out: &mut Vec<Streak>, origin: [f32; 3], axes: ([f32; 3], [f32; 3], [f32; 3])| {
                let colors = [
                    [1.0, 0.15, 0.15, 1.0],
                    [0.15, 1.0, 0.15, 1.0],
                    [0.15, 0.45, 1.0, 1.0],
                ];
                for (dir, colour) in [axes.0, axes.1, axes.2].into_iter().zip(colors) {
                    out.push(Streak {
                        a: origin,
                        wa: AXIS_W,
                        b: [
                            origin[0] + dir[0] * AXIS_LEN,
                            origin[1] + dir[1] * AXIS_LEN,
                            origin[2] + dir[2] * AXIS_LEN,
                        ],
                        wb: AXIS_W * 0.4,
                        colour,
                    });
                }
            };
        for a in self.anchors.values() {
            push_axes(&mut out, a.hand, a.hand_axes);
            push_axes(&mut out, a.head, a.head_axes);
            if let Some((grip_origin, grip_axes)) = a.weapon_grip {
                push_axes(&mut out, grip_origin, grip_axes);
            }
        }
        out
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
            anchors: BTreeMap::new(),
            overhauled: false,
            frame_hunters: Vec::new(),
            frame_prepared: false,
            interpolator: RemoteInterpolator::default(),
            last_raw: BTreeMap::new(),
            clock_start: Instant::now(),
            last_draw_ms: 0.0,
        }
    }

    /// Samples interpolation, snaps grounded hunters to terrain triangles, and
    /// poses every remote hunter once for the current frame so reflection,
    /// shadow-caster, and main world passes consume the exact same posed
    /// vertices and world transforms.
    pub fn prepare_frame(
        &mut self,
        hunters: &[RemoteHunter],
        weapon_refs: &[Ref],
        area: Option<&Area>,
        eye: [f32; 3],
    ) {
        let range = self.range;
        let now_ms = self.clock_start.elapsed().as_secs_f64() * 1000.0;
        let dt_s = ((now_ms - self.last_draw_ms) / 1000.0).clamp(0.0, 0.25) as f32;
        self.last_draw_ms = now_ms;
        self.anchors.clear();
        self.frame_hunters.clear();
        let keep: Vec<u8> = hunters.iter().map(|h| h.player).collect();
        self.interpolator.retain(&keep);
        self.last_raw.retain(|p, _| keep.contains(p));
        let boot_min_y = self.rig.rest_min_y();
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
            let raw_key = (h.pos, h.alpha, h.beta, figure.time);
            if self.last_raw.get(&h.player) != Some(&raw_key) {
                self.last_raw.insert(h.player, raw_key);
                self.interpolator.push(
                    h.player,
                    RemoteSnapshot {
                        time_ms: now_ms,
                        pos: h.pos,
                        alpha: h.alpha,
                        beta: h.beta,
                        speed: h.speed as f32,
                        clip: figure.clip,
                        clip_time_ms: figure.time,
                    },
                );
            }
            let (mut pos, alpha, beta, clip, clip_time, backward) =
                self.interpolator.sample(h.player, now_ms, dt_s).map_or(
                    (h.pos, h.alpha, h.beta, figure.clip, figure.time, false),
                    |s| (s.pos, s.alpha, s.beta, s.clip, s.clip_time_ms, s.backward),
                );
            if let Some(a) = area {
                pos[1] = grounded_hunter_y(
                    pos[1],
                    a.land_height(pos[0], pos[2]),
                    a.land_qh_no_obj(pos[0], pos[2]),
                    a.land_qh(pos[0], pos[2], pos[1]),
                    clip,
                    boot_min_y,
                );
            }
            let [x, _, z] = pos;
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
            let held_idx = should_hold_weapon(h.life, clip)
                .then(|| holds(h.weapon, h.weapon_state, weapon_refs))
                .flatten();
            let hold = held_idx.is_some();
            let grip = match held_idx.and_then(|idx| self.held.as_ref()?.weapon_class(idx)) {
                Some(c2_core::hands::WeaponClass::Sidearm) => WeaponGrip::OneHanded,
                Some(_) => WeaponGrip::TwoHanded,
                None if hold => WeaponGrip::TwoHanded,
                None => WeaponGrip::Unarmed,
            };
            let mut pose = Vec::new();
            let rig_pose = self
                .rig
                .pose_rig_gripped_into(clip, clip_time, beta, grip, backward, &mut pose);
            let turns = quarter_turns(alpha);
            let light = hunter_light(area.filter(|_| self.overhauled), pos);
            let held = hold.then_some(HeldAt {
                player: h.player,
                weapon: h.weapon,
                state: h.weapon_state,
                hand: rig_pose.hand,
                offset: pos,
                turns,
                light,
            });
            let (h_r, h_u, h_f) = hand_basis(rig_pose.hand.forward);
            let hand_world = model_to_world(rig_pose.hand.pos, pos, turns);
            let hand_axes = (
                model_dir_to_world(h_r, turns),
                model_dir_to_world(h_u, turns),
                model_dir_to_world(h_f, turns),
            );
            let head_world = model_to_world(rig_pose.head, pos, turns);
            let (hd_r, hd_u, hd_f) = hand_basis(rig_pose.head_forward);
            let head_axes = (
                model_dir_to_world(hd_r, turns),
                model_dir_to_world(hd_u, turns),
                model_dir_to_world(hd_f, turns),
            );
            self.anchors.insert(
                h.player,
                HunterAnchors {
                    head: head_world,
                    head_axes,
                    hand: hand_world,
                    hand_axes,
                    weapon_grip: hold.then_some((hand_world, hand_axes)),
                },
            );
            self.frame_hunters.push(FrameHunter {
                player: h.player,
                pos,
                turns,
                light,
                pose,
                held,
                in_range: true,
            });
        }
        self.frame_prepared = true;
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
        env: HunterDrawEnv<'_>,
    ) -> Vec<u8> {
        let env = env.for_look(self.overhauled);
        if env.update_state && !self.frame_prepared {
            self.prepare_frame(hunters, weapon_refs, env.area, eye);
        }
        let reach = self.rig.height();
        let mut drawn = Vec::new();
        let mut insts: Vec<(u8, [Instance; 1])> = Vec::new();
        let mut held: Vec<HeldAt> = Vec::new();
        let parts = self.gpu.get_or_insert_with(|| GpuParts {
            renderer: ModelRenderer::new(gpu, globals, &[self.prepared.texture_rgba.as_slice()]),
            shadows: ShadowRenderer::new(gpu, globals),
            models: BTreeMap::new(),
        });
        if env.update_state {
            parts
                .models
                .retain(|p, _| self.frame_hunters.iter().any(|fh| fh.player == *p));
        }
        let sun_k = env
            .area
            .filter(|_| env.blob_shadows)
            .map_or(0.0, |a| c2_core::dino::shadow::sun_k(a.time_weights()));
        let first_texel = self
            .prepared
            .texture_rgba
            .first_chunk::<3>()
            .copied()
            .unwrap_or_default();
        for fh in &self.frame_hunters {
            if !fh.in_range {
                continue;
            }
            let pos = fh.pos;
            let [x, y, z] = pos;
            // Counted as drawn once in range, so a turn of the camera does
            // not flash the marker.
            drawn.push(fh.player);
            let r = Vec3::splat(reach);
            if !frustum.sees_box(Vec3::new(x, y, z) - r, Vec3::new(x, y, z) + r) {
                continue;
            }
            if let Some(h_at) = fh.held {
                held.push(h_at);
            }
            let prepared = &self.prepared;
            let model = parts
                .models
                .entry(fh.player)
                .or_insert_with(|| GpuModel::new_smooth(gpu, prepared, Vec::new()));
            if let Some(sun) = env.sun_pos {
                let vlights = posed_vertex_lights(&fh.pose, &self.prepared.faces, fh.turns, sun);
                model.set_lighting(gpu, vlights, &fh.pose);
            } else {
                model.set_pose(gpu, &fh.pose);
            }
            if env.blob_shadows {
                if let Some(area) = env
                    .area
                    .filter(|_| c2_core::dino::shadow::in_range(eye, pos, env.shadow_max))
                {
                    let flat = fh.pose.iter().map(|&v| {
                        project_blob_shadow_vertex(v, pos, fh.turns, sun_k, |px, pz| {
                            area.land_height(px, pz)
                        })
                    });
                    parts.shadows.add(
                        model,
                        flat,
                        first_texel,
                        c2_core::dino::shadow::HUNTER_ALPHA,
                    );
                }
            }
            insts.push((
                fh.player,
                [Instance {
                    dither: 0.0,
                    offset: pos,
                    turns: fh.turns,
                    light: fh.light,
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
            let shadow_target = if env.blob_shadows {
                env.area.map(|area| BlobShadowTarget {
                    shadows: &mut parts.shadows,
                    area,
                    eye,
                    shadow_max: env.shadow_max,
                    sun_k,
                })
            } else {
                None
            };
            w.draw(
                gpu,
                pass,
                globals,
                weapon_refs,
                &held,
                env.sun_pos,
                shadow_target,
            );
        }
        if env.blob_shadows {
            parts.shadows.draw(gpu, pass, globals);
        }
        if env.update_state {
            self.frame_prepared = false;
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
    /// Optional area for ground-light modulation matching remote hunters.
    pub area: Option<&'a Area>,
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
        let mesh = parts.mesh(self.overhauled);
        let model = mesh
            .model
            .get_or_insert_with(|| GpuModel::new_smooth(gpu, &mesh.prepared, Vec::new()));
        model.set_pose(gpu, &self.pose);
        let renderer = mesh.renderer.get_or_insert_with(|| {
            let make = if mesh.culled {
                ModelRenderer::backface_culled
            } else {
                ModelRenderer::new
            };
            make(gpu, globals, &[mesh.prepared.texture_rgba.as_slice()])
        });
        let inst = [Instance {
            dither: fade,
            offset: legs_offset(
                legs.feet,
                legs.player.alpha,
                legs.beta,
                self.rig.rest_min_y(),
                self.overhauled,
            ),
            turns: quarter_turns(legs.player.alpha),
            light: hunter_light(legs.area.filter(|_| self.overhauled), legs.feet),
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
    let (car, prepared) = match crate::model_file::read(&path) {
        Ok(loaded) => loaded,
        Err(e) => {
            tracing::warn!("hunter model: {}: {e:#}", path.display());
            return None;
        }
    };
    let Some(rig) = HunterRig::from_mesh(&car.mesh) else {
        tracing::warn!("hunter model: not shaped like a person, keeping the marker");
        return None;
    };
    Some((rig, prepared))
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
        assert!(HunterFigures::load_local_legs(&dir, &Default::default()).is_none());
    }

    #[test]
    fn a_glb_hunter_keeps_its_hd_skin_in_the_figure_and_the_legs() {
        // Rings of a body, a head, legs and arms, in metres, facing +z.
        let mut points: Vec<[f32; 3]> = Vec::new();
        let mut ring = |x: f32, y0: f32, y1: f32, r: f32| {
            for i in 0..8 {
                let y = y0 + (y1 - y0) * i as f32 / 7.0;
                points.extend([[x + r, y, 0.0], [x - r, y, 0.0], [x, y, r], [x, y, -r]]);
            }
        };
        ring(0.0, 0.78, 1.56, 0.14);
        ring(0.0, 1.62, 1.9, 0.08);
        for s in [1.0, -1.0] {
            ring(s * 0.12, 0.1, 0.75, 0.05);
            ring(s * 0.28, 0.78, 1.53, 0.05);
        }
        for s in [0.12, -0.12] {
            points.extend((0..4).map(|k| [s, 0.02, 0.06 + k as f32 * 0.05]));
        }
        let uvs = vec![[0.5; 2]; points.len()];
        let indices: Vec<u32> = (0..points.len() as u32 / 3 * 3).collect();
        let dir = crate::test_support::Scratch::new("hd-hunter");
        std::fs::write(
            dir.path().join("HUNTER1.CAR"),
            crate::test_support::glb(&points, &uvs, &indices, 1024, |_, _| [40, 50, 60]),
        )
        .unwrap();
        let (rig, prepared) = load_rig(dir.path(), &Default::default()).expect("a hunter");
        assert_eq!(rig.vertex_count(), points.len());
        assert_eq!(prepared.texture_side(), 1024);
        let mut legs = LegParts::new(&prepared, &rig.leg_vertices()).expect("legs");
        for overhauled in [false, true] {
            assert_eq!(legs.mesh(overhauled).prepared.texture_side(), 1024);
        }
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

    // The culled, outward-wound legs are Overhauled graphics' only.
    #[test]
    fn the_leg_mesh_follows_the_look() {
        let whole = PreparedModel {
            positions: vec![[0.0; 3]; 3],
            faces: vec![PreparedFace {
                v: [0, 1, 2],
                uv: [[0.0; 2]; 3],
                flags: 0,
            }],
            texture_rgba: vec![0; 4],
        };
        let mut parts = LegParts::new(&whole, &[true; 3]).unwrap();
        assert!(!parts.mesh(false).culled);
        assert!(parts.mesh(true).culled);
        assert!(LegParts::new(&whole, &[false; 3]).is_none());
    }

    // Overhauled graphics off keeps the figures' even light and no shadows.
    #[test]
    fn figure_shading_needs_the_overhauled_look() {
        let mut area = Area::flat(10);
        area.map.light.iter_mut().for_each(|l| l.fill(0));
        let env = HunterDrawEnv {
            area: Some(&area),
            sun_pos: Some([1.0; 3]),
            blob_shadows: true,
            shadow_max: 1.0,
            update_state: true,
        };
        let off = env.for_look(false);
        assert!(off.sun_pos.is_none() && !off.blob_shadows);
        assert!(off.area.is_some() && off.update_state, "grounding stays");
        let on = env.for_look(true);
        assert!(on.sun_pos.is_some() && on.blob_shadows);
        assert_eq!(hunter_light(None, [0.0; 3]), LIGHT);
        assert!(hunter_light(Some(&area), [0.0; 3]) < LIGHT);
    }

    #[test]
    fn grounded_hunters_snap_to_sloped_triangle_and_airborne_stay_free() {
        let mut area = Area::flat(10);
        let stride = c2_formats::map::MAP_SIZE;
        // Crease cell (4, 4) diagonally so rendered triangle height differs
        // from bilinear land_height_m at the cell center.
        area.map.height[4 * stride + 4] = 10;
        area.map.height[4 * stride + 5] = 20;
        area.map.height[5 * stride + 4] = 20;
        area.map.height[5 * stride + 5] = 10;
        area.map.flags[4 * stride + 4] |= c2_core::area::cell_flags::REVERSE;

        let x = 4.0 * c2_core::CELL + 64.0;
        let z = 4.0 * c2_core::CELL + 64.0;
        let ground = area.land_height(x, z);
        let bilinear = area.land_height_m(x, z);
        let support = area.land_qh_no_obj(x, z);
        assert!(
            (ground - bilinear).abs() > 1.0,
            "test slope should separate triangle height {ground} from bilinear {bilinear}"
        );
        assert!(
            support > ground + GROUND_SNAP_TOLERANCE,
            "test slope footprint support {support} should exceed ground {ground} + tolerance"
        );

        let boot_min_y = 2.0;
        // Even when land_qh_no_obj is > 40 units above the triangle, grounded
        // hunters standing on the slope snap cleanly to ground - boot_min_y.
        for clip in [FigureClip::Idle, FigureClip::Walk, FigureClip::CrouchIdle] {
            let y = grounded_hunter_y(support, ground, support, support, clip, boot_min_y);
            assert!(
                (y - (ground - boot_min_y)).abs() < 1e-4,
                "{clip:?}: expected {}, got {y}",
                ground - boot_min_y
            );
        }

        // Standing on an elevated solid object preserves obj_support_y.
        let obj_y = support + 60.0;
        let y_on_obj = grounded_hunter_y(
            obj_y + 4.0,
            ground,
            support,
            obj_y,
            FigureClip::Idle,
            boot_min_y,
        );
        assert!(
            (y_on_obj - (obj_y - boot_min_y)).abs() < 1e-4,
            "expected {}, got {y_on_obj}",
            obj_y - boot_min_y
        );

        // Jumping above support_y + tolerance keeps raw y.
        let jump_y = support + GROUND_SNAP_TOLERANCE + 20.0;
        assert_eq!(
            grounded_hunter_y(
                jump_y,
                ground,
                support,
                support,
                FigureClip::Walk,
                boot_min_y
            ),
            jump_y
        );

        // Airborne/swimming clips always keep raw y.
        for clip in [
            FigureClip::Fall,
            FigureClip::Swim,
            FigureClip::SwimIdle,
            FigureClip::Dive,
        ] {
            assert_eq!(
                grounded_hunter_y(ground + 5.0, ground, support, support, clip, boot_min_y),
                ground + 5.0
            );
        }
    }

    #[test]
    fn blob_shadow_projection_plants_boots_and_preserves_posed_arms_and_weapon() {
        let pos = [100.0, 50.0, 200.0];
        let ground_y = 52.0;
        let boot_min_y = 2.0;
        let turns = 1.0; // 90 deg around Y: (x, y, z) -> (z, y, -x)
        let sun_k = 0.5;
        let ground = |_: f32, _: f32| ground_y;

        // Boot sole sits flush on the ground (pos[1] + boot_min_y == ground_y).
        let boot_shadow =
            project_blob_shadow_vertex([5.0, boot_min_y, 3.0], pos, turns, sun_k, ground);
        assert!((boot_shadow[0] - 103.0).abs() < 1e-4);
        assert!((boot_shadow[1] - ground_y).abs() < 1e-4);
        assert!((boot_shadow[2] - 195.0).abs() < 1e-4);

        // Posed raised arm/weapon vertex shifts strictly by height above ground * sun_k.
        let weapon_v = [40.0, 122.0, -6.0];
        let h_above = (pos[1] + weapon_v[1]) - ground_y; // 120.0
        let weap_shadow = project_blob_shadow_vertex(weapon_v, pos, turns, sun_k, ground);
        assert!((weap_shadow[0] - (100.0 + weapon_v[2] + h_above * sun_k)).abs() < 1e-4);
        assert!((weap_shadow[1] - ground_y).abs() < 1e-4);
        assert!((weap_shadow[2] - (200.0 - weapon_v[0] + h_above * sun_k)).abs() < 1e-4);
    }
}
