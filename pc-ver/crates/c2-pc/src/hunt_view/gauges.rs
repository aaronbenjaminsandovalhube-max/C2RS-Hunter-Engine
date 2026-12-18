//! The wind indicator and the compass, bottom left and bottom right of the
//! hunt view (`Hunt2.cpp`, after the binoculars): `WIND.CAR` posed by the
//! wind's speed and turned by its direction, `COMPAS.3DF` turned by where
//! the hunter looks. Hidden with the binoculars or scope up, in the trophy
//! room, during the death camera, and while Caps Lock is toggled on.

use std::path::Path;

use c2_core::game::Hunt;
use c2_core::model::{pose_car, PreparedModel};
use c2_formats::{car, three_df};
use glam::{Mat4, Vec3};

use crate::area_view::find_file;
use crate::camera;
use crate::dinos::LoadedCar;
use crate::gpu::Gpu;
use crate::look::HudLook;
use crate::render::{Globals, GpuModel, Instance, ModelRenderer};

/// `RenderNearModel(.., light = 192, ..)`.
const LIGHT: f32 = 192.0 / 255.0;

/// The projection centre's height for both models: 13/23 of the height down
/// (the original's `VideoCY`).
const CENTRE_DOWN: f32 = 13.0 / 23.0;

/// How far the compass rises on the phone's touch layout, as a share of the
/// height: clear of the rounds that go to the bottom right corner there.
pub const TOUCH_LIFT: f32 = 0.05;

pub struct Gauges {
    renderer: ModelRenderer,
    /// Texture layer 0.
    compass: Option<(PreparedModel, GpuModel)>,
    /// Texture layer 1.
    wind: Option<(LoadedCar, GpuModel)>,
}

impl Gauges {
    /// `None` when the game has neither model.
    pub fn load(gpu: &Gpu, globals: &Globals, huntdat: &Path) -> Option<Self> {
        let compass = find_file(huntdat, "COMPAS.3DF").and_then(|p| {
            let m = std::fs::read(&p)
                .map_err(anyhow::Error::from)
                .and_then(|b| Ok(three_df::parse(&b)?));
            match m {
                Ok(m) => Some(PreparedModel::from_mesh(&m.mesh)),
                Err(e) => {
                    tracing::warn!("{}: {e:#}", p.display());
                    None
                }
            }
        });
        let wind = find_file(huntdat, "WIND.CAR").and_then(|p| {
            let c = std::fs::read(&p)
                .map_err(anyhow::Error::from)
                .and_then(|b| Ok(car::parse(&b)?));
            match c {
                Ok(c) => {
                    let prepared = PreparedModel::from_mesh(&c.mesh);
                    Some((c, prepared))
                }
                Err(e) => {
                    tracing::warn!("{}: {e:#}", p.display());
                    None
                }
            }
        });
        if compass.is_none() && wind.is_none() {
            return None;
        }
        let blank = vec![0u8; 256 * 256 * 4];
        let textures: [&[u8]; 2] = [
            compass
                .as_ref()
                .map_or(blank.as_slice(), |p| p.texture_rgba.as_slice()),
            wind.as_ref()
                .map_or(blank.as_slice(), |(_, p)| p.texture_rgba.as_slice()),
        ];
        let renderer = ModelRenderer::near(gpu, globals, &textures);
        Some(Self {
            renderer,
            compass: compass.map(|p| {
                let m = GpuModel::new(gpu, &p, Vec::new());
                (p, m)
            }),
            wind: wind.map(|(c, p)| {
                let m = GpuModel::new(gpu, &p, Vec::new());
                ((c, p), m)
            }),
        })
    }

    /// Whether the original would draw them this frame (`hidden`: Caps Lock
    /// toggled on).
    pub fn shown(hunt: &Hunt, hidden: bool) -> bool {
        !hidden
            && !hunt.bin_mode
            && !hunt.weapons.optic_mode
            && !hunt.opts.trophy
            && hunt.death.is_none()
    }

    /// Draws both, in camera space moved into the world (`view`). `looks`:
    /// the screen, and the wind indicator's and the compass's looks from a
    /// script mod (hidden, moved, scaled), `None` as the game draws them.
    /// `lift`: how far the compass rises, a share of the height (0 as the
    /// game draws it; [`TOUCH_LIFT`] on the phone's touch layout).
    #[allow(clippy::too_many_arguments)] // The frame's, passed through.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        hunt: &Hunt,
        view: Mat4,
        aspect: f32,
        looks: ((u32, u32), [Option<HudLook>; 2]),
        lift: f32,
    ) {
        let (screen, [wind_look, compass_look]) = looks;
        let inv = view.inverse();
        let (_, camera_alpha, _) = hunt.camera();
        let mut batches: Vec<(&GpuModel, [Instance; 1])> = Vec::new();
        let Self {
            renderer,
            compass,
            wind,
        } = self;
        // VideoCX = WinW / 5, VideoCY = WinH - WinH * 10 / 23;
        // CreateMorphedModel(.., Wind.speed * 50); RenderNearModel(-10, -37, -96, al = CameraAlpha - Wind.alpha).
        let shown = |l: Option<HudLook>| l.is_none_or(|l| l.shown);
        if let Some(((c, _), m)) = wind.as_ref().filter(|_| shown(wind_look)) {
            let n = c.mesh.vertices.len();
            let t = (hunt.wind.speed * 50.0).max(0.0) as u32;
            if let Some(v) = c.animations.first().and_then(|a| pose_car(a, n, t)) {
                let a = camera_alpha - hunt.wind.alpha;
                let at = (-10.0, -37.0, -96.0);
                let centre = (0.2, CENTRE_DOWN);
                let world = match wind_look {
                    Some(l) => scripted(&v, at, a, centre, &inv, aspect, (screen, l)),
                    None => place(&v, at, a, centre, &inv, aspect),
                };
                m.set_pose(gpu, &world);
                batches.push((m, inst(1)));
            }
        }
        // VideoCX = WinW - WinW / 5; RenderNearModel(+8, -38, -96, al = CameraAlpha).
        if let Some((p, m)) = compass.as_ref().filter(|_| shown(compass_look)) {
            let at = (8.0, -38.0, -96.0);
            let centre = (0.8, CENTRE_DOWN - lift);
            let world = match compass_look {
                Some(l) => scripted(
                    &p.positions,
                    at,
                    camera_alpha,
                    centre,
                    &inv,
                    aspect,
                    (screen, l),
                ),
                None => place(&p.positions, at, camera_alpha, centre, &inv, aspect),
            };
            m.set_pose(gpu, &world);
            batches.push((m, inst(0)));
        }
        let refs: Vec<(&GpuModel, &[Instance])> =
            batches.iter().map(|(m, i)| (*m, i.as_slice())).collect();
        renderer.draw(gpu, pass, globals, &refs);
    }
}

fn inst(layer: u32) -> [Instance; 1] {
    [Instance {
        dither: 0.0,
        offset: [0.0; 3],
        turns: 0.0,
        light: LIGHT,
        layer,
    }]
}

/// The projection centre in NDC for `centre`: its share of the width across
/// and of the height down.
fn centre_ndc((cx, cy): (f32, f32)) -> (f32, f32) {
    (cx * 2.0 - 1.0, 1.0 - 2.0 * cy)
}

/// [`place`] with a script mod's look: scaled about its corner of the
/// screen (the one nearer the screen's, `hud_look::anchor`) and moved by
/// whole pixels.
fn scripted(
    verts: &[[f32; 3]],
    at: (f32, f32, f32),
    al: f32,
    centre: (f32, f32),
    inv: &Mat4,
    aspect: f32,
    (screen, look): ((u32, u32), HudLook),
) -> Vec<[f32; 3]> {
    let proj = camera::projection(aspect, 1.0e4, 1.0);
    let view = inv.inverse();
    let (w, h) = (screen.0.max(1) as f32, screen.1.max(1) as f32);
    // Where the plain model lies on the screen, in pixels.
    let plain = place(verts, at, al, centre, inv, aspect);
    let pixel = |p: &[f32; 3]| {
        let c = proj * view * glam::Vec4::new(p[0], p[1], p[2], 1.0);
        let w_ = c.w.max(1e-6);
        Vec3::new((c.x / w_ + 1.0) * 0.5 * w, (1.0 - c.y / w_) * 0.5 * h, 0.0)
    };
    let (lo, hi) = plain.iter().map(pixel).fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    if !lo.x.is_finite() {
        return plain;
    }
    let k = look.scale.clamp(0.25, 4.0);
    let anchor = super::hud_look::anchor([lo.x, lo.y], [hi.x, hi.y], screen);
    let anchor = Vec3::new(anchor[0], anchor[1], 0.0);
    // The model's origin moves so that the anchor stays put as it is
    // scaled about it, then by the script's pixels.
    let origin = pixel(&place(&[[0.0; 3]], at, al, centre, inv, aspect)[0]);
    let target = anchor + (origin - anchor) * k + Vec3::new(look.dx, look.dy, 0.0);
    let (dx, dy) = centre_ndc(centre);
    let ndc = (
        dx + (target.x - origin.x) / w * 2.0,
        dy - (target.y - origin.y) / h * 2.0,
    );
    let (sx, sy) = (proj.x_axis.x, proj.y_axis.y);
    let (sa, ca) = al.sin_cos();
    verts
        .iter()
        .map(|v| {
            let x = (v[0] * ca + v[2] * sa) * k + at.0;
            let y = v[1] * k + at.1;
            let z = (v[2] * ca - v[0] * sa) * k + at.2;
            let x = x - ndc.0 * z / sx;
            let y = y - ndc.1 * z / sy;
            inv.transform_point3(Vec3::new(x, y, z)).to_array()
        })
        .collect()
}

/// `RenderNearModel`: turned by `al` about the vertical, moved to `at`, then
/// shifted so it projects about the original's moved centre (`cx`), and
/// into the world.
fn place(
    verts: &[[f32; 3]],
    at: (f32, f32, f32),
    al: f32,
    centre: (f32, f32),
    inv: &Mat4,
    aspect: f32,
) -> Vec<[f32; 3]> {
    let proj = camera::projection(aspect, 1.0e4, 1.0);
    let (sx, sy) = (proj.x_axis.x, proj.y_axis.y);
    let (dx, dy) = centre_ndc(centre);
    let (sa, ca) = al.sin_cos();
    verts
        .iter()
        .map(|v| {
            let x = v[0] * ca + v[2] * sa + at.0;
            let y = v[1] + at.1;
            let z = v[2] * ca - v[0] * sa + at.2;
            // Same depth, screen position moved by (dx, dy) in NDC.
            let x = x - dx * z / sx;
            let y = y - dy * z / sy;
            inv.transform_point3(Vec3::new(x, y, z)).to_array()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centres_match_the_original() {
        // 640x480: wind at x 128, compass at x 512, both at y 271.
        let (wx, wy) = centre_ndc((0.2, CENTRE_DOWN));
        let (cx, _) = centre_ndc((0.8, CENTRE_DOWN));
        let px = |n: f32, size: f32| (n + 1.0) / 2.0 * size;
        assert!((px(wx, 640.0) - 128.0).abs() < 1e-3);
        assert!((px(cx, 640.0) - 512.0).abs() < 1e-3);
        let y = 480.0 - px(wy, 480.0);
        assert!((y - (480.0 - 480.0 * 10.0 / 23.0)).abs() < 1e-3);
    }

    #[test]
    fn a_point_on_the_axis_projects_to_the_moved_centre() {
        let aspect = 4.0 / 3.0;
        let w = place(
            &[[0.0; 3]],
            (0.0, 0.0, -96.0),
            0.0,
            (0.2, CENTRE_DOWN),
            &Mat4::IDENTITY,
            aspect,
        );
        let p = camera::projection(aspect, 1.0e4, 1.0).project_point3(Vec3::from(w[0]));
        let (dx, dy) = centre_ndc((0.2, CENTRE_DOWN));
        assert!((p.x - dx).abs() < 1e-4 && (p.y - dy).abs() < 1e-4, "{p}");
    }

    /// The touch layout's lift raises the compass by its share of the
    /// height and leaves it across.
    #[test]
    fn the_touch_lift_raises_the_compass_by_its_share_of_the_height() {
        let (x0, y0) = centre_ndc((0.8, CENTRE_DOWN));
        let (x1, y1) = centre_ndc((0.8, CENTRE_DOWN - TOUCH_LIFT));
        assert_eq!(x0, x1);
        // NDC spans two units across the height, so the rise is twice the share.
        assert!(((y1 - y0) - 2.0 * TOUCH_LIFT).abs() < 1e-6);
    }
}
