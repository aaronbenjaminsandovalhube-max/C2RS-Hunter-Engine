//! Draws one pass off screen with the headset's own pipelines, for tests on
//! a Vulkan GPU (no game assets, no headset).

#![allow(unsafe_code)] // Raw Vulkan.

use anyhow::{anyhow, Result};
use ash::vk;
use c2_core::model::MODEL_TEXTURE_SIZE;
use c2_formats::model::{Face, Mesh, StaticModel, Vertex};
use c2_formats::rsc::{object_flags, Object, ObjectInfo};

use crate::gpu::{Cleanup, Gpu};
use crate::scene;
use crate::shader_data::Globals;

pub(crate) const COLOR: vk::Format = vk::Format::R8G8B8A8_UNORM;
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
    /// For a pass of a compatible kind (`scene::render_pass` in [`COLOR`]
    /// with depth); [`copy_back`](Self::copy_back) after it.
    pub framebuffer: vk::Framebuffer,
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
        // SAFETY: the pass and target are ours and live.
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
            self.copy_back(cmd);
        })?;
        Ok(self.pixels())
    }

    /// The picture's RGBA8 rows, top first, once the work holding
    /// [`copy_back`](Self::copy_back) has been waited for.
    pub fn pixels(&self) -> Vec<u8> {
        self.readback.read()
    }

    /// Records the copy of the picture for [`pixels`](Self::pixels), after
    /// the pass that drew into [`framebuffer`](Self::framebuffer).
    pub fn copy_back(&self, cmd: vk::CommandBuffer) {
        let size = self.size;
        let dev = &self.gpu.device;
        // SAFETY: `cmd` is recording outside a render pass; the image and
        // readback buffer are ours and live until the caller has waited.
        unsafe {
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
        }
    }
}

/// A white, ground-lit square facing +z, 1000 world units across.
pub(crate) fn billboard() -> Object {
    let vertices = [
        (-250.0, -250.0),
        (250.0, -250.0),
        (250.0, 250.0),
        (-250.0, 250.0),
    ]
    .map(|(x, y)| Vertex {
        x,
        y,
        z: 0.0,
        owner: 0,
        hide: 0,
    })
    .to_vec();
    let faces = [[0, 1, 2], [0, 2, 3]]
        .map(|v| Face {
            v,
            tu: [128; 3],
            tv: [128; 3],
            flags: 0,
            dmask: 0,
            distant: 0,
            next: 0,
            group: 0,
            reserved: [0; 12],
        })
        .to_vec();
    Object {
        info: ObjectInfo {
            radius: 0,
            y_lo: 0,
            y_hi: 0,
            line_length: 0,
            line_intensity: 0,
            circle_radius: 0,
            circle_intensity: 0,
            flags: object_flags::GROUND_LIGHT | object_flags::NO_BMP,
            grass_radius: 0,
            default_light: 0,
            last_ani_time: 0,
            bound_r: 0.0,
            reserved: [0; 16],
        },
        model: StaticModel {
            mesh: Mesh {
                vertices,
                faces,
                texture: vec![0x7fff; MODEL_TEXTURE_SIZE * MODEL_TEXTURE_SIZE],
            },
            bones: Vec::new(),
        },
        sprite: Vec::new(),
        animation: None,
    }
}
