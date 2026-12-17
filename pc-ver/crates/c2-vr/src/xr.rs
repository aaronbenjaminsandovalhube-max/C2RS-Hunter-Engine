//! The headset: an OpenXR session drawn with Vulkan (`XR_KHR_vulkan_enable2`,
//! after the `openxr` crate's `vulkan` example), and the frame loop that
//! hands each frame to a [`Scene`] (the test scene, an area).
//!
//! The runtime picks the GPU and creates the Vulkan instance and device;
//! each eye is drawn into its own layer of one swapchain. Head and
//! controller poses are read every frame in the stage space (floor at 0)
//! or, where the runtime has none (Monado's PS VR2 driver), the local space,
//! its floor put `EYE_HEIGHT_M` below the head's first pose; likewise a
//! stage floor that puts the head implausibly low. Quitting: the runtime's
//! own quit (SteamVR dashboard), the scene's (`Scene::next`), the left
//! controller's menu button or the pad's - (unless the scene takes them,
//! `Scene::handles_back`), or the time limit. A scene can hand over to
//! another, which is built on the same swapchain.

#![allow(unsafe_code)] // Vulkan and OpenXR handles cross the FFI boundary here.

use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use ash::vk::{self, Handle};
use glam::{Quat, Vec2, Vec3};
use openxr as xr;

use crate::gpu::{Cleanup, Gpu};
use crate::scene::{Eye, Frame, Input, MakeScene, Next, Pose, Ray, Scene};

const VIEW_TYPE: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
const VIEWS: usize = 2;
/// Frames in flight (per-frame buffers in the scenes).
pub const DEPTH: usize = 2;
/// A stage floor less than this below the head is taken as wrong (Monado's
/// PS VR2 floor has put a standing head 0.86 m up, and below 0).
const MIN_HEAD_M: f32 = 1.2;

/// What a run measured, printed at the end.
pub struct Report {
    pub runtime: String,
    pub system: String,
    pub resolution: (u32, u32),
    pub frames: u64,
    pub skipped: u64,
    pub seconds: f32,
    /// The slowest frame's CPU time (waiting for the frame excluded), ms.
    pub worst_cpu_ms: f32,
}

/// Swapchain formats wanted, best first (sRGB: the scenes write linear
/// colour).
const FORMATS: [vk::Format; 4] = [
    vk::Format::R8G8B8A8_SRGB,
    vk::Format::B8G8R8A8_SRGB,
    vk::Format::R8G8B8A8_UNORM,
    vk::Format::B8G8R8A8_UNORM,
];

/// A text for errors from the runtime (`xr::sys::Result`).
fn xr_err(what: &'static str) -> impl FnOnce(xr::sys::Result) -> anyhow::Error {
    move |e| anyhow!("{what}: {e}")
}

struct Actions {
    set: xr::ActionSet,
    left: xr::Action<xr::Posef>,
    right: xr::Action<xr::Posef>,
    left_aim: xr::Action<xr::Posef>,
    right_aim: xr::Action<xr::Posef>,
    quit: xr::Action<bool>,
    walk: xr::Action<xr::Vector2f>,
    turn: xr::Action<xr::Vector2f>,
    select: [xr::Action<bool>; 2],
    /// The grip buttons (squeeze): hold the gun.
    grab: [xr::Action<bool>; 2],
    buzz: [xr::Action<xr::Haptic>; 2],
}

impl Actions {
    fn new(instance: &xr::Instance, sense: bool) -> Result<Self> {
        let set = instance
            .create_action_set("hunt", "Hunt", 0)
            .map_err(xr_err("creating actions"))?;
        let e = xr_err("creating actions");
        let a = Self {
            left: set
                .create_action("left_hand", "Left hand", &[])
                .map_err(e)?,
            right: set
                .create_action("right_hand", "Right hand", &[])
                .map_err(xr_err("creating actions"))?,
            left_aim: set
                .create_action("left_aim", "Left hand pointing", &[])
                .map_err(xr_err("creating actions"))?,
            right_aim: set
                .create_action("right_aim", "Right hand pointing", &[])
                .map_err(xr_err("creating actions"))?,
            select: [
                set.create_action("left_select", "Select (left)", &[])
                    .map_err(xr_err("creating actions"))?,
                set.create_action("right_select", "Select (right)", &[])
                    .map_err(xr_err("creating actions"))?,
            ],
            grab: [
                set.create_action("left_grab", "Grab (left)", &[])
                    .map_err(xr_err("creating actions"))?,
                set.create_action("right_grab", "Grab (right)", &[])
                    .map_err(xr_err("creating actions"))?,
            ],
            buzz: [
                set.create_action("left_buzz", "Vibrate (left)", &[])
                    .map_err(xr_err("creating actions"))?,
                set.create_action("right_buzz", "Vibrate (right)", &[])
                    .map_err(xr_err("creating actions"))?,
            ],
            quit: set
                .create_action("quit", "Quit", &[])
                .map_err(xr_err("creating actions"))?,
            walk: set
                .create_action("walk", "Walk", &[])
                .map_err(xr_err("creating actions"))?,
            turn: set
                .create_action("turn", "Turn", &[])
                .map_err(xr_err("creating actions"))?,
            set,
        };
        a.suggest(instance);
        if sense {
            a.suggest_sense(instance);
        }
        Ok(a)
    }

    /// The bindings every profile shares: the poses per hand, the triggers,
    /// the grip buttons (`squeeze`, if the controller has them) and the
    /// vibration.
    fn hand_bindings<'a>(
        &'a self,
        instance: &xr::Instance,
        trigger: &str,
        squeeze: Option<&str>,
    ) -> std::result::Result<Vec<xr::Binding<'a>>, xr::sys::Result> {
        let path = |p: &str| instance.string_to_path(p);
        let mut b = vec![
            xr::Binding::new(&self.left, path("/user/hand/left/input/grip/pose")?),
            xr::Binding::new(&self.right, path("/user/hand/right/input/grip/pose")?),
            xr::Binding::new(&self.left_aim, path("/user/hand/left/input/aim/pose")?),
            xr::Binding::new(&self.right_aim, path("/user/hand/right/input/aim/pose")?),
        ];
        for (k, hand) in ["left", "right"].into_iter().enumerate() {
            b.push(xr::Binding::new(
                &self.select[k],
                path(&format!("/user/hand/{hand}/input/{trigger}"))?,
            ));
            if let Some(sq) = squeeze {
                b.push(xr::Binding::new(
                    &self.grab[k],
                    path(&format!("/user/hand/{hand}/input/{sq}"))?,
                ));
            }
            b.push(xr::Binding::new(
                &self.buzz[k],
                path(&format!("/user/hand/{hand}/output/haptic"))?,
            ));
        }
        Ok(b)
    }

    /// The poses per hand, the quit button, the sticks, the triggers and the
    /// grip buttons, for each controller kind OpenXR names (the runtime
    /// takes the ones it has).
    fn suggest(&self, instance: &xr::Instance) {
        // (profile, quit button, stick or trackpad, trigger, grip button)
        type Profile<'a> = (
            &'a str,
            Option<&'a str>,
            Option<&'a str>,
            &'a str,
            Option<&'a str>,
        );
        let profiles: [Profile; 5] = [
            (
                "/interaction_profiles/khr/simple_controller",
                Some("/user/hand/left/input/menu/click"),
                None,
                "select/click",
                None,
            ),
            (
                "/interaction_profiles/valve/index_controller",
                Some("/user/hand/left/input/b/click"),
                Some("thumbstick"),
                "trigger/click",
                Some("squeeze/value"),
            ),
            (
                "/interaction_profiles/oculus/touch_controller",
                Some("/user/hand/left/input/menu/click"),
                Some("thumbstick"),
                "trigger/value",
                Some("squeeze/value"),
            ),
            (
                "/interaction_profiles/htc/vive_controller",
                Some("/user/hand/left/input/menu/click"),
                Some("trackpad"),
                "trigger/click",
                Some("squeeze/click"),
            ),
            (
                "/interaction_profiles/microsoft/motion_controller",
                None,
                Some("thumbstick"),
                "trigger/value",
                Some("squeeze/click"),
            ),
        ];
        for (profile, quit, stick, trigger, squeeze) in profiles {
            let path = |p: &str| instance.string_to_path(p);
            let r = (|| -> std::result::Result<(), xr::sys::Result> {
                let mut b = self.hand_bindings(instance, trigger, squeeze)?;
                if let Some(q) = quit {
                    b.push(xr::Binding::new(&self.quit, path(q)?));
                }
                if let Some(s) = stick {
                    b.push(xr::Binding::new(
                        &self.walk,
                        path(&format!("/user/hand/left/input/{s}"))?,
                    ));
                    b.push(xr::Binding::new(
                        &self.turn,
                        path(&format!("/user/hand/right/input/{s}"))?,
                    ));
                }
                instance.suggest_interaction_profile_bindings(path(profile)?, &b)
            })();
            if let Err(e) = r {
                println!("  controller bindings for {profile}: {e}");
            }
        }
    }

    /// The PS VR2 Sense controllers under Monado (`XR_MNDX_...pssense...`):
    /// the profile's input names aren't published where we could read them,
    /// so the likeliest sets are tried, fullest first, and the one taken is
    /// printed.
    fn suggest_sense(&self, instance: &xr::Instance) {
        let profile = "/interaction_profiles/mndx/pssense_controller_mndx";
        // (trigger, grip button, stick)
        let tries: [(&str, Option<&str>, Option<&str>); 3] = [
            ("trigger/value", Some("squeeze/value"), Some("thumbstick")),
            ("trigger/value", None, Some("thumbstick")),
            ("trigger/value", None, None),
        ];
        for (trigger, squeeze, stick) in tries {
            let path = |p: &str| instance.string_to_path(p);
            let r = (|| -> std::result::Result<(), xr::sys::Result> {
                let mut b = self.hand_bindings(instance, trigger, squeeze)?;
                if let Some(s) = stick {
                    b.push(xr::Binding::new(
                        &self.walk,
                        path(&format!("/user/hand/left/input/{s}"))?,
                    ));
                    b.push(xr::Binding::new(
                        &self.turn,
                        path(&format!("/user/hand/right/input/{s}"))?,
                    ));
                }
                instance.suggest_interaction_profile_bindings(path(profile)?, &b)
            })();
            match r {
                Ok(()) => {
                    println!(
                        "  Sense controllers: {trigger}{}{}",
                        squeeze.map_or(String::new(), |s| format!(", grip {s}")),
                        stick.map_or(String::new(), |s| format!(", {s}"))
                    );
                    return;
                }
                Err(e) => println!("  Sense controller bindings ({trigger}, {squeeze:?}): {e}"),
            }
        }
    }
}

fn eye(v: &xr::View) -> Eye {
    let (p, o, f) = (v.pose.position, v.pose.orientation, v.fov);
    Eye {
        pos: Vec3::new(p.x, p.y, p.z),
        rot: Quat::from_xyzw(o.x, o.y, o.z, o.w),
        tan: [
            f.angle_left.tan(),
            f.angle_right.tan(),
            f.angle_up.tan(),
            f.angle_down.tan(),
        ],
    }
}

/// Runs the scene `make` builds until the runtime or the player quits, or
/// for `limit` (tests, and headsets without controllers).
pub fn run(make: MakeScene, limit: Option<Duration>) -> Result<Report> {
    // SAFETY: the system's OpenXR loader, which the spec defines.
    let entry = unsafe { xr::Entry::load(&()) }.map_err(|e| {
        anyhow!("the OpenXR loader (libopenxr_loader / openxr_loader.dll) didn't load: {e}")
    })?;
    let available = entry
        .enumerate_extensions()
        .map_err(xr_err("listing OpenXR extensions"))?;
    if !available.khr_vulkan_enable2 {
        bail!("this OpenXR runtime can't draw with Vulkan (no XR_KHR_vulkan_enable2)");
    }
    let mut exts = xr::ExtensionSet::default();
    exts.khr_vulkan_enable2 = true;
    // Monado's PS VR2 Sense controller profile, where the runtime has it.
    let sense: Vec<Vec<u8>> = available
        .other
        .iter()
        .filter(|n| {
            String::from_utf8_lossy(n)
                .to_ascii_lowercase()
                .contains("pssense")
        })
        .cloned()
        .collect();
    for n in &sense {
        println!("OpenXR extension: {}", String::from_utf8_lossy(n));
    }
    exts.other.clone_from(&sense);
    let instance = entry
        .create_instance(
            &xr::ApplicationInfo {
                application_name: "Carnivores 2 (Rust) VR",
                application_version: 0,
                engine_name: "c2rs",
                engine_version: 0,
                api_version: xr::Version::new(1, 0, 0),
            },
            &exts,
            &[],
            &(),
        )
        .map_err(xr_err("starting OpenXR (is SteamVR or Monado running?)"))?;
    let props = instance
        .properties()
        .map_err(xr_err("reading the runtime"))?;
    let runtime = format!("{} {}", props.runtime_name, props.runtime_version);
    println!("OpenXR runtime: {runtime}");
    let system = instance
        .system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)
        .map_err(xr_err("finding the headset (is it connected and on?)"))?;
    let system_name = instance
        .system_properties(system)
        .map(|p| p.system_name)
        .unwrap_or_default();
    println!("Headset: {system_name}");
    let blend = *instance
        .enumerate_environment_blend_modes(system, VIEW_TYPE)
        .map_err(xr_err("reading blend modes"))?
        .first()
        .ok_or_else(|| anyhow!("the runtime offers no blend mode"))?;
    let reqs = instance
        .graphics_requirements::<xr::Vulkan>(system)
        .map_err(xr_err("reading the runtime's Vulkan needs"))?;
    if xr::Version::new(1, 1, 0) < reqs.min_api_version_supported {
        bail!(
            "the runtime needs Vulkan {} or newer",
            reqs.min_api_version_supported
        );
    }

    // SAFETY: from here on, Vulkan objects are made by the runtime for this
    // instance and destroyed below, after every OpenXR handle using them.
    unsafe {
        let vk_entry = ash::Entry::load().context("loading Vulkan")?;
        let get_proc = std::mem::transmute::<
            vk::PFN_vkGetInstanceProcAddr,
            xr::sys::platform::VkGetInstanceProcAddr,
        >(vk_entry.static_fn().get_instance_proc_addr);
        let app = vk::ApplicationInfo::default().api_version(vk::make_api_version(0, 1, 1, 0));
        let raw = instance
            .create_vulkan_instance(
                system,
                get_proc,
                &vk::InstanceCreateInfo::default().application_info(&app) as *const _ as *const _,
            )
            .map_err(xr_err("creating the Vulkan instance"))?
            .map_err(|e| anyhow!("Vulkan instance: {}", vk::Result::from_raw(e)))?;
        let vk_instance =
            ash::Instance::load(vk_entry.static_fn(), vk::Instance::from_raw(raw as _));
        let made = (|| -> Result<_> {
            let physical = vk::PhysicalDevice::from_raw(
                instance
                    .vulkan_graphics_device(system, vk_instance.handle().as_raw() as _)
                    .map_err(xr_err("finding the headset's GPU"))? as _,
            );
            println!(
                "GPU: {}",
                vk_instance
                    .get_physical_device_properties(physical)
                    .device_name_as_c_str()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            );
            let family = vk_instance
                .get_physical_device_queue_family_properties(physical)
                .iter()
                .position(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
                .ok_or_else(|| anyhow!("the GPU has no graphics queue"))?
                as u32;
            let raw = instance
                .create_vulkan_device(
                    system,
                    get_proc,
                    physical.as_raw() as _,
                    &vk::DeviceCreateInfo::default().queue_create_infos(&[
                        vk::DeviceQueueCreateInfo::default()
                            .queue_family_index(family)
                            .queue_priorities(&[1.0]),
                    ]) as *const _ as *const _,
                )
                .map_err(xr_err("creating the Vulkan device"))?
                .map_err(|e| anyhow!("Vulkan device: {}", vk::Result::from_raw(e)))?;
            let device = ash::Device::load(vk_instance.fp_v1_0(), vk::Device::from_raw(raw as _));
            Ok((physical, family, device))
        })();
        let (physical, family, device) = match made {
            Ok(m) => m,
            Err(e) => {
                // No device was made: the instance is all there is to free.
                vk_instance.destroy_instance(None);
                return Err(e);
            }
        };
        let gpu = Gpu::new(vk_instance, device, physical, family);

        let result = session(
            &instance,
            system,
            blend,
            &gpu,
            make,
            limit,
            !sense.is_empty(),
        );
        let _ = gpu.device.device_wait_idle();
        gpu.device.destroy_device(None);
        gpu.instance.destroy_instance(None);
        let (frames, skipped, seconds, worst_cpu_ms, resolution) = result?;
        Ok(Report {
            runtime,
            system: system_name,
            resolution,
            frames,
            skipped,
            seconds,
            worst_cpu_ms,
        })
    }
}

type Measured = (u64, u64, f32, f32, (u32, u32));

/// The session on `gpu`: everything that must go before the device does.
fn session(
    instance: &xr::Instance,
    system: xr::SystemId,
    blend: xr::EnvironmentBlendMode,
    gpu: &Gpu,
    make: MakeScene,
    limit: Option<Duration>,
    sense: bool,
) -> Result<Measured> {
    // SAFETY: the handles are the runtime's own, for this system.
    let (session, mut frame_wait, mut frame_stream) = unsafe {
        instance.create_session::<xr::Vulkan>(
            system,
            &xr::vulkan::SessionCreateInfo {
                instance: gpu.instance.handle().as_raw() as _,
                physical_device: gpu.physical.as_raw() as _,
                device: gpu.device.handle().as_raw() as _,
                queue_family_index: gpu.family,
                queue_index: 0,
            },
        )
    }
    .map_err(xr_err("starting the VR session"))?;
    let formats = session
        .enumerate_swapchain_formats()
        .map_err(xr_err("reading swapchain formats"))?;
    let format = FORMATS
        .into_iter()
        .find(|f| formats.contains(&(f.as_raw() as u32)))
        .ok_or_else(|| anyhow!("the runtime offers no 8-bit colour format"))?;

    let actions = Actions::new(instance, sense)?;
    session
        .attach_action_sets(&[&actions.set])
        .map_err(xr_err("attaching actions"))?;
    let hand_spaces = [&actions.left, &actions.right]
        .map(|a| a.create_space(&session, xr::Path::NULL, xr::Posef::IDENTITY));
    let [Ok(left_space), Ok(right_space)] = hand_spaces else {
        bail!("creating hand spaces failed");
    };
    let aim_spaces = [&actions.left_aim, &actions.right_aim]
        .map(|a| a.create_space(&session, xr::Path::NULL, xr::Posef::IDENTITY));
    let [Ok(left_aim), Ok(right_aim)] = aim_spaces else {
        bail!("creating hand spaces failed");
    };
    let stage_ok = session
        .enumerate_reference_spaces()
        .map(|s| s.contains(&xr::ReferenceSpaceType::STAGE))
        .unwrap_or(false);
    let (space_type, floor) = if stage_ok {
        (xr::ReferenceSpaceType::STAGE, Some(0.0))
    } else {
        println!(
            "No room-scale (stage) space: where your head starts is taken as standing eye height."
        );
        (xr::ReferenceSpaceType::LOCAL, None)
    };
    let space = session
        .create_reference_space(space_type, xr::Posef::IDENTITY)
        .map_err(xr_err("creating the tracking space"))?;

    let views = instance
        .enumerate_view_configuration_views(system, VIEW_TYPE)
        .map_err(xr_err("reading the eye views"))?;
    if views.len() != VIEWS
        || views[0].recommended_image_rect_width != views[1].recommended_image_rect_width
    {
        bail!("the headset doesn't have two same-sized eye views");
    }
    let extent = vk::Extent2D {
        width: views[0].recommended_image_rect_width,
        height: views[0].recommended_image_rect_height,
    };
    println!("Per eye: {} x {}", extent.width, extent.height);
    let mut swapchain = session
        .create_swapchain(&xr::SwapchainCreateInfo {
            create_flags: xr::SwapchainCreateFlags::EMPTY,
            usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT,
            format: format.as_raw() as _,
            sample_count: 1,
            width: extent.width,
            height: extent.height,
            face_count: 1,
            array_size: VIEWS as u32,
            mip_count: 1,
        })
        .map_err(xr_err("creating the swapchain"))?;

    let mut scene = make(gpu, format)?;
    let mut targets = Targets::default();
    let looped = (|| -> Result<Measured> {
        let images: Vec<vk::Image> = swapchain
            .enumerate_images()
            .map_err(xr_err("reading swapchain images"))?
            .into_iter()
            .map(vk::Image::from_raw)
            .collect();
        targets.build(gpu, scene.as_mut(), &images, format, extent)?;
        frame_loop(FrameLoop {
            instance,
            session: &session,
            frame_wait: &mut frame_wait,
            frame_stream: &mut frame_stream,
            swapchain: &mut swapchain,
            actions: &actions,
            hands: [&left_space, &right_space],
            aims: [&left_aim, &right_aim],
            space: &space,
            blend,
            floor,
            extent,
            format,
            images: &images,
            gpu,
            scene: &mut scene,
            targets: &mut targets,
            limit,
        })
    })();
    // OpenXR first (it may still use the Vulkan objects), then ours.
    drop((
        swapchain,
        space,
        left_space,
        right_space,
        left_aim,
        right_aim,
        actions,
        frame_stream,
        frame_wait,
        session,
    ));
    // SAFETY: the session is gone; nothing else uses the GPU.
    unsafe {
        let _ = gpu.device.device_wait_idle();
    }
    targets.destroy(gpu);
    scene.destroy(gpu);
    looped
}

/// Per swapchain image, per eye: the colour layer's view and framebuffer.
#[derive(Default)]
struct Targets {
    views: Vec<vk::ImageView>,
    framebuffers: Vec<[vk::Framebuffer; 2]>,
}

impl Targets {
    /// The scene's framebuffers on every swapchain image.
    fn build(
        &mut self,
        gpu: &Gpu,
        scene: &mut dyn Scene,
        images: &[vk::Image],
        format: vk::Format,
        extent: vk::Extent2D,
    ) -> Result<()> {
        let extra = scene.eye_targets(gpu, extent)?;
        for &image in images {
            self.add(gpu, &*scene, image, format, extent, &extra)?;
        }
        Ok(())
    }

    fn add(
        &mut self,
        gpu: &Gpu,
        scene: &dyn Scene,
        image: vk::Image,
        format: vk::Format,
        extent: vk::Extent2D,
        extra: &[Vec<vk::ImageView>; 2],
    ) -> Result<()> {
        // Listed before they are made, so `destroy` frees a half-made pair
        // (destroying a null framebuffer does nothing).
        self.framebuffers.push([vk::Framebuffer::null(); 2]);
        let image_index = self.framebuffers.len() - 1;
        for (layer, extra) in extra.iter().enumerate() {
            // SAFETY: views and framebuffers of the runtime's image, kept
            // until `destroy`.
            unsafe {
                let view = gpu.device.create_image_view(
                    &vk::ImageViewCreateInfo::default()
                        .image(image)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .format(format)
                        .subresource_range(vk::ImageSubresourceRange {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            base_mip_level: 0,
                            level_count: 1,
                            base_array_layer: layer as u32,
                            layer_count: 1,
                        }),
                    None,
                )?;
                self.views.push(view);
                let mut attachments = vec![view];
                attachments.extend(extra);
                self.framebuffers[image_index][layer] = gpu.device.create_framebuffer(
                    &vk::FramebufferCreateInfo::default()
                        .render_pass(scene.render_pass())
                        .width(extent.width)
                        .height(extent.height)
                        .attachments(&attachments)
                        .layers(1),
                    None,
                )?;
            }
        }
        Ok(())
    }

    fn destroy(&mut self, gpu: &Gpu) {
        // SAFETY: the GPU is idle.
        unsafe {
            for fb in self.framebuffers.drain(..).flatten() {
                gpu.device.destroy_framebuffer(fb, None);
            }
            for v in self.views.drain(..) {
                gpu.device.destroy_image_view(v, None);
            }
        }
    }
}

struct FrameLoop<'a> {
    instance: &'a xr::Instance,
    session: &'a xr::Session<xr::Vulkan>,
    frame_wait: &'a mut xr::FrameWaiter,
    frame_stream: &'a mut xr::FrameStream<xr::Vulkan>,
    swapchain: &'a mut xr::Swapchain<xr::Vulkan>,
    actions: &'a Actions,
    hands: [&'a xr::Space; 2],
    aims: [&'a xr::Space; 2],
    space: &'a xr::Space,
    blend: xr::EnvironmentBlendMode,
    /// The tracking space's floor; `None`: set from the first head pose.
    floor: Option<f32>,
    extent: vk::Extent2D,
    format: vk::Format,
    images: &'a [vk::Image],
    gpu: &'a Gpu,
    /// Swapped for the next one when it asks (`Scene::next`).
    scene: &'a mut Box<dyn Scene>,
    targets: &'a mut Targets,
    limit: Option<Duration>,
}

/// In the scene's place while the next one is made: nothing to free.
struct Gone;

impl Scene for Gone {
    fn render_pass(&self) -> vk::RenderPass {
        vk::RenderPass::null()
    }
    fn eye_targets(&mut self, _: &Gpu, _: vk::Extent2D) -> Result<[Vec<vk::ImageView>; 2]> {
        bail!("no scene")
    }
    fn record(&mut self, _: &Gpu, _: &Frame) -> Result<()> {
        bail!("no scene")
    }
    fn destroy(&mut self, _: &Gpu) {}
}

fn pose(p: &xr::Posef) -> Pose {
    let (o, q) = (p.position, p.orientation);
    Pose {
        pos: Vec3::new(o.x, o.y, o.z),
        rot: Quat::from_xyzw(q.x, q.y, q.z, q.w),
    }
}

fn frame_loop(l: FrameLoop<'_>) -> Result<Measured> {
    let gpu = l.gpu;
    let dev = &gpu.device;
    // SAFETY: a pool (its buffers go with it) and fences on our device,
    // which `made` frees when this returns, after the device is idle.
    let mut made = unsafe { Cleanup::new(gpu) };
    let (cmds, fences) = unsafe {
        let pool = made.add(
            dev.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(gpu.family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?,
        );
        let cmds = dev.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(pool)
                .command_buffer_count(DEPTH as u32),
        )?;
        let mut fences = Vec::new();
        for _ in 0..DEPTH {
            fences.push(made.add(dev.create_fence(
                &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                None,
            )?));
        }
        (cmds, fences)
    };

    let start = Instant::now();
    let (mut frames, mut skipped, mut worst_cpu) = (0u64, 0u64, 0f32);
    let mut events = xr::EventDataBuffer::new();
    let (mut running, mut exiting) = (false, false);
    let mut slot = 0usize;
    let mut hands_seen = [false; 2];
    let mut turn_held = false;
    // A gamepad walks and turns too (headsets without controllers: the PS
    // VR2 under Monado); its - / Select quits.
    let mut pads = c2_pad::Pads::new();
    for name in pads.names() {
        println!("Gamepad: {name} (left stick walks, right stick turns, its click recentres, - / Select quits)");
    }
    let mut floor = l.floor;
    let mut head_reported = false;
    let mut last = Instant::now();
    let r = (|| -> Result<()> {
        'frames: loop {
            while let Some(ev) = l
                .instance
                .poll_event(&mut events)
                .map_err(xr_err("reading runtime events"))?
            {
                match ev {
                    xr::Event::SessionStateChanged(e) => match e.state() {
                        xr::SessionState::READY => {
                            l.session
                                .begin(VIEW_TYPE)
                                .map_err(xr_err("beginning the session"))?;
                            running = true;
                            println!("In the headset now. Left menu button (Index: B) quits.");
                        }
                        xr::SessionState::STOPPING => {
                            l.session.end().map_err(xr_err("ending the session"))?;
                            running = false;
                        }
                        xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => {
                            break 'frames;
                        }
                        _ => {}
                    },
                    xr::Event::InstanceLossPending(_) => break 'frames,
                    xr::Event::InteractionProfileChanged(_) => {
                        for hand in ["left", "right"] {
                            let name = l
                                .instance
                                .string_to_path(&format!("/user/hand/{hand}"))
                                .and_then(|p| l.session.current_interaction_profile(p))
                                .and_then(|p| {
                                    if p == xr::Path::NULL {
                                        Ok("none".to_string())
                                    } else {
                                        l.instance.path_to_string(p)
                                    }
                                });
                            if let Ok(name) = name {
                                println!("Controller profile ({hand}): {name}");
                            }
                        }
                    }
                    _ => {}
                }
            }
            let timed_out = l.limit.is_some_and(|t| start.elapsed() >= t);
            if !running {
                if timed_out {
                    break 'frames;
                }
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            let state = l.frame_wait.wait().map_err(xr_err("waiting for a frame"))?;
            let cpu = Instant::now();
            let dt = last.elapsed().as_secs_f32().min(0.1);
            last = Instant::now();
            l.frame_stream
                .begin()
                .map_err(xr_err("beginning a frame"))?;
            if !state.should_render {
                skipped += 1;
                l.frame_stream
                    .end(state.predicted_display_time, l.blend, &[])
                    .map_err(xr_err("ending a frame"))?;
                continue;
            }

            let a = l.actions;
            l.session
                .sync_actions(&[(&a.set).into()])
                .map_err(xr_err("reading controllers"))?;
            let went_down = |act: &xr::Action<bool>| {
                act.state(l.session, xr::Path::NULL)
                    .is_ok_and(|s| s.current_state && s.changed_since_last_sync)
            };
            let pad = pads.poll();
            let back = went_down(&a.quit) || pad.pressed(c2_pad::Action::Exit);
            let recenter = pad.pressed(c2_pad::Action::Recenter);
            if !exiting && ((back && !l.scene.handles_back()) || timed_out) {
                exiting = true;
                // A refused request would leave nothing to end the loop.
                if l.session.request_exit().is_err() {
                    break 'frames;
                }
            }
            let stick = |act: &xr::Action<xr::Vector2f>| {
                act.state(l.session, xr::Path::NULL)
                    .ok()
                    .filter(|s| s.is_active)
                    .map_or(Vec2::ZERO, |s| {
                        Vec2::new(s.current_state.x, s.current_state.y)
                    })
            };
            let turn = match stick(&a.turn).x {
                t if t != 0.0 => t,
                _ => pad.look[0],
            };
            let snap_turn = if turn.abs() > 0.6 && !turn_held {
                turn_held = true;
                turn.signum() as i32
            } else {
                if turn.abs() < 0.3 {
                    turn_held = false;
                }
                0
            };
            let held = |act: &xr::Action<bool>| {
                act.state(l.session, xr::Path::NULL)
                    .is_ok_and(|s| s.is_active && s.current_state)
            };
            let posed = |spaces: [&xr::Space; 2]| {
                spaces.map(|s| {
                    s.locate(l.space, state.predicted_display_time)
                        .ok()
                        .filter(|loc| {
                            loc.location_flags.contains(
                                xr::SpaceLocationFlags::POSITION_VALID
                                    | xr::SpaceLocationFlags::ORIENTATION_VALID,
                            )
                        })
                        .map(|loc| pose(&loc.pose))
                })
            };
            let pointer = posed(l.aims);
            let grip = posed(l.hands);
            let aim = pointer.map(|p| {
                p.map(|p| Ray {
                    pos: p.pos,
                    dir: p.rot * Vec3::NEG_Z,
                })
            });
            let input = Input {
                walk: match stick(&a.walk) {
                    w if w != Vec2::ZERO => w,
                    _ => Vec2::from(pad.walk),
                },
                snap_turn,
                aim,
                select: [went_down(&a.select[0]), went_down(&a.select[1])],
                trigger: [held(&a.select[0]), held(&a.select[1])],
                grab: [held(&a.grab[0]), held(&a.grab[1])],
                grip,
                pointer,
                back,
                recenter,
                pad,
            };
            let mut hands = [None; 2];
            for (i, h) in l.hands.iter().enumerate() {
                if let Ok(loc) = h.locate(l.space, state.predicted_display_time) {
                    if loc
                        .location_flags
                        .contains(xr::SpaceLocationFlags::POSITION_VALID)
                    {
                        let p = loc.pose.position;
                        hands[i] = Some(Vec3::new(p.x, p.y, p.z));
                        if !hands_seen[i] {
                            hands_seen[i] = true;
                            println!("{} controller tracked", ["Left", "Right"][i]);
                        }
                    }
                }
            }
            let (_, views) = l
                .session
                .locate_views(VIEW_TYPE, state.predicted_display_time, l.space)
                .map_err(xr_err("locating the eyes"))?;
            if views.len() < VIEWS {
                bail!("the runtime located {} eyes", views.len());
            }
            let eyes = [eye(&views[0]), eye(&views[1])];
            let head_y = (eyes[0].pos.y + eyes[1].pos.y) * 0.5;
            if !head_reported {
                head_reported = true;
                println!("Head starts {head_y:.2} m up in the tracking space.");
                if floor.is_some_and(|f| head_y - f < MIN_HEAD_M) {
                    println!(
                        "  Too low to trust that floor: the head is taken as standing eye height."
                    );
                    floor = None;
                }
            }
            if recenter {
                println!("Recentred: the head is standing eye height now.");
                floor = None;
            }
            let floor = *floor.get_or_insert(head_y - crate::scene::EYE_HEIGHT_M);

            let index = l
                .swapchain
                .acquire_image()
                .map_err(xr_err("taking a swapchain image"))? as usize;
            let framebuffers = *l
                .targets
                .framebuffers
                .get(index)
                .ok_or_else(|| anyhow!("swapchain image {index} unknown"))?;
            let cmd = cmds[slot];
            // SAFETY: this slot's fence guards its command buffer and the
            // scene's per-slot buffers. It is reset only just before the
            // submit that signals it again, so every fence stays waitable
            // whatever fails in between.
            unsafe {
                dev.wait_for_fences(&[fences[slot]], true, u64::MAX)?;
                dev.begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )?;
            }
            l.scene.record(
                gpu,
                &Frame {
                    cmd,
                    slot,
                    eyes,
                    hands,
                    floor,
                    extent: l.extent,
                    framebuffers,
                    dt,
                    input,
                },
            )?;
            for (act, buzz) in a.buzz.iter().zip(l.scene.haptics()) {
                let Some(b) = buzz else { continue };
                let v = xr::HapticVibration::new()
                    .amplitude(b.amplitude.clamp(0.0, 1.0))
                    .frequency(xr::FREQUENCY_UNSPECIFIED)
                    .duration(xr::Duration::from_nanos((b.seconds * 1e9) as i64));
                // A controller without vibration is fine.
                let _ = act.apply_feedback(l.session, xr::Path::NULL, &v);
            }
            l.swapchain
                .wait_image(xr::Duration::INFINITE)
                .map_err(xr_err("waiting for a swapchain image"))?;
            // SAFETY: the command buffer was recorded above.
            unsafe {
                dev.end_command_buffer(cmd)?;
                dev.reset_fences(&[fences[slot]])?;
                dev.queue_submit(
                    gpu.queue,
                    &[vk::SubmitInfo::default().command_buffers(&[cmd])],
                    fences[slot],
                )?;
            }
            l.swapchain
                .release_image()
                .map_err(xr_err("handing over an image"))?;

            let rect = xr::Rect2Di {
                offset: xr::Offset2Di { x: 0, y: 0 },
                extent: xr::Extent2Di {
                    width: l.extent.width as i32,
                    height: l.extent.height as i32,
                },
            };
            let swapchain = &*l.swapchain;
            let layer_views = [0, 1].map(|i| {
                xr::CompositionLayerProjectionView::new()
                    .pose(views[i].pose)
                    .fov(views[i].fov)
                    .sub_image(
                        xr::SwapchainSubImage::new()
                            .swapchain(swapchain)
                            .image_array_index(i as u32)
                            .image_rect(rect),
                    )
            });
            l.frame_stream
                .end(
                    state.predicted_display_time,
                    l.blend,
                    &[&xr::CompositionLayerProjection::new()
                        .space(l.space)
                        .views(&layer_views)],
                )
                .map_err(xr_err("showing a frame"))?;
            frames += 1;
            slot = (slot + 1) % DEPTH;
            worst_cpu = worst_cpu.max(cpu.elapsed().as_secs_f32() * 1000.0);
            match l.scene.next() {
                Next::Stay => {}
                Next::Quit => {
                    if !exiting {
                        exiting = true;
                        if l.session.request_exit().is_err() {
                            break 'frames;
                        }
                    }
                }
                Next::Load(make) => {
                    // SAFETY: our frames finish before their scene goes.
                    unsafe {
                        dev.wait_for_fences(&fences, true, u64::MAX)?;
                    }
                    l.targets.destroy(gpu);
                    std::mem::replace(l.scene, Box::new(Gone)).destroy(gpu);
                    *l.scene = make(gpu, l.format)?;
                    l.targets
                        .build(gpu, l.scene.as_mut(), l.images, l.format, l.extent)?;
                    // The load's time isn't a frame's.
                    last = Instant::now();
                }
            }
        }
        Ok(())
    })();
    let seconds = start.elapsed().as_secs_f32();
    // SAFETY: wait for the device rather than the fences (a failed submit
    // leaves its fence unsignalled); then `made` frees the pool and fences.
    unsafe {
        let _ = dev.device_wait_idle();
    }
    drop(made);
    r?;
    Ok((
        frames,
        skipped,
        seconds,
        worst_cpu,
        (l.extent.width, l.extent.height),
    ))
}
