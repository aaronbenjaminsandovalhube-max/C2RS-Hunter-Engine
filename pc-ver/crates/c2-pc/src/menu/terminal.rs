//! The DinoHunt Corp terminal ("DHC OS") on the PC: an opt-in front end
//! for the main menu and hunt setup (`c2_core::dhc`). It lists what the
//! original menu loaded (names, prices, pictures, descriptions) under the
//! recipe's `_DHC.TXT` rules and starts the hunt the same way the original
//! menu does. The keyboard, the mouse, fingers (`gesture.rs`) and the pad
//! as keys (`pad_cursor.rs`) drive it, in its normal or compact sizes
//! (`metrics.rs`).
//!
//! Off (the default), in Play Vanilla, or after "Classic menu" this
//! session, the original menu shows. On, it also takes over from the phone
//! (APK) menus; the hunt keeps the phone's touch prompts. With the
//! "Advanced DHC OS UI" on as well, the hunt setup is the advanced
//! preparation (`prep.rs`).

use std::sync::atomic::{AtomicBool, Ordering};

use c2_core::dhc::guide::{Guide, Unlisted};
use c2_core::dhc::prep::{Prep, Stage};
use c2_core::dhc::terminal::{Action, MainItem, Outcome, Screen as TScreen, Terminal};
use c2_core::dhc::{Dhc, Item, Limits, Loadout, Rules, Tab};

use super::*;

pub(super) mod beeps;
mod catalog;
mod compact_setup;
pub(super) mod crt;
mod draw;
mod file_view;
mod files;
mod geom;
mod gesture;
mod help;
mod index_bar;
mod keyboard;
mod login;
mod metrics;
mod mission_play;
mod missions;
mod option_rows;
mod options;
mod options_input;
mod pointer;
mod prep;
mod prep_bar;
mod prep_draw;
mod prep_gear;
mod prep_info;
mod prep_sheet;
mod prep_stand;
mod prep_world;
mod previews;
mod prompt;
pub(super) mod relief;
mod skin_box;
mod state;
mod unlock_dialog;
mod update;
pub(super) mod viewer;
pub(super) use options::BIND_CANCEL;
pub(super) use state::UiState;
pub(crate) mod palette;

/// The boot log has been shown this run.
static BOOTED: AtomicBool = AtomicBool::new(false);
/// "Classic menu" was picked this run: the original menu until restart.
static CLASSIC_THIS_RUN: AtomicBool = AtomicBool::new(false);

/// The terminal and how its lists map to the menu's columns.
pub(super) struct TermView {
    pub(super) term: Terminal,
    /// Per tab: catalog index → the column's item index.
    pub(super) map: [Vec<usize>; 4],
    /// Per tab: the list's first shown row (the wheel scrolls it without
    /// moving the focus).
    pub(super) first: [usize; 4],
    /// Per index list (by tab): the field manual index's first shown row;
    /// and the open file's first shown line.
    pub(super) index_first: [usize; 4],
    pub(super) file_scroll: usize,
    /// The skin box's first shown row of tiles, the focus it last kept in
    /// view, and the skins' pictures drawn (by model file).
    pub(super) skin_first: usize,
    skin_seen: Option<usize>,
    pub(super) skin_pics: Vec<(String, Option<usize>)>,
    /// The Advanced DHC OS UI's stage and carousels, and its map previews.
    pub(super) prep: Prep,
    /// The item sheet's first description line shown, and the stage and
    /// item it was scrolled for (a new highlight starts at the top).
    pub(super) info_scroll: usize,
    pub(super) info_for: Option<(Stage, usize)>,
    pub(super) previews: previews::Previews,
}

/// The game's `_DHC.TXT`, when the recipe has one (never in Play Vanilla).
pub(super) fn read_rules(huntdat: &Path) -> Option<Dhc> {
    let rules = if crate::classic::on() {
        None
    } else {
        find_file(
            huntdat,
            c2_formats::dhc::PATH.trim_start_matches("HUNTDAT/"),
        )
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| Dhc::parse(&b))
    };
    // The recipe's menu colours (`[settings.dhc.theme]`) go with its rules.
    palette::set_overrides(rules.as_ref().map(|d| d.theme).unwrap_or_default());
    rules
}

/// Whether the terminal's look is in use with settings `pc`: its option
/// on, not Play Vanilla, not "Classic menu" this run (`--dhc-only` is
/// always in the look). The hunt's exit
/// prompt follows it too.
pub(crate) fn terminal_look(pc: &crate::settings::PcSettings) -> bool {
    crate::instance_rules::dhc_only()
        || (pc.dhc_terminal != 0
            && !crate::classic::on()
            && !CLASSIC_THIS_RUN.load(Ordering::Relaxed))
}

/// Whether the Advanced DHC OS UI presents the hunt setup with settings
/// `pc`: its switch on (or the instance's Always On, applied into `pc` by
/// `instance_rules`), and only while the terminal's look is in use.
pub(crate) fn advanced_ui_look(pc: &crate::settings::PcSettings) -> bool {
    terminal_look(pc) && pc.dhc_advanced != 0
}

impl Menu {
    /// Whether the menus take the terminal's look (the hunter list too).
    /// It overrides the phone (APK) menus when its option is on.
    pub(super) fn terminal_style(&self) -> bool {
        terminal_look(&self.pc)
    }

    /// Whether the terminal stands in for the main menu now.
    pub(super) fn terminal_on(&self) -> bool {
        self.terminal_style() && self.me().is_some()
    }

    /// The hunter list is the first screen: the boot log plays before it
    /// (once a run).
    pub(super) fn boot_before_login(&mut self) {
        if self.terminal_style() && !BOOTED.swap(true, Ordering::Relaxed) {
            self.term = Some(self.build_terminal(true));
        }
    }

    /// The main menu: the terminal's, or the original's.
    pub(super) fn go_home(&mut self) {
        if self.terminal_on() {
            self.enter_terminal();
        } else {
            self.screen = Screen::Main;
        }
    }

    /// Opens the terminal (its boot log the first time this run).
    pub(super) fn enter_terminal(&mut self) {
        let boot = !BOOTED.swap(true, Ordering::Relaxed);
        let (score, tranq) = (self.me().map_or(0, |s| s.score), self.tranq());
        let survival = self.survival_labels();
        match &mut self.term {
            Some(v) => {
                v.term.score = score;
                v.term.tranq = tranq;
                v.term.survival = survival;
                v.term.specimen_models = self.pc.dhc_models != 0;
                // Back from options or the quit prompt: the main menu.
                if !matches!(v.term.screen, TScreen::Main | TScreen::Setup) {
                    v.term.act(Action::Back);
                }
            }
            None => self.term = Some(self.build_terminal(boot)),
        }
        self.refresh_missions();
        self.refresh_guide();
        self.screen = Screen::Terminal;
    }

    /// The Field Guide's finds for the hunter signed in, from the record
    /// (`c2_core::dhc::guide`): the unlisted species and the skins found.
    pub(super) fn refresh_guide(&mut self) {
        let Some(v) = &self.term else {
            return;
        };
        let candidates: Vec<Unlisted> = self
            .specimens
            .unlisted
            .iter()
            .map(|(name, cols, _, kind)| Unlisted {
                name: name.clone(),
                areas: cols
                    .iter()
                    .filter_map(|c| v.map[0].iter().position(|x| x == c))
                    .collect(),
                kind: *kind,
            })
            .collect();
        let guide = Guide::of(
            &v.term.cat,
            &candidates,
            &self.specimens.skin_sets,
            self.rec(),
        );
        if let Some(v) = &mut self.term {
            v.term.guide = guide;
        }
    }

    pub(super) fn build_terminal(&self, boot: bool) -> TermView {
        let (cat, map) = catalog::catalog(&self.columns, &self.areas);
        // The limits the original setup screen applies.
        let inst = crate::instance_rules::get();
        let hc = &inst.hunt;
        let cap = MAX_PICKS.get().copied();
        let firearms = hc.max_firearms.map(|n| n as usize);
        let max_weapons = match (cap, firearms) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let barred_cols = [
            (1, hc.no_radar),
            (2, hc.no_cover_scent),
            (4, hc.no_night_vision),
        ];
        let barred_equipment = barred_cols
            .into_iter()
            .filter(|&(_, on)| on)
            .filter_map(|(col, _)| map[3].iter().position(|&i| i == col))
            .collect();
        let times = (0..3)
            .filter(|&t| inst.time_allowed(t))
            .fold(0u8, |m, t| m | 1 << t);
        // A regular hunt only has the menu's own limits; the hardcore
        // hunt's entry adds the ruleset's (and exists only when the
        // recipe turned the ruleset on).
        let rules = Rules {
            dhc: self.dhc.clone(),
            limits: Limits {
                times,
                max_animals: cap,
                max_weapons: cap,
                barred_equipment: Vec::new(),
            },
        };
        let hardcore = Limits {
            times,
            max_animals: cap,
            max_weapons,
            barred_equipment,
        };
        let score = self.me().map_or(0, |s| s.score);
        let mut term = Terminal::new(cat, rules, score, boot);
        if !hc.is_empty() {
            term.offer_hardcore(hardcore);
        }
        term.survival = self.survival_labels();
        term.multiplayer = cfg!(feature = "multiplayer")
            && super::OFFER_MULTIPLAYER.get().copied().unwrap_or(true);
        term.tranq = self.tranq();
        // The field manual is the specimen database here (PC, Android).
        term.specimen_db = true;
        term.index_search = true;
        term.specimen_models = self.pc.dhc_models != 0;
        // The accessories the save keeps, and the last area and time.
        let c = &self.choice;
        let back = |tab: usize, i: usize| map[tab].iter().position(|&x| x == i);
        // The last hunt's animals and weapons come back only when asked.
        let again = self.pc.remember_hunt != 0;
        let picked = |tab: usize, has: &dyn Fn(usize) -> bool| -> Vec<usize> {
            (0..map[tab].len())
                .filter(|&k| again && has(map[tab][k]))
                .collect()
        };
        let keep = Loadout {
            area: back(0, c.area).unwrap_or(0),
            animals: picked(1, &|i| c.dinos.has(i)),
            weapons: picked(2, &|i| c.weapons.has(i)),
            equipment: (0..32)
                .filter(|&b| c.equip & (1 << b) != 0)
                .filter_map(|b| back(3, b))
                .collect(),
            time: c.time,
            observer: c.observer,
            hardcore: false,
        };
        term.restore(&keep);
        TermView {
            term,
            map,
            first: [0; 4],
            index_first: [0; 4],
            file_scroll: 0,
            skin_first: 0,
            skin_seen: None,
            skin_pics: Vec::new(),
            prep: Prep::default(),
            info_scroll: 0,
            info_for: None,
            previews: Default::default(),
        }
    }

    /// Opens the terminal for a screenshot: `terminal` (main menu),
    /// `terminal-boot`, `terminal-hunt` (the setup's targets, two picks),
    /// `terminal-manual` (the field manual's index of animals;
    /// `--script 'enter;enter'` opens the first file, `left` / `right`
    /// change the list), `terminal-manual-3d` (with 3D models).
    pub(super) fn show_terminal(&mut self, which: &str) {
        self.pc.dhc_terminal = 1;
        if which.starts_with("terminal-prep") {
            self.pc.dhc_advanced = 1;
        }
        if which == "terminal-prep-hints" {
            self.pc.hints = 1;
        }
        if which == "terminal-manual-3d" {
            self.pc.dhc_models = 1;
        }
        self.term = Some(self.build_terminal(which == "terminal-boot"));
        BOOTED.store(true, Ordering::Relaxed);
        self.screen = Screen::Terminal;
        match which {
            "terminal-login" | "terminal-delete" => {
                self.picked = (!self.players.is_empty()).then_some(0);
                self.name = self.me().map(|p| p.player_name()).unwrap_or_default();
                self.screen = if which == "terminal-login" {
                    Screen::Register
                } else {
                    Screen::Delete
                };
            }
            "terminal-options" => self.screen = Screen::Options,
            "terminal-quit" => self.screen = Screen::Quit,
            "terminal-waiver" => {
                self.name = "Newcomer".into();
                self.screen = Screen::Waiver;
            }
            _ => {}
        }
        if which.starts_with("terminal-manual") {
            if let Some(v) = &mut self.term {
                let t = &mut v.term;
                t.step(1.0);
                let manual = t.main_items().iter().position(|&m| m == MainItem::Manual);
                t.act(Action::Pick(manual.unwrap_or(0)));
            }
            if let Some(reg) = self.me().map(|p| p.reg_number) {
                self.record = save::load_record(reg);
            }
            self.refresh_guide();
        }
        if which.starts_with("terminal-prep") {
            if let Some(v) = &mut self.term {
                v.term.step(1.0);
                v.term.act(Action::Pick(0));
                v.prep.enter(&mut v.term);
                v.previews.inline = true;
            }
        }
        if which == "terminal-hunt" {
            if let Some(v) = &mut self.term {
                let t = &mut v.term;
                t.step(1.0);
                for a in [
                    Action::Pick(0),
                    Action::Tab(Tab::Arms),
                    Action::Pick(0),
                    Action::Tab(Tab::Targets),
                    Action::Pick(0),
                ] {
                    t.act(a);
                }
            }
        }
    }

    fn terminal_outcome(&mut self, o: Outcome) {
        match o {
            Outcome::Deploy(l) => self.deploy(&l),
            Outcome::TrophyRoom => {
                if let Some(trophy) =
                    find_file(&self.huntdat, "AREAS").and_then(|a| find_file(&a, "TROPHY.MAP"))
                {
                    self.start(trophy, TimeOfDay::Day, Bits::NONE, Bits::NONE, false, false);
                }
            }
            Outcome::ToggleTranq => {
                self.toggle_tranq();
                let tranq = self.tranq();
                if let Some(v) = &mut self.term {
                    v.term.tranq = tranq;
                }
            }
            Outcome::Survival(i) => {
                if let Some(&kind) = self.survival_modes().get(i) {
                    self.start_survival(kind);
                    if self.screen == Screen::Loading {
                        self.term_loading = Some(vec![
                            "> FLIGHT PLAN FILED: SURVIVAL ZONE".into(),
                            format!(
                                "> PROTOCOL: {}",
                                self.survival_labels().get(i).cloned().unwrap_or_default()
                            ),
                            "> NO EXTRACTION SCHEDULED".into(),
                            "> DROPSHIP DEPARTING...".into(),
                        ]);
                    }
                }
            }
            Outcome::Mission { index } => self.start_mission(index),
            Outcome::MissionUnlock { index, cost, hide } => self.unlock_mission(index, cost, hide),
            Outcome::Options => self.screen = Screen::Options,
            #[cfg(feature = "multiplayer")]
            Outcome::Multiplayer => self.open_multiplayer(),
            #[cfg(not(feature = "multiplayer"))]
            Outcome::Multiplayer => {}
            Outcome::Hunters => {
                self.name = self.me().map(|p| p.player_name()).unwrap_or_default();
                self.picked = self.player;
                self.screen = Screen::Register;
            }
            // A game locked into the DHC OS menu has no other.
            Outcome::ClassicMenu if crate::instance_rules::dhc_only() => {}
            Outcome::ClassicMenu => {
                CLASSIC_THIS_RUN.store(true, Ordering::Relaxed);
                self.screen = Screen::Main;
            }
            Outcome::Quit => self.screen = Screen::Quit,
        }
    }

    /// The survival modes' labels, as `survival_modes` lists them.
    pub(super) fn survival_labels(&self) -> Vec<String> {
        self.survival_modes()
            .iter()
            .map(|k| {
                match k {
                    SurvivalKind::Classic => "CLASSIC SURVIVAL",
                    SurvivalKind::Modded => "MODDED SURVIVAL",
                    SurvivalKind::Hardcore => "HARDCORE SURVIVAL",
                }
                .to_string()
            })
            .collect()
    }

    /// Starts the hunt `l` describes, through the original menu's start.
    pub(super) fn deploy(&mut self, l: &Loadout) {
        let Some(v) = &self.term else { return };
        let v_log = v.term.deploy_log();
        let col = |tab: usize, i: usize| v.map[tab].get(i).copied();
        let mut c = Choice {
            area: col(0, l.area).unwrap_or(0),
            time: l.time.min(2),
            observer: l.observer,
            hardcore: l.hardcore,
            ..Default::default()
        };
        for i in l.animals.iter().filter_map(|&i| col(1, i)) {
            c.dinos.set(i);
        }
        for i in l.weapons.iter().filter_map(|&i| col(2, i)) {
            c.weapons.set(i);
        }
        for i in l.equipment.iter().filter_map(|&i| col(3, i)) {
            c.equip |= 1u32.checked_shl(i as u32).unwrap_or(0);
        }
        // The original menu's checks still apply (a refusal stays put).
        self.choice = c;
        if self.can_hunt() {
            self.launch_hunt();
            if self.screen == Screen::Loading {
                self.term_loading = Some(v_log);
            }
        } else {
            tracing::warn!("terminal loadout refused by the hunt setup's checks");
            self.beep(Some(c2_core::dhc::beep::Beep::Refuse));
        }
    }
}

/// What a spot on the terminal does when pointed at.
#[derive(Debug, Clone, Copy)]
pub(super) enum Hit {
    Row(usize),
    Tab(Tab),
    /// The Missions screen's easy (false) or hard tab.
    MissionTab(bool),
    Time,
    Tranq,
    Observer,
    Deploy,
    Back,
    /// The skin box's button (open, or close it).
    Skins,
    /// The field manual index's search box, filter chip or clear button.
    Filter(Action),
}
