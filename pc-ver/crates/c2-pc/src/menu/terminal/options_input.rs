//! Operating the terminal's options screen: one row is focused. Up and
//! down move the focus (so does the pointer), left and right change its
//! value, Enter or the pad's A flips a switch, starts a key binding or
//! opens the trophies' confirmation. A pointer on a slider's track sets it;
//! anywhere else on the row only focuses it.

use super::*;

/// A row the focus can rest on.
#[derive(Debug, Clone, Copy)]
pub(in crate::menu) enum Target {
    Row(Opt),
    /// A key binding, by its index in `ACTIONS`.
    Key(usize),
}

/// The slider's track on row `r`: the drawn bar, as tall as the row.
pub(in crate::menu) fn slider_track(r: Rect) -> Rect {
    (r.0 + r.2 - 128.0 - 8.0, r.1, 128.0, r.3)
}

/// The values the count of secret animals steps through (it is a number,
/// so every small one is reachable).
fn count_steps() -> impl Iterator<Item = i32> {
    (0..=20)
        .chain((25..=50).step_by(5))
        .chain((60..=100).step_by(10))
        .chain((125..=250).step_by(25))
        .chain([255])
}

/// `v` moved to the next of `steps` (ascending) in direction `dir`.
fn next_step(v: i32, dir: i32, mut steps: impl Iterator<Item = i32>) -> i32 {
    if dir > 0 {
        steps.find(|&s| s > v).unwrap_or(v)
    } else {
        steps.take_while(|&s| s < v).last().unwrap_or(v)
    }
}

/// A 0..=255 slider moved a twentieth of its range.
pub(in crate::menu) fn slider_step(v: i32, dir: i32) -> i32 {
    next_step(v, dir, (0..=20).map(|k| (k * 255 + 10) / 20))
}

/// PC slider `name` at `v`, stepped. The survival budget is kept in points,
/// ten to the slider's unit.
pub(in crate::menu) fn pc_slider_step(name: &str, v: i32, dir: i32) -> i32 {
    match name {
        "Total number of secret dinos on map" => next_step(v, dir, count_steps()),
        "Survival starting budget" => {
            let steps = (0..=20).map(|k| ((k * 255 + 10) / 20) * 10);
            next_step(v, dir, steps)
        }
        _ => slider_step(v, dir),
    }
}

impl Menu {
    /// The shown tab's focusable rows in order: the key bindings, then the
    /// other rows (headings take no focus).
    pub(in crate::menu) fn term_option_targets(&self) -> Vec<(Target, Rect)> {
        let keys = self
            .key_rows()
            .into_iter()
            .map(|(i, r)| (Target::Key(i), r));
        let rows = self
            .option_rows()
            .into_iter()
            .filter(|(o, _)| !matches!(o, Opt::Header(_)))
            .map(|(o, r)| (Target::Row(o), r));
        keys.chain(rows).collect()
    }

    /// Unlocked trophies in the room.
    pub(in crate::menu) fn unlocked_trophies(&self) -> usize {
        self.me().map_or(0, |s| {
            s.bodies
                .iter()
                .filter(|b| b.ctype != 0 && !b.locked())
                .count()
        })
    }

    pub(in crate::menu) fn update_term_options(&mut self, input: &Input) {
        if let Some(mut focus) = self.ui.clear_confirm {
            match self.prompt_input(input, &mut focus) {
                Some(remove) => {
                    if remove {
                        if let Some(s) = self.me_mut() {
                            c2_core::profile::clear_unlocked(s);
                        }
                        self.store_me();
                    }
                    self.ui.clear_confirm = None;
                }
                None => self.ui.clear_confirm = Some(focus),
            }
            return;
        }
        let back = input.clicked && inside(self.cursor, self.geom().back());
        if input.pressed(KeyCode::Escape) || back {
            self.store_me();
            self.pc.store();
            self.drag = None;
            self.ui.opt_focus = 0;
            self.go_home();
            return;
        }
        if self.term_options_tabs(input) {
            return;
        }
        if !input.mouse_down {
            self.drag = None;
        }
        let targets = self.term_option_targets();
        let Some(last) = targets.len().checked_sub(1) else {
            return;
        };
        let mut focus = self.ui.opt_focus.min(last);
        if input.pressed(KeyCode::ArrowUp) {
            focus = focus.saturating_sub(1);
        }
        if input.pressed(KeyCode::ArrowDown) {
            focus = (focus + 1).min(last);
        }
        let over = targets.iter().position(|(_, r)| inside(self.cursor, *r));
        if let Some(i) = over.filter(|_| self.ui.moved && !input.touching()) {
            if self.drag.is_none() {
                focus = i;
            }
        }
        let dir = i32::from(input.pressed(KeyCode::ArrowRight))
            - i32::from(input.pressed(KeyCode::ArrowLeft));
        if dir != 0 {
            focus = self.term_option_turn(&targets, focus, dir);
        }
        let enter = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]
            .into_iter()
            .any(|k| input.pressed(k));
        if enter {
            self.term_option_activate(targets[focus].0);
        }
        if let Some(i) = over.filter(|_| input.clicked) {
            focus = i;
            let (target, r) = targets[i];
            match target {
                // A slider reacts on its track only.
                Target::Row(o @ (Opt::Slider(..) | Opt::PcSlider(..))) => {
                    if inside(self.cursor, slider_track(r)) {
                        self.drag = Some(o);
                    }
                }
                _ => self.term_option_activate(target),
            }
        }
        // A switch can add or drop rows.
        let n = self.term_option_targets().len();
        self.ui.opt_focus = focus.min(n.saturating_sub(1));
        self.term_option_drag();
    }

    /// Left (`dir` -1) or right on row `focus`: a slider steps, a switch
    /// flips, a key binding moves across to the mouse's column. Returns the
    /// row focused afterwards.
    fn term_option_turn(&mut self, targets: &[(Target, Rect)], focus: usize, dir: i32) -> usize {
        match targets[focus].0 {
            Target::Key(_) if dir > 0 => targets
                .iter()
                .position(|(t, _)| matches!(t, Target::Row(_)))
                .unwrap_or(focus),
            Target::Key(_) => focus,
            Target::Row(Opt::Slider(_, f)) => {
                if let Some(s) = self.me_mut() {
                    let v = f(s);
                    *v = slider_step(*v, dir);
                }
                focus
            }
            Target::Row(Opt::PcSlider(name, f)) => {
                let v = f(&mut self.pc);
                *v = pc_slider_step(name, *v, dir);
                focus
            }
            target @ Target::Row(Opt::Toggle(..) | Opt::PcToggle(..)) => {
                self.term_option_activate(target);
                focus
            }
            Target::Row(Opt::ClearTrophies | Opt::Header(_)) => focus,
        }
    }

    /// Enter, A or a click on `target`.
    fn term_option_activate(&mut self, target: Target) {
        match target {
            Target::Key(i) => self.binding = Some(i),
            Target::Row(Opt::Toggle(_, _, f)) => {
                if let Some(s) = self.me_mut() {
                    let v = f(s);
                    *v = i32::from(*v == 0);
                }
            }
            Target::Row(Opt::PcToggle(_, f)) => {
                let v = f(&mut self.pc);
                *v = i32::from(*v == 0);
                self.offer_animals();
            }
            Target::Row(Opt::ClearTrophies) => {
                if self.unlocked_trophies() > 0 {
                    // The safe answer first.
                    self.ui.clear_confirm = Some(false);
                }
            }
            Target::Row(Opt::Slider(..) | Opt::PcSlider(..) | Opt::Header(_)) => {}
        }
    }

    /// The slider held by the pointer follows it.
    fn term_option_drag(&mut self) {
        let Some(held) = self.drag else {
            return;
        };
        let rows = self.option_rows();
        let row = rows.iter().find_map(|(o, r)| match (o, held) {
            (Opt::Slider(a, _), Opt::Slider(b, _)) if *a == b => Some(*r),
            (Opt::PcSlider(a, _), Opt::PcSlider(b, _)) if *a == b => Some(*r),
            _ => None,
        });
        let Some(v) = row.and_then(|r| self.slider_value(r)) else {
            return;
        };
        match held {
            Opt::Slider(_, f) => {
                if let Some(s) = self.me_mut() {
                    *f(s) = v;
                }
            }
            Opt::PcSlider(name, f) => {
                let budget = name == "Survival starting budget";
                *f(&mut self.pc) = if budget { v * 10 } else { v };
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slider_steps_a_twentieth_and_reaches_both_ends() {
        let mut v = 128;
        for want in [140, 153, 166] {
            v = slider_step(v, 1);
            assert_eq!(v, want);
        }
        // Between two steps it goes to the neighbouring one.
        assert_eq!(slider_step(130, -1), 128);
        for _ in 0..30 {
            v = slider_step(v, 1);
        }
        assert_eq!(v, 255);
        for _ in 0..20 {
            v = slider_step(v, -1);
        }
        assert_eq!(v, 0);
        assert_eq!(slider_step(0, -1), 0);
    }

    #[test]
    fn the_secret_count_and_survival_budget_step_in_their_own_units() {
        const COUNT: &str = "Total number of secret dinos on map";
        // The default is reachable from both sides.
        assert_eq!(pc_slider_step(COUNT, 9, 1), 10);
        assert_eq!(pc_slider_step(COUNT, 11, -1), 10);
        assert_eq!(pc_slider_step(COUNT, 200, 1), 225);
        assert_eq!(pc_slider_step(COUNT, 250, 1), 255);
        const BUDGET: &str = "Survival starting budget";
        assert_eq!(pc_slider_step(BUDGET, 0, 1), 130);
        assert_eq!(pc_slider_step(BUDGET, 130, -1), 0);
        assert_eq!(pc_slider_step(BUDGET, 2420, 1), 2550);
    }
}
