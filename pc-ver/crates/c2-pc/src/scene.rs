use crate::gpu::Gpu;
use crate::input::Input;

/// Builds a scene once the GPU exists.
pub type MakeScene = Box<dyn FnOnce(&Gpu) -> anyhow::Result<Box<dyn Scene>>>;

pub trait Scene {
    fn title(&self) -> String;
    fn update(&mut self, gpu: &Gpu, dt: f32, input: &Input);
    fn clear_color(&self) -> [f64; 3];
    /// Draws what the frame's pass reads back (the water's mirror), in
    /// passes of its own, submitted before [`Scene::draw`] is called.
    fn prepare(&mut self, _gpu: &Gpu, _screen: (u32, u32)) {}
    /// Records the frame. Called once per frame.
    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32));
    /// RT MODE: the frame is drawn offscreen and composited with god rays
    /// (`render::rt_composite`). `None`: drawn straight to the screen.
    fn rt_frame(&self, _screen: (u32, u32)) -> Option<crate::render::RtFrame> {
        None
    }
    /// With RT MODE's frame (`rt_frame` is `Some`): what draws on the
    /// screen after the composite, so god rays never touch it (the HUD).
    fn draw_late(&mut self, _gpu: &Gpu, _pass: &mut wgpu::RenderPass<'_>, _screen: (u32, u32)) {}
    /// Capture and hide the cursor for mouse-look.
    fn grab_cursor(&self) -> bool {
        false
    }
    /// Show the pointer for now (a prompt to click) although the cursor is
    /// grabbed otherwise.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    fn free_cursor(&self) -> bool {
        false
    }
    /// The scene uses Escape itself (otherwise it releases the cursor / quits).
    #[cfg_attr(target_os = "android", allow(dead_code))]
    fn handles_escape(&self) -> bool {
        false
    }
    /// Rewrites this frame's input before [`Scene::update`] (the hunt's
    /// on-screen touch buttons become pad actions).
    fn before_update(&mut self, _input: &mut Input) {}
    /// The app is being suspended or closed: keep what would be lost.
    fn suspend(&mut self) {}
    /// The scene takes typed text now (Android shows its keyboard).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn wants_text(&self) -> bool {
        false
    }
    /// The scene is done; close the window.
    fn wants_exit(&self) -> bool {
        false
    }
    /// Keep the screen on while this scene shows (Android: a run that must
    /// not be dimmed away).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn keep_awake(&self) -> bool {
        false
    }
    /// A GPU timer to write the frame's pass times to (the benchmark's).
    fn gpu_timer(&self) -> Option<crate::benchmark::gpu_time::GpuTimer> {
        None
    }
    /// Present without waiting for the display (the benchmark's run, on the
    /// desktop); the frame rate is then the machine's, not the display's.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    fn uncapped(&self) -> bool {
        false
    }
    /// Switch to another scene (checked after each frame is shown).
    fn next(&mut self) -> Option<MakeScene> {
        None
    }
}

/// Renders one frame of `scene` into `view`.
pub fn render(
    gpu: &Gpu,
    scene: &mut dyn Scene,
    view: &wgpu::TextureView,
    frame: &crate::gpu::Frame,
) {
    render_with(gpu, scene, view, frame, &mut |_, _, _| {});
}

/// Drawn over a scene in its pass (`render_with`).
pub type Overlay<'a> = dyn FnMut(&Gpu, &mut wgpu::RenderPass<'_>, (u32, u32)) + 'a;

/// [`render`], then `overlay` on top in the same pass (the gamepad pointer).
pub fn render_with(
    gpu: &Gpu,
    scene: &mut dyn Scene,
    out: &wgpu::TextureView,
    frame: &crate::gpu::Frame,
    overlay: &mut Overlay<'_>,
) {
    scene.prepare(gpu, frame.size);
    let rt = scene.rt_frame(frame.size);
    let (rt_pass, view) = match rt {
        Some(_) => {
            let c = frame.rt(gpu);
            (Some(c), c.target())
        }
        None => (None, out),
    };
    let timer = scene.gpu_timer();
    let writes = timer.as_ref().and_then(|t| t.writes());
    let timed = writes.is_some();
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let [r, g, b] = scene.clear_color();
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("frame"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &frame.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            timestamp_writes: writes,
            ..Default::default()
        });
        scene.draw(gpu, &mut pass, frame.size);
        if rt.is_none() {
            overlay(gpu, &mut pass, frame.size);
        }
    }
    if let (Some(c), Some(rt)) = (rt_pass, rt) {
        c.composite(gpu, &mut enc, out, rt);
        // The HUD and overlays go on the screen after the composite.
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("frame late"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &frame.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            ..Default::default()
        });
        scene.draw_late(gpu, &mut pass, frame.size);
        overlay(gpu, &mut pass, frame.size);
    }
    if let (true, Some(t)) = (timed, &timer) {
        t.resolve(&mut enc);
    }
    gpu.queue.submit([enc.finish()]);
    if let (true, Some(t)) = (timed, &timer) {
        t.submitted();
    }
}
