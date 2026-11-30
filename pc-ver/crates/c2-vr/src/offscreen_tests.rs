//! Draws one pass off screen with the headset's own pipelines, for tests on
//! a Vulkan GPU (no game assets, no headset).

#![allow(unsafe_code)] // Raw Vulkan.

use anyhow::{anyhow, Result};
use ash::vk;

use crate::gpu::{Cleanup, Gpu};
use crate::scene;
use crate::shader_data::Globals;

const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
const DEPTH: vk::Format = vk::Format::D32_SFLOAT;

fn attachment(
    gpu: &Gpu,
    made: &mut Cleanup<'_>,
    size: u32,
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
                    width: size,
                    height: size,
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

/// A square colour and depth target, its pass, and set 0 holding one
/// eye's `Globals`. Dropped after the scene drawn into it is destroyed.
pub(crate) struct Offscreen<'a> {
    gpu: &'a Gpu,
    pub render_pass: vk::RenderPass,
    pub set_layout: vk::DescriptorSetLayout,
    pub set: vk::DescriptorSet,
    size: u32,
    image: vk::Image,
    framebuffer: vk::Framebuffer,
    readback: crate::gpu::Buffer,
    /// Frees all of the above.
    _made: Cleanup<'a>,
}

impl<'a> Offscreen<'a> {
    pub fn new(gpu: &'a Gpu, size: u32, globals: &Globals) -> Result<Self> {
        let dev = &gpu.device;
        // SAFETY: everything made here is ours, used only by `draw`'s
        // submit, which is waited for before `_made` drops.
        unsafe {
            let mut made = Cleanup::new(gpu);
            let render_pass = made.add(scene::render_pass(gpu, COLOR, Some(DEPTH))?);
            let (image, color) = attachment(
                gpu,
                &mut made,
                size,
                COLOR,
                vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
                vk::ImageAspectFlags::COLOR,
            )?;
            let (_, depth) = attachment(
                gpu,
                &mut made,
                size,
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
                        .width(size)
                        .height(size)
                        .layers(1),
                    None,
                )?,
            );
            let uniform = made
                .buffer(gpu.buffer_with(&globals.bytes(), vk::BufferUsageFlags::UNIFORM_BUFFER)?);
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
                u64::from(size * size * 4),
                vk::BufferUsageFlags::TRANSFER_DST,
            )?);

            Ok(Self {
                gpu,
                render_pass,
                set_layout,
                set,
                size,
                image,
                framebuffer,
                readback,
                _made: made,
            })
        }
    }

    /// Records `draw` into the pass over `clear` (depth 1), waits for it and
    /// returns the picture's RGBA8 rows, top first.
    pub fn draw(&self, clear: [u8; 4], draw: impl FnOnce(vk::CommandBuffer)) -> Result<Vec<u8>> {
        let size = self.size;
        let clears = [
            vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: clear.map(|c| f32::from(c) / 255.0),
                },
            },
            vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            },
        ];
        let (gpu, dev) = (self.gpu, &self.gpu.device);
        // SAFETY: the pass, target and readback buffer are ours and live;
        // `submit_once` waits before they are read.
        gpu.submit_once(|cmd| unsafe {
            let extent = vk::Extent2D {
                width: size,
                height: size,
            };
            scene::begin(
                gpu,
                cmd,
                self.render_pass,
                self.framebuffer,
                extent,
                &clears,
            );
            draw(cmd);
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
                    .image(self.image)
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
                self.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.readback.buffer,
                &[vk::BufferImageCopy {
                    image_subresource: vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    },
                    image_extent: vk::Extent3D {
                        width: size,
                        height: size,
                        depth: 1,
                    },
                    ..Default::default()
                }],
            );
        })?;
        Ok(self.readback.read())
    }
}
