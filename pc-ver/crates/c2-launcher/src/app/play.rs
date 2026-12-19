//! PC and VR launch actions.
use super::*;

impl Launcher {
    pub(super) fn play(&mut self) {
        // An instance with advanced settings: the DHC OS terminal is
        // recommended once, before it starts.
        if !self.busy() {
            if let Some(p) = self.dhc_hint_due() {
                self.ui.dialog = Some(home::Dialog::Dhc(p));
                return;
            }
        }
        // More animals per hunt than the default: warned once.
        if !self.busy() && self.animals_warning_due() {
            self.ui.dialog = Some(home::Dialog::Animals);
            return;
        }
        self.launch_game(false);
    }

    /// Starts the game; `classic`: as Play Vanilla (`--classic`).
    pub(super) fn launch_game(&mut self, classic: bool) {
        if !self.can_start_operation() {
            return;
        }
        if self.active_recipe().and_then(|r| r.game.as_ref()).is_none() {
            self.ui.note = Some((
                "The instance has no base game: Edit it and choose one.".into(),
                theme::red(),
            ));
            return;
        }
        if self.ui.mode == Mode::Phone {
            self.start_on_phone(Some(self.game_args(classic)));
            return;
        }
        let Some(pc) = find_tool("c2-pc", self.cfg.tools.as_deref()) else {
            self.ui.note = Some((
                "c2-pc not found: set the tools folder in Settings.".into(),
                theme::red(),
            ));
            return;
        };
        let step = Step::Launch {
            program: pc,
            args: self.game_args(classic),
        };
        // The time played goes to the instance in use.
        let instance = self.active_recipe().map(|r| r.path.clone());
        if let Err(e) = self.job.start_task("Starting the game", move |job| {
            let (secs, result) = job.run_game(step);
            Ok(crate::jobs::Completion::Played(Box::new((
                instance, secs, result,
            ))))
        }) {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// Asks the Android app to start the game activity (`phone::PhoneHost`):
    /// `Some(args)` for an instance, `None` for the installed game or the
    /// screen that gets one from the PC. The game runs in a process of its
    /// own, so the time played is not counted here.
    pub(super) fn start_on_phone(&mut self, args: Option<Vec<String>>) {
        let result = match crate::phone::host() {
            Some(h) => (h.start_game)(args),
            None => Err("The game can only be started from the Android app.".into()),
        };
        if let Err(e) = result {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// The game closed: its time added to the instance's.
    pub(super) fn played(&mut self, instance: Option<PathBuf>, secs: u64, error: Option<String>) {
        // The game's options may have changed its settings file.
        crate::game_cfg::refresh();
        if let Some(p) = instance {
            *self.cfg.playtime.entry(p).or_default() += secs;
            self.save();
            self.ui.instances.refresh(&self.cfg);
        }
        if let Some(e) = error {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// The same game in a VR headset (`c2-vr`, README M17): it checks the
    /// OpenXR runtime and the game, its findings in the log. A first draft:
    /// it shows a test scene in the headset, not the game yet; run and
    /// waited for rather than launched, so its report lands in the log.
    pub(super) fn play_vr(&mut self) {
        if !self.can_start_operation() {
            return;
        }
        let Some(vr) = find_tool("c2-vr", self.cfg.tools.as_deref()) else {
            self.ui.note = Some((
                "c2-vr not found: set the tools folder in Settings.".into(),
                theme::red(),
            ));
            return;
        };
        let steps = vec![Step::Run {
            program: vr,
            args: self.play_args(),
        }];
        self.start_job("Starting the game in VR", steps);
    }
}
