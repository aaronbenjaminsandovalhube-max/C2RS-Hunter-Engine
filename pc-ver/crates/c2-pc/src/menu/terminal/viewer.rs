//! The field manual's 3D models ("DHC OS 3D specimens", off by default):
//! an animal's model (its first animation playing), a weapon's (at rest)
//! or an area's relief (`relief.rs`) on a turntable in its file's picture
//! panel, drawn in the menu's own pass through a viewport, as the model
//! viewer draws it (`model_view.rs`: unlit). Drag to turn it, the wheel to
//! zoom; the pad's right stick turns it. It is made when a file shows and
//! dropped when the file closes.

use c2_core::model::{car_anim_duration_ms, pose_car, PreparedModel};
use c2_formats::car::Car;
use glam::Vec3;

use crate::camera::{projection, OrbitCam};
use crate::gpu::Gpu;
use crate::input::{Finger, Input};
use crate::render::{FrameParams, Globals, GpuModel, Instance, ModelRenderer};

/// Radians a second the turntable turns, and how long it waits after a
/// drag before turning again.
const TURN: f32 = 0.45;
const REST_S: f32 = 2.0;
/// A long lens from further back (`camera::projection`'s zoom): little
/// perspective, so the near end of a long animal doesn't loom.
const LENS: f32 = 2.4;

/// What a file's model shows.
pub(in crate::menu) enum Subject {
    /// An animal: its first animation plays.
    Animal(Car),
    /// A weapon: its model at rest.
    Weapon(Car),
    /// An area's relief, seen from higher up.
    Terrain(PreparedModel),
}

pub(in crate::menu) struct Viewer {
    /// The animation played (animals only).
    anim: Option<Car>,
    prepared: PreparedModel,
    gpu_model: GpuModel,
    renderer: ModelRenderer,
    globals: Globals,
    cam: OrbitCam,
    /// The framed distance (zoom stays near it).
    home: f32,
    time_ms: f32,
    /// Seconds since the player last turned it.
    idle: f32,
    /// Whether the pose on the card is the animation's current frame.
    posed: bool,
    /// How far apart two fingers pinching it were, last frame.
    pinch: Option<f32>,
}

/// How far apart the first two fingers are (none: fewer than two).
fn spread(fingers: &[Finger]) -> Option<f32> {
    match fingers {
        [a, b, ..] => Some((a.at.0 - b.at.0).hypot(a.at.1 - b.at.1).max(1.0)),
        _ => None,
    }
}

/// The distance after the fingers' spread went from `before` to `now`:
/// spreading comes closer, within the zoom's limits around `home`.
fn pinched(dist: f32, home: f32, before: f32, now: f32) -> f32 {
    (dist * before / now).clamp(home * 0.4, home * 2.5)
}

impl Viewer {
    /// `None` (logged) if the graphics driver cannot build it
    /// (`Gpu::guarded`): the panel then shows no model.
    pub(in crate::menu) fn new(gpu: &Gpu, subject: Subject) -> Option<Self> {
        gpu.guarded("the 3D model viewer", || Ok(Self::build(gpu, subject)))
            .map_err(|e| tracing::warn!("{e:#}"))
            .ok()
    }

    fn build(gpu: &Gpu, subject: Subject) -> Self {
        // An area is seen from higher up, and framed closer: its square's
        // corners are what the diagonal measures, not its outline.
        let (prepared, anim, pitch, frame) = match subject {
            Subject::Animal(car) => (PreparedModel::from_mesh(&car.mesh), Some(car), 0.25, 0.6),
            Subject::Weapon(car) => (PreparedModel::from_mesh(&car.mesh), None, 0.25, 0.6),
            Subject::Terrain(p) => (p, None, 0.6, 0.45),
        };
        let globals = Globals::new(gpu);
        // Characters are unlit, as in the hunt (`model_view.rs`).
        let gpu_model = GpuModel::new(gpu, &prepared, Vec::new());
        let renderer = ModelRenderer::new(gpu, &globals, &[&prepared.texture_rgba]);
        let posed = anim
            .as_ref()
            .and_then(|c| pose_car(c.animations.first()?, c.mesh.vertices.len(), 0))
            .unwrap_or_else(|| prepared.positions.clone());
        // Framed on the points a face uses (stray vertices would stretch it).
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for f in &prepared.faces {
            for p in f.v.iter().filter_map(|&v| posed.get(v as usize)) {
                lo = lo.min(Vec3::from(*p));
                hi = hi.max(Vec3::from(*p));
            }
        }
        let (target, dist) = if lo.x <= hi.x {
            ((lo + hi) * 0.5, (hi - lo).length().max(50.0) * frame * LENS)
        } else {
            (Vec3::ZERO, 1000.0)
        };
        Viewer {
            anim,
            prepared,
            gpu_model,
            renderer,
            globals,
            cam: OrbitCam {
                target,
                dist,
                yaw: 0.8,
                pitch,
            },
            home: dist,
            time_ms: 0.0,
            idle: REST_S,
            posed: false,
            pinch: None,
        }
    }

    /// Turns, zooms and animates it; `over`: the pointer is on its panel.
    pub(in crate::menu) fn update(&mut self, gpu: &Gpu, dt: f32, input: &Input, over: bool) {
        let stick = input.pad.look[0];
        let now = spread(&input.fingers).filter(|_| over);
        if let Some(now) = now {
            // Two fingers zoom, and do not turn it.
            if let Some(before) = self.pinch {
                self.cam.dist = pinched(self.cam.dist, self.home, before, now);
            }
            self.idle = 0.0;
        } else if over && (input.dragging || input.scroll != 0.0) {
            self.cam.update(input);
            self.cam.dist = self.cam.dist.clamp(self.home * 0.4, self.home * 2.5);
            self.idle = 0.0;
        } else if stick.abs() > 0.2 {
            self.cam.yaw -= stick * 2.0 * dt;
            self.idle = 0.0;
        } else {
            self.idle += dt;
            if self.idle > REST_S {
                self.cam.yaw += TURN * dt;
            }
        }
        self.pinch = now;
        self.animate(gpu, dt);
    }

    /// Plays its animation on by `dt` seconds (animals only). With none
    /// (`0.0`) it holds its frame: a paused one is posed once, at its
    /// first frame, and costs nothing after.
    pub(in crate::menu) fn animate(&mut self, gpu: &Gpu, dt: f32) {
        let Some(car) = &self.anim else { return };
        if dt <= 0.0 && self.posed {
            return;
        }
        self.posed = true;
        self.time_ms += dt * 1000.0;
        let pose = car.animations.first().and_then(|a| {
            let d = car_anim_duration_ms(a).max(1) as f32;
            pose_car(a, car.mesh.vertices.len(), (self.time_ms % d) as u32)
        });
        match pose {
            Some(p) => self.gpu_model.set_pose(gpu, &p),
            None => self.gpu_model.set_pose(gpu, &self.prepared.positions),
        }
    }

    /// Frames it from `k` times further back (a carousel's smaller box).
    pub(in crate::menu) fn back_off(&mut self, k: f32) {
        self.cam.dist *= k;
        self.home *= k;
    }

    /// Turns it slowly, with no input (the Advanced DHC OS UI's carousel:
    /// free rotation belongs in the field manual).
    pub(in crate::menu) fn spin(&mut self, dt: f32) {
        self.cam.yaw += TURN * 0.5 * dt;
    }

    /// Draws it into `rect` (window pixels: x, y, w, h), then gives the
    /// pass its whole `screen` back.
    pub(in crate::menu) fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        rect: (f32, f32, f32, f32),
        screen: (u32, u32),
    ) {
        self.draw_clipped(gpu, pass, rect, (rect.0, rect.0 + rect.2), 1.0, screen);
    }

    /// As `draw`, but only the columns `clip` (window x range) show, and
    /// lit by `light` (1: as is); the picture is not squeezed by the cut.
    pub(in crate::menu) fn draw_clipped(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        rect: (f32, f32, f32, f32),
        clip: (f32, f32),
        light: f32,
        screen: (u32, u32),
    ) {
        let (sw, sh) = (screen.0 as f32, screen.1 as f32);
        let x0 = rect.0.clamp(0.0, sw);
        let y0 = rect.1.clamp(0.0, sh);
        let x1 = (rect.0 + rect.2).clamp(0.0, sw);
        let y1 = (rect.1 + rect.3).clamp(0.0, sh);
        let (w, h) = (x1 - x0, y1 - y0);
        if w < 2.0 || h < 2.0 {
            return;
        }
        let (cx0, cx1) = (x0.max(clip.0), x1.min(clip.1));
        if cx1 - cx0 < 1.0 {
            return;
        }
        self.globals.write(
            gpu,
            &FrameParams {
                view: self.cam.view(),
                proj: projection(w / h, self.cam.dist * 10.0 + 1000.0, LENS),
                eye: self.cam.eye(),
                fog_rgb: [0.0; 3],
                fog: (1e9, 2e9),
                daylight: [0.0, 1.0, 0.0],
                stars: false,
                night_vision: 0.0,
                ambient: 1.0,
                flashlight: false,
                narrow_flashlight: false,
                time_s: 0.0,
                brightness: 1.0,
                night_grey: 0.0,
                absorb: [1.0; 3],
                sky: Default::default(),
                mirror: None,
                look: Default::default(),
            },
        );
        pass.set_viewport(x0, y0, w, h, 0.0, 1.0);
        let sx = cx0.floor();
        pass.set_scissor_rect(
            sx as u32,
            y0 as u32,
            (cx1.ceil() - sx).max(1.0) as u32,
            h as u32,
        );
        let inst = [Instance {
            dither: 0.0,
            offset: [0.0; 3],
            turns: 0.0,
            light,
            layer: 0,
        }];
        self.renderer
            .draw(gpu, pass, &self.globals, &[(&self.gpu_model, &inst)]);
        pass.set_viewport(0.0, 0.0, sw, sh, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, screen.0, screen.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreading_two_fingers_comes_closer_within_the_zooms_limits() {
        let finger = |id, x| Finger {
            id,
            at: (x, 0.0),
            start: (x, 0.0),
            new: false,
        };
        assert_eq!(spread(&[finger(1, 0.0)]), None);
        assert_eq!(spread(&[finger(1, 0.0), finger(2, 200.0)]), Some(200.0));
        assert_eq!(pinched(1000.0, 1000.0, 100.0, 200.0), 500.0);
        assert_eq!(pinched(1000.0, 1000.0, 200.0, 100.0), 2000.0);
        assert_eq!(pinched(1000.0, 1000.0, 100.0, 1000.0), 400.0);
    }
}
