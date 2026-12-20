//! Wording that depends on how the launcher is used: a pointer and keyboard
//! on a PC, a touch screen in phone mode (`Mode::Phone`). Each text with a
//! phone variant is a [`Text`] listed in [`ALL`], so the tests can check
//! that none of them sends a phone user to a right click or a drop.

use std::sync::atomic::{AtomicBool, Ordering};

static PHONE: AtomicBool = AtomicBool::new(false);

/// Called once at start-up: the launcher runs in phone mode.
pub(crate) fn set_phone(on: bool) {
    PHONE.store(on, Ordering::Relaxed);
}

/// Whether the launcher runs in phone mode.
pub(crate) fn phone() -> bool {
    PHONE.load(Ordering::Relaxed)
}

/// A finger-sized tap target (points), the height of a phone button.
pub(crate) const TOUCH: f32 = 48.0;

/// A text with its desktop and its touch wording.
pub(crate) struct Text {
    desktop: &'static str,
    phone: &'static str,
}

impl Text {
    /// The wording for how the launcher is used now.
    pub(crate) fn get(&self) -> &'static str {
        self.pick(phone())
    }

    fn pick(&self, phone: bool) -> &'static str {
        if phone {
            self.phone
        } else {
            self.desktop
        }
    }
}

pub(crate) const INSTANCES_HELP: Text = Text {
    desktop: "Each instance is a whole game: a base game, its add-ons and its choices. Play it, \
              build it for another platform, or use Options (or right click) to edit it.",
    phone: "Each instance is a whole game: a base game, its add-ons and its choices. Tap Play \
            to hunt it, or More to edit it.",
};

pub(crate) const MOBILE_LAYOUT_NOTE: Text = Text {
    desktop: "Keeps full artwork, daylight and equipment options. Rebuild the Android package \
              to apply.",
    phone: "Keeps full artwork, daylight and equipment options.",
};

#[cfg(feature = "hands-editor")]
pub(crate) const HANDS_HELP: Text = Text {
    desktop: "Click a part to hide or show it. Drag to turn, right-drag to move, wheel to \
              zoom. Left/Right: gun. 1-0: guns 1-10, Shift+1-0: 11-20. Enter: Save.",
    phone: "Tap a part to hide or show it. Two fingers turn the gun, or pinch to zoom. \
            Gun buttons change the gun.",
};

pub(crate) const DHC_ADVANCED_HELP: Text = Text {
    desktop: "Forces the game's Advanced DHC OS UI on for this instance and fixes its in-game \
              switch (Options > DHC OS). The look only: it turns on no advanced AI, hardcore \
              hunt, mission or other rule. Applies only while the DHC OS terminal is on. PC and \
              Android; Windows and Android packages keep it.",
    phone: "Forces the game's Advanced DHC OS UI on for this instance and fixes its in-game \
            switch (Options > DHC OS). The look only: it turns on no advanced AI, hardcore \
            hunt, mission or other rule. Applies only while the DHC OS terminal is on.",
};

pub(crate) const NO_GAME_YET: Text = Text {
    desktop: "No game there yet. Build your game for Android in the PC launcher, turn on \
              Share on my network, and get it here; or copy it into the app's folder.",
    phone: "No game there yet. Turn on Share on my network in the PC launcher and get it \
            here; or copy it into the app's folder.",
};

pub(crate) const FOOTER_HINT: Text = Text {
    desktop: "Drop game folders, APKs or add-ons on an instance's Edit pages.",
    phone: "Add a game folder or add-ons from an instance's Edit pages.",
};

pub(crate) const ADDONS_DROP: Text = Text {
    desktop: "Drop folders on the window to add them as add-ons. ",
    phone: "",
};

pub(crate) const ENTRY_FOLDERS: Text = Text {
    desktop: "Browse, drop folders on the window, or look in a downloads folder.",
    phone: "Browse, or look in a downloads folder.",
};

pub(crate) const APK_PICK_HELP: Text = Text {
    desktop: "Your own copy of the Android game: the game is built from it into the data folder \
              (or drop the APK on the window).",
    phone: "Your own copy of the Android game: the game is built from it into the data folder.",
};

/// The button (and the name in messages) that gets the game from the
/// player's own APK.
pub(crate) const APK_BUTTON: Text = Text {
    desktop: "Build from my APK...",
    phone: "Use my APK...",
};

pub(crate) const APK_BUTTON_TIP: Text = Text {
    desktop: "Carnivores: Dinosaur Hunter or Ice Age for Android: the game is built from your \
              own APK into the data folder. It all stays on this computer.",
    phone: "Carnivores: Dinosaur Hunter or Ice Age for Android: the game is prepared from your \
            own mobile APK into the app's data folder. It all stays on this phone.",
};

pub(crate) const BASE_GAME_HELP: Text = Text {
    desktop: "The game this instance is built on: your Carnivores 2 folder (the one with \
              HUNTDAT in it), a game built from your Android APK, or a standalone mod (a \
              whole game made from Carnivores 2) used as the base game on its own. Drop a \
              game folder or an APK on the window, or:",
    phone: "The game this instance is built on: your Carnivores 2 folder (the one with \
            HUNTDAT in it), a game built from your Android APK, or a standalone mod (a \
            whole game made from Carnivores 2) used as the base game on its own. Choose \
            one:",
};

pub(crate) const HANDS_UNSAVED: Text = Text {
    desktop: "Weapon hands changed in the editor and not saved were left out: press Save in \
              the editor to keep them.",
    phone: "Weapon hands changed in the editor and not saved were left out: tap Save in \
            the editor to keep them.",
};

pub(crate) const SCALE_HELP: Text = Text {
    desktop: "Auto makes the launcher smaller when the window can't show a whole page (the \
              Steam Deck, small screens). Under Steam's game mode or Big Picture it starts full \
              screen (C2_LAUNCHER_FULLSCREEN=1 asks for that anywhere).",
    phone: "Auto makes the launcher smaller when the screen can't show a whole page.",
};

pub(crate) const SCRIPT_MODS_HELP: Text = Text {
    desktop: "Play runs the script mods in this folder with every instance (Play Vanilla \
              does not): one folder each, with its main.lua and mod.json. What they print \
              goes to the game's log.",
    phone: "Play runs the script mods in this folder with every instance (Play Vanilla \
            does not): one folder each, with its main.lua and mod.json. Copy mods into the \
            app's scripts folder shown here, then tap Refresh. What they print goes to the \
            game's log.",
};

/// The welcome page's hint above a tile's Choose button.
pub(crate) const TILE_HINT: Text = Text {
    desktop: "Drop a folder here, or:",
    phone: "Choose a folder:",
};

pub(crate) const TILE_HINT_APK: Text = Text {
    desktop: "Drop the APK here, or:",
    phone: "Choose the APK:",
};

/// The job log's button that moves it to a window of its own.
pub(crate) const LOG_WINDOW: Text = Text {
    desktop: "Pop out",
    phone: "Show log window",
};

/// Every text with a phone variant.
#[cfg(test)]
const ALL: &[&Text] = &[
    &INSTANCES_HELP,
    &MOBILE_LAYOUT_NOTE,
    #[cfg(feature = "hands-editor")]
    &HANDS_HELP,
    &DHC_ADVANCED_HELP,
    &NO_GAME_YET,
    &FOOTER_HINT,
    &ADDONS_DROP,
    &ENTRY_FOLDERS,
    &APK_PICK_HELP,
    &APK_BUTTON,
    &APK_BUTTON_TIP,
    &BASE_GAME_HELP,
    &HANDS_UNSAVED,
    &SCALE_HELP,
    &SCRIPT_MODS_HELP,
    &LOG_WINDOW,
    &TILE_HINT,
    &TILE_HINT_APK,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// No phone text sends the user to a pointer, a keyboard or a drop.
    #[test]
    fn phone_texts_are_for_touch() {
        let mut banned: Vec<String> = [
            "click",
            "right-click",
            "right click",
            "hover",
            "drop ",
            "drag",
            "keyboard",
            "mouse",
            "ctrl",
            "esc ",
            "on the window",
        ]
        .map(String::from)
        .into();
        banned.extend((1..=12).map(|n| format!("f{n}")));
        for t in ALL {
            let low = t.phone.to_lowercase();
            for b in &banned {
                let word = b.starts_with('f') && b.len() <= 3;
                let hit = if word {
                    low.split(|c: char| !c.is_alphanumeric()).any(|w| w == b)
                } else {
                    low.contains(b.as_str())
                };
                assert!(!hit, "{b:?} in the phone text {:?}", t.phone);
            }
        }
    }

    /// The phone builds nothing, so no phone text talks about building for
    /// another platform.
    #[test]
    fn phone_texts_do_not_mention_builds() {
        for t in ALL {
            let low = t.phone.to_lowercase();
            for w in ["build", "package", "another platform"] {
                assert!(!low.contains(w), "{w:?} in {:?}", t.phone);
            }
        }
    }

    /// The desktop wording is the one the launcher always had, and the
    /// phone picks its own.
    #[test]
    fn desktop_wording_is_kept() {
        assert_eq!(
            FOOTER_HINT.pick(false),
            "Drop game folders, APKs or add-ons on an instance's Edit pages."
        );
        assert!(INSTANCES_HELP
            .pick(false)
            .ends_with("(or right click) to edit it."));
        assert!(ADDONS_DROP
            .pick(false)
            .starts_with("Drop folders on the window"));
        assert!(ENTRY_FOLDERS
            .pick(false)
            .contains("drop folders on the window"));
        assert!(APK_PICK_HELP
            .pick(false)
            .ends_with("(or drop the APK on the window)."));
        assert!(BASE_GAME_HELP.pick(false).ends_with("on the window, or:"));
        assert_eq!(APK_BUTTON.pick(false), "Build from my APK...");
        assert_eq!(APK_BUTTON.pick(true), "Use my APK...");
        assert!(HANDS_UNSAVED.pick(false).contains("press Save"));
        assert!(SCALE_HELP.pick(false).contains("Steam Deck"));
        for t in ALL {
            assert_ne!(t.pick(false), t.pick(true));
        }
    }
}
