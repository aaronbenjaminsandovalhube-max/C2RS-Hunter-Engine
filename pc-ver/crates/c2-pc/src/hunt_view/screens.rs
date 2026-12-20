//! The DHC OS screens over a hunt (the terminal's look on): the field menu,
//! the countdown to leaving and the end-of-hunt recap. Their state is
//! `c2_core::dhc::hunt_end`; here the view feeds and draws them. With DHC OS
//! off none of this runs.

use c2_core::dhc::hunt_end::{Command, Page};
use c2_pad::Action as Pad;
use winit::keyboard::KeyCode;

use super::*;

mod draw;
pub(super) mod input;
pub(super) mod layout;
#[cfg(test)]
mod tests;

impl HuntView {
    /// Whether this hunt shows the DHC OS screens (APK-built games too).
    pub(super) fn dhc(&self) -> bool {
        crate::menu::terminal_look(&self.setup.pc)
    }

    /// A screen is open: the hunt takes no input of its own.
    pub(super) fn dialog_open(&self) -> bool {
        self.flow.screens.dialog().is_some()
    }

    /// The pause key or button; P too (laptops lack the key) unless it is
    /// bound.
    fn pause_pressed(&self, input: &Input) -> bool {
        input.pad.pressed(Pad::Pause)
            || input.pressed(KeyCode::Pause)
            || (!self.key_bound(80) && input.pressed(KeyCode::KeyP))
    }

    /// The pause and the death camera's skip, with no screen open. Escape
    /// and Select have opened the menu already (`Hunt::press_escape`).
    pub(super) fn dhc_keys(&mut self, input: &Input) {
        if self.hunt.death.is_some() {
            // Enter or A asks for the recap early, as Escape does.
            if input.pressed(KeyCode::Enter) || input.pad.pressed(Pad::Jump) {
                self.hunt.exit_prompt = true;
            }
        } else if self.pause_pressed(input) {
            self.hunt.toggle_pause();
        }
    }

    /// The touches the screens take before the hunt reads its input: all of
    /// them under a screen; a tap during the death camera (the recap early);
    /// the menu tab. True when the hunt's own touch buttons are not to run.
    pub(super) fn dhc_touch(&mut self, input: &mut Input) -> bool {
        // The pad is read here, not turned into a pointer.
        input.pad_direct = self.dialog_open();
        if self.dialog_open() {
            return true;
        }
        let tap = input.fingers.iter().find(|f| f.new).map(|f| f.at);
        if self.hunt.death.is_some() {
            if tap.is_some() {
                self.hunt.exit_prompt = true;
                input.clicked = false;
            }
            return true;
        }
        let tab = layout::menu_tab(self.screen);
        let shown = self.kit.is_none() && self.touch_art.is_none() && input.touch_mode;
        if shown && !self.hunt.paused && tap.is_some_and(|at| layout::inside(at, tab)) {
            input.pad.press(Pad::Exit);
            // Not a shot.
            input.clicked = false;
            input.mouse_down = false;
        }
        false
    }

    /// A frame with a screen open: the screen takes the input, the hunt goes
    /// on without it (the live menu, a death) or stands still.
    pub(super) fn update_dialog(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        self.note_input(input);
        let field = matches!(
            self.flow.screens.dialog().map(|d| d.page()),
            Some(Page::Menu | Page::Confirm(_))
        );
        if field && self.pause_pressed(input) {
            self.hunt.toggle_pause();
        }
        self.flow.screens.touch = input.touch_mode;
        self.flow.screens.rows = layout::ROWS;
        let ms = (dt * 1000.0).round() as u32;
        self.flow.screens.step(ms, input::held(input));
        if let Some(lay) = self.dialog_layout(self.screen) {
            let page = self.flow.screens.dialog().map(|d| d.page().clone());
            let armed = self.flow.screens.dialog().is_some_and(|d| d.armed());
            for nav in self.pointer.navs(input, &lay, armed, dt) {
                if let Some(command) = self.flow.screens.input(nav, &mut self.hunt) {
                    if command == Command::Settings {
                        self.want_settings();
                        break;
                    }
                    let from_menu = self.setup.from_menu;
                    let step = self.flow.command(command, &mut self.hunt, from_menu);
                    self.apply(step);
                    break;
                }
                // The next screen starts with the next frame's input.
                if self.flow.screens.dialog().map(|d| d.page()) != page.as_ref() {
                    break;
                }
            }
        }
        if self.flow.done {
            return;
        }
        // The answer's own press is not a shot or a jump.
        self.release_wait |= !self.dialog_open();
        let still = self.hunt.finished() && self.hunt.death.is_none();
        if !still {
            self.run_ticks(HuntInput::default(), dt);
            self.handle_events();
            self.age_notices(dt);
        }
        self.check_outcome();
        if still {
            self.view.update(gpu, 0.0, &Input::default());
        } else {
            self.follow_camera(gpu, dt, &Input::default());
        }
    }
}
