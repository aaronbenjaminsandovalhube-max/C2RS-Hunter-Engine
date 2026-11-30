//! Operating the terminal's options screen: one row is focused. Up and
//! down move the focus (so does the pointer), left and right change its
//! value, Enter or the pad's A flips a switch, starts a key binding or
//! opens the trophies' confirmation. A pointer on a slider's track sets it;
//! anywhere else on the row only focuses it.

use super::geom::Geom;
use super::gesture::Tap;
use super::option_rows::{self, Item};
use super::*;

/// A row the focus can rest on.
#[derive(Debug, Clone, Copy)]
pub(in crate::menu) enum Target {
    Row(Opt),
    /// A key binding, by its index in `ACTIONS`.
    Key(usize),
}

/// The rows a page moves the focus: a compact tab's shown rows less one.
const PAGE: usize = 7;

/// The slider's track on row `r`: the drawn bar, as tall as the row.
pub(super) fn slider_track(g: Geom, r: Rect) -> Rect {
    let w = if g.compact { 260.0 } else { 128.0 };
    (r.0 + r.2 - w - 8.0, r.1, w, r.3)
}

/// The value the slider with `track` takes at `x`.
fn track_value(track: Rect, x: f32) -> i32 {
    (((x - track.0 - 4.0) / (track.2 - 8.0)) * 255.0).clamp(0.0, 255.0) as i32
}

/// Whether tap `t` came down and lifted on the same row.
fn inside_same(targets: &[(Target, Option<Rect>)], t: Tap) -> bool {
    targets
        .iter()
        .filter_map(|&(_, r)| r)
        .any(|r| inside(Some(t.start), r) && inside(Some(t.end), r))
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
    /// The shown tab's focusable rows in order, with where they are (none:
    /// scrolled out of view). Headings take no focus.
    pub(in crate::menu) fn term_option_targets(&self) -> Vec<(Target, Option<Rect>)> {
        self.term_rows()
            .into_iter()
            .filter_map(|p| match p.item {
                Item::Key(i) => Some((Target::Key(i), p.rect)),
                Item::Row(Opt::Header(_)) => None,
                Item::Row(o) => Some((Target::Row(o), p.rect)),
            })
            .collect()
    }

    /// Scrolls the compact tab so that focus `focus` shows.
    fn show_option(&mut self, focus: usize) {
        if !self.ui.compact {
            return;
        }
        let rows = self.term_rows();
        let at = rows
            .iter()
            .enumerate()
            .filter(|(_, p)| !matches!(p.item, Item::Row(Opt::Header(_))))
            .nth(focus)
            .map(|(i, _)| i);
        let visible = self.geom().opt_rows();
        if let Some(at) = at {
            self.ui.opt_first = option_rows::show_row(&rows, self.ui.opt_first, at, visible);
        }
    }

    /// The wheel, or a drag down the rows, scrolls the compact tab.
    fn scroll_term_options(&mut self, input: &Input) {
        let g = self.geom();
        if !g.compact {
            self.ui.opt_first = 0;
            return;
        }
        let mut rows = match self.drag {
            // A slider held by the mouse scrolls nothing.
            Some(_) => 0,
            None => self.ui.gesture.rows(g.opt_wide(), g.row()),
        };
        if input.scroll.abs() >= 0.5 {
            rows -= input.scroll.signum() as isize;
        }
        let max = self.term_rows().len().saturating_sub(g.opt_rows());
        self.ui.opt_first = self.ui.opt_first.saturating_add_signed(rows).min(max);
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
        self.ui.options_open = true;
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
        if input.pressed(KeyCode::Escape) || self.tapped(self.back_rect()) {
            self.store_me();
            self.pc.store();
            self.drag = None;
            (self.ui.opt_focus, self.ui.opt_first) = (0, 0);
            self.ui.options_open = false;
            self.go_home();
            return;
        }
        if self.term_options_tabs(input) {
            return;
        }
        self.scroll_term_options(input);
        let targets = self.term_option_targets();
        let Some(last) = targets.len().checked_sub(1) else {
            return;
        };
        let mut focus = self.ui.opt_focus.min(last);
        let up = input.pressed(KeyCode::ArrowUp);
        let down = input.pressed(KeyCode::ArrowDown);
        if up {
            focus = focus.saturating_sub(1);
        }
        if down {
            focus = (focus + 1).min(last);
        }
        // The triggers (and Page Up / Down) move a page.
        let up = up || input.pressed(KeyCode::PageUp);
        let down = down || input.pressed(KeyCode::PageDown);
        if input.pressed(KeyCode::PageUp) {
            focus = focus.saturating_sub(PAGE);
        }
        if input.pressed(KeyCode::PageDown) {
            focus = (focus + PAGE).min(last);
        }
        let on = |p, r: Option<Rect>| r.is_some_and(|r| inside(p, r));
        let at = |p| targets.iter().position(|&(_, r)| on(p, r));
        let hover = self.ui.moved && !input.mouse_down && !input.touching();
        if let Some(i) = at(self.cursor).filter(|_| hover) {
            focus = i;
        }
        let dir = i32::from(input.pressed(KeyCode::ArrowRight))
            - i32::from(input.pressed(KeyCode::ArrowLeft));
        if dir != 0 {
            focus = self.term_option_turn(&targets, focus, dir);
        }
        let enter = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]
            .into_iter()
            .any(|k| input.pressed(k));
        // The keys bring their row into view.
        if up || down || dir != 0 || enter {
            self.show_option(focus);
        }
        if enter {
            self.term_option_activate(targets[focus].0);
        }
        if let Some(i) = self.term_option_press(input, &targets) {
            focus = i;
        }
        // A switch can add or drop rows.
        let n = self.term_option_targets().len();
        self.ui.opt_focus = focus.min(n.saturating_sub(1));
    }

    /// The pointer on the rows: a tap picks one, and a slider's track
    /// takes its value from the mouse as it goes down, from a finger as it
    /// taps or drags across. Returns the row it focused.
    fn term_option_press(
        &mut self,
        input: &Input,
        targets: &[(Target, Option<Rect>)],
    ) -> Option<usize> {
        let g = self.geom();
        let gesture = &self.ui.gesture;
        let (tap, drag, at) = (gesture.tap, gesture.drag, gesture.position());
        let mouse = input.clicked && !input.touching();
        // The slider whose track `p` is on.
        let track = |p: Option<(f32, f32)>| {
            targets.iter().enumerate().find_map(|(i, &(t, r))| match t {
                Target::Row(o @ (Opt::Slider(..) | Opt::PcSlider(..)))
                    if r.is_some_and(|r| inside(p, slider_track(g, r))) =>
                {
                    Some((i, o))
                }
                _ => None,
            })
        };
        let grabbed = if mouse {
            track(self.cursor)
        } else if let Some(d) = drag.filter(|d| d.touch && !d.vertical) {
            track(Some(d.start))
        } else {
            tap.filter(|t| t.touch)
                .and_then(|t| track(Some(t.start)).filter(|_| inside_same(targets, t)))
        };
        let mut focus = None;
        if let Some((i, o)) = grabbed {
            self.drag = Some(o);
            focus = Some(i);
        }
        if let Some(x) = at.or(self.cursor).map(|p| p.0) {
            self.term_option_drag(x);
        }
        // The slider is held while the pointer is.
        if !input.mouse_down && self.ui.gesture.followed().is_none() {
            self.drag = None;
        }
        let tapped = targets
            .iter()
            .position(|&(_, r)| r.is_some_and(|r| self.tapped(r)));
        if let Some(i) = tapped {
            focus = Some(i);
            match targets[i].0 {
                // A slider reacts on its track only.
                Target::Row(Opt::Slider(..) | Opt::PcSlider(..)) => {}
                target => self.term_option_activate(target),
            }
        }
        focus
    }

    /// Left (`dir` -1) or right on row `focus`: a slider steps, a switch
    /// flips, a key binding moves across to the mouse's column. Returns the
    /// row focused afterwards.
    fn term_option_turn(
        &mut self,
        targets: &[(Target, Option<Rect>)],
        focus: usize,
        dir: i32,
    ) -> usize {
        match targets[focus].0 {
            // The normal sizes' two columns: right goes to the mouse's.
            Target::Key(_) if dir > 0 && !self.ui.compact => targets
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

    /// The slider held by the pointer follows it to `x`.
    fn term_option_drag(&mut self, x: f32) {
        let Some(held) = self.drag else {
            return;
        };
        let rows = self.option_rows();
        let row = rows.iter().find_map(|(o, r)| match (o, held) {
            (Opt::Slider(a, _), Opt::Slider(b, _)) if *a == b => Some(*r),
            (Opt::PcSlider(a, _), Opt::PcSlider(b, _)) if *a == b => Some(*r),
            _ => None,
        });
        let g = self.geom();
        let Some(v) = row.map(|r| track_value(slider_track(g, r), x)) else {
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
