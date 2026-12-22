//! The PC's event loop: winit hosting one [`Scene`].

use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::gpu::{Frame, Gpu, Target};
use crate::input::Input;
use crate::pad_cursor::PadCursor;
use crate::save::{pending, recovery};
use crate::save_notice::SaveNotice;
use crate::scene::{render_with, MakeScene, Scene};
use crate::screenshot_key::Screenshots;

struct Running {
    window: Arc<Window>,
    gpu: Gpu,
    /// None while Android has taken the window away (paused).
    target: Option<Target>,
    frame: Frame,
    scene: Box<dyn Scene>,
    input: Input,
    last: Instant,
    pads: c2_pad::Pads,
    pad_cursor: PadCursor,
    save_notice: SaveNotice,
    screenshots: Screenshots,
    /// The cursor was freed for a prompt (and is grabbed again after it).
    freed: bool,
}

/// Captures (or releases) the cursor; returns whether it is now captured.
fn grab(window: &Window, on: bool) -> bool {
    use winit::window::CursorGrabMode;
    if !on {
        let _ = window.set_cursor_grab(CursorGrabMode::None);
        window.set_cursor_visible(true);
        return false;
    }
    let ok = window
        .set_cursor_grab(CursorGrabMode::Locked)
        .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
        .is_ok();
    window.set_cursor_visible(!ok);
    ok
}

/// Presents without vsync while `uncapped` (the benchmark), else with it.
fn set_present_mode(gpu: &Gpu, target: &mut Option<Target>, uncapped: bool) {
    let want = if uncapped {
        wgpu::PresentMode::AutoNoVsync
    } else {
        wgpu::PresentMode::AutoVsync
    };
    if let Some(Target::Window { surface, config }) = target {
        if config.present_mode != want {
            config.present_mode = want;
            surface.configure(&gpu.device, config);
        }
    }
}

/// Whether a left click captures the pointer: the scene wants it captured
/// and isn't showing something to click.
fn captures_click(grabbed: bool, wants: bool, frees: bool) -> bool {
    !grabbed && wants && !frees
}

struct App {
    make: Option<MakeScene>,
    running: Option<Running>,
    error: Option<anyhow::Error>,
}

pub fn run(make: MakeScene) -> Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        make: Some(make),
        running: None,
        error: None,
    };
    let ran = event_loop.run_app(&mut app);
    // The scene closes first, so what it holds is queued for the last try.
    drop(app.running.take());
    pending::lock(pending::queue()).last_try(&recovery::places());
    ran?;
    app.error.map_or(Ok(()), Err)
}

impl App {
    fn start(&mut self, el: &ActiveEventLoop) -> Result<()> {
        let Some(make) = self.make.take() else {
            // Back from a pause with a new window under the old one.
            if let Some(r) = &mut self.running {
                if r.target.is_none() {
                    let size = r.window.inner_size();
                    r.target = Some(
                        r.gpu
                            .new_surface(r.window.clone(), (size.width, size.height))?,
                    );
                    r.frame = Frame::new(&r.gpu, (size.width, size.height));
                    r.last = Instant::now();
                }
            }
            return Ok(());
        };
        let window = Arc::new(
            el.create_window(
                Window::default_attributes()
                    .with_title("c2rs")
                    .with_inner_size(winit::dpi::LogicalSize::new(1280, 720)),
            )?,
        );
        let (gpu, target) = Gpu::for_window(el.owned_display_handle(), window.clone())?;
        let size = window.inner_size();
        let frame = Frame::new(&gpu, (size.width, size.height));
        let scene = make(&gpu)?;
        window.set_title(&scene.title());
        let pad_cursor = PadCursor::new(&gpu);
        let save_notice = SaveNotice::new(&gpu);
        let screenshots = Screenshots::new(&gpu);
        let mut input = Input::default();
        if scene.grab_cursor() {
            input.grabbed = grab(&window, true);
        }
        self.running = Some(Running {
            window,
            gpu,
            target: Some(target),
            frame,
            scene,
            input,
            last: Instant::now(),
            pad_cursor,
            save_notice,
            screenshots,
            freed: false,
            pads: {
                let pads = c2_pad::Pads::new();
                for name in pads.names() {
                    tracing::info!("gamepad: {name}");
                }
                pads
            },
        });
        Ok(())
    }

    fn fail(&mut self, el: &ActiveEventLoop, e: anyhow::Error) {
        self.error = Some(e);
        el.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Err(e) = self.start(el) {
            self.fail(el, e);
        }
    }

    /// Android takes the window (and its surface) away while paused.
    fn suspended(&mut self, _el: &ActiveEventLoop) {
        if let Some(r) = &mut self.running {
            r.scene.suspend();
            pending::lock(pending::queue()).suspended(&recovery::places());
            r.target = None;
            r.input.release_all();
        }
    }

    /// The window was closed, or the game left.
    fn exiting(&mut self, _el: &ActiveEventLoop) {
        if let Some(r) = &mut self.running {
            r.scene.suspend();
        }
        #[cfg(feature = "lua")]
        crate::scripts::quit();
    }

    fn device_event(
        &mut self,
        _el: &ActiveEventLoop,
        _id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        if let (Some(r), DeviceEvent::MouseMotion { delta }) = (&mut self.running, event) {
            if r.input.dragging || r.input.grabbed {
                r.input.mouse_delta.0 += delta.0 as f32;
                r.input.mouse_delta.1 += delta.1 as f32;
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(r) = &mut self.running else { return };
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(k) = event.physical_key {
                    let down = event.state == ElementState::Pressed;
                    // `VK_F12`: the app's own key, which no scene sees.
                    if k == KeyCode::F12 {
                        if down && !event.repeat {
                            r.screenshots.request();
                        }
                        return;
                    }
                    // Escape releases a captured cursor first, then quits.
                    if k == KeyCode::Escape && down && !event.repeat && !r.scene.handles_escape() {
                        if r.input.grabbed {
                            r.input.grabbed = grab(&r.window, false);
                        } else {
                            el.exit();
                        }
                    }
                    r.input.key(k, down);
                }
                if event.state == ElementState::Pressed {
                    if let Some(t) = &event.text {
                        r.input.typed.extend(t.chars().filter(|c| !c.is_control()));
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                r.input.cursor = Some((position.x as f32, position.y as f32));
                r.pad_cursor
                    .mouse_moved(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state,
                ..
            } => {
                let down = state == ElementState::Pressed;
                r.input.right_down = down;
                r.input.right_clicked |= down;
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let down = state == ElementState::Pressed;
                r.input.dragging = down;
                r.input.mouse_down = down;
                r.input.clicked |= down;
                if down
                    && captures_click(
                        r.input.grabbed,
                        r.scene.grab_cursor(),
                        r.scene.free_cursor(),
                    )
                {
                    r.input.grabbed = grab(&r.window, true);
                }
            }
            WindowEvent::Touch(t) => {
                let at = (t.location.x as f32, t.location.y as f32);
                r.input.touch(t.id, t.phase, at);
            }
            WindowEvent::Focused(false) => {
                // The keys' releases go to another window.
                r.input.release_all();
                if r.input.grabbed {
                    r.input.grabbed = grab(&r.window, false);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                r.input.touch_mode = false;
                r.input.scroll += match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(Target::Window { surface, config }) = &mut r.target {
                    config.width = size.width.max(1);
                    config.height = size.height.max(1);
                    surface.configure(&r.gpu.device, config);
                }
                r.frame = Frame::new(&r.gpu, (size.width, size.height));
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - r.last).as_secs_f32().min(0.25);
                r.last = now;
                r.input.pad = r.pads.poll().pc_layout();
                if r.input.pad.active() {
                    r.input.touch_mode = false;
                }
                r.scene.before_update(&mut r.input);
                r.pad_cursor.apply(&mut r.input, r.frame.size, dt);
                r.scene.update(&r.gpu, dt, &r.input);
                r.input.end_frame();
                let free = r.scene.free_cursor();
                if free && r.input.grabbed {
                    r.input.grabbed = grab(&r.window, false);
                    r.freed = true;
                } else if !free && r.freed {
                    r.freed = false;
                    r.input.grabbed = grab(&r.window, r.scene.grab_cursor());
                }
                r.pad_cursor.after_frame(&mut r.input);
                set_present_mode(&r.gpu, &mut r.target, r.scene.uncapped());
                r.save_notice.tick(dt);
                r.screenshots.tick(dt);
                let Some(Target::Window { surface, config }) = &r.target else {
                    return;
                };
                let tex = match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(t)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                        surface.configure(&r.gpu.device, config);
                        return;
                    }
                    _ => return,
                };
                r.screenshots.take(&r.gpu, r.scene.as_mut(), &r.frame);
                let view = tex.texture.create_view(&Default::default());
                let (notice, pointer) = (&mut r.save_notice, &mut r.pad_cursor);
                let shots = &mut r.screenshots;
                render_with(
                    &r.gpu,
                    r.scene.as_mut(),
                    &view,
                    &r.frame,
                    &mut |gpu, pass, size| {
                        notice.draw(gpu, pass, size);
                        shots.draw(gpu, pass, size);
                        pointer.draw(gpu, pass, size);
                    },
                );
                if r.scene.wants_exit() {
                    el.exit();
                }
                r.gpu.queue.present(tex);
                if let Some(make) = r.scene.next() {
                    match make(&r.gpu) {
                        Ok(scene) => {
                            r.scene = scene;
                            r.input.release_all();
                            r.input.grabbed = grab(&r.window, r.scene.grab_cursor());
                            r.last = Instant::now();
                        }
                        Err(e) => {
                            self.error = Some(e);
                            el.exit();
                            return;
                        }
                    }
                }
                r.window.set_title(&r.scene.title());
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        if let Some(r) = &self.running {
            r.window.request_redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::captures_click;

    #[test]
    fn a_click_on_a_screen_that_freed_the_pointer_does_not_take_it_back() {
        assert!(captures_click(false, true, false), "back into the hunt");
        assert!(!captures_click(false, true, true), "a button to click");
        assert!(!captures_click(true, true, false));
        assert!(!captures_click(false, false, false));
    }
}
