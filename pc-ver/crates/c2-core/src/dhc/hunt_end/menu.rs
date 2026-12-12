//! The words and buttons of the field menu, its questions and a failed
//! save, and the evacuation countdown.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use super::{Choice, HuntScreens, Page, Question};
use crate::game::Hunt;

/// A button: its label and, in the field menu, what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub choice: Choice,
    pub label: &'static str,
    /// Empty: none.
    pub note: String,
}

fn button(choice: Choice, label: &'static str, note: impl Into<String>) -> Button {
    Button {
        choice,
        label,
        note: note.into(),
    }
}

/// A dialog's words above its buttons.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    /// The terminal's heading.
    pub header: &'static str,
    /// At the heading's right; empty: none.
    pub status: &'static str,
    /// A question or notice; empty: none (the field menu).
    pub title: &'static str,
    pub lines: Vec<String>,
}

/// The countdown to leaving, shown while the hunt goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Countdown {
    pub title: &'static str,
    pub seconds: i32,
    pub note: &'static str,
}

/// The pending evacuation, if the hunter waits for one.
pub fn countdown(hunt: &Hunt) -> Option<Countdown> {
    let seconds = hunt.evacuation_seconds()?;
    Some(if hunt.exit_forfeits() {
        Countdown {
            title: "FORFEITING THE HUNT",
            seconds,
            note: "Stay alive. This cannot be cancelled.",
        }
    } else {
        Countdown {
            title: "PREPARING FOR EVACUATION",
            seconds,
            note: "Stay alive. Evacuation cannot be cancelled.",
        }
    })
}

/// This hunt's kills and points so far.
fn tally(hunt: &Hunt) -> (usize, i32) {
    let points = hunt
        .kills
        .iter()
        .map(|k| k.score)
        .fold(0, i32::saturating_add);
    (hunt.kills.len(), points)
}

fn kills(n: usize) -> String {
    format!("{n} kill{}", if n == 1 { "" } else { "s" })
}

/// The field menu's rows.
fn menu_buttons(hunt: &Hunt, touch: bool, settings: bool) -> Vec<Button> {
    let mut v = vec![button(Choice::Resume, "RESUME HUNT", "")];
    if touch && !hunt.paused {
        v.push(button(Choice::Pause, "PAUSE", "freezes the hunt"));
    }
    // Already on the way out: nothing else to ask for.
    if hunt.evacuation_seconds().is_some() {
        return v;
    }
    let o = &hunt.opts;
    // The platform's settings screen, at the bottom (the platform says
    // whether it has one).
    let settings_button = || button(Choice::Settings, "SETTINGS", "");
    if o.trophy {
        v.push(button(Choice::Leave, "LEAVE TROPHY ROOM", "saves the room"));
        v.extend(settings.then(settings_button));
        return v;
    }
    v.push(if hunt.exit_forfeits() {
        button(
            Choice::Forfeit,
            "FORFEIT HUNT",
            "trophies and points are lost",
        )
    } else if hunt.survival.is_some() {
        button(Choice::Leave, "END SURVIVAL", "ends it at once")
    } else if o.observer {
        button(Choice::Leave, "LEAVE", "evacuation takes 4 s")
    } else {
        button(
            Choice::Leave,
            "LEAVE HUNT",
            "evacuation takes 4 s, then saves",
        )
    });
    // Nothing to restart while the hardcore zones are picked.
    if hunt.deploying().is_none() {
        v.push(button(
            Choice::Restart,
            "RESTART HUNT",
            "discards this hunt",
        ));
    }
    v.extend(settings.then(settings_button));
    v
}

impl HuntScreens {
    /// The open dialog's buttons (none: no dialog).
    pub fn buttons(&self, hunt: &Hunt) -> Vec<Button> {
        let Some(d) = self.dialog() else {
            return Vec::new();
        };
        match d.page() {
            Page::Menu => menu_buttons(hunt, self.touch, self.settings),
            Page::Confirm(q) => vec![
                button(Choice::KeepHunting, "KEEP HUNTING", ""),
                match q {
                    Question::Restart => button(Choice::ConfirmRestart, "RESTART", ""),
                    Question::Forfeit => button(Choice::ConfirmForfeit, "FORFEIT", ""),
                },
            ],
            Page::Recap { summary, exit_game } => {
                let again = if summary.ending == crate::game::Ending::Died {
                    button(Choice::Retry, "RETRY", "")
                } else {
                    button(Choice::TryAgain, "TRY AGAIN", "")
                };
                let exit = if *exit_game {
                    "EXIT GAME"
                } else {
                    "EXIT TO MENU"
                };
                vec![again, button(Choice::Exit, exit, "")]
            }
            Page::SaveFailed { restarts, .. } => vec![
                button(Choice::SaveAgain, "SAVE AGAIN", ""),
                button(
                    Choice::DropSave,
                    if *restarts {
                        "RESTART WITHOUT SAVING"
                    } else {
                        "LEAVE WITHOUT SAVING"
                    },
                    "",
                ),
            ],
            Page::ConfirmDrop { .. } => vec![
                button(Choice::KeepTrying, "KEEP TRYING", ""),
                button(Choice::ConfirmDrop, "DISCARD HUNT", ""),
            ],
        }
    }

    /// The open dialog's words; a recap's are [`HuntSummary::recap`]'s.
    ///
    /// [`HuntSummary::recap`]: crate::game::HuntSummary::recap
    pub fn text(&self, hunt: &Hunt) -> Text {
        let Some(d) = self.dialog() else {
            return Text::default();
        };
        let link = "DHC-OS // FIELD LINK";
        let (n, points) = tally(hunt);
        match d.page() {
            Page::Menu => {
                let status = if hunt.paused {
                    "PAUSED"
                } else {
                    "LINK LIVE: ANIMALS ARE STILL ACTIVE"
                };
                let o = &hunt.opts;
                let mut lines = vec![if o.trophy {
                    "TROPHY ROOM".to_string()
                } else if o.observer {
                    "OBSERVER".to_string()
                } else if hunt.survival.is_some() {
                    format!("SURVIVAL  wave {}  {}", hunt.wave(), kills(n))
                } else {
                    let saved = if hunt.exit_forfeits() {
                        "saved only by the ship"
                    } else {
                        "saved on leaving"
                    };
                    format!("THIS HUNT  {}  {points} pts  ({saved})", kills(n))
                }];
                if let Some(c) = countdown(hunt) {
                    lines.push(format!("{}: {} seconds left", c.title, c.seconds));
                }
                Text {
                    header: link,
                    status,
                    title: "",
                    lines,
                }
            }
            Page::Confirm(q) => {
                let counts = !hunt.opts.observer && hunt.survival.is_none();
                let (title, first) = match q {
                    Question::Restart => (
                        "DISCARD THIS HUNT?",
                        if counts {
                            format!("{points} points and their trophies are not saved.")
                        } else {
                            "A new one starts.".to_string()
                        },
                    ),
                    Question::Forfeit => (
                        "FORFEIT THIS HUNT?",
                        format!(
                            "Leaving without the ship loses {points} points and their trophies."
                        ),
                    ),
                };
                let mut lines = vec![first];
                if n > 0 {
                    lines.push("Kills stay in the Field Guide.".to_string());
                }
                Text {
                    header: link,
                    status: if hunt.paused { "PAUSED" } else { "LINK LIVE" },
                    title,
                    lines,
                }
            }
            Page::Recap { .. } => Text {
                header: "DHC-OS // DEBRIEF",
                ..Text::default()
            },
            Page::SaveFailed { reason, .. } => Text {
                header: "DHC-OS // DEBRIEF",
                status: "",
                title: "HUNT NOT SAVED",
                lines: vec![reason.clone()],
            },
            Page::ConfirmDrop { reason, .. } => Text {
                header: "DHC-OS // DEBRIEF",
                status: "",
                title: "DISCARD THE UNSAVED HUNT?",
                lines: vec![
                    "What could not be saved is lost.".to_string(),
                    reason.clone(),
                ],
            },
        }
    }
}
