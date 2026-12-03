//! Holding the breath to keep the rifle steady (`c2_core::game::breath`):
//! Left Ctrl, or a click of the pad's right stick. The right stick's click
//! also cycles the lights, so while the aim sways a quick tap (under
//! [`TAP_S`]) still cycles them, on release, and holding is the breath.

use c2_formats::sav::KeyMap;
use winit::keyboard::KeyCode;

use super::*;

/// A right-stick click shorter than this is a tap (the lights), not a hold.
pub(super) const TAP_S: f32 = 0.3;

/// The Windows virtual-key code of Ctrl, the default Strafe key.
const VK_CONTROL: i32 = 17;

/// Whether Left Ctrl holds the breath: not while it is the Strafe key in use
/// with a turn key (that is a side-step, not a held breath).
fn ctrl_holds_breath(ctrl: bool, strafe_vk: i32, turning: bool) -> bool {
    ctrl && !(strafe_vk == VK_CONTROL && turning)
}

/// Whether a right-stick click held for `held_s` and now released is a tap.
fn is_tap(held_s: f32) -> bool {
    held_s < TAP_S
}

impl HuntView {
    /// The aim sways in this game (an APK base's has it off unless chosen).
    pub(super) fn sway_on(&self) -> bool {
        self.hunt.opts.rifle_sway
    }

    /// The hold-breath button is down: Left Ctrl or the right stick's click.
    pub(super) fn breath_held(&self, input: &Input, k: &KeyMap) -> bool {
        let turning = keys::held(input, k.left) || keys::held(input, k.right);
        ctrl_holds_breath(input.held(KeyCode::ControlLeft), k.strafe, turning)
            || input.pad.held(c2_pad::Action::Recenter)
    }

    /// Whether the right stick's click cycled the lights this frame: on
    /// press where the aim does not sway, otherwise on a short release.
    pub(super) fn light_cycle_clicked(&mut self, input: &Input, dt: f32) -> bool {
        let pad = &input.pad;
        if !self.sway_on() {
            self.r3_down = None;
            return pad.pressed(c2_pad::Action::Recenter);
        }
        if pad.held(c2_pad::Action::Recenter) {
            *self.r3_down.get_or_insert(0.0) += dt;
            false
        } else {
            self.r3_down.take().is_some_and(is_tap)
        }
    }

    /// The hint bar's hold-breath entry, while the aim sways.
    pub(super) fn breath_hints(&self, pad: bool, k: &KeyMap) -> Vec<(String, &'static str)> {
        if !self.sway_on() || self.hunt.opts.observer || self.hunt.opts.trophy {
            return Vec::new();
        }
        if pad {
            vec![("R stick click".into(), "Hold breath")]
        } else if k.strafe == VK_CONTROL {
            Vec::new()
        } else {
            vec![("Left Ctrl".into(), "Hold breath")]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_holds_the_breath_unless_it_is_strafing() {
        assert!(ctrl_holds_breath(true, VK_CONTROL, false));
        assert!(!ctrl_holds_breath(true, VK_CONTROL, true), "a side-step");
        assert!(ctrl_holds_breath(true, 65, true), "Strafe is another key");
        assert!(!ctrl_holds_breath(false, 65, false));
    }

    #[test]
    fn a_short_click_is_a_tap_and_a_long_one_a_hold() {
        assert!(is_tap(0.1));
        assert!(!is_tap(TAP_S));
        assert!(!is_tap(2.0));
    }
}
