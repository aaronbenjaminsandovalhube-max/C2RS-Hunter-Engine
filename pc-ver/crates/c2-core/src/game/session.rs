//! Pause, exit prompts and hunt outcomes.

use super::Hunt;

/// How a hunt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Left alive: the trophy room should be saved.
    Exited,
    /// Died (or quit while dead, or forfeited a hardcore hunt by leaving
    /// without the ship): this hunt's trophies are discarded.
    Died,
}

/// How long a respawned multiplayer hunter cannot be struck, ms.
pub const RESPAWN_SHIELD_MS: i32 = 10_000;

impl Hunt {
    /// Starts the respawn shield: animals' strikes do not land for
    /// [`RESPAWN_SHIELD_MS`].
    pub fn grant_respawn_shield(&mut self) {
        self.shield_ms = RESPAWN_SHIELD_MS;
    }

    /// Whether the respawn shield is up.
    pub fn shielded(&self) -> bool {
        self.shield_ms > 0
    }

    /// How the hunt ended, once it has (death: 12 s after dying, and in a
    /// session not before the host lets the hunter respawn).
    pub fn outcome(&self) -> Option<Outcome> {
        if self.death.is_some_and(|d| d.time > 12_000) && !self.respawn_hold {
            return Some(Outcome::Died);
        }
        self.outcome
    }

    /// Show the exit prompt (`EXITMODE`, or 6 s after death).
    pub fn show_exit(&self) -> bool {
        self.exit_prompt
            || self
                .death
                .is_some_and(|d| d.time > 6_000 || !self.opts.death_anim)
    }

    /// Escape: toggle the exit prompt; the trophy room is left at once.
    pub fn press_escape(&mut self) {
        if self.opts.trophy {
            self.outcome = Some(Outcome::Exited);
            return;
        }
        if self.paused {
            self.paused = false;
            return;
        }
        if self.exit_time == 0 {
            self.exit_prompt = !self.exit_prompt;
        }
    }

    /// Y / Enter at the prompt: leave (in 4 s if alive).
    /// With extraction as the way out (the hardcore hunt ruleset), leaving
    /// alive this way forfeits the hunt.
    pub fn confirm_exit(&mut self) {
        if self.show_exit() && self.exit_time == 0 {
            // A survival ends at once; a hunt is evacuated in 4 s.
            let wait = if self.survival.is_some() {
                1
            } else {
                self.rules.evacuate_ms.max(1)
            };
            self.exit_time = if self.health > 0 { wait } else { 1 };
            self.exit_prompt = false;
        }
    }

    /// Calls off an evacuation that has just been confirmed (a session's exit
    /// is refused away from its extraction points).
    pub fn cancel_exit(&mut self) {
        self.exit_time = 0;
        self.exit_prompt = false;
    }

    /// Whole seconds left of a pending evacuation, as the original counts
    /// them (`1 + ExitTime / 1000`).
    pub fn evacuation_seconds(&self) -> Option<i32> {
        (self.exit_time > 0 && self.health > 0 && self.outcome.is_none())
            .then(|| 1 + self.exit_time / 1000)
    }

    /// Closes the prompt and the pause.
    pub fn resume(&mut self) {
        self.paused = false;
        self.exit_prompt = false;
    }

    /// Leaves from a menu that is itself the question: the trophy room at
    /// once, a hunt as a confirmed prompt does.
    pub fn leave_now(&mut self) {
        self.paused = false;
        if self.opts.trophy {
            self.press_escape();
        } else if self.exit_time == 0 {
            self.exit_prompt = true;
            self.confirm_exit();
        }
    }

    /// The pause key: toggle `PAUSE`, closing the exit prompt.
    /// Multiplayer sessions never pause.
    pub fn toggle_pause(&mut self) {
        if self.opts.session {
            self.paused = false;
            self.exit_prompt = false;
            return;
        }
        self.paused = !self.paused;
        self.exit_prompt = false;
    }

    /// Counts down a confirmed exit; on leaving alive, folds this hunt into
    /// the totals and updates the rank (`AnimateProcesses`, `SaveTrophy`).
    pub(super) fn exit_step(&mut self, dt: i32) {
        if self.exit_time == 0 || self.outcome.is_some() {
            return;
        }
        self.exit_time -= dt;
        if self.exit_time > 0 {
            return;
        }
        if self.health > 0 && !self.exit_forfeits() {
            self.leave_alive();
        } else {
            self.outcome = Some(Outcome::Died);
        }
    }

    /// Left alive: folds this hunt into the totals, updates the rank and
    /// ends the hunt as [`Outcome::Exited`].
    pub(super) fn leave_alive(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        {
            let r = &mut self.room;
            r.last = c2_formats::sav::Stats {
                shots_made: self.shots_made as i32,
                success: self.successes as i32,
                path: self.path,
                time: self.time_s,
            };
            r.total.shots_made += r.last.shots_made;
            r.total.success += r.last.success;
            r.total.path += r.last.path;
            r.total.time += r.last.time;
            r.rank = if r.score >= 300 {
                2
            } else if r.score >= 100 {
                1
            } else {
                0
            };
        }
        self.outcome = Some(Outcome::Exited);
    }
}
