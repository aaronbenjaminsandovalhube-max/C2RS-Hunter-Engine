//! HD model skins in the model renderer (HDTEX).
//!
//! The games' models are 256x256 and share one texture array. A model with an
//! HD skin has a 512 or 1024 square texture instead; arrays hold one size, so
//! the renderer keeps one array per size ("bucket") and the instance's layer
//! names a model by the order of the textures it was built with. Here that
//! order maps to a bucket and a layer in it. With no HD skin nothing here is
//! built: the renderer is its one 256 array, as before.

use std::borrow::Cow;

use c2_core::model::{plan_texture_sides, square_side, TextureLimits, MODEL_TEXTURE_SIZE};
use c2_formats::hd_skin::{resample_square, HD_BUCKETS};

use crate::gpu::Gpu;

/// Bytes of model textures, mip levels included, past which the largest
/// skins are drawn smaller. Android's GPUs share the phone's memory.
///
/// This bounds one `ModelRenderer`, not the game: the animals, the weapons,
/// the held weapons and the hunter figures each build their own, so the total
/// can be a multiple of it.
const BUDGET_BYTES: usize = if cfg!(target_os = "android") {
    256 << 20
} else {
    1 << 30
};

/// The layer of an instance, minus a script tint's bits (`tinted_layer`).
const LAYER_BITS: u32 = 0xfff;

/// Whether the array of `bucket` gets mip levels: always for an HD size, whose
/// texels are minified hardest; the games' 256 follows the platform
/// (`platform`: `world_mips`), so a skin beside them leaves them as they were.
fn bucket_mips(bucket: usize, platform: bool) -> bool {
    bucket > 0 || platform
}

/// Where each model's texture is: a bucket (index into [`HD_BUCKETS`]) and
/// the layer in that bucket's array, and the bind group of each bucket.
pub(super) struct Skins {
    slots: Vec<(usize, u32)>,
    pub(super) groups: Vec<Option<wgpu::BindGroup>>,
}

impl Skins {
    /// The buckets for `textures` (square RGBA8 pictures, 256, 512 or 1024
    /// wide), or `None` when every one is the games' 256: the single array
    /// renderer. `group` makes the bind group of an array's view.
    pub(super) fn new(
        gpu: &Gpu,
        textures: &[&[u8]],
        group: impl Fn(&wgpu::TextureView) -> wgpu::BindGroup,
    ) -> Option<Self> {
        let sides: Vec<usize> = textures.iter().map(|t| square_side(t.len())).collect();
        if sides.iter().all(|&s| s <= MODEL_TEXTURE_SIZE) {
            return None;
        }
        let limits = TextureLimits {
            max_dimension: gpu.device.limits().max_texture_dimension_2d,
            max_layers: gpu.max_layers,
            budget_bytes: BUDGET_BYTES,
            // Counted for the 256 array too: a little over where it has none.
            mips: true,
        };
        let (plan, reduced) = plan_texture_sides(&sides, limits);
        if reduced > 0 {
            // Once per renderer: it is built once per area or model set.
            tracing::warn!(
                "{reduced} of {} model textures drawn smaller than their skins: \
                 the device's texture limits or the {} MiB budget",
                textures.len(),
                BUDGET_BYTES >> 20
            );
        }
        let mut slots = vec![(0, 0); textures.len()];
        let mut groups = Vec::new();
        for (b, &side) in HD_BUCKETS.iter().enumerate() {
            let mut layers: Vec<Cow<[u8]>> = Vec::new();
            for (i, (&p, &s)) in plan.iter().zip(&sides).enumerate() {
                if p != side && !(b == 0 && p == 0) {
                    continue;
                }
                slots[i] = (b, layers.len() as u32);
                layers.push(if s > p && p > 0 {
                    resample_square(textures[i], s, s, p).into()
                } else {
                    textures[i].into()
                });
            }
            if layers.is_empty() && b > 0 {
                groups.push(None);
                continue;
            }
            let refs: Vec<&[u8]> = layers.iter().map(|l| l.as_ref()).collect();
            let view = gpu.texture_array_mips(
                "model textures",
                side as u32,
                side as u32,
                &refs,
                bucket_mips(b, crate::gpu::world_mips()),
            );
            groups.push(Some(group(&view)));
        }
        Some(Self { slots, groups })
    }

    /// The bucket and in-bucket layer an instance's `layer` draws.
    pub(super) fn slot(&self, layer: u32) -> (usize, u32) {
        let i = (layer & LAYER_BITS) as usize;
        self.slots.get(i).copied().unwrap_or((0, i as u32))
    }

    /// Consecutive `instances` of one bucket, as `(bucket, range)`.
    pub(super) fn runs(
        &self,
        instances: &[crate::render::Instance],
    ) -> Vec<(usize, std::ops::Range<u32>)> {
        let mut out: Vec<(usize, std::ops::Range<u32>)> = Vec::new();
        for (i, inst) in instances.iter().enumerate() {
            let bucket = self.slot(inst.layer).0;
            match out.last_mut() {
                Some((b, r)) if *b == bucket => r.end = i as u32 + 1,
                _ => out.push((bucket, i as u32..i as u32 + 1)),
            }
        }
        out
    }

    /// `layer` renumbered into its bucket's array, a tint kept.
    pub(super) fn local_layer(&self, layer: u32) -> u32 {
        (layer & !LAYER_BITS) | self.slot(layer).1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skins(slots: &[(usize, u32)]) -> Skins {
        Skins {
            slots: slots.to_vec(),
            groups: Vec::new(),
        }
    }

    #[test]
    fn a_layer_maps_to_its_bucket_and_keeps_a_tint() {
        let s = skins(&[(0, 0), (2, 0), (1, 0), (0, 1)]);
        assert_eq!(s.slot(1), (2, 0));
        assert_eq!(s.slot(3), (0, 1));
        let tinted = 0x8000_0000 | 0x00ab_c000 | 3;
        assert_eq!(s.local_layer(tinted), 0x8000_0000 | 0x00ab_c000 | 1);
        assert_eq!(s.local_layer(2), 0);
    }

    #[test]
    fn hd_sizes_always_have_mips_and_the_256_array_follows_the_platform() {
        for platform in [false, true] {
            assert_eq!(bucket_mips(0, platform), platform);
            assert!(bucket_mips(1, platform) && bucket_mips(2, platform));
        }
    }

    fn at(layer: u32) -> crate::render::Instance {
        crate::render::Instance {
            offset: [0.0; 3],
            turns: 0.0,
            light: 0.0,
            layer,
            dither: 0.0,
        }
    }

    #[test]
    fn instances_split_into_runs_of_one_size() {
        let s = skins(&[(0, 0), (1, 0), (1, 1), (0, 1)]);
        let inst = [at(0), at(3), at(1), at(2), at(0)];
        assert_eq!(s.runs(&inst), vec![(0, 0..2), (1, 2..4), (0, 4..5)]);
        assert!(s.runs(&[]).is_empty());
    }

    #[test]
    fn a_layer_past_the_list_stays_in_the_first_bucket() {
        let s = skins(&[(1, 0)]);
        assert_eq!(s.slot(7), (0, 7));
        assert_eq!(s.local_layer(7), 7);
    }

    #[test]
    #[ignore = "requires an available wgpu adapter"]
    fn mixed_sizes_build_one_array_each_without_validation_errors() -> anyhow::Result<()> {
        use crate::render::{Globals, ModelRenderer};
        let (gpu, _) = Gpu::offscreen((8, 8))?;
        let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let globals = Globals::new(&gpu);
        let (a, b, c) = (
            vec![255u8; 256 * 256 * 4],
            vec![128u8; 1024 * 1024 * 4],
            vec![64u8; 512 * 512 * 4],
        );
        let r = ModelRenderer::new(&gpu, &globals, &[&a, &b, &c, &a]);
        let sk = r.skins.as_ref().expect("a 1024 skin makes buckets");
        assert_eq!(sk.slot(0), (0, 0));
        assert_eq!(sk.slot(1), (2, 0));
        assert_eq!(sk.slot(2), (1, 0));
        assert_eq!(sk.slot(3), (0, 1));
        assert!(sk.groups[1].is_some() && sk.groups[2].is_some());
        // Only 256 textures: the one array, no buckets.
        assert!(ModelRenderer::new(&gpu, &globals, &[&a, &a])
            .skins
            .is_none());
        if let Some(error) = pollster::block_on(errors.pop()) {
            anyhow::bail!("{error}");
        }
        Ok(())
    }
}
