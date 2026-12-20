//! A dead session hunter watches the living ones (`multiplayer` feature).
//!
//! While the host's respawn delay runs, or for good when respawning is off, the
//! camera follows another hunter. `,` and `.` (or a tap on the left or right
//! third of the screen) switch between them. The respawn itself is the
//! session's: the hunt restarts as before and the view returns to the hunter.

use c2_core::player::HEAD_STAND;
use winit::keyboard::KeyCode;

use super::*;

/// How far behind the watched hunter the camera sits, and how far above its eyes (units).
const BEHIND: f32 = 360.0;
const ABOVE: f32 = 120.0;

/// The way a tap at `x` switches hunters: left third back, right third forward, the middle none.
pub(super) fn tap_dir(x: f32, width: f32) -> i32 {
    if x < width / 3.0 {
        -1
    } else if x > width * 2.0 / 3.0 {
        1
    } else {
        0
    }
}

impl HuntView {
    /// Whether the dead hunter is watching the others.
    pub(super) fn spectating(&self) -> bool {
        self.observer.is_some()
            && self.hunt.death.is_some()
            && self.hunt.outcome().is_none()
            && !self.session_waits()
    }

    /// Keys and taps that switch the watched hunter.
    pub(super) fn spectate_keys(&mut self, input: &Input) {
        if !self.spectating() {
            self.mp_hud.spectate.clear();
            self.mp_hud.watching = None;
            return;
        }
        let mut dir =
            i32::from(input.pressed(KeyCode::Period)) - i32::from(input.pressed(KeyCode::Comma));
        let w = self.screen.0 as f32;
        for &(x, _) in &input.taps {
            let tap = tap_dir(x, w);
            if tap != 0 {
                dir = tap;
            }
        }
        if dir == 0 {
            return;
        }
        if let Some(obs) = self.observer.as_ref() {
            self.mp_hud.spectate.cycle(obs.remote_hunters(), dir);
        }
    }

    /// Puts the camera behind the watched hunter (after the scripts' own camera).
    pub(super) fn spectate_camera(&mut self) {
        if !self.spectating() {
            return;
        }
        let Some(obs) = self.observer.as_ref() else {
            return;
        };
        let Some(h) = self.mp_hud.spectate.current(obs.remote_hunters()) else {
            self.mp_hud.watching = None;
            return;
        };
        self.mp_hud.watching = Some(h.name.clone());
        // The hunter's heading (`alpha`) faces along (sin, -cos).
        let ahead = Vec3::new(h.alpha.sin(), 0.0, -h.alpha.cos());
        let target = Vec3::from(h.pos) + Vec3::Y * HEAD_STAND * 0.8;
        let mut eye = target - ahead * BEHIND + Vec3::Y * ABOVE;
        let ground = self.view.area().land_up_h(eye.x, eye.z) + 64.0;
        eye.y = eye.y.max(ground);
        let to = target - eye;
        self.view.cam.pos = eye;
        self.view.cam.yaw = -to.x.atan2(-to.z);
        self.view.cam.pitch = to.y.atan2(Vec3::new(to.x, 0.0, to.z).length());
        self.audio.set_camera(eye.to_array(), -self.view.cam.yaw);
        self.look.following = true;
    }

    /// The line at the bottom while watching.
    pub(super) fn draw_spectating(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if !self.spectating() {
            return;
        }
        let text = match &self.mp_hud.watching {
            Some(name) => format!("Watching {name}   ,  .  or tap left / right: switch"),
            None => "No one left to watch".to_owned(),
        };
        let px = 10.0 * scale;
        let w = self.hud.label_width(px, &text);
        out.extend(self.hud.label(
            (screen.0 as f32 - w) * 0.5,
            screen.1 as f32 - 28.0 * scale,
            px,
            [0.92, 0.95, 0.9, 1.0],
            &text,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::tap_dir;

    #[test]
    fn the_sides_of_the_screen_switch_hunters_and_the_middle_does_not() {
        assert_eq!(tap_dir(10.0, 900.0), -1);
        assert_eq!(tap_dir(450.0, 900.0), 0);
        assert_eq!(tap_dir(890.0, 900.0), 1);
    }
}
