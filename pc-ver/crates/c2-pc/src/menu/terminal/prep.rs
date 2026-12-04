//! The Advanced DHC OS UI on PC and Android (spec `ADVANCEDDHCOS.md`): an
//! optional presentation of the terminal's hunt setup, on only while the
//! terminal is ("Advanced DHC OS UI", or the launcher's Always On). Its
//! state is shared with the terminal (`c2_core::dhc::prep`): the picks,
//! rules and refusals are the terminal's, so it starts the same hunts.
//!
//! Built so far: the map stage (phase B), a carousel of the areas with a
//! low-resolution relief of each turning in it (`previews.rs`), and the
//! dinosaur stage (phase C), the same carousel with each species' own
//! model, the centred one walking; the loadout record and the item's
//! survey beside them (`prep_draw.rs`, `prep_info.rs`); the gun stage
//! (phase D), the same carousel with each weapon's model less the hunter's
//! hands; and the equipment stage (phase E), a list with the score
//! multiplier and the launch buttons (`prep_gear.rs`, `prep_bar.rs`).
//! With Worlds (map groups) the World stage comes first: a carousel of
//! holographic globes in each World's colour (`prep_world.rs`).

use c2_core::dhc::prep::{launch, PrepAction, Stage};
use c2_core::dhc::terminal::{Action, Screen as TScreen};

use super::prep_sheet::WHEEL_LINES;
use super::previews::Source;

use super::*;

/// What a spot of a stage does when clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PrepHit {
    /// A neighbour in the carousel: highlight it.
    Item(usize),
    /// The highlighted item, or the button: use the map, add the animal
    /// or gun.
    Use,
    /// The NEXT button: on to the next stage.
    Continue,
    /// A row of the equipment list: pick it.
    Row(usize),
    /// BEGIN HUNT, and the observation probe.
    Hunt,
    Probe,
    /// The time of day and the tranquilizer.
    Time,
    Tranq,
    Prev,
    Next,
    Back,
    /// The red x before a dinosaur or gun in the loadout record.
    Remove(Tab, usize),
    /// A stage's name in the trail at the top: go to that stage.
    Stage(Stage),
    /// The corporation's name at the top: the main menu.
    Home,
}

/// What the equipment stage asks of the terminal beyond picking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extra {
    Hunt,
    Probe,
    Time,
    Tranq,
}

/// A wheel notch (the pad's right stick scrolls a little every frame and
/// would spin the carousel).
const NOTCH: f32 = 0.5;
/// How far a finger drags (canvas units) to swipe the carousel.
pub(super) const SWIPE: f32 = 40.0;

impl Menu {
    /// Whether the Advanced DHC OS UI presents the hunt setup.
    pub(super) fn advanced_ui(&self) -> bool {
        advanced_ui_look(&self.pc)
    }

    /// The stage that shows now, if the preparation does.
    pub(super) fn prep_stage(&self) -> Option<Stage> {
        let v = self.term.as_ref()?;
        (self.screen == Screen::Terminal && self.advanced_ui() && v.term.screen == TScreen::Setup)
            .then_some(v.prep.stage)
    }

    /// Whether a stage of the preparation shows now.
    pub(super) fn prep_shown(&self) -> bool {
        self.prep_stage().is_some()
    }

    /// A stage. Browse with the arrows, the wheel or the chevrons (a
    /// finger swipes). On the map stage use the map with Enter, Space, the
    /// pad's A or R, or a click; on the dinosaur and gun stages add with
    /// Space, A or a click, and go on with Enter or R. On the equipment
    /// stage Enter, Space, A or a click pick the row, T / X the time, Q /
    /// Select the tranquilizer, F / Start begin the hunt and O / Y the
    /// observer's.
    pub(super) fn update_prep(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        let hits = self.prep_hits();
        let stage = self.prep_stage().unwrap_or(Stage::Map);
        let pg = self.prep_geom();
        let (s, ox, oy) = self.canvas();
        let tranq = self.tranq();
        // The wheel over the item sheet scrolls its description instead of
        // turning the carousel.
        let sheet_max = self
            .term
            .as_ref()
            .map_or(0, |v| self.sheet_scroll_max(v, stage));
        let on_sheet = sheet_max > 0 && inside(self.cursor, pg.info);
        let gesture = &self.ui.gesture;
        // A long press by a finger (the mouse removes with a click).
        let hold = gesture
            .hold
            .filter(|_| gesture.followed().flatten().is_some());
        let tap = gesture.tap;
        let Some(v) = &mut self.term else { return };
        let t = &mut v.term;
        t.tranq = tranq;
        t.step(dt);
        let key = |k| input.pressed(k);
        let shift = input.held(KeyCode::ShiftLeft) || input.held(KeyCode::ShiftRight);
        let mut acts = Vec::new();
        let mut extras = Vec::new();
        // The pad's A is Enter to the terminal (`pad_cursor.rs`); on the
        // dinosaur and gun stages it adds, and R goes on (spec §4).
        let adds = matches!(stage, Stage::Dinos | Stage::Guns);
        let pad_a = adds && input.pad.pressed(c2_pad::Action::Jump);
        if pad_a {
            acts.push(PrepAction::Add);
        }
        for (k, a) in [
            (KeyCode::ArrowLeft, PrepAction::Prev),
            (KeyCode::ArrowUp, PrepAction::Prev),
            (KeyCode::ArrowRight, PrepAction::Next),
            (KeyCode::ArrowDown, PrepAction::Next),
            (KeyCode::Enter, PrepAction::Commit),
            (KeyCode::NumpadEnter, PrepAction::Commit),
            (KeyCode::Space, PrepAction::Add),
            (KeyCode::Escape, PrepAction::Back),
        ] {
            let from_pad = pad_a && matches!(k, KeyCode::Enter | KeyCode::NumpadEnter);
            if key(k) && !from_pad {
                acts.push(a);
            }
        }
        if stage == Stage::Gear {
            for (k, e) in [
                (KeyCode::KeyF, Extra::Hunt),
                (KeyCode::F5, Extra::Hunt),
                (KeyCode::KeyO, Extra::Probe),
                (KeyCode::KeyT, Extra::Time),
                (KeyCode::KeyQ, Extra::Tranq),
            ] {
                if key(k) {
                    extras.push(e);
                }
            }
        }
        // The pad's R is Tab, its L Shift+Tab (`pad_cursor.rs`).
        if key(KeyCode::Tab) {
            acts.push(if shift {
                PrepAction::Back
            } else {
                PrepAction::Commit
            });
        }
        if on_sheet {
            if input.scroll >= NOTCH {
                v.info_scroll = v.info_scroll.saturating_sub(WHEEL_LINES);
            } else if input.scroll <= -NOTCH {
                v.info_scroll = (v.info_scroll + WHEEL_LINES).min(sheet_max);
            }
        } else if input.scroll >= NOTCH {
            acts.push(PrepAction::Prev);
        } else if input.scroll <= -NOTCH {
            acts.push(PrepAction::Next);
        }
        // A finger swipes the carousel and taps its items on lifting, so a
        // swipe that starts on the centred item does not use it; a press
        // on a button, a chevron or a list row acts at once.
        let at = |p: (f32, f32)| Some(((p.0 - ox) / s, (p.1 - oy) / s));
        let (c, bar) = (pg.carousel, pg.bottom.1);
        let carousel = stage != Stage::Gear;
        let mut taps: Vec<Option<(f32, f32)>> = Vec::new();
        if carousel {
            for f in &input.lifted {
                let (start, end) = (at(f.start), at(f.at));
                if !start.is_some_and(|p| inside(Some(p), c)) {
                    continue;
                }
                let dx = f.at.0 - f.start.0;
                if dx.abs() > SWIPE * s {
                    acts.push(if dx < 0.0 {
                        PrepAction::Next
                    } else {
                        PrepAction::Prev
                    });
                } else {
                    taps.push(end);
                }
            }
        }
        // The buttons, rows and chevrons act on a tap (a finger's, or the
        // mouse's click let go); a finger takes a loadout row out by holding
        // it, so a brush of the small rows removes nothing.
        let item = |r: &Rect, h: &PrepHit| {
            carousel && matches!(h, PrepHit::Item(_) | PrepHit::Use) && r.1 < bar
        };
        let mut found: Vec<PrepHit> = taps
            .iter()
            .filter_map(|&p| hits.iter().find(|(r, h)| inside(p, *r) && item(r, h)))
            .map(|&(_, h)| h)
            .collect();
        if let Some(tap) = tap {
            let on = hits
                .iter()
                .find(|(r, _)| inside(Some(tap.start), *r) && inside(Some(tap.end), *r));
            found.extend(on.and_then(|(r, h)| {
                let by_other = tap.touch && (item(r, h) || matches!(h, PrepHit::Remove(..)));
                (!by_other).then_some(*h)
            }));
        }
        if let Some(at) = hold {
            found.extend(
                hits.iter()
                    .find(|(r, h)| inside(Some(at), *r) && matches!(h, PrepHit::Remove(..)))
                    .map(|&(_, h)| h),
            );
        }
        for hit in found {
            match hit {
                PrepHit::Item(i) => acts.push(PrepAction::Highlight(i)),
                PrepHit::Use if matches!(stage, Stage::World | Stage::Map) => {
                    acts.push(PrepAction::Commit)
                }
                PrepHit::Use => acts.push(PrepAction::Add),
                PrepHit::Continue => acts.push(PrepAction::Commit),
                PrepHit::Row(i) => acts.extend([PrepAction::Highlight(i), PrepAction::Add]),
                PrepHit::Hunt => extras.push(Extra::Hunt),
                PrepHit::Probe => extras.push(Extra::Probe),
                PrepHit::Time => extras.push(Extra::Time),
                PrepHit::Tranq => extras.push(Extra::Tranq),
                PrepHit::Prev => acts.push(PrepAction::Prev),
                PrepHit::Next => acts.push(PrepAction::Next),
                PrepHit::Back => acts.push(PrepAction::Back),
                PrepHit::Remove(tab, i) => acts.push(PrepAction::Remove(tab, i)),
                PrepHit::Stage(s) => acts.push(PrepAction::GoTo(s)),
                PrepHit::Home => acts.push(PrepAction::Home),
            }
        }
        let mut beep = None;
        for a in acts {
            beep = v.prep.act(t, a).or(beep);
        }
        for e in extras {
            beep = match e {
                Extra::Hunt => launch(t, false),
                Extra::Probe => launch(t, true),
                Extra::Time => t.act_beep(Action::CycleTime),
                Extra::Tranq => t.act_beep(Action::ToggleTranq),
            }
            .or(beep);
        }
        v.prep.step(t, dt);
        // A new highlight, or a new stage, starts its description at the top.
        let at = Some((v.prep.stage, v.prep.highlight(t, v.prep.stage)));
        if v.info_for != at {
            v.info_for = at;
            v.info_scroll = 0;
        }
        let outcome = t.take_outcome();
        self.prep_previews(gpu, dt);
        if let Some(o) = outcome {
            self.terminal_outcome(o);
        }
        self.beep(beep);
    }

    /// Keeps the shown stage's 3D previews coming and moving on by `dt`
    /// seconds. Every item the carousel shows is previewed, the one it is
    /// heading for first, then the visible ones from the centre out, then
    /// that one's neighbours, built ahead. Previews read the game's files
    /// only; the hunt setup is the terminal's alone.
    pub(in crate::menu) fn prep_previews(&mut self, gpu: &Gpu, dt: f32) {
        let Some(v) = &mut self.term else { return };
        let t = &v.term;
        let stage = v.prep.stage;
        let tab = stage.tab();
        let files = &self.areas;
        let (specimens, huntdat) = (&self.specimens, &self.huntdat);
        let path = |i: usize| {
            let item = *v.map[tab.index()].get(i)?;
            let source = match tab {
                Tab::Area => Source::Area(files.get(item)?.clone()),
                Tab::Targets => Source::Animal(specimens.model_path(huntdat, item)?),
                _ => {
                    // A scoped weapon, or one the rules ask for, shows its menu
                    // picture instead.
                    if specimens.menu_art(item) {
                        return None;
                    }
                    let (p, hands) = specimens.arm_file(huntdat, item)?;
                    Source::Weapon(p, hands)
                }
            };
            Some((tab, item, source))
        };
        let shown = t.screen == TScreen::Setup && stage != Stage::Gear;
        let mut order: Vec<usize> = Vec::new();
        if shown && stage == Stage::World {
            // The highlighted World's maps are built ahead, for the map
            // carousel that follows.
            let w = v.prep.highlight(t, stage);
            if let Some(g) = v.prep.groups(t).get(w) {
                order.extend(g.areas.iter().take(3));
            }
        } else if shown {
            let ring = v.prep.ring(t, stage);
            let n = ring.len();
            let h = v.prep.highlight(t, stage);
            let at = v.prep.place(t, stage).unwrap_or(0);
            let mut seen: Vec<(usize, f32)> = v
                .prep
                .placed(t, stage)
                .into_iter()
                .filter(|(_, o)| o.abs() < 2.0)
                .collect();
            seen.sort_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
            order.push(h);
            order.extend(seen.into_iter().map(|(i, _)| i));
            if n > 0 {
                order.extend([ring[(at + 1) % n], ring[(at + n - 1) % n]]);
            }
            let mut done = Vec::new();
            order.retain(|i| {
                let fresh = !done.contains(i);
                done.push(*i);
                fresh
            });
        }
        let want: Vec<_> = order.into_iter().filter_map(path).collect();
        // The highlighted animal walks; its neighbours hold still.
        let h = v.prep.highlight(t, stage);
        let live = (stage == Stage::Dinos)
            .then(|| v.map[tab.index()].get(h).copied())
            .flatten();
        v.previews.update(gpu, dt, &want, live);
    }
}

#[cfg(test)]
impl Menu {
    /// The right-hand panel.
    pub(in crate::menu) fn info_rect(&self) -> Rect {
        self.prep_geom().info
    }

    /// The trail's target for `stage` (none: the corporation's name).
    pub(in crate::menu) fn trail_rect(&self, stage: Option<Stage>) -> Rect {
        self.prep_hits()
            .into_iter()
            .find_map(|(r, h)| match (h, stage) {
                (PrepHit::Stage(s), Some(want)) if s == want => Some(r),
                (PrepHit::Home, None) => Some(r),
                _ => None,
            })
            .expect("a trail target")
    }

    /// The first loadout row that takes an item out of the hunt.
    pub(in crate::menu) fn loadout_remove_rect(&self) -> Rect {
        self.prep_hits()
            .into_iter()
            .find_map(|(r, h)| matches!(h, PrepHit::Remove(..)).then_some(r))
            .expect("a row to remove")
    }
}
