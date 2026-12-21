//! The touch layout's settings in `c2rs.cfg` (for a game with the phone's
//! kit; a PC game ignores them): lefty mode, the fire button's place, the
//! tap to jump and the look's speed and inversion. All touch only: the
//! mouse and key paths never read them, and the defaults are the layout as
//! it was before they existed.

/// The fire button's place (the mobile game's options offer these three).
pub const FIRE_LEFT: i32 = 0;
pub const FIRE_TAP: i32 = 1;
pub const FIRE_ATTACHED: i32 = 2;

/// The look speed slider's middle: no change.
pub const LOOK_SPEED_MID: i32 = 128;

/// The options rows' labels, offered only in a game with the phone's kit
/// (`instance_rules::hides`).
pub const ROW_LEFTY: &str = "Touch: lefty layout";
pub const ROW_FIRE: &str = "Touch: fire button";
pub const ROW_TAP_JUMP: &str = "Touch: tap to jump";
pub const ROW_LOOK_SPEED: &str = "Touch: look speed";
pub const ROW_LOOK_INVERT: &str = "Touch: invert look";
pub const ROW_COLOUR: &str = "Touch: button colour";

/// The button colour's words: the first follows the DHC OS terminal's
/// colour theme, the rest are the themes' own (`c2_core::dhc::theme::NAMES`).
const COLOUR_CHOICES: [&str; 6] = ["DHC OS colour", "Green", "Orange", "Red", "Purple", "Blue"];

/// Whether `label` is one of the touch rows.
pub fn is_row(label: &str) -> bool {
    matches!(
        label,
        ROW_LEFTY | ROW_FIRE | ROW_TAP_JUMP | ROW_LOOK_SPEED | ROW_LOOK_INVERT | ROW_COLOUR
    )
}

/// The values a toggle row steps through, as words: most are On and Off,
/// these have more. `None`: the plain two.
pub fn choices(label: &str) -> Option<&'static [&'static str]> {
    match label {
        ROW_FIRE => Some(&["Left", "Tap lower screen", "On weapon"]),
        ROW_LOOK_INVERT => Some(&["Off", "Up and down", "Left and right", "Both"]),
        ROW_COLOUR => Some(&COLOUR_CHOICES),
        crate::menu::CONTROLS_LIST => Some(&["Keyboard", "Controller"]),
        crate::menu::KILL_CARD => Some(&["None", "Kill notice", "Trophy plaque"]),
        crate::menu::DHC_THEME => Some(&crate::menu::THEME_NAMES),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchPrefs {
    /// The layout mirrored for the left hand (1 = on).
    pub lefty: i32,
    /// [`FIRE_LEFT`]: the button replaces the binoculars one while armed;
    /// [`FIRE_TAP`]: a quick tap on the lower part of the screen fires;
    /// [`FIRE_ATTACHED`]: the button sits at the weapon, in the middle of
    /// the screen.
    pub fire: i32,
    /// A quick tap on the look area jumps (the mobile game's; 1 = on).
    pub tap_jump: i32,
    /// The look's speed, 0..=255; the middle is the layout's own, the ends
    /// half and twice that.
    pub look_speed: i32,
    /// The look's inversion: bit 0 up and down, bit 1 left and right (on
    /// top of the options' Reverse mouse).
    pub look_invert: i32,
    /// The drawn buttons' colour: 0 follows the DHC OS terminal's colour
    /// theme (the default); 1..=5 is theme 0..=4 of
    /// `c2_core::dhc::theme::NAMES`, whatever the terminal's.
    pub colour: i32,
}

impl Default for TouchPrefs {
    fn default() -> Self {
        Self {
            lefty: 0,
            fire: FIRE_LEFT,
            tap_jump: 0,
            look_speed: LOOK_SPEED_MID,
            look_invert: 0,
            colour: 0,
        }
    }
}

impl TouchPrefs {
    /// Reads a `c2rs.cfg` line's key and value; false if the key is not
    /// one of these.
    pub fn parse(&mut self, key: &str, v: i32) -> bool {
        match key {
            "touch_lefty" => self.lefty = i32::from(v != 0),
            "touch_fire" => self.fire = v.clamp(FIRE_LEFT, FIRE_ATTACHED),
            "touch_tap_jump" => self.tap_jump = i32::from(v != 0),
            "touch_look_speed" => self.look_speed = v.clamp(0, 255),
            "touch_look_invert" => self.look_invert = v.clamp(0, 3),
            "touch_colour" => self.colour = v.clamp(0, COLOUR_CHOICES.len() as i32 - 1),
            _ => return false,
        }
        true
    }

    /// The lines for `c2rs.cfg`.
    pub fn to_text(self) -> String {
        format!(
            "touch_lefty = {}\ntouch_fire = {}\ntouch_tap_jump = {}\ntouch_look_speed = {}\ntouch_look_invert = {}\ntouch_colour = {}\n",
            self.lefty, self.fire, self.tap_jump, self.look_speed, self.look_invert, self.colour
        )
    }

    /// The colour theme (an index into `c2_core::dhc::theme::NAMES`) the
    /// buttons are drawn in, given the terminal's theme `dhc_theme`.
    pub fn theme(self, dhc_theme: i32) -> i32 {
        if self.colour <= 0 {
            dhc_theme
        } else {
            self.colour - 1
        }
    }

    /// The look's speed as a multiplier: 0.5 to 2, 1 at the middle.
    pub fn look_scale(self) -> f32 {
        2f32.powf((self.look_speed - LOOK_SPEED_MID) as f32 / LOOK_SPEED_MID as f32)
    }

    /// The look's signs (x, y): -1 where inverted.
    pub fn look_signs(self) -> (f32, f32) {
        (
            if self.look_invert & 2 != 0 { -1.0 } else { 1.0 },
            if self.look_invert & 1 != 0 { -1.0 } else { 1.0 },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::PcSettings;

    #[test]
    fn the_defaults_are_the_layout_as_it_was() {
        let t = TouchPrefs::default();
        assert_eq!((t.lefty, t.fire, t.tap_jump, t.look_invert), (0, 0, 0, 0));
        assert_eq!(t.look_scale(), 1.0);
        assert_eq!(t.look_signs(), (1.0, 1.0));
        assert_eq!(PcSettings::parse("").touch, t, "an old config");
        assert_eq!(PcSettings::default().touch, t);
    }

    #[test]
    fn they_round_trip_and_clamp() {
        let on = PcSettings {
            touch: TouchPrefs {
                lefty: 1,
                fire: FIRE_ATTACHED,
                tap_jump: 1,
                look_speed: 200,
                look_invert: 3,
                colour: 4,
            },
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&on.to_text()), on);
        let bad = PcSettings::parse(
            "touch_lefty = 9\ntouch_fire = 7\ntouch_look_speed = 999\ntouch_look_invert = -4\n",
        );
        assert_eq!(bad.touch.lefty, 1);
        assert_eq!(bad.touch.fire, FIRE_ATTACHED);
        assert_eq!(bad.touch.look_speed, 255);
        assert_eq!(bad.touch.look_invert, 0);
        // The other settings are untouched by a config with only these.
        let only = PcSettings::parse("touch_fire = 1\n");
        assert_eq!(
            PcSettings {
                touch: only.touch,
                ..only
            },
            only
        );
        assert_eq!(only.blood, PcSettings::default().blood);
    }

    #[test]
    fn the_buttons_follow_the_terminal_unless_given_a_colour() {
        let t = TouchPrefs::default();
        assert_eq!(t.colour, 0, "the default matches the terminal");
        for dhc in 0..5 {
            assert_eq!(t.theme(dhc), dhc);
        }
        let own = PcSettings::parse("touch_colour = 3\ndhc_theme = 1\n");
        assert_eq!(
            own.touch.theme(own.dhc_theme),
            2,
            "its own, not the terminal's"
        );
        assert_eq!(PcSettings::parse(&own.to_text()).touch.colour, 3);
        assert_eq!(PcSettings::parse("touch_colour = 99\n").touch.colour, 5);
        assert_eq!(PcSettings::parse("touch_colour = -2\n").touch.colour, 0);
        assert_eq!(choices(ROW_COLOUR).map(<[_]>::len), Some(6));
        assert!(is_row(ROW_COLOUR));
    }

    #[test]
    fn the_look_speed_runs_from_half_to_twice() {
        let at = |v| {
            TouchPrefs {
                look_speed: v,
                ..TouchPrefs::default()
            }
            .look_scale()
        };
        assert!((at(0) - 0.5).abs() < 1e-6);
        assert_eq!(at(128), 1.0);
        assert!((at(255) - 2f32.powf(127.0 / 128.0)).abs() < 1e-5);
        assert!(at(100) < at(128) && at(128) < at(200));
    }
}
