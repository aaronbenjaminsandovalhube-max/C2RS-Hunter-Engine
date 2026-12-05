//! The headset's ground and water drawn off screen by [`TerrainScene`], on
//! a Vulkan GPU (no game assets, no headset).

use std::f32::consts::FRAC_PI_2;

use anyhow::Result;
use c2_core::area::Area;
use c2_formats::rsc::Water;
use glam::{Quat, Vec3};

use crate::gpu::tests::with_device;
use crate::gpu::Gpu;
use crate::offscreen_tests::{billboard, Offscreen, COLOR};
use crate::scene::{Eye, Frame, Input, Scene};
use crate::shader_data::Globals;
use crate::terrain::TerrainScene;

const MAP: usize = c2_formats::map::MAP_SIZE;
/// Pixels along each side of an eye's picture.
const SIZE: u32 = 64;

/// A red shore with deep blue water west of the first landing's column
/// (cell 256), and an object by it: objects are drawn between the ground and
/// the water, with vertex buffers of their own.
fn shore() -> Area {
    let mut area = Area::flat(10);
    area.rsc.textures = vec![vec![0x7c00; 128 * 128], vec![0x001f; 128 * 128]];
    area.rsc.waters = vec![Water {
        texture_index: 1,
        level: 20,
        transp: 1.0,
        fog_rgb: 0,
    }];
    for y in 0..MAP {
        for x in 0..256 {
            area.map.height[y * MAP + x] = 0;
            area.map.water[y * MAP + x] = 0;
        }
    }
    // A green sky and fog, unlike the ground and the water.
    area.rsc.fade_rgb = [[0, 255, 0]; 3];
    area.rsc.objects = vec![billboard()];
    area.map.objects[258 * MAP + 258] = 0;
    area
}

/// A red bed under blue water one height step deep everywhere, with the
/// RSC water coefficient `transp`.
fn shallows(transp: f32) -> Area {
    let mut area = Area::flat(10);
    area.rsc.textures = vec![vec![0x7c00; 128 * 128], vec![0x001f; 128 * 128]];
    area.rsc.waters = vec![Water {
        texture_index: 1,
        level: 11,
        transp,
        fog_rgb: 0,
    }];
    area.map.water.fill(0);
    area
}

/// Both eyes' RGBA8 pixels of `area` seen straight down from 20 m (the
/// screen's right is +x).
fn look_down(gpu: &Gpu, area: Area) -> Result<[Vec<u8>; 2]> {
    let targets = [
        Offscreen::new(gpu, SIZE, &Globals::default())?,
        Offscreen::new(gpu, SIZE, &Globals::default())?,
    ];
    let mut scene = TerrainScene::new(gpu, COLOR, area, None)?;
    let eye = |side: f32| Eye {
        pos: Vec3::new(side * 0.03, 20.0, 0.0),
        rot: Quat::from_rotation_x(-FRAC_PI_2),
        tan: [-1.0, 1.0, 1.0, -1.0],
    };
    let mut drawn = Ok(());
    let submitted = gpu.submit_once(|cmd| {
        let frame = Frame {
            cmd,
            slot: 0,
            eyes: [eye(-1.0), eye(1.0)],
            hands: [None; 2],
            floor: 0.0,
            extent: ash::vk::Extent2D {
                width: SIZE,
                height: SIZE,
            },
            framebuffers: [targets[0].framebuffer, targets[1].framebuffer],
            dt: 0.0,
            input: Input::default(),
        };
        drawn = scene.draw(gpu, &frame, &[], None);
        for t in &targets {
            t.copy_back(cmd);
        }
    });
    scene.destroy(gpu);
    submitted?;
    drawn?;
    Ok(targets.map(|t| t.pixels()))
}

#[test]
#[ignore = "needs a Vulkan GPU"]
fn the_ground_and_water_reach_both_eyes() -> Result<()> {
    with_device(|gpu| {
        for (i, pixels) in look_down(gpu, shore())?.iter().enumerate() {
            let at = |x: u32, y: u32| -> [u8; 3] {
                let k = ((y * SIZE + x) * 4) as usize;
                [pixels[k], pixels[k + 1], pixels[k + 2]]
            };
            for y in [4, SIZE / 2, SIZE - 5] {
                // The ground's light of 128, sRGB undone.
                for x in [SIZE * 5 / 8, SIZE - 5] {
                    let [r, g, b] = at(x, y);
                    assert!(
                        r.abs_diff(55) <= 2 && g <= 1 && b <= 1,
                        "eye {i}, ground at ({x}, {y}): {:?}",
                        [r, g, b]
                    );
                }
                // Opaque over its deep bed; its light shimmers.
                for x in [4, SIZE / 8] {
                    let [r, g, b] = at(x, y);
                    assert!(
                        r <= 1 && g <= 1 && (60..=140).contains(&b),
                        "eye {i}, water at ({x}, {y}): {:?}",
                        [r, g, b]
                    );
                }
            }
        }
        Ok(())
    })
}

// The RSC water value is a depth coefficient, not an alpha (docs/DECISIONS.md,
// 2026-11-12 and 2026-11-30): above 1 it makes even shallow water opaque, as
// on PC (`c2-pc render_water_tests.rs`). Clamping it to 1 showed the bed.
#[test]
#[ignore = "needs a Vulkan GPU"]
fn a_water_coefficient_above_one_is_not_clamped() -> Result<()> {
    with_device(|gpu| {
        // The most red (the bed) and least blue (the water) of both eyes'
        // middle halves.
        let bed_and_water = |transp| -> Result<(u8, u8)> {
            let mut seen = (0, u8::MAX);
            for pixels in look_down(gpu, shallows(transp))? {
                for y in SIZE / 4..SIZE * 3 / 4 {
                    for x in SIZE / 4..SIZE * 3 / 4 {
                        let k = ((y * SIZE + x) * 4) as usize;
                        seen = (seen.0.max(pixels[k]), seen.1.min(pixels[k + 2]));
                    }
                }
            }
            Ok(seen)
        };
        // At 1 the bed shows through these shallows.
        let (red, blue) = bed_and_water(1.0)?;
        assert!(red > 20 && blue > 5, "at 1: bed {red}, water {blue}");
        // At 8 the alpha is past 255 here, whatever the shimmer.
        let (red, blue) = bed_and_water(8.0)?;
        assert!(red <= 1 && blue >= 60, "at 8: bed {red}, water {blue}");
        Ok(())
    })
}
