//! The recipe's base game as the page checks it. Only a game that was
//! compared and found different may be used anyway: no game, and a game
//! that can't be checked, are kept apart from it.

use super::*;
use crate::source_text as text;

/// Why the instance's game isn't taken as its base, once checked.
#[derive(Debug, Clone, PartialEq)]
pub enum BaseProblem {
    /// No game folder (`None`), or a folder with no game in it.
    NoGame(Option<PathBuf>),
    /// The game could not be compared with the base: the reason.
    Unchecked(String),
    /// A different game, not accepted.
    Differs,
}

/// Whether `dir` holds a game: a `HUNTDAT` folder in it, or in the one
/// folder in it that has one (`c2_mods::pack::find_root`).
pub(crate) fn holds_game(dir: &Path) -> bool {
    c2_mods::pack::find_root(dir).is_some() || crate::config::describe_game(dir).is_some()
}

/// The status of a chosen folder with no game in it.
pub(crate) fn no_data() -> Status {
    Status::NoGame("no HUNTDAT folder there: choose the game with Edit, Base game".into())
}

impl Page {
    /// The game differs from the recipe's base, and the player said to use
    /// it anyway (never for a game built from an APK: that is another game).
    pub(super) fn base_accepted(&self) -> bool {
        self.accept_base && (self.list_unusable() || (!self.is_apk_base() && self.base_differs()))
    }

    /// The hash list is missing or broken, and a game is there to play:
    /// the player may use it without the check ("Use anyway").
    pub fn list_unusable(&self) -> bool {
        self.base_error.is_some() && matches!(self.base_status, Status::Bad(_))
    }

    /// The game was compared with the recipe's base and isn't it (never
    /// true with no game, or when it can't be checked).
    pub fn base_differs(&self) -> bool {
        matches!(self.base_status, Status::Differs(_))
    }

    /// What is wrong with the base game; nothing once it matches or was
    /// accepted. A game not checked yet is never reported as fine.
    pub fn base_problems(&self) -> Vec<BaseProblem> {
        let no_game = || BaseProblem::NoGame(self.game());
        if self.base_accepted() {
            return Vec::new();
        }
        if let Some(e) = &self.base_error {
            let mut found = Vec::new();
            if self.game().is_none() {
                found.push(no_game());
            }
            found.push(BaseProblem::Unchecked(e.clone()));
            return found;
        }
        match &self.base_status {
            Status::Ok(_) => Vec::new(),
            Status::NoGame(_) => vec![no_game()],
            Status::Differs(_) if self.base_accepted() => Vec::new(),
            Status::Differs(_) => vec![BaseProblem::Differs],
            Status::Bad(why) => vec![BaseProblem::Unchecked(why.clone())],
            Status::Unset | Status::Checking => {
                vec![BaseProblem::Unchecked("it was not checked".into())]
            }
        }
    }

    /// Whether the player's "Use this game anyway" applies to the game
    /// as it will be used (kept by the launcher for that folder).
    pub fn base_accepted_game(&self) -> Option<PathBuf> {
        self.base_accepted().then(|| self.game()).flatten()
    }

    /// The game folder accepted earlier for this instance: ticked again
    /// when it is still the game in use.
    pub fn set_accepted(&mut self, game: Option<PathBuf>) {
        self.accepted_for = game;
        self.accept_base = self.accepted_for.is_some() && self.accepted_for == self.game();
    }

    /// The base game checked against the recipe's hash list (or, for an
    /// APK base, against the APK it was built from).
    pub fn check_base(&mut self, game_dirs: Vec<PathBuf>) {
        let dirs = match &self.game {
            Some(g) => vec![g.clone()],
            None => game_dirs,
        };
        self.fallback = match &self.game {
            None => dirs.first().map(|g| crate::config::game_root(g)),
            Some(_) => None,
        };
        self.accept_base = self.accepted_for.is_some() && self.accepted_for == self.game();
        // A removed game is not looked for: its folder is still on disk.
        if self.base_removed() && dirs.is_empty() {
            self.base_status = Status::NoGame(text::RECIPE_APK_REMOVED.into());
            return;
        }
        let no_game = || Status::NoGame("no game folder: pick one with Edit, Base game".into());
        if let Some(e) = &self.base_error {
            // Launch protection fails closed: a game that can't be checked
            // is played only after the player's "Use anyway".
            self.base_status = match dirs.first() {
                None => no_game(),
                Some(g) if !holds_game(g) => no_data(),
                Some(_) => Status::Bad(format!("can't check the game: {e}")),
            };
            return;
        }
        let Some(base) = self.base.clone() else {
            self.base_status = match dirs.first() {
                None => no_game(),
                Some(g) if !holds_game(g) => no_data(),
                Some(_) => Status::Ok("any".into()),
            };
            return;
        };
        // An instance without a game of its own looks for its base in the
        // candidates; a folder the player chose is theirs. A game built
        // from an APK whose folder is gone is looked for among the others
        // built from APKs.
        let others = match &self.game {
            None => self.candidates.clone(),
            Some(g) if !base.base.apk.is_empty() && !holds_game(g) => {
                vec![crate::config::data_dir().join("apk-base")]
            }
            Some(_) => Vec::new(),
        };
        if dirs.is_empty() && others.is_empty() {
            self.base_status = no_game();
            return;
        }
        let first = dirs.first().cloned();
        self.base_status = Status::Checking;
        self.requests.push(crate::jobs::recipe::Check::Base {
            base,
            first,
            dirs,
            others,
        });
    }
}
