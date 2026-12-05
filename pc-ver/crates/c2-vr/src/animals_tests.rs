//! Synthetic GPU coverage of the model passes, off screen; no game assets and
//! no headset.

use anyhow::Result;
use c2_core::model::{PreparedFace, PreparedModel, MODEL_TEXTURE_SIZE};
use c2_formats::model::face_flags;

use super::{Animals, Posed};
use crate::gpu::tests::with_device;
use crate::offscreen_tests::Offscreen;
use crate::shader_data::Globals;

const SIZE: u32 = 64;
const CLEAR: [u8; 4] = [255, 0, 0, 255];

/// Four upright triangles across the view, left to right: black solid, black
/// cut-out, black see-through and white solid. Black is the keyed texel. They
/// are listed out of pass order.
fn model() -> PreparedModel {
    let mut positions = Vec::new();
    let mut faces = Vec::new();
    for (slot, flags, u) in [
        (2, face_flags::TRANSPARENT, 0.25),
        (1, face_flags::OPACITY, 0.25),
        (0, 0, 0.25),
        (3, 0, 0.75),
    ] {
        let x = -0.75 + 0.5 * slot as f32;
        let i = positions.len() as u32;
        positions.extend([[x - 0.2, -0.5, 0.5], [x + 0.2, -0.5, 0.5], [x, 0.5, 0.5]]);
        faces.push(PreparedFace {
            v: [i, i + 1, i + 2],
            uv: [[u, 0.5]; 3],
            flags,
        });
    }
    let texture_rgba = (0..MODEL_TEXTURE_SIZE * MODEL_TEXTURE_SIZE)
        .flat_map(|i| {
            if i % MODEL_TEXTURE_SIZE < MODEL_TEXTURE_SIZE / 2 {
                [0, 0, 0, 0]
            } else {
                [255; 4]
            }
        })
        .collect();
    PreparedModel {
        positions,
        faces,
        texture_rgba,
    }
}

/// Identity matrices (clip-space models), no fog, full ambient light.
fn globals() -> Globals {
    let identity: [f32; 16] = std::array::from_fn(|i| f32::from(u8::from(i % 5 == 0)));
    Globals {
        view_proj: identity,
        proj: identity,
        fog: [1.0e9, 2.0e9, 0.0, 0.0],
        misc: [0.0, 0.0, 1.0, 1.0],
        ..Default::default()
    }
}

#[test]
#[ignore = "needs a Vulkan GPU"]
fn only_flagged_faces_are_cut_out() -> Result<()> {
    with_device(|gpu| {
        let target = Offscreen::new(gpu, SIZE, &globals())?;
        let model = model();
        let mut animals =
            Animals::new(gpu, &[Some(&model)], target.render_pass, target.set_layout)?;
        let posed = [Posed {
            model: 0,
            positions: model.positions.clone(),
            offset: [0.0; 3],
            turns: 0.0,
            light: 1.0,
        }];
        let drawn = animals
            .prepare(gpu, 0, &posed)
            .and_then(|()| target.draw(CLEAR, |cmd| animals.draw(gpu, cmd, 0, target.set)));
        animals.destroy(gpu);
        let pixels = drawn?;
        // The middle of each triangle's width, on the middle row.
        let at = |slot: u32| {
            let i = ((SIZE / 2 * SIZE + SIZE / 8 + slot * SIZE / 4) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        assert_eq!(at(0), [0, 0, 0, 255], "solid black face was cut out");
        assert_eq!(at(1), CLEAR, "cut-out black face was drawn");
        // See-through: half the texture's alpha, which the key set to 0.
        assert_eq!(at(2), CLEAR, "keyed see-through face was drawn");
        assert_eq!(at(3), [255; 4], "solid white face");
        Ok(())
    })
}
