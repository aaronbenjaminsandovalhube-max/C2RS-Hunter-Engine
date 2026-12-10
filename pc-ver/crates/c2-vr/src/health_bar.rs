//! The health bar in the headset (`c2_core::game::HealthBar`, the
//! original's `RenderHealthBar`): what warns of poisonous fog.
//!
//! A screen's top right corner is out of sight in a headset, and a bar fixed
//! to the head is uncomfortable (`GAMEPLAN.md`), so it stands in the world a
//! little below the eyes: it comes with the hunter as he walks, stays put as
//! he looks about, and is pulled round once he turns well away from it.

#![allow(unsafe_code)] // Raw Vulkan.

use std::f32::consts::{PI, TAU};

use anyhow::Result;
use ash::vk;
use c2_core::game::{HealthBar, HEALTH_BAR_ALPHA, HEALTH_BAR_BACK};
use glam::{Mat4, Quat, Vec3};

use crate::gpu::{Cleanup, Gpu};
use crate::scene;

const SHADER: &str = include_str!("../shaders/health_bar.wgsl");
/// `Push` in the shader.
const PUSH: u32 = 80;
/// Metres ahead of the head, and below the eyes.
const AHEAD_M: f32 = 1.5;
const BELOW_M: f32 = 0.45;
/// The full length, the thickness with the edge, and the edge.
const LENGTH_M: f32 = 0.4;
const THICK_M: f32 = 0.024;
const EDGE_M: f32 = 0.005;
/// How far the head turns from the bar before it follows.
const SLACK: f32 = PI / 6.0;

/// The heading the bar stands at, `at` before, with the head now at
/// `heading` (radians).
fn follow(at: f32, heading: f32) -> f32 {
    let off = (heading - at + PI).rem_euclid(TAU) - PI;
    at + off - off.clamp(-SLACK, SLACK)
}

/// One flat rectangle of the bar: its middle right of the bar's, its size
/// (metres) and colour.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    x: f32,
    w: f32,
    h: f32,
    rgb: [u8; 3],
}

/// The backing, then the fill over it, from the left as the original.
fn parts(bar: HealthBar) -> [Part; 2] {
    let filled = LENGTH_M * bar.fraction();
    let x = (filled - LENGTH_M) / 2.0;
    [
        Part {
            x,
            w: filled + 2.0 * EDGE_M,
            h: THICK_M,
            rgb: HEALTH_BAR_BACK,
        },
        Part {
            x,
            w: filled,
            h: THICK_M - 2.0 * EDGE_M,
            rgb: bar.rgb(),
        },
    ]
}

/// What to draw this frame: each part's unit quad to the world, and its
/// colour.
pub type Placed = [(Mat4, [u8; 3]); 2];

pub struct HealthHud {
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    /// The heading it stands at; `None` while hidden.
    heading: Option<f32>,
}

impl HealthHud {
    /// `render_pass`: the scene's, which the bar is drawn in.
    pub fn new(gpu: &Gpu, render_pass: vk::RenderPass) -> Result<Self> {
        // SAFETY: what is made below is ours and unused until returned;
        // `made` destroys it if a later step fails, `temp` the shader modules.
        let (mut made, mut temp) = unsafe { (Cleanup::new(gpu), Cleanup::new(gpu)) };
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        // SAFETY: plain object creation on our device.
        let layout = made.add(unsafe {
            gpu.device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&[
                    vk::PushConstantRange {
                        stage_flags: stages,
                        offset: 0,
                        size: PUSH,
                    },
                ]),
                None,
            )?
        });
        let vs = scene::wgsl(SHADER, "vs_bar", naga::ShaderStage::Vertex)?;
        let fs = scene::wgsl(SHADER, "fs_bar", naga::ShaderStage::Fragment)?;
        let vs = temp.add(gpu.shader(&vs)?);
        let fs = temp.add(gpu.shader(&fs)?);
        let pipeline = made.add(scene::pipeline(
            gpu,
            &scene::PipelineDesc {
                vert: (vs, c"vs_bar"),
                frag: (fs, c"fs_bar"),
                layout,
                render_pass,
                // Over everything: grass and trees don't hide it.
                depth: None,
                blend: scene::Blend::Alpha,
                bindings: &[],
                attributes: &[],
            },
        )?);
        made.keep();
        Ok(Self {
            layout,
            pipeline,
            heading: None,
        })
    }

    /// Where `bar` goes for a head at `head` turned `rot` (tracking space),
    /// taken through `to_world`. `None` (no bar) forgets where it stood.
    pub fn place(
        &mut self,
        bar: Option<HealthBar>,
        head: Vec3,
        rot: Quat,
        to_world: impl Fn(Vec3) -> Vec3,
    ) -> Option<Placed> {
        let Some(bar) = bar else {
            self.heading = None;
            return None;
        };
        let look = rot * Vec3::NEG_Z;
        let now = f32::atan2(-look.x, -look.z);
        let heading = self.heading.map_or(now, |at| follow(at, now));
        self.heading = Some(heading);
        let ahead = Quat::from_rotation_y(heading) * Vec3::NEG_Z;
        let right = Vec3::new(-ahead.z, 0.0, ahead.x);
        let middle = head + ahead * AHEAD_M - Vec3::Y * BELOW_M;
        Some(parts(bar).map(|p| {
            let c = middle + right * p.x;
            let at = to_world(c);
            let r = to_world(c + right * p.w) - at;
            let u = to_world(c + Vec3::Y * p.h) - at;
            let n = r.cross(u).normalize_or_zero();
            let model =
                Mat4::from_cols(r.extend(0.0), u.extend(0.0), n.extend(0.0), at.extend(1.0));
            (model, p.rgb)
        }))
    }

    /// Records the bar for one eye.
    pub fn draw(&self, gpu: &Gpu, cmd: vk::CommandBuffer, view_proj: Mat4, placed: &Placed) {
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        // SAFETY: `cmd` is recording inside the render pass the pipeline
        // was made for.
        unsafe {
            let dev = &gpu.device;
            dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            for (model, [r, g, b]) in placed {
                let colour = [*r, *g, *b, HEALTH_BAR_ALPHA].map(|c| f32::from(c) / 255.0);
                let push: Vec<u8> = (view_proj * *model)
                    .to_cols_array()
                    .iter()
                    .chain(&colour)
                    .flat_map(|f| f.to_ne_bytes())
                    .collect();
                dev.cmd_push_constants(cmd, self.layout, stages, 0, &push);
                dev.cmd_draw(cmd, 6, 1, 0, 0);
            }
        }
    }

    pub fn destroy(&mut self, gpu: &Gpu) {
        // SAFETY: the GPU is idle; each handle is destroyed once.
        unsafe {
            gpu.device.destroy_pipeline(self.pipeline, None);
            gpu.device.destroy_pipeline_layout(self.layout, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::tests::with_device;
    use crate::offscreen_tests::Offscreen;
    use crate::shader_data::Globals;

    #[test]
    fn it_follows_only_a_head_turned_well_away() {
        assert_eq!(follow(1.0, 1.0 + SLACK / 2.0), 1.0);
        assert!((follow(1.0, 2.0) - (2.0 - SLACK)).abs() < 1e-5);
        assert!((follow(1.0, 0.0) - SLACK).abs() < 1e-5);
        // Across the back of the circle it takes the short way.
        let at = follow(3.0, -3.0);
        assert!((at - 3.0).abs() < 1e-5, "{at}");
    }

    #[test]
    fn the_fill_starts_at_the_left_and_shortens() {
        let [back, fill] = parts(HealthBar::for_health(25_000).expect("a bar"));
        assert!((fill.w - LENGTH_M / 4.0).abs() < 1e-6);
        assert!((fill.x - fill.w / 2.0 + LENGTH_M / 2.0).abs() < 1e-6);
        assert!(back.w > fill.w && back.h > fill.h);
        assert_eq!(fill.rgb, [160, 60, 0]);
    }

    #[test]
    fn the_shader_compiles_for_vulkan() {
        for (entry, stage) in [
            ("vs_bar", naga::ShaderStage::Vertex),
            ("fs_bar", naga::ShaderStage::Fragment),
        ] {
            assert!(scene::wgsl(SHADER, entry, stage).is_ok(), "{entry}");
        }
    }

    #[test]
    #[ignore = "needs a Vulkan GPU"]
    fn it_draws_the_fill_over_its_backing() -> Result<()> {
        with_device(|gpu| {
            const SIZE: u32 = 64;
            let target = Offscreen::new(gpu, SIZE, &Globals::default())?;
            let mut hud = HealthHud::new(gpu, target.render_pass)?;
            // A quad over the middle half, then one inside it.
            let quad = |w: f32, h: f32| Mat4::from_scale(Vec3::new(w, h, 1.0));
            let placed = [(quad(1.0, 1.0), [0, 0, 255]), (quad(0.5, 0.5), [255, 0, 0])];
            let pixels = target.draw([0, 0, 0, 255], |cmd| {
                hud.draw(gpu, cmd, Mat4::IDENTITY, &placed);
            });
            hud.destroy(gpu);
            let pixels = pixels?;
            let at = |x: u32, y: u32| {
                let k = ((y * SIZE + x) * 4) as usize;
                [pixels[k], pixels[k + 1], pixels[k + 2]]
            };
            let [r, _, b] = at(SIZE / 2, SIZE / 2);
            assert!(r > 200 && b < 40, "the fill: {r} {b}");
            let [r, _, b] = at(SIZE / 2, SIZE * 5 / 16);
            assert!(b > 200 && r < 40, "the backing: {r} {b}");
            assert_eq!(at(2, 2), [0, 0, 0], "nothing outside");
            Ok(())
        })
    }
}
