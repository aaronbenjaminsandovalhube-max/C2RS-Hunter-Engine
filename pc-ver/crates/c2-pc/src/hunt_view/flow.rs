//! A hunt's end: finishing and saving it once, the original prompt's keys,
//! the DHC OS screens' answers, and what the view does next. No drawing, so
//! it runs without a window.

use std::path::{Path, PathBuf};

use c2_core::dhc::hunt_end::{Command, Due, HuntScreens};
use c2_core::game::{Hunt, HuntEnd, HuntRecord, HuntSummary, Outcome};
use c2_formats::sav::Save;
use c2_pad::Action as Pad;
use winit::keyboard::KeyCode;

use crate::input::Input;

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
}

/// A write that failed: the error for the log, and the line the screen
/// shows (the file's name and the system's reason, not its folder).
struct Failed {
    error: anyhow::Error,
    shown: String,
}

impl Failed {
    fn new(path: &Path, error: anyhow::Error) -> Self {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let shown = format!("Could not write {name}: {}", error.root_cause());
        Failed { error, shown }
    }
}

/// What a finished hunt still has to write.
#[derive(Debug, Default)]
struct Unsaved {
    /// The save of a hunt left alive.
    room: Option<Box<Save>>,
    /// Record lines, oldest first.
    record: Vec<HuntRecord>,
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
    unsaved: Unsaved,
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
            unsaved: Unsaved::default(),
            screens: HuntScreens::default(),
            after: None,
        }
    }

    /// Finishes the hunt, if it isn't finished, and queues what it keeps:
    /// the record's lines and, left alive, the save.
    fn finish(&mut self, hunt: &mut Hunt) -> Option<HuntSummary> {
        let completed = hunt.outcome() == Some(Outcome::Exited);
        let weapons = &self.books.weapons;
        let weapon = |i: usize| weapons.get(i).cloned().unwrap_or_default();
        let done = hunt.finish(&HuntEnd {
            completed,
            map: &self.books.map,
            area: &self.books.area,
            weapon: &weapon,
        })?;
        if completed {
            self.unsaved.room = Some(Box::new(hunt.room.clone()));
        }
        self.unsaved.record.extend(done.record);
        Some(done.summary)
    }

    /// Writes what is queued: the save first, then the record. What fails
    /// stays queued, and nothing written is written again.
    fn save(&mut self) -> Result<(), Failed> {
        if let Some(room) = &self.unsaved.room {
            crate::save::store_at(&self.books.sav, room)
                .map_err(|e| Failed::new(&self.books.sav, e))?;
            self.unsaved.room = None;
        }
        while let Some(lines) = self.unsaved.record.first() {
            crate::save::add_to_record(&self.books.rec, lines)
                .map_err(|e| Failed::new(&self.books.rec, e))?;
            self.unsaved.record.remove(0);
        }
        Ok(())
    }

    fn save_or_log(&mut self) {
        if let Err(e) = self.save() {
            tracing::error!("{:#}", e.error);
        }
    }

    /// A new hunt was asked for: the one given up is recorded first (the
    /// deploy, its kills, rounds and scans; no points or trophies).
    pub fn restart(&mut self, hunt: &mut Hunt) -> Step {
        self.finish(hunt);
        self.save_or_log();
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
        self.finish(hunt);
        self.save_or_log();
        if outcome == Outcome::Died && !from_menu {
            return Some(Step::Restart);
        }
        self.done = true;
        Some(Step::Over)
    }

    /// The next hunt on the same area (what couldn't be written stays).
    pub fn next_hunt(&mut self) {
        self.done = false;
        self.screens = HuntScreens::default();
        self.after = None;
    }

    /// DHC OS: the screens follow the hunt, which is finished and saved
    /// before its recap shows.
    fn watch(&mut self, hunt: &mut Hunt, from_menu: bool) -> Option<Step> {
        if self.done {
            return None;
        }
        let due = self.screens.watch(hunt)?;
        let summary = self.finish(hunt)?;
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
                self.finish(hunt);
                self.conclude(After::Restart, from_menu)
            }
            Command::Exit => Some(self.over()),
            Command::SaveAgain => {
                let after = self.after.take()?;
                self.conclude(after, from_menu)
            }
            Command::DropSave => {
                let after = self.after.take()?;
                self.unsaved = Unsaved::default();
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
        if let Err(e) = self.save() {
            tracing::error!("{:#}", e.error);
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
}

impl Drop for Flow {
    /// One more try at anything that could not be written.
    fn drop(&mut self) {
        self.save_or_log();
    }
}

/// A touch target: x, y, width, height in screen pixels.
pub(super) type Target = (f32, f32, f32, f32);

/// Touch targets for the three entries of a hint bar centred at `y`, their
/// text `widths` wide: the bar's strip and the room under it, each reaching
/// half way to its neighbour.
pub(super) fn exit_targets(screen_w: f32, y: f32, scale: f32, widths: [f32; 3]) -> [Target; 3] {
    let gap = 14.0 * scale;
    let mut x = (screen_w - widths.iter().sum::<f32>() - 2.0 * gap) / 2.0;
    widths.map(|w| {
        let target = (x - gap / 2.0, y - 6.0 * scale, w + gap, 48.0 * scale);
        x += w + gap;
        target
    })
}

/// An answer to the original leave prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Leave,
    Restart,
    /// The prompt's "no" ([`decline`]).
    Resume,
}

/// The answers in the order of the prompt's hint bar, and of the phone's
/// hexagons.
pub(super) const BAR: [Answer; 3] = [Answer::Leave, Answer::Restart, Answer::Resume];
pub(super) const HEXES: [Answer; 3] = [Answer::Restart, Answer::Resume, Answer::Leave];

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
    }
    false
}

/// The answer under `at`, its `targets` in `order`.
pub(super) fn answer_at(
    targets: &[Target; 3],
    order: [Answer; 3],
    at: (f32, f32),
) -> Option<Answer> {
    targets
        .iter()
        .position(|&(x, y, w, h)| at.0 >= x && at.1 >= y && at.0 < x + w && at.1 < y + h)
        .map(|i| order[i])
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
