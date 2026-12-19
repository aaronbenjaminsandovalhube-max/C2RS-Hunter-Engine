//! What the main menu offers and what each of its board regions does.
//!
//! The boards come from three sources whose region ids overlap: the
//! original `MAIN_MAP.RAW` (1 hunt, 2 options, 3 trophy, 4 credits, 5 quit,
//! 6 statistics; MEE 1.2 maps add 7 survival and 8 multiplayer), and the
//! phone kit's boards (7 survive, 8 more, 9 back). [`region_action`] is the
//! single place that tells them apart; [`Offer::entries`] lists what a menu
//! shows from the game state, so dispatch, drawing and tests share it.

use super::*;

/// One thing the main menu (or its MORE page) can do.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)] // LuaMods and Custom: reserved, no menu offers them yet.
pub(super) enum MainAction {
    Hunt,
    HardcoreHunt,
    Survival,
    Trophy,
    Options,
    Stats,
    Credits,
    Quit,
    More,
    Back,
    LuaMods,
    Multiplayer,
    Missions,
    Custom(String),
}

/// A menu button: its action, its label and whether it can be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MenuEntry {
    pub action: MainAction,
    pub label: &'static str,
    pub enabled: bool,
}

impl MenuEntry {
    fn new(action: MainAction, label: &'static str) -> Self {
        Self {
            action,
            label,
            enabled: true,
        }
    }
}

/// The game state the menu's entries depend on.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Offer {
    /// The phone's kit boards are in use (an APK-built game or `--mobile-menu`).
    pub kit: bool,
    /// The MORE page is open (the kit's, or the classic board's).
    pub more: bool,
    /// `survival_modes()` is not empty.
    pub survival: bool,
    /// The instance turned the hardcore hunt ruleset on.
    pub hardcore_rules: bool,
    /// The menu has its own Hardcore Hunt entry (the terminal look; never
    /// under `--classic`, which plays the original menu).
    pub hardcore_entry: bool,
    pub multiplayer: bool,
    /// The pack has a mission this build can play.
    pub missions: bool,
    /// The classic board's OPTIONS button is MORE (`patch.rs`): MORE is
    /// always offered there, and Settings (the options screen) moves to
    /// its page, with Survival.
    pub options_is_more: bool,
}

/// What clicking region `region` of a main-menu board does; `None` for an
/// id the board does not use. Kit and MEE ids 7 to 9 differ, hence `kit`.
pub(super) fn region_action(kit: bool, region: u8) -> Option<MainAction> {
    Some(match (region, kit) {
        (1, _) => MainAction::Hunt,
        (2, _) => MainAction::Options,
        (3, _) => MainAction::Trophy,
        (4, _) => MainAction::Credits,
        (5, _) => MainAction::Quit,
        (6, _) => MainAction::Stats,
        (7, _) => MainAction::Survival,
        (8, true) => MainAction::More,
        (8, false) => MainAction::Multiplayer,
        (9, true) => MainAction::Back,
        _ => return None,
    })
}

impl Offer {
    /// The buttons of the board now shown, top to bottom.
    pub(super) fn entries(&self) -> Vec<MenuEntry> {
        use MainAction::*;
        let mut v = Vec::new();
        let mut add = |on: bool, a, label| {
            if on {
                v.push(MenuEntry::new(a, label));
            }
        };
        if self.kit && self.more {
            add(true, Stats, "STATISTICS");
            add(true, Options, "OPTIONS");
            add(true, Credits, "CREDITS");
            add(true, Quit, "QUIT");
            add(true, Back, "BACK");
        } else if self.kit {
            add(true, Hunt, "HUNT");
            add(self.survival, Survival, "SURVIVE");
            add(true, Trophy, "TROPHY");
            add(true, More, "MORE");
        } else if self.more {
            // The classic board's MORE page: what the original art has no
            // slot for. One list, top to bottom; unused slots are not
            // listed. A later "next page" button would take a slice of it.
            add(self.missions, Missions, "MISSIONS");
            add(self.options_is_more && self.survival, Survival, "SURVIVAL");
            add(self.options_is_more, Options, "SETTINGS");
            add(true, Back, "BACK");
        } else {
            add(true, Hunt, "HUNT");
            add(
                self.hardcore_entry && self.hardcore_rules,
                HardcoreHunt,
                "HARDCORE HUNT",
            );
            add(self.survival, Survival, "SURVIVAL");
            add(true, Trophy, "TROPHY");
            add(self.multiplayer, Multiplayer, "MULTIPLAYER");
            // The patched art says MORE where it said OPTIONS (same region).
            add(!self.options_is_more, Options, "OPTIONS");
            add(self.options_is_more, More, "MORE");
            add(true, Stats, "STATISTICS");
            add(true, Credits, "CREDITS");
            add(true, Quit, "QUIT");
            // Hidden while the page would hold only BACK.
            add(self.missions && !self.options_is_more, More, "MORE");
        }
        v
    }

    /// Whether `action` is offered now (an unoffered region click is ignored).
    pub(super) fn offers(&self, action: &MainAction) -> bool {
        match action {
            MainAction::Survival => self.survival,
            MainAction::Multiplayer => self.multiplayer,
            MainAction::Missions => self.missions && !self.kit,
            MainAction::More => self.kit || self.missions || self.options_is_more,
            MainAction::Back => self.kit || self.more,
            _ => true,
        }
    }
}

impl Menu {
    /// The state the entries are built from.
    pub(super) fn offer(&self) -> Offer {
        Offer {
            kit: self.kit.is_some(),
            more: self.more,
            survival: !self.survival_modes().is_empty(),
            missions: self.has_missions(),
            options_is_more: self.options_is_more && self.kit.is_none(),
            hardcore_rules: !crate::instance_rules::get().hunt.is_empty(),
            hardcore_entry: self.hardcore_entry(),
            #[cfg(feature = "multiplayer")]
            multiplayer: super::OFFER_MULTIPLAYER.get().copied().unwrap_or(true)
                && !self.kit.is_some(),
            #[cfg(not(feature = "multiplayer"))]
            multiplayer: false,
        }
    }

    /// The main board's entries.
    pub(super) fn main_entries(&self) -> Vec<MenuEntry> {
        Offer {
            more: false,
            ..self.offer()
        }
        .entries()
    }

    /// The classic board's MORE page entries (empty with the kit).
    pub(super) fn more_page_entries(&self) -> Vec<MenuEntry> {
        let o = Offer {
            more: true,
            ..self.offer()
        };
        if o.kit {
            Vec::new()
        } else {
            o.entries()
        }
    }

    /// The phone's MORE page entries (empty without the kit).
    #[allow(dead_code)] // listed for the tests; the kit's board draws its own buttons.
    pub(super) fn more_entries(&self) -> Vec<MenuEntry> {
        let o = Offer {
            more: true,
            ..self.offer()
        };
        if o.kit {
            o.entries()
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
