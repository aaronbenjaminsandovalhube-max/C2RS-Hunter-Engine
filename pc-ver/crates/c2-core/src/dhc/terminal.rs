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
use super::{earnings_factor, Catalog, Limits, Loadout, Rules, Tab};

mod filter;
mod missions;
mod specimens;
mod unlock;

pub use missions::Row as MissionRow;
pub use specimens::{Link, INDEX_TABS, SKIN_COLS};
pub use unlock::{UnlockAsk, UNLOCK_WARNING};

/// Seconds between boot log lines, and the pause after the last.
pub const BOOT_LINE_S: f32 = 0.12;
pub const BOOT_HOLD_S: f32 = 0.5;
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

impl MainItem {
    /// The entry's label; [`Terminal::main_label`] names the field manual
    /// as the platform offers it.
    pub fn label(self) -> &'static str {
        match self {
            MainItem::Hunt => "HUNT SETUP",
            MainItem::HardcoreHunt => "HARDCORE HUNT",
            MainItem::Survival => "SURVIVAL",
            MainItem::Multiplayer => "MULTIPLAYER",
            MainItem::Missions => "MISSIONS",
            MainItem::Manual => "FIELD MANUAL",
            MainItem::Trophy => "TROPHY ROOM",
            MainItem::Options => "SYSTEM OPTIONS",
            MainItem::Hunters => "CHANGE HUNTER",
            MainItem::Classic => "CLASSIC MENU",
            MainItem::Quit => "LOG OFF",
        }
    }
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

    /// The main menu's entries, in order.
    pub fn main_items(&self) -> Vec<MainItem> {
        let mut v = vec![MainItem::Hunt];
        if self.hardcore_limits.is_some() {
            v.push(MainItem::HardcoreHunt);
        }
        if !self.survival.is_empty() {
            v.push(MainItem::Survival);
        }
        if self.multiplayer {
            v.push(MainItem::Multiplayer);
        }
        if self.missions.is_some() {
            v.push(MainItem::Missions);
        }
        v.extend([
            MainItem::Manual,
            MainItem::Trophy,
            MainItem::Options,
            MainItem::Hunters,
            MainItem::Classic,
            MainItem::Quit,
        ]);
        v
    }

    /// Entry `item`'s label here: the field manual is the FIELD GUIDE
    /// where it is the specimen database (PC and Android), whose files keep
    /// the hunter's records; elsewhere it stays the text manual.
    pub fn main_label(&self, item: MainItem) -> &'static str {
        match item {
            MainItem::Manual if self.specimen_db => "FIELD GUIDE",
            _ => item.label(),
        }
    }

    /// The focused survival mode.
    pub fn survival_row(&self) -> usize {
        self.survival_row
    }

    /// Opens the hunt setup as a regular or a hardcore hunt: the limits
    /// switch, and picks the new ones bar or cap are dropped.
    fn open_setup(&mut self, hardcore: bool) {
        self.hardcore = hardcore && self.hardcore_limits.is_some();
        self.rules.limits = match (&self.hardcore_limits, self.hardcore) {
            (Some(l), true) => l.clone(),
            _ => self.regular_limits.clone(),
        };
        self.prune();
        if let Some(cap) = self.rules.limits.max_weapons {
            let mut kept = 0;
            for p in self.picks[Tab::Arms.index() - 1].iter_mut().filter(|p| **p) {
                kept += 1;
                *p = kept <= cap;
            }
        }
        self.go(Screen::Setup);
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

    fn finish_deploy(&mut self) {
        self.outcome = Some(Outcome::Deploy(self.loadout()));
        self.go(Screen::Setup);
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

    fn act_survival(&mut self, a: Action) {
        let n = self.survival.len();
        match a {
            Action::Up => self.survival_row = self.survival_row.saturating_sub(1),
            Action::Down => self.survival_row = (self.survival_row + 1).min(n.saturating_sub(1)),
            Action::Focus(i) if i < n => self.survival_row = i,
            Action::Pick(i) if i < n => {
                self.survival_row = i;
                self.outcome = Some(Outcome::Survival(i));
            }
            Action::Confirm if n > 0 => {
                self.outcome = Some(Outcome::Survival(self.survival_row.min(n - 1)));
            }
            Action::Back => self.go(Screen::Main),
            _ => {}
        }
    }

    fn act_main(&mut self, a: Action) {
        let items = self.main_items();
        let n = items.len();
        match a {
            Action::Up => self.main_row = self.main_row.saturating_sub(1),
            Action::Down => self.main_row = (self.main_row + 1).min(n - 1),
            Action::Focus(i) if i < n => self.main_row = i,
            Action::Pick(i) if i < n => {
                self.main_row = i;
                self.open(items[i]);
            }
            Action::Confirm => self.open(items[self.main_row.min(n - 1)]),
            // As the original's Escape on its main menu: the quit prompt.
            Action::Back => self.outcome = Some(Outcome::Quit),
            _ => {}
        }
    }

    fn open(&mut self, item: MainItem) {
        match item {
            MainItem::Hunt => self.open_setup(false),
            MainItem::HardcoreHunt => self.open_setup(true),
            MainItem::Survival => {
                self.survival_row = 0;
                self.go(Screen::Survival);
            }
            MainItem::Multiplayer => self.outcome = Some(Outcome::Multiplayer),
            MainItem::Missions => self.open_missions(),
            MainItem::Manual if self.specimen_db => self.go(Screen::Specimens),
            MainItem::Manual => self.go(Screen::Manual),
            MainItem::Trophy => self.outcome = Some(Outcome::TrophyRoom),
            MainItem::Options => self.outcome = Some(Outcome::Options),
            MainItem::Hunters => self.outcome = Some(Outcome::Hunters),
            MainItem::Classic => self.outcome = Some(Outcome::ClassicMenu),
            MainItem::Quit => self.outcome = Some(Outcome::Quit),
        }
    }

    /// The items of `tab` the setup lists on the chosen area, in order:
    /// all but those the map hides ([`Rules::listed`]).
    pub fn listed(&self, tab: Tab) -> Vec<usize> {
        self.rules.listed(&self.cat, self.area, tab)
    }

    /// Whether the setup lists item `i` of `tab` on the chosen area.
    fn lists(&self, tab: Tab, i: usize) -> bool {
        i < self.cat.list(tab).len() && !self.rules.hides(&self.cat, self.area, tab, i)
    }

    /// The setup's focused item of `tab`: [`Terminal::rows`]' while it is
    /// listed, else the list's first (none: nothing is listed).
    pub fn focused(&self, tab: Tab) -> Option<usize> {
        let i = self.rows[tab.index()];
        if self.lists(tab, i) {
            Some(i)
        } else {
            self.listed(tab).first().copied()
        }
    }

    /// Moves the focus a row down the tab's list (`down` false: up),
    /// stopping at its ends.
    fn step_row(&mut self, down: bool) {
        let list = self.listed(self.tab);
        let Some(at) = self
            .focused(self.tab)
            .and_then(|i| list.iter().position(|&j| j == i))
        else {
            return;
        };
        let to = if down {
            (at + 1).min(list.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        self.rows[self.tab.index()] = list[to];
    }

    fn act_setup(&mut self, a: Action) {
        let tab = self.tab;
        match a {
            Action::Up => self.step_row(false),
            Action::Down => self.step_row(true),
            Action::Left => self.tab = Tab::ALL[(self.tab.index() + 3) % 4],
            Action::Right => self.tab = Tab::ALL[(self.tab.index() + 1) % 4],
            Action::Tab(t) => self.tab = t,
            Action::Focus(i) if self.lists(tab, i) => self.rows[tab.index()] = i,
            Action::Pick(i) if self.lists(tab, i) => {
                self.rows[tab.index()] = i;
                self.toggle(tab, i);
            }
            Action::Confirm => {
                if let Some(i) = self.focused(tab) {
                    self.rows[tab.index()] = i;
                    self.toggle(tab, i);
                }
            }
            Action::Back => {
                self.go(Screen::Main);
            }
            Action::CycleTime => self.cycle_time(),
            Action::ToggleTranq => self.outcome = Some(Outcome::ToggleTranq),
            Action::ToggleObserver => self.toggle_observer(),
            Action::SetTime(t) if self.rules.allows_time(&self.cat, self.area, t) => self.time = t,
            Action::Inspect if self.specimen_db && tab != Tab::Gear => {
                if let Some(i) = self.focused(tab) {
                    self.rows[tab.index()] = i;
                    self.open_file(tab, i, Screen::Setup);
                }
            }
            Action::Deploy => match self.deploy_problem() {
                None => self.go(Screen::Deploy),
                Some(n) => self.refuse(n),
            },
            _ => {}
        }
    }

    pub fn picked(&self, tab: Tab, i: usize) -> bool {
        match tab {
            Tab::Area => i == self.area,
            _ => self.picks[tab.index() - 1].get(i).copied().unwrap_or(false),
        }
    }

    fn picked_list(&self, tab: Tab) -> Vec<usize> {
        (0..self.cat.list(tab).len())
            .filter(|&i| self.picked(tab, i))
            .collect()
    }

    pub fn allowed(&self, tab: Tab, i: usize) -> bool {
        self.rules.allows(&self.cat, self.area, tab, i)
    }

    /// Observer mode on or off; off, picks the account can't pay go.
    fn toggle_observer(&mut self) {
        self.observer = !self.observer;
        if !self.observer && self.remaining() < 0 {
            for p in &mut self.picks {
                p.iter_mut().for_each(|b| *b = false);
            }
        }
    }

    /// What the picks cost (nothing to an observer).
    pub fn spent(&self) -> i32 {
        if self.observer {
            return 0;
        }
        Tab::ALL
            .into_iter()
            .flat_map(|t| {
                self.picked_list(t)
                    .into_iter()
                    .map(move |i| self.cat.list(t)[i].price)
            })
            .sum()
    }

    /// The account after the picks.
    pub fn remaining(&self) -> i32 {
        self.score - self.spent()
    }

    /// Whether picking item `i` of `tab` (not yet picked) is affordable.
    pub fn affordable(&self, tab: Tab, i: usize) -> bool {
        let price = self.cat.list(tab).get(i).map_or(0, |it| it.price);
        if self.observer || self.picked(tab, i) || price <= 0 {
            return true;
        }
        // Another map gives back the one chosen, and the picks it hides,
        // which are dropped on arrival.
        let swap = if tab == Tab::Area {
            self.cat.areas.get(self.area).map_or(0, |a| a.price) + self.hidden_cost(i)
        } else {
            0
        };
        self.remaining() + swap - price >= 0
    }

    /// What the picked targets and arms area `area` hides cost.
    fn hidden_cost(&self, area: usize) -> i32 {
        [Tab::Targets, Tab::Arms]
            .into_iter()
            .flat_map(|t| {
                self.picked_list(t)
                    .into_iter()
                    .filter(move |&i| self.rules.hides(&self.cat, area, t, i))
                    .map(move |i| self.cat.list(t)[i].price)
            })
            .sum()
    }

    /// The kill-score multiplier the gear and tranquilizer give.
    pub fn earnings(&self) -> f32 {
        let names = self
            .picked_list(Tab::Gear)
            .into_iter()
            .map(|i| self.cat.equipment[i].name.as_str());
        earnings_factor(names, self.tranq)
    }

    fn toggle(&mut self, tab: Tab, i: usize) {
        self.notice = None;
        if !self.allowed(tab, i) {
            self.refuse(Notice::NotAuthorised);
            return;
        }
        if !self.affordable(tab, i) {
            self.refuse(Notice::Funds);
            return;
        }
        if tab == Tab::Area {
            self.area = i;
            self.prune();
            return;
        }
        let adding = !self.picked(tab, i);
        let count = self.picked_list(tab).len();
        let cap = match tab {
            Tab::Targets => self.rules.limits.max_animals.map(Notice::LimitAnimals),
            Tab::Arms => self.rules.limits.max_weapons.map(Notice::LimitWeapons),
            _ => None,
        };
        if let Some(n @ (Notice::LimitAnimals(c) | Notice::LimitWeapons(c))) = cap {
            if adding && count >= c {
                self.refuse(n);
                return;
            }
        }
        if let Some(p) = self.picks[tab.index() - 1].get_mut(i) {
            *p = adding;
        }
    }

    /// Drops picks the island does not allow, and keeps the time offered.
    fn prune(&mut self) {
        for tab in [Tab::Targets, Tab::Arms, Tab::Gear] {
            for i in 0..self.cat.list(tab).len() {
                if !self.allowed(tab, i) {
                    self.picks[tab.index() - 1][i] = false;
                }
            }
        }
        self.fit_time();
    }

    fn fit_time(&mut self) {
        if !self.rules.allows_time(&self.cat, self.area, self.time) {
            if let Some(t) = [1, 0, 2]
                .into_iter()
                .find(|&t| self.rules.allows_time(&self.cat, self.area, t))
            {
                self.time = t;
            }
        }
    }

    fn cycle_time(&mut self) {
        for k in 1..=3 {
            let t = (self.time + k) % 3;
            if self.rules.allows_time(&self.cat, self.area, t) {
                self.time = t;
                return;
            }
        }
    }

    /// Why the hunt can't start now (none: it can).
    pub fn deploy_problem(&self) -> Option<Notice> {
        let l = self.loadout();
        if self.cat.areas.is_empty() {
            return Some(Notice::NotAuthorised);
        }
        if !self.rules.allows_time(&self.cat, l.area, l.time) {
            return Some(Notice::TimeUnavailable);
        }
        if l.animals.is_empty() && !self.observer {
            return Some(Notice::NoTargets);
        }
        if l.weapons.is_empty() && !self.observer {
            return Some(Notice::NoArms);
        }
        let lim = &self.rules.limits;
        if let Some(n) = lim.max_animals.filter(|&n| l.animals.len() > n) {
            return Some(Notice::LimitAnimals(n));
        }
        if let Some(n) = lim.max_weapons.filter(|&n| l.weapons.len() > n) {
            return Some(Notice::LimitWeapons(n));
        }
        let forbidden = [
            (Tab::Targets, &l.animals),
            (Tab::Arms, &l.weapons),
            (Tab::Gear, &l.equipment),
        ]
        .into_iter()
        .any(|(t, list)| list.iter().any(|&i| !self.allowed(t, i)));
        if forbidden {
            return Some(Notice::NotAuthorised);
        }
        if self.remaining() < 0 {
            return Some(Notice::Funds);
        }
        None
    }

    pub fn loadout(&self) -> Loadout {
        Loadout {
            area: self.area,
            animals: self.picked_list(Tab::Targets),
            weapons: self.picked_list(Tab::Arms),
            equipment: self.picked_list(Tab::Gear),
            time: self.time,
            observer: self.observer,
            hardcore: self.hardcore,
        }
    }

    /// Picks `l` as far as the rules and the account allow (a loadout kept
    /// from an earlier hunt, or read from a save edited by hand).
    pub fn restore(&mut self, l: &Loadout) {
        self.observer = l.observer;
        if l.area < self.cat.areas.len() {
            self.area = l.area;
        }
        for (tab, list) in [
            (Tab::Targets, &l.animals),
            (Tab::Arms, &l.weapons),
            (Tab::Gear, &l.equipment),
        ] {
            for &i in list {
                if !self.picked(tab, i) {
                    self.toggle(tab, i);
                }
            }
        }
        self.notice = None;
        if self.rules.allows_time(&self.cat, self.area, l.time) {
            self.time = l.time;
        }
        self.fit_time();
    }

    /// The deploy sequence's log, for the loadout picked.
    pub fn deploy_log(&self) -> Vec<String> {
        let l = self.loadout();
        let area = self.cat.areas.get(l.area).map_or("?", |a| a.name.as_str());
        let time = ["DAWN", "DAY", "NIGHT"][l.time.min(2)];
        let mut log = vec![
            format!("> FLIGHT PLAN FILED: {area} / {time}"),
            format!("> PERMITS ISSUED: {}", l.animals.len()),
            format!("> ARMS CRATED: {}", l.weapons.len()),
            format!("> PERMITS FILED: {} PTS", self.spent()),
            "> DROPSHIP DEPARTING...".into(),
        ];
        if self.hardcore {
            log.insert(1, "> RULESET: HARDCORE".into());
        }
        log
    }
}

/// The boot log for a catalog and its rules (each platform draws it).
pub fn boot_log(cat: &Catalog, rules: &Rules) -> Vec<String> {
    let restricted = rules
        .dhc
        .as_ref()
        .map_or(0, |d| d.islands.iter().filter(|i| !i.is_open()).count());
    let mut v = vec![
        "DHC-OS FIELD TERMINAL // DINOHUNT CORP".into(),
        "SECURE LINK ........... OK".into(),
        format!("AREA SURVEYS .......... {}", cat.areas.len()),
        format!("SPECIMEN INDEX ........ {}", cat.animals.len()),
        format!("ARMOURY ............... {}", cat.weapons.len()),
        format!("FIELD EQUIPMENT ....... {}", cat.equipment.len()),
    ];
    match &rules.dhc {
        Some(d) => {
            v.push(format!("RESTRICTED ISLANDS .... {restricted}"));
            v.push(format!("LICENCE FEE ........... {} PTS", d.licence_cost));
        }
        None => v.push("CORPORATE RULES ....... STANDARD".into()),
    }
    v.push("READY.".into());
    v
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
