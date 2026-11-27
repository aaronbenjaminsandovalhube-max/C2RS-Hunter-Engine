//! Synthetic GPU coverage of the model passes, off screen; no game assets and
//! no headset.

#![allow(unsafe_code)] // Raw Vulkan.

use anyhow::{anyhow, Result};
use ash::vk;
use c2_core::model::{PreparedFace, PreparedModel, MODEL_TEXTURE_SIZE};
use c2_formats::model::face_flags;

use super::{Animals, Posed};
use crate::gpu::{tests::with_device, Cleanup, Gpu};
use crate::scene;

const SIZE: u32 = 64;
const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;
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

/// `Globals` (`common.wgsl`) for clip-space models: identity matrices, no
/// fog, full ambient light.
fn globals() -> Vec<u8> {
    let identity: [f32; 16] = std::array::from_fn(|i| f32::from(u8::from(i % 5 == 0)));
    let mut v = vec![0f32; 72];
    v[..16].copy_from_slice(&identity);
    v[16..32].copy_from_slice(&identity);
    v[40..42].copy_from_slice(&[1.0e9, 2.0e9]); // fog start, end
    v[46..48].copy_from_slice(&[1.0, 1.0]); // brightness, ambient
    v.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

fn attachment(
    gpu: &Gpu,
    made: &mut Cleanup<'_>,
    format: vk::Format,
    usage: vk::ImageUsageFlags,
    aspect: vk::ImageAspectFlags,
) -> Result<(vk::Image, vk::ImageView)> {
    let image = made.image(
        gpu.image(
            &vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(vk::Extent3D {
                    width: SIZE,
                    height: SIZE,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage),
        )?,
    );
    // SAFETY: a view of the image just made.
    let view = made.add(unsafe {
        gpu.device.create_image_view(
            &vk::ImageViewCreateInfo::default()
                .image(image.image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: aspect,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                }),
            None,
        )?
    });
    Ok((image.image, view))
}

#[test]
#[ignore = "needs a Vulkan GPU"]
fn only_flagged_faces_are_cut_out() -> Result<()> {
    with_device(|gpu| {
        let dev = &gpu.device;
        // SAFETY: everything made here is ours, used only by the submit below,
        // which is waited for before `made` drops.
        unsafe {
            let mut made = Cleanup::new(gpu);
            let render_pass = made.add(scene::render_pass(gpu, COLOR, Some(DEPTH))?);
            let (image, color) = attachment(
                gpu,
                &mut made,
                COLOR,
                vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
                vk::ImageAspectFlags::COLOR,
            )?;
            let (_, depth) = attachment(
                gpu,
                &mut made,
                DEPTH,
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
                vk::ImageAspectFlags::DEPTH,
            )?;
            let views = [color, depth];
            let framebuffer = made.add(
                dev.create_framebuffer(
                    &vk::FramebufferCreateInfo::default()
                        .render_pass(render_pass)
                        .attachments(&views)
                        .width(SIZE)
                        .height(SIZE)
                        .layers(1),
                    None,
                )?,
            );

            let uniform =
                made.buffer(gpu.buffer_with(&globals(), vk::BufferUsageFlags::UNIFORM_BUFFER)?);
            let set_layout = made.add(
                dev.create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&[
                        vk::DescriptorSetLayoutBinding::default()
                            .binding(0)
                            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                            .descriptor_count(1)
                            .stage_flags(
                                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            ),
                    ]),
                    None,
                )?,
            );
            let pool = made.add(
                dev.create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(1)
                        .pool_sizes(&[vk::DescriptorPoolSize {
                            ty: vk::DescriptorType::UNIFORM_BUFFER,
                            descriptor_count: 1,
                        }]),
                    None,
                )?,
            );
            let set = *dev
                .allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(pool)
                        .set_layouts(&[set_layout]),
                )?
                .first()
                .ok_or_else(|| anyhow!("no descriptor set"))?;
            let info = [vk::DescriptorBufferInfo {
                buffer: uniform.buffer,
                offset: 0,
                range: vk::WHOLE_SIZE,
            }];
            dev.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&info)],
                &[],
            );
            let readback = made.buffer(gpu.buffer(
                u64::from(SIZE * SIZE * 4),
                vk::BufferUsageFlags::TRANSFER_DST,
            )?);

            let model = model();
            let mut animals = Animals::new(gpu, &[Some(&model)], render_pass, set_layout)?;
            animals.prepare(
                gpu,
                0,
                &[Posed {
                    model: 0,
                    positions: model.positions.clone(),
                    offset: [0.0; 3],
                    turns: 0.0,
                    light: 1.0,
                }],
            )?;

            let area = vk::Rect2D {
                offset: vk::Offset2D::default(),
                extent: vk::Extent2D {
                    width: SIZE,
                    height: SIZE,
                },
            };
            let clears = [
                vk::ClearValue {
                    color: vk::ClearColorValue {
                        float32: CLEAR.map(|c| f32::from(c) / 255.0),
                    },
                },
                vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                },
            ];
            let submitted = gpu.submit_once(|cmd| {
                dev.cmd_begin_render_pass(
                    cmd,
                    &vk::RenderPassBeginInfo::default()
                        .render_pass(render_pass)
                        .framebuffer(framebuffer)
                        .render_area(area)
                        .clear_values(&clears),
                    vk::SubpassContents::INLINE,
                );
                dev.cmd_set_viewport(
                    cmd,
                    0,
                    &[vk::Viewport {
                        x: 0.0,
                        y: 0.0,
                        width: SIZE as f32,
                        height: SIZE as f32,
                        min_depth: 0.0,
                        max_depth: 1.0,
                    }],
                );
                dev.cmd_set_scissor(cmd, 0, &[area]);
                animals.draw(gpu, cmd, 0, set);
                dev.cmd_end_render_pass(cmd);
                dev.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[vk::ImageMemoryBarrier::default()
                        .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                        .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                        .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                        .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .image(image)
                        .subresource_range(vk::ImageSubresourceRange {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            base_mip_level: 0,
                            level_count: 1,
                            base_array_layer: 0,
                            layer_count: 1,
                        })],
                );
                dev.cmd_copy_image_to_buffer(
                    cmd,
                    image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    readback.buffer,
                    &[vk::BufferImageCopy {
                        image_subresource: vk::ImageSubresourceLayers {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            mip_level: 0,
                            base_array_layer: 0,
                            layer_count: 1,
                        },
                        image_extent: vk::Extent3D {
                            width: SIZE,
                            height: SIZE,
                            depth: 1,
                        },
                        ..Default::default()
                    }],
                );
            });
            animals.destroy(gpu);
            submitted?;

            let pixels = readback.read();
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
        }
        Ok(())
    })
}
