//! A frame of the terminal outside the options and the hunter list: the
//! keys, the pointer and the pad as the terminal's actions, the lists'
//! scrolling and the open file's model.

use c2_core::dhc::prep::PrepAction;
use c2_core::dhc::terminal::{Action, Screen as TScreen};
use c2_core::dhc::Tab;

use super::*;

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
    pub(in crate::menu) fn update_terminal(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        if self.prep_shown() {
            self.update_prep(gpu, dt, input);
            return;
        }
        let advanced = self.advanced_ui();
        if let Some(v) = &mut self.term {
            // Off the carousel stages, nothing is previewed.
            v.previews.update(gpu, dt, &[], None);
        }
        // The pad's search keyboard takes all the input while it shows.
        if self.search_keyboard(input) {
            return;
        }
        let bar = self.index_bar_keys(input);
        // A page is a list's rows less one, so a row stays in sight.
        let g = self.geom();
        let page_rows = match self.term.as_ref().map(|v| v.term.screen) {
            Some(TScreen::Specimens) => g.index_rows(),
            _ => g.list_rows(),
        }
        .saturating_sub(1);
        let tranq = self.tranq();
        let hits = self.terminal_hits();
        let pic = self.geom().file_pic();
        let skin_vis = self.skin_rows_visible();
        let (s, ox, oy) = self.canvas();
        // The pointer, or a finger (which a desktop gives no cursor).
        let finger = input
            .fingers
            .first()
            .map(|f| ((f.at.0 - ox) / s, (f.at.1 - oy) / s));
        let over_model = inside(self.cursor, pic) || inside(finger, pic);
        let tap = self.ui.gesture.tap;
        // The compact Back button, pressed on a screen a press skips.
        let back = g.compact.then(|| self.back_rect());
        let on_back = back.is_some_and(|r| {
            let canvas = |p: (f32, f32)| Some(((p.0 - ox) / s, (p.1 - oy) / s));
            input.clicked && inside(self.cursor, r)
                || input.taps.iter().any(|&p| inside(canvas(p), r))
        });
        // A pointer moving over a row focuses it; one held down is a press.
        let hover = self.ui.moved && !input.mouse_down && !input.touching();
        let Some(v) = &mut self.term else {
            self.screen = Screen::Main;
            return;
        };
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
        // it turns) steps to the next or previous file of the list.
        if file_open {
            for f in &input.lifted {
                let (dx, dy) = (f.at.0 - f.start.0, f.at.1 - f.start.1);
                let canvas = |p: (f32, f32)| Some(((p.0 - ox) / s, (p.1 - oy) / s));
                let across = dx.abs() > prep::SWIPE * s && dx.abs() >= dy.abs() * 1.5;
                if across && !inside(canvas(f.start), pic) && !picker {
                    acts.push(if dx < 0.0 {
                        Action::Right
                    } else {
                        Action::Left
                    });
                }
            }
        }
        // Screens any key or tap skips.
        let skipping = matches!(t.screen, TScreen::Boot | TScreen::Deploy)
            || t.screen == TScreen::Specimen && t.retrieving();
        if skipping {
            if input.last_pressed.is_some() || input.clicked || !input.taps.is_empty() {
                acts.push(if key(KeyCode::Escape) || on_back {
                    Action::Back
                } else {
                    Action::Skip
                });
            }
        } else if let Some(keys) = &bar {
            acts.extend(keys.iter().copied());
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
            if t.unlock_ask().is_some() && key(KeyCode::KeyH) {
                acts.push(Action::HideWarning);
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
            // The triggers (and Page Up / Down) move a page.
            let page = i32::from(input.pressed(KeyCode::PageDown))
                - i32::from(input.pressed(KeyCode::PageUp));
            if page != 0 && !(file_open && links == 0) {
                let step = if page > 0 { Action::Down } else { Action::Up };
                acts.extend(std::iter::repeat_n(step, page_rows));
            }
        }
        if !skipping {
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
            // The pointer: hover focuses, a tap or a click picks.
            for &(r, hit) in &hits {
                if hover && inside(self.cursor, r) {
                    if let Hit::Row(i) = hit {
                        acts.push(Action::Focus(i));
                    }
                }
                if !tap.is_some_and(|t| inside(Some(t.start), r) && inside(Some(t.end), r)) {
                    continue;
                }
                acts.push(match hit {
                    Hit::Row(i) => Action::Pick(i),
                    Hit::Tab(tab) => Action::Tab(tab),
                    Hit::MissionTab(true) => Action::Right,
                    Hit::MissionTab(false) => Action::Left,
                    Hit::Time => Action::CycleTime,
                    Hit::Tranq => Action::ToggleTranq,
                    Hit::Observer => Action::ToggleObserver,
                    Hit::Deploy => Action::Deploy,
                    Hit::Back => Action::Back,
                    Hit::Skins => Action::Inspect,
                    Hit::Filter(a) => a,
                });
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
        // A finger or a held button dragged over a list scrolls it.
        self.drag_scroll();
        let g = self.geom();
        let (rows_vis, index_vis) = (g.list_rows(), g.index_rows());
        let Some(v) = &mut self.term else { return };
        let t = &mut v.term;
        // Keep a focus the keys moved in view; the wheel scrolls apart.
        if t.screen == TScreen::Setup {
            // The list's rows leave out what the area hides.
            let shown = t.listed(t.tab);
            let (vis, n) = (rows_vis, shown.len());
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
            let (vis, n, row) = (index_vis, t.index_view(it).len(), t.index_row());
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
            let page = (input.pressed(KeyCode::PageDown) as i32
                - input.pressed(KeyCode::PageUp) as i32)
                * 12;
            let lines = if picker {
                0
            } else {
                (input.pressed(KeyCode::ArrowDown) as i32 - input.pressed(KeyCode::ArrowUp) as i32)
                    + wheel
                    + if links == 0 { page } else { 0 }
            };
            v.file_scroll = v.file_scroll.saturating_add_signed(lines as isize);
        }
        let retrieving = t.retrieving();
        let fresh_index = t.screen == TScreen::Specimens && screen_before != TScreen::Specimens;
        if let Some(o) = t.take_outcome() {
            self.terminal_outcome(o);
        }
        // Back from the Missions screen opened from the original menu.
        if self.missions_from_classic
            && self
                .term
                .as_ref()
                .is_some_and(|v| v.term.screen == TScreen::Main)
        {
            self.missions_from_classic = false;
            self.screen = Screen::Main;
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
}
