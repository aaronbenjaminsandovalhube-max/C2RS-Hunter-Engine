//! The PC keyboard's hide-HUD key (`PcSettings::hide_hud_key`, H by
//! default): flips `PcSettings::hide_hud`, the value the Options row and
//! the in-hunt Settings edit. No pad, touch or Android binding. It shows
//! no message (the HUD is going away) and is kept like the setting is.
//! A key the hunter bound to a hunt action is left to that action.

use c2_formats::sav::KeyMap;

use super::*;
use crate::settings::PcSettings;

/// Flips `pc.hide_hud` if the hide-HUD key went down this frame and
/// nothing is `blocked` (a prompt, a menu, the settings, a death or trophy
/// screen). True: it flipped.
pub(super) fn flip_on_key(
    pc: &mut PcSettings,
    hunters: &KeyMap,
    input: &Input,
    blocked: bool,
) -> bool {
    let vk = pc.hide_hud_key;
    let bound = [
        hunters.forward,
        hunters.backward,
        hunters.up,
        hunters.down,
        hunters.left,
        hunters.right,
        hunters.fire,
        hunters.show,
        hunters.strafe_left,
        hunters.strafe_right,
        hunters.strafe,
        hunters.jump,
        hunters.run,
        hunters.crouch,
        hunters.call,
        hunters.change_call,
        hunters.binoculars,
    ]
    .contains(&vk);
    if cfg!(target_os = "android") || blocked || bound || !keys::pressed(input, vk) {
        return false;
    }
    pc.hide_hud = i32::from(pc.hide_hud == 0);
    true
}

impl HuntView {
    /// The key, once a frame while the hunt is live (`update_extras`).
    pub(super) fn update_hide_hud_key(&mut self, input: &Input) {
        let blocked = self.settings_open() || self.dialog_open() || self.dead_prompt();
        let keys = self.hunt.room.options.keys;
        if flip_on_key(&mut self.setup.pc, &keys, input, blocked) {
            // Kept for the next hunt, as the Options row keeps it.
            let mut pc = PcSettings::load();
            pc.hide_hud = self.setup.pc.hide_hud;
            pc.store();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_core::profile::default_keys;

    fn press(k: KeyCode) -> Input {
        let mut i = Input::default();
        i.key(k, true);
        i
    }

    #[test]
    fn h_flips_the_setting_there_and_back() {
        let mut pc = PcSettings::default();
        let keys = default_keys();
        assert!(flip_on_key(&mut pc, &keys, &press(KeyCode::KeyH), false));
        assert_eq!(pc.hide_hud, 1);
        assert!(flip_on_key(&mut pc, &keys, &press(KeyCode::KeyH), false));
        assert_eq!(pc.hide_hud, 0);
        assert!(!flip_on_key(&mut pc, &keys, &press(KeyCode::KeyJ), false));
        assert!(!flip_on_key(&mut pc, &keys, &Input::default(), false));
        assert_eq!(pc.hide_hud, 0);
    }

    #[test]
    fn nothing_flips_while_a_dialog_is_open() {
        let mut pc = PcSettings::default();
        assert!(!flip_on_key(
            &mut pc,
            &default_keys(),
            &press(KeyCode::KeyH),
            true
        ));
        assert_eq!(pc.hide_hud, 0);
    }

    #[test]
    fn a_rebound_key_flips_and_h_no_longer_does() {
        let mut pc = PcSettings {
            hide_hud_key: keys::vk_of(KeyCode::KeyU).unwrap(),
            ..PcSettings::default()
        };
        let keys = default_keys();
        assert!(!flip_on_key(&mut pc, &keys, &press(KeyCode::KeyH), false));
        assert!(flip_on_key(&mut pc, &keys, &press(KeyCode::KeyU), false));
        assert_eq!(pc.hide_hud, 1);
    }

    #[test]
    fn a_key_the_hunter_bound_is_left_to_that_action() {
        let mut pc = PcSettings::default();
        let mut keys = default_keys();
        keys.crouch = pc.hide_hud_key;
        assert!(!flip_on_key(&mut pc, &keys, &press(KeyCode::KeyH), false));
    }

    #[test]
    fn h_is_free_in_the_original_defaults() {
        let k = default_keys();
        let all = [
            k.forward,
            k.backward,
            k.up,
            k.down,
            k.left,
            k.right,
            k.fire,
            k.show,
            k.strafe_left,
            k.strafe_right,
            k.strafe,
            k.jump,
            k.run,
            k.crouch,
            k.call,
            k.change_call,
            k.binoculars,
        ];
        assert!(!all.contains(&crate::settings::DEFAULT_HIDE_HUD_KEY));
    }

    #[test]
    fn the_key_is_kept_in_the_config_file() {
        let dir = std::env::temp_dir().join(format!("c2-hide-key-{}", std::process::id()));
        crate::save::isolate(dir);
        std::fs::create_dir_all(crate::save::data_dir()).unwrap();
        let mut pc = PcSettings::load();
        pc.hide_hud = 1;
        pc.store();
        assert_eq!(PcSettings::load().hide_hud, 1);
    }
}
