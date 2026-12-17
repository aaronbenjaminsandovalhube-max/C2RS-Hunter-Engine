//! Other games on the home screen (`crate::other_games`, owner request
//! 2026-12-17): adding and editing one (its name, program, launch prefix,
//! arguments and folder, typed or browsed: a file dialog is awkward on a
//! Steam Deck in game mode), Play and Delete.
use super::*;
use crate::other_games::{free_id, OtherGame};

/// The add or edit form, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Form {
    /// The id of the game being edited; `None`: a new one.
    pub editing: Option<String>,
    pub name: String,
    pub program: String,
    pub prefix: String,
    pub args: String,
    /// Empty: the program's own folder.
    pub folder: String,
}

impl Form {
    pub fn edit(g: &OtherGame) -> Self {
        Form {
            editing: Some(g.id.clone()),
            name: g.name.clone(),
            program: g.program.display().to_string(),
            prefix: g.prefix.clone(),
            args: g.args.clone(),
            folder: g
                .folder
                .as_ref()
                .map(|f| f.display().to_string())
                .unwrap_or_default(),
        }
    }

    /// The game as it would be saved (`played` and `id` from `was`).
    fn game(&self, was: Option<&OtherGame>) -> OtherGame {
        let folder = self.folder.trim();
        OtherGame {
            id: was.map(|g| g.id.clone()).unwrap_or_default(),
            name: self.name.trim().to_string(),
            program: PathBuf::from(self.program.trim()),
            prefix: self.prefix.trim().to_string(),
            args: self.args.trim().to_string(),
            folder: (!folder.is_empty()).then(|| PathBuf::from(folder)),
            played: was.map_or(0, |g| g.played),
        }
    }

    /// Why it can't be saved yet, if it can't.
    fn problem(&self) -> Option<String> {
        if self.name.trim().is_empty() {
            return Some("Give it a name.".into());
        }
        let g = self.game(None);
        if g.program.as_os_str().is_empty() {
            return Some("Choose its program.".into());
        }
        if !g.program.is_file() {
            return Some(format!("{} is not a file.", g.program.display()));
        }
        if let Some(f) = g.folder.as_ref().filter(|f| !f.is_dir()) {
            return Some(format!("{} is not a folder.", f.display()));
        }
        g.command().err()
    }
}

/// Where the program dialog starts: the program's folder, if typed.
fn start_dir(path: &str) -> Option<PathBuf> {
    let p = Path::new(path.trim());
    let dir = if p.is_dir() { Some(p) } else { p.parent() };
    dir.filter(|d| d.is_dir()).map(Path::to_path_buf)
}

/// One labelled text line with an optional Browse button; whether Browse
/// was pressed.
fn field(ui: &mut egui::Ui, label: &str, text: &mut String, hint: &str, browse: bool) -> bool {
    ui.label(RichText::new(label).color(theme::sand()).strong());
    let mut pressed = false;
    ui.horizontal(|ui| {
        let w = ui.available_width() - if browse { 90.0 } else { 0.0 };
        ui.add(
            egui::TextEdit::singleline(text)
                .hint_text(hint)
                .desired_width(w.max(120.0)),
        );
        pressed = browse && ui.button("Browse...").clicked();
    });
    pressed
}

impl Launcher {
    /// Home screen: + Other game.
    pub(super) fn add_other(&mut self) {
        self.ui.dialog = Some(home::Dialog::Other(Box::default()));
    }

    pub(super) fn edit_other(&mut self, id: &str) {
        if let Some(g) = self.cfg.other_games.iter().find(|g| g.id == id) {
            self.ui.dialog = Some(home::Dialog::Other(Box::new(Form::edit(g))));
        }
    }

    /// The add or edit form; whether it is finished (saved or cancelled).
    pub(super) fn other_form_ui(&mut self, ui: &mut egui::Ui, f: &mut Form) -> bool {
        let title = if f.editing.is_some() {
            "Edit other game"
        } else {
            "Add other game"
        };
        ui.label(
            RichText::new(title)
                .size(18.0)
                .color(theme::sand())
                .strong(),
        );
        help(
            ui,
            "Any game on this computer, played from here. Nothing in it is checked or changed.",
        );
        ui.add_space(4.0);
        field(ui, "Name", &mut f.name, "Carnivores Cityscape", false);
        let (kind, hint) = if cfg!(windows) {
            ("Programs", "C:\\Games\\Carnivores 2\\Carnivores2.exe")
        } else {
            ("All files", "/home/you/Games/Carnivores 2/Carnivores2.exe")
        };
        if field(ui, "Program", &mut f.program, hint, true) {
            let mut d = rfd::FileDialog::new();
            if cfg!(windows) {
                d = d.add_filter(kind, &["exe", "bat", "cmd"]);
            }
            if let Some(dir) = start_dir(&f.program) {
                d = d.set_directory(dir);
            }
            if let Some(p) = d.pick_file() {
                if f.name.trim().is_empty() {
                    if let Some(stem) = p.file_stem() {
                        f.name = stem.to_string_lossy().into_owned();
                    }
                }
                f.program = p.display().to_string();
            }
        }
        field(
            ui,
            "Launch with (optional)",
            &mut f.prefix,
            if cfg!(windows) { "" } else { "wine" },
            false,
        );
        help(
            ui,
            "Put before the program, like Steam's launch options: wine, umu-run or a Proton \
             path for a Windows game on Linux. NAME=value words at the start are set for it \
             (WINEPREFIX=~/.wine-c2 wine).",
        );
        field(ui, "Arguments (optional)", &mut f.args, "", false);
        if field(
            ui,
            "Runs in (optional)",
            &mut f.folder,
            "the program's own folder",
            true,
        ) {
            let mut d = rfd::FileDialog::new();
            if let Some(dir) = start_dir(&f.folder).or_else(|| start_dir(&f.program)) {
                d = d.set_directory(dir);
            }
            if let Some(p) = d.pick_folder() {
                f.folder = p.display().to_string();
            }
        }
        let problem = f.problem();
        let warning = problem.is_none().then(|| f.game(None).warning()).flatten();
        if let Some(p) = &problem {
            ui.label(RichText::new(p).color(theme::red()));
        } else if let Some(w) = &warning {
            ui.label(RichText::new(format!("⚠ {w}")).color(theme::warn()));
        }
        let mut done = false;
        ui.horizontal(|ui| {
            let save = ui
                .add_enabled(
                    problem.is_none(),
                    egui::Button::new(RichText::new("Save").color(theme::gold()))
                        .fill(theme::green()),
                )
                .clicked();
            if save {
                self.save_other(f);
                done = true;
            }
            if ui.button("Cancel").clicked() {
                done = true;
            }
        });
        done
    }

    /// The form's game kept: a new one added, an edited one replaced (its
    /// time played kept).
    fn save_other(&mut self, f: &Form) {
        let games = &mut self.cfg.other_games;
        let was = f
            .editing
            .as_deref()
            .and_then(|id| games.iter().position(|g| g.id == id));
        let mut g = f.game(was.map(|i| &games[i]));
        match was {
            Some(i) => games[i] = g.clone(),
            None => {
                g.id = free_id(&g.name, games, None);
                games.push(g.clone());
            }
        }
        self.save();
        self.ui.note = Some((format!("Saved {}.", g.name), theme::text()));
    }

    /// Takes the game off the launcher; its files are not touched.
    pub(super) fn delete_other(&mut self, id: &str) {
        let Some(i) = self.cfg.other_games.iter().position(|g| g.id == id) else {
            return;
        };
        let g = self.cfg.other_games.remove(i);
        self.save();
        self.ui.note = Some((
            format!(
                "Removed {} from the launcher. Its files are not touched.",
                g.name
            ),
            theme::text(),
        ));
    }

    /// Play on another game: started as it is, in its folder, its job held
    /// until it closes so the time played is counted.
    pub(super) fn play_other(&mut self, id: &str) {
        if !self.can_start_operation() {
            return;
        }
        let Some(g) = self.cfg.other_games.iter().find(|g| g.id == id) else {
            return;
        };
        let command = match g.command() {
            Ok(c) => c,
            Err(e) => {
                self.ui.note = Some((e, theme::red()));
                return;
            }
        };
        let id = g.id.clone();
        if let Err(e) = self
            .job
            .start_task(format!("Starting {}", g.name), move |job| {
                let t = std::time::Instant::now();
                let result = job.run(Step::LaunchOther(command)).err();
                let secs = t.elapsed().as_secs();
                Ok(crate::jobs::Completion::PlayedOther(Box::new((
                    id, secs, result,
                ))))
            })
        {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// Another game closed: its time added.
    pub(super) fn played_other(&mut self, id: &str, secs: u64, error: Option<String>) {
        if let Some(g) = self.cfg.other_games.iter_mut().find(|g| g.id == id) {
            g.played += secs;
            self.save();
        }
        if let Some(e) = error {
            self.ui.note = Some((e, theme::red()));
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn a_form_needs_a_name_and_a_program_that_is_there() {
        let exe = std::env::current_exe().expect("exe");
        let mut f = Form {
            program: exe.display().to_string(),
            ..Default::default()
        };
        assert!(f.problem().is_some_and(|p| p.contains("name")));
        f.name = "  Test  ".into();
        assert_eq!(f.problem(), None);
        f.prefix = "\"wine".into();
        assert!(f.problem().is_some_and(|p| p.contains("quote")));
        f.prefix.clear();
        f.folder = "/no/such/folder".into();
        assert!(f.problem().is_some_and(|p| p.contains("not a folder")));
        f.folder.clear();
        f.program = "/no/such/game.exe".into();
        assert!(f.problem().is_some_and(|p| p.contains("not a file")));
    }

    #[test]
    fn editing_keeps_the_id_and_time_played() {
        let was = OtherGame {
            id: "c3".into(),
            name: "Carnivores 3".into(),
            program: "/g/c3.exe".into(),
            prefix: "wine".into(),
            folder: Some("/g".into()),
            played: 90,
            ..Default::default()
        };
        let mut f = Form::edit(&was);
        assert_eq!(f.game(Some(&was)), was);
        f.name = "Carnivores 3 (Wine)".into();
        f.folder = " ".into();
        let g = f.game(Some(&was));
        assert_eq!((g.id.as_str(), g.played, g.folder), ("c3", 90, None));
    }
}
