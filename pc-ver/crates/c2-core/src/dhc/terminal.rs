//! The terminal's screens and what each action does to them: the boot log,
//! the numbered main menu, the hunt setup tabs with their budget, the field
//! manual (the specimen database where the platform offers it,
//! `specimens.rs`) and the deploy sequence. Time only moves through [`Terminal::step`],
//! so the same actions and steps always give the same state.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::filter::Filter;
use super::guide::Guide;
use super::missions::{Missions, State};
use super::{Catalog, Limits, Loadout, Rules, Tab};

mod boot;
mod deploy;
mod filter;
mod menu;
mod missions;
mod picks;
mod setup;
mod specimens;
mod unlock;

pub use boot::{boot_log, BOOT_HOLD_S, BOOT_LINE_S};
pub use missions::Row as MissionRow;
pub use specimens::{Link, INDEX_TABS, SKIN_COLS};
pub use unlock::{UnlockAsk, UNLOCK_WARNING};

/// Seconds the deploy sequence runs before the hunt starts.
pub const DEPLOY_S: f32 = 1.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Boot,
    Main,
    Setup,
    /// The field manual's text (platforms without the specimen database).
    Manual,
    Deploy,
    /// The survival modes the platform offers.
    Survival,
    /// The missions, in an easy and a hard tab ([`Terminal::mission_rows`]).
    Missions,
    /// The field manual as the database: an index of the areas, the
    /// animals or the weapons ([`Terminal::index_tab`]).
    Specimens,
    /// One area's, animal's or weapon's file: its retrieval sequence, then
    /// the file.
    Specimen,
}

/// The main menu's entries, numbered from 1 in the order of
/// [`Terminal::main_items`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainItem {
    Hunt,
    /// The hardcore ruleset's own hunt setup, under the regular one; only
    /// when the recipe turns the ruleset on.
    HardcoreHunt,
    /// Survival modes, when the platform offers any.
    Survival,
    /// LAN / online multiplayer, when the platform offers it.
    Multiplayer,
    /// The missions, when the platform offers them
    /// ([`Terminal::offer_missions`]).
    Missions,
    Manual,
    Trophy,
    Options,
    Hunters,
    Classic,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    /// Setup: the previous / next tab.
    Left,
    Right,
    /// Main: open the entry; setup: pick or drop the focused row.
    Confirm,
    Back,
    Tab(Tab),
    /// Focus row `i` of the main menu, or item `i` of the setup tab's list
    /// (an item the map hides is ignored), e.g. hover.
    Focus(usize),
    /// Focus and confirm row `i`, e.g. a click.
    Pick(usize),
    /// The next time of day the island offers.
    CycleTime,
    SetTime(usize),
    Deploy,
    /// The tranquilizer on or off (the platform keeps the setting).
    ToggleTranq,
    /// Observer mode: no weapons or fees, just watching the animals.
    ToggleObserver,
    /// Skip the boot log, the deploy sequence or a file's retrieval.
    Skip,
    /// Setup, on the area, targets or arms tab: open the focused item's
    /// file.
    Inspect,
    /// The field manual index: start typing the search (platforms with a
    /// keyboard, [`Terminal::index_search`]).
    Search,
    /// The search text takes a character / loses its last.
    Type(char),
    Erase,
    /// The index's filters: the next kind, status or map, or all off.
    CycleKind,
    CycleStatus,
    CycleMap,
    ClearFilters,
    /// The unlock warning: tick or clear "Hide next time".
    HideWarning,
}

/// What the platform must do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Deploy(Loadout),
    /// Start survival mode `i` of [`Terminal::survival`].
    Survival(usize),
    Multiplayer,
    /// Start mission `index` of [`Terminal::missions`] (open, and paid for
    /// if it has a price): no cost to play.
    Mission {
        index: usize,
    },
    /// Pay `cost` points from the account to unlock mission `index`, for
    /// good (the terminal has checked the balance and the floor); `hide`:
    /// the hunter ticked "Hide next time". Then [`Terminal::apply_unlock`].
    MissionUnlock {
        index: usize,
        cost: i32,
        hide: bool,
    },
    /// Flip the tranquilizer setting (then set [`Terminal::tranq`]).
    ToggleTranq,
    TrophyRoom,
    Options,
    /// The hunter list (sign in as another, register, delete).
    Hunters,
    ClassicMenu,
    Quit,
}

/// Why a deploy is refused, or a pick was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Funds,
    NotAuthorised,
    LimitAnimals(usize),
    LimitWeapons(usize),
    NoTargets,
    NoArms,
    TimeUnavailable,
    MissionLocked,
    /// An unlock would leave the account below this many points.
    MissionFloor(i32),
}

impl Notice {
    pub fn text(self) -> String {
        match self {
            Notice::Funds => "INSUFFICIENT FUNDS".into(),
            Notice::NotAuthorised => "NOT AUTHORISED ON THIS ISLAND".into(),
            Notice::LimitAnimals(n) => format!("LIMIT REACHED: {n} TARGETS PER HUNT"),
            Notice::LimitWeapons(n) => format!("LIMIT REACHED: {n} WEAPONS PER HUNT"),
            Notice::NoTargets => "SELECT AT LEAST ONE TARGET".into(),
            Notice::NoArms => "SELECT AT LEAST ONE WEAPON".into(),
            Notice::TimeUnavailable => "NO TIME OF DAY AVAILABLE ON THIS ISLAND".into(),
            Notice::MissionLocked => "MISSION LOCKED".into(),
            Notice::MissionFloor(n) => format!("KEEP {n} PTS IN RESERVE FOR A HUNT"),
        }
    }
}

/// The field manual's text (controls are drawn by each platform).
pub const MANUAL: [&str; 12] = [
    "DINOHUNT CORP // FIELD MANUAL",
    "",
    "AREA     choose the island you are flown to.",
    "TARGETS  animals you hold a permit for. Kills of",
    "         unlisted animals earn half.",
    "ARMS     weapons issued for the hunt.",
    "GEAR     accessories. Radar x0.70, cover scent",
    "         x0.80 and camouflage x0.85 on earnings.",
    "",
    "The budget meter shows your account after the",
    "permits. Islands may restrict what is issued.",
    "Unlisted items are marked RESTRICTED.",
];

/// An open file of the field manual: an item of the guide's list `kind`
/// (area, animal or weapon; [`Terminal::guide_item`]), its focused link
/// and, for an animal, the skin its model shows (none: its own) and the
/// skin box's focused place (none: the box is closed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileRef {
    pub kind: Tab,
    pub i: usize,
    pub link: Option<usize>,
    pub skin: Option<usize>,
    pub picker: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Terminal {
    pub cat: Catalog,
    pub rules: Rules,
    /// The hunter's account (`Save::score`).
    pub score: i32,
    /// The tranquilizer option (earnings ×1.25).
    pub tranq: bool,
    /// The setup is the hardcore hunt's (its own limits, its own deploy).
    pub hardcore: bool,
    /// The survival modes the platform offers, by label (none: no entry).
    pub survival: Vec<String>,
    /// Whether the platform offers multiplayer.
    pub multiplayer: bool,
    /// The pack's missions, when the platform offers them.
    missions: Option<Missions>,
    mission_state: State,
    mission_hard: bool,
    mission_row: usize,
    pub(super) unlock_ask: Option<UnlockAsk>,
    /// The limits of a regular hunt, and of a hardcore one (none: the
    /// recipe leaves the hardcore hunt off and the menu has no entry).
    regular_limits: Limits,
    hardcore_limits: Option<Limits>,
    survival_row: usize,
    /// Observer mode: the picks cost nothing and no arms are needed.
    pub observer: bool,
    /// The platform offers the field manual's database (PC and Android):
    /// it lists the areas, animals and weapons, and the setup can open
    /// their files.
    pub specimen_db: bool,
    /// Files show a 3D model (the platform's option), as their retrieval
    /// log says.
    pub specimen_models: bool,
    /// The index offers a text search (PC and Android); the consoles have
    /// the filters only.
    pub index_search: bool,
    /// What the hunter signed in has found beyond the catalog: unlisted
    /// species and skins (the platform sets it from the record).
    pub guide: Guide,
    /// The index's list, and its focused row per list.
    index_tab: Tab,
    index_rows: [usize; 4],
    /// The index's search and filters; the search text is being typed.
    index_filter: Filter,
    searching: bool,
    /// The open files, the one shown last (a file opened from another's
    /// link goes back to it), and the screen the first returns to.
    files: Vec<FileRef>,
    file_from: Screen,
    pub screen: Screen,
    pub tab: Tab,
    pub main_row: usize,
    /// The focused item of each tab (a catalog index). One the map hides
    /// is not listed: [`Terminal::focused`] says what the setup shows.
    pub rows: [usize; 4],
    pub area: usize,
    /// Picks of targets, arms and gear, by catalog index.
    picks: [Vec<bool>; 3],
    /// 0 dawn, 1 day, 2 night.
    pub time: usize,
    pub notice: Option<Notice>,
    /// Notices shown so far (a repeated refusal counts again).
    refusals: u32,
    pub boot_lines: Vec<String>,
    clock: f32,
    outcome: Option<Outcome>,
}

impl Terminal {
    /// A terminal over `cat`; `boot`: start with the boot log.
    pub fn new(cat: Catalog, rules: Rules, score: i32, boot: bool) -> Self {
        let picks = [
            vec![false; cat.animals.len()],
            vec![false; cat.weapons.len()],
            vec![false; cat.equipment.len()],
        ];
        let boot_lines = boot_log(&cat, &rules);
        let mut t = Terminal {
            cat,
            regular_limits: rules.limits.clone(),
            rules,
            score,
            tranq: false,
            hardcore: false,
            survival: Vec::new(),
            multiplayer: false,
            missions: None,
            mission_state: State::default(),
            mission_hard: false,
            mission_row: 0,
            unlock_ask: None,
            hardcore_limits: None,
            survival_row: 0,
            observer: false,
            specimen_db: false,
            specimen_models: false,
            index_search: false,
            guide: Guide::default(),
            index_tab: Tab::Targets,
            index_rows: [0; 4],
            index_filter: Filter::default(),
            searching: false,
            files: Vec::new(),
            file_from: Screen::Specimens,
            screen: if boot { Screen::Boot } else { Screen::Main },
            tab: Tab::Area,
            main_row: 0,
            rows: [0; 4],
            area: 0,
            picks,
            time: 1,
            notice: None,
            refusals: 0,
            boot_lines,
            clock: 0.0,
            outcome: None,
        };
        t.fit_time();
        t
    }

    /// Seconds into the current screen.
    pub fn clock(&self) -> f32 {
        self.clock
    }

    /// Boot log lines shown so far.
    pub fn boot_shown(&self) -> usize {
        ((self.clock / BOOT_LINE_S) as usize + 1).min(self.boot_lines.len())
    }

    /// The deploy sequence's progress, 0..=1.
    pub fn deploy_progress(&self) -> f32 {
        (self.clock / DEPLOY_S).clamp(0.0, 1.0)
    }

    pub fn take_outcome(&mut self) -> Option<Outcome> {
        self.outcome.take()
    }

    /// Shows notice `n`: a pick or the deploy was refused.
    fn refuse(&mut self, n: Notice) {
        self.notice = Some(n);
        self.refusals = self.refusals.wrapping_add(1);
    }

    /// How many refusals there have been (a beep each).
    pub fn refusals(&self) -> u32 {
        self.refusals
    }

    /// Whether an outcome waits for the platform.
    pub fn has_outcome(&self) -> bool {
        self.outcome.is_some()
    }

    /// Offers the hardcore hunt below the regular one, with its own
    /// `limits` (what the ruleset bars and caps).
    pub fn offer_hardcore(&mut self, limits: Limits) {
        self.hardcore_limits = Some(limits);
    }

    fn go(&mut self, s: Screen) {
        self.screen = s;
        self.clock = 0.0;
        self.notice = None;
    }

    /// Moves time on by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        self.clock += dt.max(0.0);
        match self.screen {
            Screen::Boot => {
                let end = self.boot_lines.len() as f32 * BOOT_LINE_S + BOOT_HOLD_S;
                if self.clock >= end {
                    self.go(Screen::Main);
                }
            }
            Screen::Deploy if self.clock >= DEPLOY_S => self.finish_deploy(),
            _ => {}
        }
    }

    pub fn act(&mut self, a: Action) {
        match self.screen {
            Screen::Boot => self.go(Screen::Main),
            Screen::Deploy => {
                if matches!(a, Action::Skip | Action::Confirm) {
                    self.finish_deploy();
                } else if a == Action::Back {
                    self.go(Screen::Setup);
                }
            }
            Screen::Manual => {
                if matches!(a, Action::Back | Action::Confirm | Action::Pick(_)) {
                    self.go(Screen::Main);
                }
            }
            Screen::Main => self.act_main(a),
            Screen::Setup => self.act_setup(a),
            Screen::Survival => self.act_survival(a),
            Screen::Missions => self.act_missions(a),
            Screen::Specimens => self.act_specimens(a),
            Screen::Specimen => self.act_specimen(a),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplayer_entry_follows_flag_and_sets_outcome() {
        let mut t = Terminal::new(Catalog::default(), Rules::default(), 0, false);
        assert!(!t.multiplayer);
        assert!(!t.main_items().contains(&MainItem::Multiplayer));

        t.multiplayer = true;
        t.survival = vec!["CLASSIC SURVIVAL".into()];
        let items = t.main_items();
        let survival_idx = items.iter().position(|&m| m == MainItem::Survival).unwrap();
        let mp_idx = items
            .iter()
            .position(|&m| m == MainItem::Multiplayer)
            .unwrap();
        assert_eq!(mp_idx, survival_idx + 1);
        assert_eq!(t.main_label(MainItem::Multiplayer), "MULTIPLAYER");

        t.act(Action::Pick(mp_idx));
        assert_eq!(t.take_outcome(), Some(Outcome::Multiplayer));
    }
}
