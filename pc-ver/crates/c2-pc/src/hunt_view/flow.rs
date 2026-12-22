//! A hunt's end: finishing and saving it once, the original prompt's keys,
//! the DHC OS screens' answers, and what the view does next. No drawing, so
//! it runs without a window.

use std::path::PathBuf;

use c2_core::dhc::hunt_end::{Command, Due, HuntScreens};
use c2_core::game::{Hunt, HuntEnd, HuntSummary, Outcome};
use c2_pad::Action as Pad;
use winit::keyboard::KeyCode;

use crate::input::Input;
use crate::save::pending::{lock, Queue};

#[cfg(test)]
pub(super) mod tests;

/// What the view does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// A new hunt on the same area.
    Restart,
    /// The hunt is over: silence, then the menu (or the game closes).
    Over,
}

/// What the record calls the hunt's map, area and weapons, and the hunter's
/// files.
#[derive(Debug, Clone)]
pub(super) struct Books {
    pub sav: PathBuf,
    pub rec: PathBuf,
    /// The map's file stem and the area's name.
    pub map: String,
    pub area: String,
    pub weapons: Vec<String>,
    /// Where finished hunts wait to be written.
    pub queue: Queue,
}

/// What follows once a finished DHC OS hunt is saved.
enum After {
    Recap(Box<HuntSummary>),
    Restart,
    Leave,
}

pub(super) struct Flow {
    books: Books,
    /// The hunt is over (saved if left alive).
    pub done: bool,
    /// The hunt was finished and saved while its end was held back for a
    /// session's results ([`bank`](Self::bank)): no screen follows it.
    banked: bool,
    /// This hunt's writes in the queue.
    queued: Vec<u64>,
    /// The DHC OS screens (never opened with DHC OS off).
    pub screens: HuntScreens,
    /// What a failed save holds back.
    after: Option<After>,
}

impl Flow {
    pub fn new(books: Books) -> Self {
        Flow {
            books,
            done: false,
            banked: false,
            queued: Vec::new(),
            screens: Self::field_screens(),
            after: None,
        }
    }

    /// The DHC OS screens of a hunt here: the field menu offers SETTINGS
    /// (`settings`).
    fn field_screens() -> HuntScreens {
        let mut screens = HuntScreens::default();
        screens.settings = true;
        screens
    }

    /// Finishes the hunt, if it isn't finished, and queues what it keeps:
    /// the record's lines and, left alive, the save. `held`: a DHC OS screen
    /// shows what becomes of them.
    fn finish(&mut self, hunt: &mut Hunt, held: bool) -> Option<HuntSummary> {
        let completed = hunt.outcome() == Some(Outcome::Exited);
        let weapons = &self.books.weapons;
        let weapon = |i: usize| weapons.get(i).cloned().unwrap_or_default();
        let done = hunt.finish(&HuntEnd {
            completed,
            map: &self.books.map,
            area: &self.books.area,
            weapon: &weapon,
            best_score: crate::save::best_score(&self.books.rec),
        })?;
        // A mission whose trophies are off keeps the room as it was.
        let room = (completed && hunt.saves_room()).then(|| hunt.room.clone());
        let files = (self.books.sav.as_path(), self.books.rec.as_path());
        let id = lock(&self.books.queue).push(files, room, done.record, held);
        self.queued.push(id);
        Some(done.summary)
    }

    /// Tries to write what the original screens left waiting. A failure is
    /// reported by the queue, shown by the notice, and tried again: nothing
    /// waits for it.
    fn save_quietly(&mut self) {
        let _ = lock(&self.books.queue).flush(false);
    }

    /// A new hunt was asked for: the one given up is recorded first (the
    /// deploy, its kills, rounds and scans; no points or trophies).
    pub fn restart(&mut self, hunt: &mut Hunt) -> Step {
        self.finish(hunt, false);
        self.save_quietly();
        Step::Restart
    }

    /// What comes of a frame's ticks: with DHC OS off the original ending
    /// ([`outcome`](Self::outcome)), else the screens follow the hunt.
    /// `from_menu`: there is a menu to go back to.
    pub fn after_ticks(&mut self, hunt: &mut Hunt, dhc: bool, from_menu: bool) -> Option<Step> {
        if dhc {
            self.watch(hunt, from_menu)
        } else {
            self.outcome(hunt, from_menu)
        }
    }

    /// The hunt left alive (saved) or died. A death from the menu goes back
    /// to it; otherwise the hunt starts over. A survival ends this way too.
    fn outcome(&mut self, hunt: &mut Hunt, from_menu: bool) -> Option<Step> {
        if self.done {
            return None;
        }
        let outcome = hunt.outcome()?;
        self.finish(hunt, false);
        self.save_quietly();
        if outcome == Outcome::Died && !from_menu {
            return Some(Step::Restart);
        }
        self.done = true;
        Some(Step::Over)
    }

    /// Saves a hunt that was left alive without ending the view (a session
    /// waits for the others' results).
    #[cfg(feature = "multiplayer")]
    pub fn bank(&mut self, hunt: &mut Hunt) {
        if self.done || hunt.outcome().is_none() {
            return;
        }
        self.banked = true;
        self.finish(hunt, false);
        self.save_quietly();
    }

    /// The next hunt on the same area (what couldn't be written stays).
    pub fn next_hunt(&mut self) {
        self.release();
        self.done = false;
        self.banked = false;
        self.screens = Self::field_screens();
        self.after = None;
    }

    /// DHC OS: the screens follow the hunt, which is finished and saved
    /// before its recap shows.
    fn watch(&mut self, hunt: &mut Hunt, from_menu: bool) -> Option<Step> {
        if self.done {
            return None;
        }
        // The screens ignore a hunt already finished, so nothing else ends it.
        if self.banked {
            return Some(self.over());
        }
        let due = self.screens.watch(hunt)?;
        let summary = self.finish(hunt, true)?;
        let after = match due {
            Due::Recap => After::Recap(Box::new(summary)),
            Due::Leave => After::Leave,
        };
        self.conclude(after, from_menu)
    }

    /// DHC OS: does what a screen's answer asks.
    pub fn command(&mut self, command: Command, hunt: &mut Hunt, from_menu: bool) -> Option<Step> {
        match command {
            Command::Restart => {
                self.finish(hunt, true);
                self.conclude(After::Restart, from_menu)
            }
            Command::Exit => Some(self.over()),
            // The view opens the settings; nothing here changes.
            Command::Settings => None,
            Command::SaveAgain => {
                let after = self.after.take()?;
                self.conclude(after, from_menu)
            }
            Command::DropSave => {
                let after = self.after.take()?;
                lock(&self.books.queue).discard(&self.queued);
                Some(match after {
                    After::Restart => Step::Restart,
                    _ => self.over(),
                })
            }
        }
    }

    /// Saves, then goes on to `after`; a failed save is shown and holds it
    /// back, so nothing leaves the screen unsaved without being asked.
    fn conclude(&mut self, after: After, from_menu: bool) -> Option<Step> {
        let mut queue = lock(&self.books.queue);
        let failed = queue.flush(true).err();
        // Another hunt's failure holds nothing back here if this one's
        // writes are done.
        let failed = failed.filter(|_| queue.waiting(&self.queued));
        drop(queue);
        if let Some(e) = failed {
            let restarts = matches!(after, After::Restart);
            self.after = Some(after);
            self.screens.save_failed(e.shown, restarts);
            return None;
        }
        match after {
            After::Recap(summary) => {
                self.screens.show_recap(*summary, !from_menu);
                None
            }
            After::Restart => Some(Step::Restart),
            After::Leave => Some(self.over()),
        }
    }

    fn over(&mut self) -> Step {
        self.done = true;
        Step::Over
    }

    /// No screen shows this hunt's writes any more.
    fn release(&mut self) {
        lock(&self.books.queue).release(&self.queued);
        self.queued.clear();
    }
}

impl Drop for Flow {
    /// The hunt closes: what it could not write stays queued, with one more
    /// try now.
    fn drop(&mut self) {
        self.release();
        self.save_quietly();
    }
}

/// A touch target: x, y, width, height in screen pixels.
pub(super) type Target = (f32, f32, f32, f32);

/// Touch targets for the entries of a hint bar centred at `y`, their text
/// `widths` wide: the bar's strip and the room under it, each reaching half
/// way to its neighbour.
pub(super) fn exit_targets(screen_w: f32, y: f32, scale: f32, widths: &[f32]) -> Vec<Target> {
    let gap = 14.0 * scale;
    let between = gap * widths.len().saturating_sub(1) as f32;
    let mut x = (screen_w - widths.iter().sum::<f32>() - between) / 2.0;
    widths
        .iter()
        .map(|w| {
            let target = (x - gap / 2.0, y - 6.0 * scale, w + gap, 48.0 * scale);
            x += w + gap;
            target
        })
        .collect()
}

/// An answer to the original leave prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Leave,
    Restart,
    /// The prompt's "no" ([`decline`]).
    Resume,
    /// The phone's OPTIONS hexagon: the settings over the hunt (the view
    /// opens them; the prompt stays).
    Settings,
}

/// Over a hunter dead in a hunt started without a menu every answer starts a
/// new hunt, so the prompt has one entry, naming the keys (or pad buttons)
/// that give it.
fn only_a_new_hunt(pad: bool, dead: bool, from_menu: bool) -> Option<&'static str> {
    (dead && !from_menu).then_some(if pad { "A / Y / B" } else { "Y / R / N" })
}

/// The prompt's hint bar, left to right: what to press, what it does, and the
/// answer a tap on it gives.
pub(super) fn bar_entries(
    pad: bool,
    dead: bool,
    from_menu: bool,
) -> Vec<(&'static str, &'static str, Answer)> {
    let (no, _) = no_labels(dead, from_menu);
    if let Some(keys) = only_a_new_hunt(pad, dead, from_menu) {
        return vec![(keys, no, Answer::Resume)];
    }
    let keys = if pad {
        ["A", "Y", "B"]
    } else {
        ["Y", "R", "N"]
    };
    vec![
        (keys[0], "Leave", Answer::Leave),
        (keys[1], "Restart", Answer::Restart),
        (keys[2], no, Answer::Resume),
    ]
}

/// The phone's hexagons, in their places: label, key and answer.
pub(super) fn hex_entries(
    pad: bool,
    dead: bool,
    from_menu: bool,
) -> Vec<(&'static str, &'static str, Answer)> {
    let (_, no) = no_labels(dead, from_menu);
    if let Some(keys) = only_a_new_hunt(pad, dead, from_menu) {
        return vec![(no, keys, Answer::Resume)];
    }
    let keys = if pad {
        ["Y", "B", "A"]
    } else {
        ["R", "N", "Y"]
    };
    vec![
        ("RESTART", keys[0], Answer::Restart),
        (no, keys[1], Answer::Resume),
        ("ESCAPE!", keys[2], Answer::Leave),
    ]
}

/// What the "no" entry is called on the hint bar and on the phone's hexagon.
/// After a death it leaves for the main menu, or without a menu
/// (`from_menu` false) starts a new hunt, as a death there does.
pub(super) fn no_labels(dead: bool, from_menu: bool) -> (&'static str, &'static str) {
    match (dead, from_menu) {
        (false, _) => ("Resume", "RESUME"),
        (true, true) => ("Main menu", "MENU"),
        (true, false) => ("New hunt", "AGAIN"),
    }
}

/// The prompt's "no": it closes the prompt. After a death there is no hunt
/// to resume, so it ends it at once, as the hunt's own end would later
/// (`Outcome::Died`).
pub(super) fn decline(hunt: &mut Hunt) {
    if hunt.death.is_some() {
        hunt.confirm_exit();
    } else {
        hunt.exit_prompt = false;
    }
}

/// Answers the prompt: whether a new hunt was asked for.
pub(super) fn answer(hunt: &mut Hunt, answer: Answer) -> bool {
    match answer {
        Answer::Leave => hunt.confirm_exit(),
        Answer::Restart => return !hunt.opts.trophy,
        Answer::Resume => decline(hunt),
        Answer::Settings => {}
    }
    false
}

/// The answer under `at`, its `targets` in `order`.
pub(super) fn answer_at(targets: &[Target], order: &[Answer], at: (f32, f32)) -> Option<Answer> {
    targets
        .iter()
        .position(|&(x, y, w, h)| at.0 >= x && at.1 >= y && at.0 < x + w && at.1 < y + h)
        .and_then(|i| order.get(i).copied())
}

/// The original prompt's keys and the pause keys, once a frame. `prompt`:
/// the prompt was up as the frame began (the pad answers it then); `p_free`:
/// P is bound to nothing. Whether a new hunt was asked for.
pub(super) fn prompt_keys(hunt: &mut Hunt, input: &Input, prompt: bool, p_free: bool) -> bool {
    let pad = &input.pad;
    if input.pressed(KeyCode::KeyY)
        || input.pressed(KeyCode::Enter)
        || (prompt && pad.pressed(Pad::Jump))
    {
        hunt.confirm_exit();
    }
    if prompt && pad.pressed(Pad::FireMode) {
        decline(hunt);
    }
    if pad.pressed(Pad::Pause) {
        hunt.toggle_pause();
    }
    // Pause; P too (laptops lack the key) unless P is bound to something.
    if input.pressed(KeyCode::Pause) || (p_free && input.pressed(KeyCode::KeyP)) {
        hunt.toggle_pause();
    }
    if input.pressed(KeyCode::KeyN) {
        decline(hunt);
    }
    !hunt.opts.trophy
        && (input.pressed(KeyCode::KeyR) || pad.pressed(Pad::NextWeapon))
        && hunt.show_exit()
}
