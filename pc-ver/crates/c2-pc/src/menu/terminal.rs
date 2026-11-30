//! The DinoHunt Corp terminal ("DHC OS") on the PC: an opt-in front end
//! for the main menu and hunt setup (`c2_core::dhc`). It lists what the
//! original menu loaded (names, prices, pictures, descriptions) under the
//! recipe's `_DHC.TXT` rules and starts the hunt the same way the original
//! menu does. Keyboard, mouse and the pad's pointer drive it.
//!
//! Off (the default), in Play Vanilla, or after "Classic menu" this
//! session, the original menu shows. On, it also takes over from the phone
//! (APK) menus; the hunt keeps the phone's touch prompts. With the
//! "Advanced DHC OS UI" on as well, the hunt setup is the advanced
//! preparation (`prep.rs`).

use std::sync::atomic::{AtomicBool, Ordering};

use c2_core::dhc::guide::{Guide, Unlisted};
use c2_core::dhc::prep::{Prep, PrepAction};
use c2_core::dhc::terminal::{Action, MainItem, Outcome, Screen as TScreen, Terminal};
use c2_core::dhc::{Catalog, Dhc, Item, Limits, Loadout, Rules, Tab};

use super::*;

pub(super) mod beeps;
pub(super) mod crt;
mod draw;
mod file_view;
mod files;
mod geom;
mod login;
mod options;
mod prep;
mod prep_bar;
mod prep_draw;
mod prep_gear;
mod prep_info;
mod prep_stand;
mod prep_world;
mod previews;
pub(super) mod relief;
mod skin_box;
pub(super) mod viewer;
pub(super) use options::term_layout;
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
    /// The pointer last frame (hovering focuses only when it moves).
    pub(super) last_cursor: Option<(f32, f32)>,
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
    pub(super) previews: previews::Previews,
}

/// The open file's model this frame ([`Menu::update_file_view`]).
struct FileView {
    /// The file's list and its item (`files::item_of`); none: no file.
    file: Option<(Tab, usize)>,
    /// The model of the skin it shows (none: its own).
    skin: Option<String>,
    /// It opened this frame, or its skin changed.
    opened: bool,
    reskin: bool,
    retrieving: bool,
    /// The pointer is over the model.
    over: bool,
}

/// The game's `_DHC.TXT`, when the recipe has one (never in Play Vanilla).
pub(super) fn read_rules(huntdat: &Path) -> Option<Dhc> {
    if crate::classic::on() {
        return None;
    }
    find_file(
        huntdat,
        c2_formats::dhc::PATH.trim_start_matches("HUNTDAT/"),
    )
    .and_then(|p| std::fs::read(p).ok())
    .map(|b| Dhc::parse(&b))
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

/// The menu screen's key for each tab, `1`..`4`.
const TAB_KEYS: [KeyCode; 4] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
];

const MAIN_KEYS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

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
        let mut map: [Vec<usize>; 4] = Default::default();
        let mut lists: [Vec<Item>; 4] = Default::default();
        for (ci, col) in self.columns.iter().enumerate().take(4) {
            for &i in &col.order {
                let mut it = Item::new(&col.names[i], col.prices[i]);
                if ci == 0 {
                    it.stem = self
                        .areas
                        .get(i)
                        .and_then(|p| p.file_stem())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                }
                lists[ci].push(it);
                map[ci].push(i);
            }
        }
        let [areas, animals, weapons, equipment] = lists;
        let cat = Catalog {
            areas,
            animals,
            weapons,
            equipment,
        };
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
            weapons: picked(2, &|i| c.weapons >> i & 1 != 0),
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
            last_cursor: None,
            first: [0; 4],
            index_first: [0; 4],
            file_scroll: 0,
            skin_first: 0,
            skin_seen: None,
            skin_pics: Vec::new(),
            prep: Prep::default(),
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

    pub(super) fn update_terminal(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        if self.prep_shown() {
            self.update_prep(gpu, dt, input);
            return;
        }
        let advanced = self.advanced_ui();
        if let Some(v) = &mut self.term {
            // Off the carousel stages, nothing is previewed.
            v.previews.update(gpu, dt, &[], None);
        }
        let tranq = self.tranq();
        let hits = self.terminal_hits();
        let pic = self.geom().file_pic();
        let skin_vis = self.skin_rows_visible();
        let over_model = inside(self.cursor, pic);
        let (s, ox, oy) = self.canvas();
        let Some(v) = &mut self.term else {
            self.screen = Screen::Main;
            return;
        };
        let moved = self.cursor != v.last_cursor;
        v.last_cursor = self.cursor;
        let t = &mut v.term;
        // The question for the tranquilizer's ammo is up: it takes the input.
        t.tranq = tranq;
        t.step(dt);
        let mut acts = Vec::new();
        let key = |k| input.pressed(k);
        let file_open = t.screen == TScreen::Specimen && !t.retrieving();
        // The skin box is open on the file: it takes the arrows and the
        // wheel.
        let picker = file_open && t.skin_picker().is_some();
        // The pad's X opens the focused area's, target's or weapon's file
        // (on the gear tab it is the time), or an animal's skin box.
        let pad_file = input.pad.pressed(c2_pad::Action::Call)
            && t.specimen_db
            && (t.screen == TScreen::Setup && t.tab != Tab::Gear
                || file_open && !t.file_slots().is_empty());
        // A file with links takes the arrows to move between them.
        let links = if file_open { t.links().len() } else { 0 };
        // A finger on an open file: a swipe across it (off the model, which
        // it turns) steps to the next or previous file of the list, and a
        // tap opens a link when the finger lifts, so a swipe that starts on
        // a link does not open it.
        let touch_file = file_open && input.touch_mode;
        let mut lifted_taps = Vec::new();
        if touch_file {
            for f in &input.lifted {
                let (dx, dy) = (f.at.0 - f.start.0, f.at.1 - f.start.1);
                let canvas = |p: (f32, f32)| Some(((p.0 - ox) / s, (p.1 - oy) / s));
                if dx.abs() <= prep::SWIPE * s || dx.abs() < dy.abs() * 1.5 {
                    if dx.hypot(dy) <= prep::SWIPE * s {
                        lifted_taps.push(canvas(f.at));
                    }
                } else if !inside(canvas(f.start), pic) && !picker {
                    acts.push(if dx < 0.0 {
                        Action::Right
                    } else {
                        Action::Left
                    });
                }
            }
        }
        if matches!(t.screen, TScreen::Boot | TScreen::Deploy)
            || t.screen == TScreen::Specimen && t.retrieving()
        {
            if input.last_pressed.is_some() || input.clicked {
                acts.push(if key(KeyCode::Escape) {
                    Action::Back
                } else {
                    Action::Skip
                });
            }
        } else {
            // The index's search takes the typing: only the arrows, Enter and
            // Escape (which leave it) are keys then.
            let searching = t.index_searching();
            let on_index = t.screen == TScreen::Specimens;
            if on_index && searching {
                acts.extend(input.typed.chars().map(Action::Type));
                if key(KeyCode::Backspace) {
                    acts.push(Action::Erase);
                }
            } else if on_index {
                for (k, a) in [
                    (KeyCode::Slash, Action::Search),
                    (KeyCode::KeyK, Action::CycleKind),
                    (KeyCode::KeyS, Action::CycleStatus),
                    (KeyCode::KeyM, Action::CycleMap),
                    (KeyCode::KeyX, Action::ClearFilters),
                ] {
                    if key(k) {
                        acts.push(a);
                    }
                }
            }
            for (k, a) in [
                (KeyCode::ArrowUp, Action::Up),
                (KeyCode::ArrowDown, Action::Down),
                (KeyCode::ArrowLeft, Action::Left),
                (KeyCode::ArrowRight, Action::Right),
                (KeyCode::Enter, Action::Confirm),
                (KeyCode::NumpadEnter, Action::Confirm),
                (KeyCode::Space, Action::Confirm),
                (KeyCode::Escape, Action::Back),
                (KeyCode::KeyT, Action::CycleTime),
                (KeyCode::KeyV, Action::Inspect),
                (KeyCode::KeyQ, Action::ToggleTranq),
                (KeyCode::KeyO, Action::ToggleObserver),
                (KeyCode::KeyF, Action::Deploy),
                (KeyCode::F5, Action::Deploy),
            ] {
                // A file without links scrolls with the arrows
                // (`file_scroll`).
                let scrolls = file_open
                    && links == 0
                    && !picker
                    && matches!(k, KeyCode::ArrowUp | KeyCode::ArrowDown);
                let typing_key = !matches!(
                    k,
                    KeyCode::ArrowUp
                        | KeyCode::ArrowDown
                        | KeyCode::Enter
                        | KeyCode::NumpadEnter
                        | KeyCode::Escape
                );
                if key(k)
                    && !scrolls
                    && !(pad_file && k == KeyCode::KeyT)
                    && !(searching && typing_key)
                {
                    acts.push(a);
                }
            }
            if pad_file {
                acts.push(Action::Inspect);
            }
            if key(KeyCode::Tab) && !searching {
                let back = input.held(KeyCode::ShiftLeft) || input.held(KeyCode::ShiftRight);
                acts.push(if back { Action::Left } else { Action::Right });
            }
            // The setup's tabs, and the field manual's lists (1-3).
            if matches!(t.screen, TScreen::Setup | TScreen::Specimens) && !searching {
                for (i, &k) in TAB_KEYS.iter().enumerate() {
                    if key(k) {
                        acts.push(Action::Tab(Tab::ALL[i]));
                    }
                }
            } else if matches!(t.screen, TScreen::Main | TScreen::Survival) {
                for (i, &k) in MAIN_KEYS.iter().enumerate() {
                    if key(k) {
                        acts.push(Action::Pick(i));
                    }
                }
            }
            // The wheel scrolls the setup's lists and the specimen index,
            // leaving the focus; the main menu's rows all show, so there it
            // moves the focus.
            if matches!(t.screen, TScreen::Main | TScreen::Survival) {
                if input.scroll > 0.0 {
                    acts.push(Action::Up);
                } else if input.scroll < 0.0 {
                    acts.push(Action::Down);
                }
            }
            // The pointer: hover focuses, a click picks.
            for (r, hit) in &hits {
                if let Hit::Row(i) = *hit {
                    if lifted_taps.iter().any(|&p| inside(p, *r)) {
                        acts.push(Action::Pick(i));
                    }
                }
                if !inside(self.cursor, *r) {
                    continue;
                }
                match *hit {
                    Hit::Row(i) if input.clicked && !touch_file => acts.push(Action::Pick(i)),
                    Hit::Row(i) if moved => acts.push(Action::Focus(i)),
                    Hit::Tab(tab) if input.clicked => acts.push(Action::Tab(tab)),
                    Hit::Time if input.clicked => acts.push(Action::CycleTime),
                    Hit::Tranq if input.clicked => acts.push(Action::ToggleTranq),
                    Hit::Observer if input.clicked => acts.push(Action::ToggleObserver),
                    Hit::Deploy if input.clicked => acts.push(Action::Deploy),
                    Hit::Back if input.clicked => acts.push(Action::Back),
                    Hit::Skins if input.clicked => acts.push(Action::Inspect),
                    Hit::Filter(a) if input.clicked => acts.push(a),
                    _ => {}
                }
            }
        }
        let (tab, before) = (t.tab.index(), t.rows[t.tab.index()]);
        let (screen_before, index_before) = (t.screen, (t.index_tab(), t.index_row()));
        let (file_before, link_before) = (t.open_file_ref(), t.file_link());
        // One beep a frame: the last action's that made one.
        let mut beep = None;
        for a in acts {
            // The advanced preparation: Back goes to the stage before.
            beep = if advanced && t.screen == TScreen::Setup && a == Action::Back {
                v.prep.act(t, PrepAction::Back)
            } else {
                t.act_beep(a)
            }
            .or(beep);
        }
        if advanced && t.screen == TScreen::Setup {
            if screen_before == TScreen::Main {
                v.prep.enter(t);
            } else {
                v.prep.follow(t);
            }
        }
        // The skin box keeps its focus in view; the wheel scrolls apart.
        match t.skin_picker().filter(|_| t.screen == TScreen::Specimen) {
            Some(at) => {
                let rows = t
                    .file_slots()
                    .len()
                    .div_ceil(c2_core::dhc::terminal::SKIN_COLS);
                let row = at / c2_core::dhc::terminal::SKIN_COLS;
                if v.skin_seen != Some(at) {
                    v.skin_first = v.skin_first.clamp((row + 1).saturating_sub(skin_vis), row);
                }
                if input.scroll > 0.0 && !over_model {
                    v.skin_first = v.skin_first.saturating_sub(1);
                } else if input.scroll < 0.0 && !over_model {
                    v.skin_first += 1;
                }
                v.skin_first = v.skin_first.min(rows.saturating_sub(skin_vis));
                v.skin_seen = Some(at);
            }
            None => {
                v.skin_first = 0;
                v.skin_seen = None;
            }
        }
        // Keep a focus the keys moved in view; the wheel scrolls apart.
        if t.screen == TScreen::Setup {
            // The list's rows leave out what the area hides.
            let shown = t.listed(t.tab);
            let (vis, n) = (draw::visible_rows(), shown.len());
            let now = t.tab.index();
            let row = t
                .focused(t.tab)
                .and_then(|i| shown.iter().position(|&j| j == i))
                .unwrap_or(0);
            let first = &mut v.first[now];
            if now != tab || t.rows[now] != before {
                *first = (*first).clamp((row + 1).saturating_sub(vis), row);
            }
            if input.scroll > 0.0 {
                *first = first.saturating_sub(1);
            } else if input.scroll < 0.0 {
                *first += 1;
            }
            *first = (*first).min(n.saturating_sub(vis));
        }
        if t.screen == TScreen::Specimens {
            let it = t.index_tab();
            let (vis, n, row) = (files::index_rows(), t.index_view(it).len(), t.index_row());
            let first = &mut v.index_first[it.index()];
            if (it, row) != index_before || screen_before != TScreen::Specimens {
                *first = (*first).clamp((row + 1).saturating_sub(vis), row);
            }
            if input.scroll > 0.0 {
                *first = first.saturating_sub(1);
            } else if input.scroll < 0.0 {
                *first += 1;
            }
            *first = (*first).min(n.saturating_sub(vis));
        }
        // A file opened (from the index, the setup or a link, or back to
        // the one before): its model is read.
        let shown = (t.screen == TScreen::Specimen)
            .then(|| t.open_file_ref())
            .flatten()
            .map(|f| (f.kind, f.i));
        let opened = shown.is_some()
            && (screen_before != TScreen::Specimen || file_before.map(|f| (f.kind, f.i)) != shown);
        let file = shown.and_then(|(kind, i)| {
            Some((kind, files::item_of(&v.map, t, &self.specimens, kind, i)?))
        });
        // A skin picked in the open file: its model (none: the animal's own).
        let skin = t.file_skin();
        let reskin = !opened && file_before.is_some_and(|f| f.skin != skin);
        let skin_file = skin.and_then(|k| Some(t.file_skins().get(k)?.file.clone()));
        if opened {
            v.file_scroll = 0;
        }
        let link_moved = !opened && t.file_link() != link_before;
        if file_open {
            // A wheel notch scrolls a line; the pad's right stick (a little
            // scroll every frame) turns the model instead, the D-pad scrolls.
            let wheel = if over_model || input.scroll.abs() < 0.5 {
                0
            } else {
                -input.scroll.signum() as i32
            };
            let lines = if picker {
                0
            } else {
                (input.pressed(KeyCode::ArrowDown) as i32 - input.pressed(KeyCode::ArrowUp) as i32)
                    + wheel
            };
            v.file_scroll = v.file_scroll.saturating_add_signed(lines as isize);
        }
        let retrieving = t.retrieving();
        let fresh_index = t.screen == TScreen::Specimens && screen_before != TScreen::Specimens;
        if let Some(o) = t.take_outcome() {
            self.terminal_outcome(o);
        }
        self.beep(beep);
        // The record behind the files' kills and hunts, read when the
        // database opens.
        if fresh_index || opened && screen_before == TScreen::Setup {
            if let Some(reg) = self.me().map(|p| p.reg_number) {
                self.record = save::load_record(reg);
            }
            self.refresh_guide();
        }
        // Scrolling stops at the file's ends, and keeps a link the keys
        // moved to in view.
        if let Some(v) = &self.term {
            let first = self.file_first(v, link_moved);
            if let Some(v) = &mut self.term {
                v.file_scroll = first;
            }
        }
        let view = FileView {
            file,
            skin: skin_file,
            opened,
            reskin,
            retrieving,
            over: over_model,
        };
        self.update_file_view(gpu, dt, input, view);
        self.update_skin_pics(gpu);
    }

    /// The open file's model: read when it opens (an animal's height
    /// measured, and the 3D model made when that option is on), turned
    /// while the file shows, dropped when it closes. `file`: the shown
    /// file's list and its column's item.
    fn update_file_view(&mut self, gpu: &Gpu, dt: f32, input: &Input, view: FileView) {
        let FileView {
            file,
            skin,
            opened,
            reskin,
            retrieving,
            over,
        } = view;
        let Some((kind, k)) = file else {
            self.viewer = None;
            return;
        };
        let models = self.pc.dhc_models != 0;
        // A skin found shows its own model in place of the animal's.
        if reskin && models {
            let car = match &skin {
                Some(f) => find_file(&self.huntdat, f).and_then(|p| specimens::read_car_file(&p)),
                None => self.specimens.model(&self.huntdat, k),
            };
            if let Some(car) = car {
                self.viewer = viewer::Viewer::new(gpu, viewer::Subject::Animal(car));
            }
        }
        if opened {
            self.viewer = None;
            let subject = match kind {
                Tab::Targets if models || self.specimens.unmeasured(k) => {
                    let car = self.specimens.model(&self.huntdat, k);
                    self.specimens.measure(k, car.as_ref());
                    car.filter(|_| models).map(viewer::Subject::Animal)
                }
                Tab::Arms if models => self
                    .specimens
                    .arm_model(&self.huntdat, k)
                    .map(viewer::Subject::Weapon),
                Tab::Area if models => self
                    .areas
                    .get(k)
                    .and_then(|m| specimens::relief(m))
                    .map(viewer::Subject::Terrain),
                _ => None,
            };
            self.viewer = subject.and_then(|s| viewer::Viewer::new(gpu, s));
        }
        if let Some(w) = self.viewer.as_mut().filter(|_| !retrieving) {
            w.update(gpu, dt, input, over);
        }
    }

    fn terminal_outcome(&mut self, o: Outcome) {
        match o {
            Outcome::Deploy(l) => self.deploy(&l),
            Outcome::TrophyRoom => {
                if let Some(trophy) =
                    find_file(&self.huntdat, "AREAS").and_then(|a| find_file(&a, "TROPHY.MAP"))
                {
                    self.start(trophy, TimeOfDay::Day, Bits::NONE, 0, false, false);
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
            Outcome::Options => self.screen = Screen::Options,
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
            c.weapons |= 1u128.checked_shl(i as u32).unwrap_or(0);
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
