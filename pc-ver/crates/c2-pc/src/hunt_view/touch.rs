//! The phone's hunt buttons, for a game built from the player's APK, while
//! the last input was a touch (`Input::touch_mode`; a key or a pad hides
//! them, as controller-friendly phone games do). The mobile game's layout
//! and pictures (`HuntKit::touch`), from the owner's screenshots of it:
//!
//! - the compass, top left, opens the map (and closes it again);
//! - under it the binoculars, or fire while a weapon is in hand;
//! - the move stick, bottom left (pushed all the way: run); a drag
//!   anywhere else looks around;
//! - the call, top right: a tap calls, holding opens the call picker;
//! - under it the weapon in use: a tap takes it out or puts it away,
//!   holding opens the weapon picker (slide to a hexagon and let go);
//! - the "menu" tab is the hunt menu (Restart, Resume, Escape!), whose
//!   hexagons take taps; a tap ends a pause.
//!
//! The buttons become pad actions (`c2_pad::Frame`), so the hunt reads them
//! as it reads a pad, and the first finger stops acting as the mouse (a tap
//! no longer fires).
use std::time::Instant;

use super::touch_layout::{Control, Layout};
use super::*;
use crate::touch_geom::in_rect;

/// The touch controls' state between frames.
#[derive(Default)]
pub(super) struct Touch {
    /// Showing (an APK game, the last input a touch, nothing over the hunt).
    pub(super) on: bool,
    /// The pickers show the phone's hexagons (on Android, or the last
    /// input a touch); otherwise a PC game on an APK base keeps the list.
    pub(super) hexes: bool,
    stick: Option<u64>,
    /// The knob's offset from the stick's centre, in pixels.
    knob: (f32, f32),
    pub(super) look: Option<(u64, (f32, f32))>,
    /// Where and when the look finger came down (for the quick tap).
    look_start: Option<(Instant, (f32, f32))>,
    fire: Option<u64>,
    /// A quick tap's press: fire (the quick-tap fire mode), or jump.
    pulse_fire: Option<Instant>,
    pulse_jump: Option<Instant>,
    /// The weapon or call button held: which, since when.
    pub(super) hold: Option<(u64, Pick, Instant)>,
    /// The finger holding a picker open, where it is, and whether it left.
    picking: Option<(u64, (f32, f32))>,
    pick_lifted: Option<(f32, f32)>,
    /// A tap with the picker open (not by holding).
    pick_tap: Option<(f32, f32)>,
    /// The stick's push (right, forward), each -1..1, while a finger holds it.
    pub(super) axes: Option<[f32; 2]>,
    /// The stick pushed all the way.
    pub(super) run: bool,
    /// The last call by touch (the ring spreading from its button).
    called: Option<Instant>,
}

impl Touch {
    fn release(&mut self) {
        *self = Self {
            on: self.on,
            hexes: self.hexes,
            picking: self.picking,
            called: self.called,
            ..Self::default()
        };
    }
}

/// Seconds the call's ring takes to spread and fade.
const RIPPLE: f32 = 0.7;

/// Where the light buttons go while the touch buttons show: down the call
/// and weapon side's edge, under their panel.
pub(super) fn light_top(screen: (u32, u32), lefty: bool) -> f32 {
    Geom::new(screen, lefty).light_top()
}

/// A finger up within this long of coming down, and moved less than
/// `TAP_SLOP` of the screen's height, is a quick tap.
const TAP_SECS: f32 = 0.25;
const TAP_SLOP: f32 = 0.03;

/// How long a quick tap's press lasts: past a frame, so the hunt sees it,
/// and short.
const TAP_PULSE: f32 = 0.12;

/// Whether a pulse started at `t` is still on (cleared once over).
fn pulse(t: &mut Option<Instant>) -> bool {
    match *t {
        Some(at) if at.elapsed().as_secs_f32() < TAP_PULSE => true,
        _ => {
            *t = None;
            false
        }
    }
}

impl HuntView {
    /// The full set (weapons, calls), not just walking and looking (the
    /// trophy room, observing).
    fn touch_full(&self) -> bool {
        !self.hunt.opts.trophy && !self.hunt.opts.observer
    }

    fn touch_layout(&self) -> Layout {
        let lights = self.light_buttons().into_iter().map(|(_, b)| b).collect();
        let t = self.setup.pc.touch;
        let attached = t.fire == FIRE_ATTACHED && self.touch_armed();
        Layout::new(self.screen, t.lefty != 0, attached, lights)
    }

    /// The layout for the player's lefty setting.
    pub(super) fn touch_geom(&self) -> Geom {
        Geom::new(self.screen, self.setup.pc.touch.lefty != 0)
    }

    /// A weapon in hand (the left button fires).
    fn touch_armed(&self) -> bool {
        self.hunt.weapons.pose().is_some() && !self.hunt.bin_mode
    }

    /// The phone's sight ring shows: a weapon in hand and no binoculars,
    /// scope or map (which have their own), the hunter alive.
    pub(super) fn touch_sight(&self) -> bool {
        let h = &self.hunt;
        self.touch_armed()
            && self.touch_full()
            && h.death.is_none()
            && !h.map_mode
            && !(h.weapons.optic_mode && h.zoom() > 1.0)
    }

    /// The touches as pad actions, before the hunt reads its input.
    pub(super) fn touch_input(&mut self, input: &mut Input) {
        let live = self.kit.is_some() && input.touch_mode;
        self.touch.hexes = self.kit.is_some() && (live || cfg!(target_os = "android"));
        // The DHC OS screens read touches themselves.
        if self.dhc() && self.dhc_touch(input) {
            self.touch.on = false;
            self.touch.release();
            self.touch.picking = None;
            return;
        }
        // Over a dead hunter the original prompt takes the pointer: no pad
        // pointer, and a click answers as a tap does.
        if self.dead_prompt() {
            input.pad_direct = true;
            self.click_prompt(input);
        }
        // The original prompt's hint bar: its entries are buttons, without
        // the phone's hexagons or, over a dead hunter, beside `EXIT.TGA`.
        let bar = self.kit.is_none() || (self.exit_img.is_some() && self.dead_prompt());
        if !self.dhc() && bar && self.hunt.show_exit() {
            self.touch_prompt(input);
        }
        if !live {
            self.touch.on = false;
            self.touch.release();
            self.touch.picking = None;
            return;
        }
        if self.picker.is_some() {
            self.touch.on = false;
            self.touch_picking(input);
            return;
        }
        self.touch.picking = None;
        let h = &self.hunt;
        if h.show_exit() || h.paused || h.death.is_some() {
            self.touch.on = false;
            self.touch.release();
            self.touch_menu(input);
            return;
        }
        self.touch.on = true;
        use c2_pad::Action as A;
        let lay = self.touch_layout();
        let prefs = self.setup.pc.touch;
        let map = self.hunt.map_mode;
        let full = self.touch_full();
        let mut pad = c2_pad::Frame::default();
        let mut used = false;
        for f in input.fingers.iter().filter(|f| f.new) {
            let hit = lay.hit(f.at, map, full);
            used |= hit.is_some();
            match hit {
                Some(Control::Stick) => self.touch.stick = Some(f.id),
                Some(Control::Left) if self.touch_armed() && prefs.fire == FIRE_LEFT => {
                    self.touch.fire = Some(f.id);
                }
                Some(Control::Left) => pad.press(A::Binoculars),
                Some(Control::Fire) => self.touch.fire = Some(f.id),
                Some(Control::Call) => self.touch.hold = Some((f.id, Pick::Call, Instant::now())),
                Some(Control::Weapon) => {
                    self.touch.hold = Some((f.id, Pick::Weapon, Instant::now()));
                }
                Some(Control::Compass) => pad.press(A::Map),
                Some(Control::Tab) => pad.press(A::Exit),
                Some(Control::Light) => {}
                None if self.touch.look.is_none() && !map => {
                    self.touch.look = Some((f.id, f.at));
                    self.touch.look_start = Some((Instant::now(), f.at));
                }
                None => {}
            }
        }
        for f in &input.lifted {
            if self.touch.stick == Some(f.id) {
                self.touch.stick = None;
            }
            if self.touch.look.is_some_and(|(id, _)| id == f.id) {
                self.touch.look = None;
                if let Some((t0, p0)) = self.touch.look_start.take() {
                    let slop = lay.geom.sh * TAP_SLOP;
                    if t0.elapsed().as_secs_f32() < TAP_SECS
                        && (f.at.0 - p0.0).hypot(f.at.1 - p0.1) < slop
                    {
                        self.quick_tap(p0, &lay);
                    }
                }
            }
            if self.touch.fire == Some(f.id) {
                self.touch.fire = None;
            }
            // Let go before the picker opened: a tap.
            if let Some((id, kind, _)) = self.touch.hold {
                if id == f.id {
                    self.touch.hold = None;
                    match kind {
                        Pick::Call => {
                            pad.press(A::Call);
                            self.touch.called = Some(Instant::now());
                        }
                        Pick::Weapon => self.pending.toggle_weapon = true,
                    }
                }
            }
        }
        // Held long enough: the picker opens, the finger holding it.
        if let Some((id, kind, since)) = self.touch.hold {
            if since.elapsed().as_secs_f32() >= HOLD_TO_PICK {
                self.touch.hold = None;
                let at = input.fingers.iter().find(|f| f.id == id).map(|f| f.at);
                self.open_pick(kind, true);
                if self.picker.is_some() {
                    self.touch.picking = at.map(|at| (id, at));
                }
            }
        }
        // In the map the pointer pans and picks as before.
        if map {
            if used {
                input.clicked = false;
            }
            input.pad.merge(&pad);
            return;
        }
        let finger = |id: Option<u64>| id.and_then(|id| input.fingers.iter().find(|f| f.id == id));
        let (sx, sy, _) = lay.stick;
        let r = lay.geom.stick_travel();
        self.touch.knob = (0.0, 0.0);
        self.touch.run = false;
        self.touch.axes = None;
        if let Some(f) = finger(self.touch.stick) {
            let (dx, dy) = (f.at.0 - sx, f.at.1 - sy);
            let len = dx.hypot(dy);
            let k = if len > r { r / len } else { 1.0 };
            self.touch.knob = (dx * k, dy * k);
            let push = [dx * k / r, -dy * k / r];
            self.touch.axes = Some(push);
            self.touch.run = stick::runs(push);
        }
        let mut look = (0.0, 0.0);
        if let Some((id, last)) = self.touch.look {
            if let Some(f) = input.fingers.iter().find(|f| f.id == id) {
                // A full-width swipe turns about half way round.
                let k = 1920.0 / self.screen.0.max(1) as f32 * prefs.look_scale();
                let (sx, sy) = prefs.look_signs();
                look = ((f.at.0 - last.0) * k * sx, (f.at.1 - last.1) * k * sy);
                self.touch.look = Some((id, f.at));
            }
        }
        let shot = pulse(&mut self.touch.pulse_fire);
        pad.hold(A::Fire, self.touch.fire.is_some() || shot);
        pad.hold(A::Jump, pulse(&mut self.touch.pulse_jump));
        // The first finger no longer acts as the mouse here.
        input.clicked = false;
        input.mouse_down = false;
        input.dragging = false;
        input.mouse_delta = look;
        input.pad.merge(&pad);
    }

    /// A quick tap on the look area at `at`: a shot in the lower part of
    /// the screen when the player chose that fire mode and a weapon is out;
    /// otherwise a jump, if the player turned that on.
    fn quick_tap(&mut self, at: (f32, f32), lay: &Layout) {
        let prefs = self.setup.pc.touch;
        if prefs.fire == FIRE_TAP && self.touch_armed() && at.1 >= lay.geom.quick_tap_top() {
            self.touch.pulse_fire = Some(Instant::now());
        } else if prefs.tap_jump != 0 {
            self.touch.pulse_jump = Some(Instant::now());
        }
    }

    /// A tap on the original leave prompt answers it.
    fn touch_prompt(&mut self, input: &mut Input) {
        let hit = input.taps.iter().find_map(|&at| self.prompt_answer_at(at));
        if let Some(answer) = hit {
            self.answer_prompt(input, answer);
        }
    }

    /// A mouse click on the prompt over a dead hunter.
    fn click_prompt(&mut self, input: &mut Input) {
        if !input.clicked || input.grabbed || input.touching() {
            return;
        }
        if let Some(answer) = input.cursor.and_then(|at| self.prompt_answer_at(at)) {
            self.answer_prompt(input, answer);
        }
    }

    fn answer_prompt(&mut self, input: &mut Input, answer: flow::Answer) {
        // Not a shot.
        input.clicked = false;
        input.mouse_down = false;
        if flow::answer(&mut self.hunt, answer) {
            self.restart_hunt();
        }
    }

    /// The picker open: the finger holding it slides over its hexagons, or
    /// (opened by a key) a tap picks one.
    fn touch_picking(&mut self, input: &mut Input) {
        self.touch.pick_tap = input.fingers.iter().find(|f| f.new).map(|f| f.at);
        if let Some((id, _)) = self.touch.picking {
            if let Some(f) = input.fingers.iter().find(|f| f.id == id) {
                self.touch.picking = Some((id, f.at));
            } else if let Some(f) = input.lifted.iter().find(|f| f.id == id) {
                self.touch.picking = None;
                self.touch.pick_lifted = Some(f.at);
            }
        }
        input.clicked = false;
    }

    /// The finger holding the picker open (it picks when let go).
    pub(super) fn touch_holds_picker(&self) -> bool {
        self.touch.picking.is_some()
    }

    /// The picker's touch this frame, for `n` hexagons: the row under the
    /// finger, and whether to pick it now; `Err` closes it unpicked (let go
    /// off the hexagons).
    pub(super) fn touch_pick(&mut self, n: usize) -> Result<(Option<usize>, bool), ()> {
        let places = HuntKit::hex_places(self.screen, n);
        let under = |p: (f32, f32)| places.iter().position(|&r| in_rect(p, r));
        if let Some(at) = self.touch.pick_lifted.take() {
            return under(at).map(|r| (Some(r), true)).ok_or(());
        }
        if let Some(at) = self.touch.pick_tap.take() {
            return under(at).map(|r| (Some(r), true)).ok_or(());
        }
        Ok((self.touch.picking.and_then(|(_, at)| under(at)), false))
    }

    /// The hunt menu's hexagons and the pause, by touch.
    fn touch_menu(&mut self, input: &mut Input) {
        let Some(tap) = input.fingers.iter().find(|f| f.new).map(|f| f.at) else {
            return;
        };
        input.clicked = false;
        if self.hunt.show_exit() {
            let entries = self.hex_entries();
            let places = HuntKit::menu_places(self.screen, entries.len());
            let hit = places.iter().position(|&r| in_rect(tap, r));
            if hit.is_some_and(|i| entries[i].2 == flow::Answer::Settings) {
                self.want_settings();
            } else if hit.is_some_and(|i| flow::answer(&mut self.hunt, entries[i].2)) {
                self.restart_hunt();
            }
        } else if self.hunt.paused {
            self.hunt.toggle_pause();
        }
    }

    /// The buttons' translucent backs, under the compass and the buttons
    /// (not in the map, the trophy room or observing, which have only some
    /// of them).
    pub(super) fn draw_touch_panels(&self, out: &mut Vec<Sprite>) {
        let Some(k) = &self.kit else { return };
        if self.touch.on && !self.hunt.map_mode && self.touch_full() {
            k.touch_panels(&self.hud, &self.touch_geom(), out);
        }
    }

    /// The buttons over the hunt.
    pub(super) fn draw_touch(&self, out: &mut Vec<Sprite>) {
        let Some(k) = &self.kit else { return };
        if !self.touch.on {
            return;
        }
        let lay = self.touch_layout();
        let t = &k.touch;
        let round = |id: Option<usize>,
                     (x, y, d): (f32, f32, f32),
                     a: f32,
                     label: &str,
                     out: &mut Vec<Sprite>| {
            if let Some(id) = id {
                out.push(Sprite {
                    size: Some([d, d]),
                    color: [1.0, 1.0, 1.0, a],
                    ..Sprite::new(id, x - d / 2.0, y - d / 2.0, 1.0)
                });
            } else {
                k.disc_at((x, y, d), [0.95, 0.86, 0.25, a * 0.8], out);
                k.centred_text((x, y), (d * 0.3).round(), [0.1, 0.1, 0.1, a], label, out);
            }
        };
        if self.hunt.map_mode {
            // The way back out of the map.
            let (x, y, w, h) = lay.compass;
            round(
                None,
                (x + w / 2.0, y + h / 2.0, lay.geom.button()),
                0.9,
                "map",
                out,
            );
            return;
        }
        let (sx, sy, sd) = lay.stick;
        let a = if self.touch.stick.is_some() {
            0.95
        } else {
            0.7
        };
        round(t.stick, (sx, sy, sd), a, "", out);
        let (kx, ky) = self.touch.knob;
        round(t.knob, (sx + kx, sy + ky, sd * 0.43), a, "", out);
        if !self.touch_full() {
            return;
        }
        let prefs = self.setup.pc.touch;
        if let Some(c) = lay.attached {
            // The fire button at the weapon; the left one is binoculars.
            let a = if self.touch.fire.is_some() { 1.0 } else { 0.85 };
            round(t.fire, c, a, "fire", out);
        }
        if self.touch_armed() && prefs.fire == FIRE_LEFT {
            let a = if self.touch.fire.is_some() { 1.0 } else { 0.85 };
            round(t.fire, lay.left, a, "fire", out);
        } else {
            let a = if self.hunt.bin_mode { 1.0 } else { 0.85 };
            round(t.binoculars, lay.left, a, "bino", out);
        }
        let held = |kind| matches!(self.touch.hold, Some((_, k, _)) if k == kind);
        let a = if held(Pick::Call) { 1.0 } else { 0.85 };
        // The phone's call: a gold ring spreads from the button and fades.
        if let Some(t0) = self.touch.called {
            let f = t0.elapsed().as_secs_f32() / RIPPLE;
            if let (Some(id), true) = (t.call_circle, f < 1.0) {
                let (x, y, d) = lay.call;
                let d = d * (1.0 + 1.6 * f);
                out.push(Sprite {
                    size: Some([d, d]),
                    color: [1.0, 1.0, 1.0, 1.0 - f],
                    ..Sprite::new(id, x - d / 2.0, y - d / 2.0, 1.0)
                });
            }
        }
        round(t.call, lay.call, a, "call", out);
        let ws = &self.hunt.weapons;
        let w = ws.target;
        let a = if held(Pick::Weapon) || ws.pose().is_some() {
            1.0
        } else {
            0.7
        };
        let id = t.weapons.get(w).copied().flatten();
        round(id, lay.weapon, a, &(w + 1).to_string(), out);
        // The rounds left, small at the button's top right corner.
        if ws.pose().is_some() {
            let (x, y, d) = lay.weapon;
            let px = (lay.geom.sh * 0.026).round();
            k.text_right(
                (x + d * 0.55, y - d * 0.72),
                px,
                LIGHT,
                &self.kit_ammo(),
                out,
            );
        }
        // The sight ring, where the weapon aims.
        if self.touch_sight() {
            k.sight_ring(self.screen, out);
        }
    }
}
