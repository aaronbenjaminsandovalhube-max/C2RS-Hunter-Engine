//! What the main menu offers and what each of its board regions does.
//!
//! The boards come from three sources whose region ids overlap: the
//! original `MAIN_MAP.RAW` (1 hunt, 2 options, 3 trophy, 4 credits, 5 quit,
//! 6 statistics; MEE 1.2 maps add 7 survival and 8 multiplayer), and the
//! phone kit's boards (7 survive, 8 more, 9 back). [`region_action`] is the
//! single place that tells them apart; [`Offer::entries`] lists what a menu
//! shows from the game state, so dispatch, drawing and tests share it.

use super::wording as w;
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
    /// The classic board's OPTIONS button is MORE (`patch.rs`): the board
    /// is patched and at least one of Survival, Hardcore Hunt and Missions
    /// is offered. Options (the settings screen) then sits on the MORE
    /// page. With none of them the art stays vanilla, with OPTIONS.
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
            add(true, Stats, w::STATISTICS);
            add(true, Options, w::OPTIONS);
            add(true, Credits, w::CREDITS);
            add(true, Quit, w::QUIT);
            add(true, Back, w::BACK);
        } else if self.kit {
            add(true, Hunt, w::HUNT);
            add(self.survival, Survival, w::SURVIVE);
            add(true, Trophy, w::TROPHY);
            add(true, More, w::MORE);
        } else if self.more {
            // The classic board's MORE page: the entries of its slots.
            v.extend(self.more_slots().into_iter().flatten());
        } else {
            add(true, Hunt, w::HUNT);
            add(
                self.hardcore_entry && self.hardcore_rules,
                HardcoreHunt,
                w::HARDCORE_HUNT,
            );
            add(self.survival, Survival, w::SURVIVAL);
            add(true, Trophy, w::TROPHY);
            add(self.multiplayer, Multiplayer, w::MULTIPLAYER);
            // The patched art says MORE where it said OPTIONS (same region).
            add(!self.options_is_more, Options, w::OPTIONS);
            add(self.options_is_more, More, w::MORE);
            add(true, Stats, w::STATISTICS);
            add(true, Credits, w::CREDITS);
            add(true, Quit, w::QUIT);
            // Where the art has no MORE, Missions is a button of its own.
            add(
                self.missions && !self.options_is_more,
                Missions,
                w::MISSIONS,
            );
        }
        v
    }

    /// The classic MORE page's five buttons in the main board's positions
    /// (region 1 to 5): Options, Survival, Hardcore Hunt, Missions, Back.
    /// A button the pack does not offer is `None` (blank, no hit area);
    /// Options and Back are always there, so Settings stays reachable.
    pub(super) fn more_slots(&self) -> [Option<MenuEntry>; 5] {
        use MainAction::*;
        let slot = |on: bool, a, label| on.then(|| MenuEntry::new(a, label));
        [
            slot(true, Options, w::OPTIONS),
            slot(self.survival, Survival, w::SURVIVAL),
            slot(
                self.hardcore_entry && self.hardcore_rules,
                HardcoreHunt,
                w::HARDCORE_HUNT,
            ),
            slot(self.missions, Missions, w::MISSIONS),
            slot(true, Back, w::GO_BACK),
        ]
    }

    /// Whether the MORE button replaces OPTIONS: the art is patched and one
    /// of the entries behind it is offered.
    pub(super) fn wants_more(&self, patched: bool) -> bool {
        patched
            && !self.kit
            && (self.survival || (self.hardcore_entry && self.hardcore_rules) || self.missions)
    }

    /// Whether `action` is offered now (an unoffered region click is ignored).
    pub(super) fn offers(&self, action: &MainAction) -> bool {
        match action {
            MainAction::Survival => self.survival,
            MainAction::Multiplayer => self.multiplayer,
            MainAction::Missions => self.missions && !self.kit,
            MainAction::More => self.kit || self.options_is_more,
            MainAction::Back => self.kit || self.more,
            _ => true,
        }
    }
}

impl Menu {
    /// The state the entries are built from.
    pub(super) fn offer(&self) -> Offer {
        let mut o = Offer {
            kit: self.kit.is_some(),
            more: self.more,
            survival: !self.survival_modes().is_empty(),
            missions: self.has_missions(),
            hardcore_rules: !crate::instance_rules::get().hunt.is_empty(),
            hardcore_entry: self.hardcore_entry(),
            options_is_more: false,
            #[cfg(feature = "multiplayer")]
            multiplayer: super::OFFER_MULTIPLAYER.get().copied().unwrap_or(true)
                && !self.kit.is_some(),
            #[cfg(not(feature = "multiplayer"))]
            multiplayer: false,
        };
        let demo = |i: usize| DEMO_OFFERS[i].load(std::sync::atomic::Ordering::Relaxed);
        o.missions |= demo(0);
        (o.hardcore_entry, o.hardcore_rules) =
            (o.hardcore_entry || demo(1), o.hardcore_rules || demo(1));
        o.options_is_more = o.wants_more(self.more_patched);
        o
    }

    /// The main board's entries.
    pub(super) fn main_entries(&self) -> Vec<MenuEntry> {
        Offer {
            more: false,
            ..self.offer()
        }
        .entries()
    }

    /// The classic board's MORE page buttons, by slot (see [`Offer::more_slots`]).
    pub(super) fn more_page_slots(&self) -> [Option<MenuEntry>; 5] {
        Offer {
            more: true,
            ..self.offer()
        }
        .more_slots()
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
