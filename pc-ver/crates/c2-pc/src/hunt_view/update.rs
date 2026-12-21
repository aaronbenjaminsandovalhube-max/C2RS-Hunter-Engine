//! Input, fixed simulation ticks and what follows them (events, sounds,
//! the outcome, the camera).

use c2_core::game::TRANSPORT_CANCELLED;
use c2_formats::sav::KeyMap;
use c2_pad::Action as Pad;

use super::*;
use crate::settings::KILL_NOTICE;

#[cfg(feature = "multiplayer")]
thread_local! {
    static MP_OTHERS: std::cell::RefCell<Vec<c2_core::dino::HunterView>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

impl HuntView {
    /// Controls from the player's key bindings (`ProcessControls`), and a
    /// gamepad's (`c2_pad`): the left stick walks (past a third of the way,
    /// as the keys do: the hunter's speed is the run toggle's), the right
    /// stick looks as the mouse does, curved for fine aim; `dt` seconds.
    pub(super) fn controls(&self, input: &Input, dt: f32) -> Controls {
        let o = &self.hunt.room.options;
        let k = &o.keys;
        let held = |vk| keys::held(input, vk);
        // The strafe key turns the turn keys into side-steps.
        let strafe = held(k.strafe);
        let mut mouse = if o.reverse_mouse != 0 {
            (input.mouse_delta.0, -input.mouse_delta.1)
        } else {
            input.mouse_delta
        };
        let pad = &input.pad;
        let [wx, wy] = pad.walk;
        let [lx, ly] = pad.look;
        mouse.0 += lx * lx.abs() * PAD_LOOK * dt;
        mouse.1 -= ly * ly.abs() * PAD_LOOK * dt;
        // The touch stick is analogue: past its dead zone it pushes, and
        // `limit_touch_walk` holds the speed to its share.
        let touch = stick::walk(self.touch.axes.unwrap_or_default());
        Controls {
            forward: held(k.forward) || wy > PAD_STEP || touch.fwd > 0.0,
            backward: held(k.backward) || wy < -PAD_STEP || touch.fwd < 0.0,
            strafe_left: held(k.strafe_left)
                || (strafe && held(k.left))
                || wx < -PAD_STEP
                || touch.side < 0.0,
            strafe_right: held(k.strafe_right)
                || (strafe && held(k.right))
                || wx > PAD_STEP
                || touch.side > 0.0,
            turn_left: !strafe && held(k.left),
            turn_right: !strafe && held(k.right),
            look_up: held(k.up),
            look_down: held(k.down),
            crouch: held(k.crouch) || self.pad_crouch,
            jump: held(k.jump) || pad.held(c2_pad::Action::Jump),
            run: self.run || self.touch.run,
            mouse,
            mouse_sens: o.mouse_sens as f32,
        }
    }

    pub(super) fn step(&mut self, input: &HuntInput) {
        let cars: Vec<Option<&Car>> = self
            .dinos
            .cars
            .iter()
            .map(|c| c.as_ref().map(|(c, _)| c))
            .collect();
        step_hunt(
            &mut self.hunt,
            &mut self.view,
            &cars,
            input,
            &mut self.events,
            &mut self.prev_cam,
            self.touch.axes,
            self.touch.run,
            #[cfg(feature = "multiplayer")]
            &[],
            #[cfg(feature = "lua")]
            &mut self.message,
        );
    }
}

/// Runs one fixed `TICK_MS` simulation step on `hunt` and `view`.
#[allow(clippy::too_many_arguments)]
fn step_hunt(
    hunt: &mut Hunt,
    view: &mut AreaView,
    cars: &[Option<&Car>],
    input: &HuntInput,
    events: &mut Vec<GameEvent>,
    prev_cam: &mut [f32; 3],
    touch_axes: Option<[f32; 2]>,
    touch_run: bool,
    #[cfg(feature = "multiplayer")] others: &[c2_core::dino::HunterView],
    #[cfg(feature = "lua")] message: &mut Option<(String, f32)>,
) {
    *prev_cam = hunt.camera().0;
    if hunt.opts.session {
        view.area.cycle = None;
    }
    hunt.opts.dynamic_night = if hunt.opts.session {
        None
    } else {
        view.area.cycle.map(|c| c.is_night())
    };
    if !hunt.opts.session {
        if let Some(c) = view.area.cycle {
            hunt.herd.set_eco_time(c.period());
        }
    }
    hunt.opts.night_vision_active = view.night_vision == Some(true);
    let before = hunt.real_time;
    #[cfg(feature = "lua")]
    let seen = events.len();
    #[cfg(feature = "multiplayer")]
    hunt.tick_with_others(view.area(), cars, input, TICK_MS as i32, others, events);
    #[cfg(not(feature = "multiplayer"))]
    hunt.tick(view.area(), cars, input, TICK_MS as i32, events);
    if !hunt.opts.session {
        if let Some(cycle) = &mut view.area.cycle {
            cycle.advance(hunt.real_time.wrapping_sub(before) as u32);
        }
    }
    #[cfg(feature = "lua")]
    if !hunt.opts.session {
        crate::scripts::hunt_tick(hunt, view.area(), cars, &events[seen..], message);
    }
    if let Some(push) = touch_axes {
        let w = stick::walk(push);
        let p = &mut hunt.player;
        if !(p.swim || p.underwater) {
            let can_run = hunt.weapons.state == c2_core::game::WeaponState::Hidden
                || hunt.weapons.mee().is_some_and(|m| m.can_run);
            let top = if touch_run && can_run && p.head_y == c2_core::player::HEAD_STAND {
                0.7
            } else {
                0.3
            };
            if hunt.opts.session {
                p.vspeed = stick::limit(p.vspeed, w.fwd, 1.3 * top);
                p.sspeed = stick::limit(p.sspeed, w.side, 0.7 * top);
            } else {
                p.vspeed = stick::limit(p.vspeed, w.fwd, top);
                p.sspeed = stick::limit(p.sspeed, w.side, top);
            }
        }
    }
}

/// Fixed-step tick accumulator loop shared by [`HuntView::run_ticks`] and unit tests.
pub(super) fn run_tick_loop<F>(
    acc_ms: &mut f32,
    hunt: &mut Hunt,
    empty_reload: &mut Option<usize>,
    pending: &mut HuntInput,
    mut hin: HuntInput,
    dt: f32,
    mut step_one: F,
) where
    F: FnMut(&mut Hunt, &HuntInput),
{
    *acc_ms = (*acc_ms + dt * 1000.0).min(250.0);
    while *acc_ms >= TICK_MS as f32 {
        if let Some(weapon) = *empty_reload {
            let w = &hunt.weapons;
            if w.current != weapon || w.state == c2_core::game::WeaponState::Hidden {
                *empty_reload = None;
            } else if w.state == c2_core::game::WeaponState::Ready && w.ftime == 0 {
                hin.reload = true;
                *empty_reload = None;
            }
        }
        step_one(hunt, &hin);
        hin.controls.mouse = (0.0, 0.0);
        hin.toggle_weapon = false;
        hin.select_weapon = None;
        hin.toggle_binoculars = false;
        hin.toggle_map = false;
        hin.call = false;
        hin.reload = false;
        hin.switch_mode = false;
        hin.change_call = false;
        *pending = HuntInput::default();
        *acc_ms -= TICK_MS as f32;
    }
}

impl HuntView {
    /// A new hunt asked for: the one given up is recorded first.
    pub(super) fn restart_hunt(&mut self) {
        if self.flow.restart(&mut self.hunt) == flow::Step::Restart {
            self.restart();
        }
    }

    /// A fresh hunt on the same area, reloading the saved trophy room.
    fn restart(&mut self) {
        #[cfg(feature = "lua")]
        crate::scripts::hunt_end(&mut self.hunt, self.view.area(), &mut self.message);
        self.flow.next_hunt();
        self.audio.stop_all();
        self.last_jump_tap = None;
        self.fire_was_down = false;
        self.empty_reload = None;
        self.held_pick = None;
        self.picker = None;
        self.map_viewport = map_viewport::MapViewport::default();
        self.glare = Default::default();
        self.view.flashlight = self.setup.flashlight && Self::endless_night(&self.setup);
        if self.view.night_vision.is_some() {
            self.view.night_vision = Some(Self::free_vision(&self.setup));
        }
        if self.view.area.cycle.is_some() {
            self.view.area.cycle = Self::day_cycle(&self.setup);
        }
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let species = std::mem::take(&mut self.hunt.herd.species);
        let ship_ms = self.hunt.ship_anim_ms;
        self.hunt = Self::new_hunt(
            &self.view,
            species,
            &self.weapon_infos,
            &self.weapon_anims,
            self.seed,
            &self.setup,
            self.mee.as_ref(),
        );
        #[cfg(feature = "multiplayer")]
        self.respawn_in_session();
        let muzzle = self.weapons.muzzle_ms();
        self.hunt.opts.rifle_sway =
            crate::instance_rules::sways(self.kit.is_some(), &self.setup.pc);
        self.hunt.ship_anim_ms = ship_ms;
        if let Some(ms) = muzzle {
            self.hunt.weapons.muzzle_ms = ms;
        }
        self.keep_settings();
        self.prev_cam = self.hunt.camera().0;
        if self.dhc() {
            self.reset_view();
        }
        #[cfg(feature = "lua")]
        if !self.setup.trophy() {
            crate::scripts::hunt_new(
                &mut self.hunt,
                self.view.area(),
                self.seed,
                &mut self.message,
            );
        }
    }

    /// A session's hunter comes back at its original drop point, untouchable for
    /// [`c2_core::game::RESPAWN_SHIELD_MS`], instead of at a seeded landing.
    #[cfg(feature = "multiplayer")]
    fn respawn_in_session(&mut self) {
        let Some(obs) = self.observer.as_ref() else {
            return;
        };
        respawn_at_drop_point(&mut self.hunt, obs.drop_point());
    }

    /// The dead session hunter returns at its drop point under the shield.
    #[cfg(feature = "multiplayer")]
    pub(super) fn revive_in_session(&mut self, drop: Option<([f32; 3], f32)>) {
        self.audio.stop_all();
        self.picker = None;
        self.held_pick = None;
        self.last_jump_tap = None;
        self.fire_was_down = false;
        self.empty_reload = None;
        self.hunt.revive(drop);
        self.hunt.grant_respawn_shield();
        self.prev_cam = self.hunt.camera().0;
        self.reset_view();
    }

    /// What the last hunt left on the view, for the DHC OS screens' Retry and
    /// Try again.
    pub(super) fn reset_view(&mut self) {
        self.message = None;
        self.kill = None;
        self.kill_plaque = None;
        self.pending = HuntInput::default();
        self.events.clear();
        self.run = false;
        self.pad_crouch = false;
        self.weapon_flash = 0.0;
        self.map_cursor = None;
        self.teleport_pick = None;
        self.ask = None;
        self.acc_ms = 0.0;
        self.touch = Default::default();
        self.pointer = Default::default();
        self.release_wait = true;
    }

    /// Logs what killed the hunter (an attacker the player never saw:
    /// a model that didn't load, past the draw distance, under water) and
    /// returns its name for the death message.
    pub(super) fn report_killer(&self) -> Option<String> {
        let h = &self.hunt;
        let c = h
            .death
            .and_then(|d| d.killer)
            .and_then(|i| h.herd.chars.get(i))?;
        let sp = h.herd.species.get(c.ctype)?;
        let (dx, dz) = (c.pos[0] - h.player.x, c.pos[2] - h.player.z);
        let dist = (dx * dx + dz * dz).sqrt();
        let drawn_r = self.view.radius as f32 * c2_core::CELL;
        let model = self.dinos.cars.get(c.ctype).and_then(Option::as_ref);
        let area = self.view.area();
        let water = area.land_up_h(c.pos[0], c.pos[2]) - area.land_height(c.pos[0], c.pos[2]);
        tracing::warn!(
            species = %sp.info.name,
            model = %sp.info.file,
            ai = sp.info.ai,
            dialect_ai = sp.mee.as_ref().map(|m| m.ai),
            kill_dist = sp.mee.as_ref().map(|m| m.kill_dist),
            scale = c.scale,
            distance = dist as i32,
            draw_distance = drawn_r as i32,
            model_loaded = model.is_some(),
            vertices = model.map_or(0, |(car, _)| car.mesh.vertices.len()),
            water_depth = water as i32,
            wave = c.wave,
            "hunter killed"
        );
        if model.is_none() || dist > drawn_r {
            tracing::warn!(species = %sp.info.name, "the killer was not drawn");
        }
        Some(sp.info.name.clone())
    }

    pub(super) fn handle_events(&mut self) {
        self.play_sounds();
        let killer = self
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::HunterDied { .. }))
            .then(|| self.report_killer())
            .flatten();
        // The death's line replaces whatever came just before it, so it
        // carries the cancelled evacuation along.
        let cancelled = self
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::Message(m) if m == TRANSPORT_CANCELLED));
        let (mut scored, mut kept) = (false, false);
        for e in self.events.drain(..) {
            match e {
                GameEvent::Message(m) => self.message = Some((m, 2.0)),
                GameEvent::HunterDied { kind, .. } => {
                    let m = death_message(kind, killer.as_deref(), cancelled);
                    self.message = Some((m, 6.0));
                }
                GameEvent::Scored {
                    ctype,
                    score,
                    range,
                    tranq,
                    night_bonus,
                } => {
                    let name = self
                        .hunt
                        .herd
                        .species
                        .get(ctype)
                        .map_or_else(String::new, |s| s.info.name.clone());
                    if self.setup.pc.kill_card == KILL_NOTICE {
                        self.kill = Some((name, score, range, tranq, 6.0, night_bonus));
                    }
                    scored = true;
                }
                GameEvent::Trophy { .. } => kept = true,
                // A survival has its own kill feedback; the banner is noise there.
                GameEvent::Killed { trophy: true, .. } if self.hunt.survival.is_none() => {
                    self.message = Some(("Trophy!".into(), 2.0));
                }
                _ => {}
            }
        }
        if scored {
            self.kill_card_chosen(kept);
        }
    }

    /// Plays the sounds for this frame's events (`AddVoice*` call sites).
    pub(super) fn play_sounds(&mut self) {
        // Script mods' ambience: the area's random sounds (the loop's in
        // `look_update`).
        let ambience = crate::look::with(|l| l.ambience);
        for c in c2_core::sound::commands(&self.events, &self.hunt) {
            match c {
                SoundCmd::Play {
                    id: id @ c2_core::sound::SoundId::Random(_),
                    pos,
                    volume,
                } if ambience != 1.0 => {
                    let volume = (volume as f32 * ambience.max(0.0)).round() as i32;
                    self.audio.play(self.sounds.clip(id), pos, volume)
                }
                SoundCmd::Play { id, pos, volume } => {
                    self.audio.play(self.sounds.clip(id), pos, volume)
                }
                SoundCmd::Ambient { zone, volume } => {
                    let clip = match zone {
                        Some(z) => get(&self.sounds.ambients, z),
                        None => self.sounds.underwater.as_ref(),
                    };
                    self.audio.set_ambient(clip, volume);
                }
            }
        }
    }

    /// A frame: the picker's input while it's up; otherwise the keys and
    /// pad, the ticks they drive, then what came of them.
    pub(super) fn update_hunt(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        if self.dialog_open() {
            return self.update_dialog(gpu, dt, input);
        }
        #[cfg(feature = "multiplayer")]
        self.session_keys(input);
        #[cfg(feature = "multiplayer")]
        if self.update_chat_input(input) {
            self.run_ticks(HuntInput::default(), dt);
            self.handle_events();
            self.age_notices(dt);
            self.check_outcome();
            self.follow_camera(gpu, dt, &Input::default());
            return;
        }
        self.touch_last = input.touch_mode;
        if let Some(row) = self.picker {
            self.update_picker(input, row);
            if self.setup.pc.pause_pickers == 0 || self.hunt.opts.session {
                let hin = if self.picker.is_none() {
                    self.pending
                } else {
                    HuntInput::default()
                };
                self.run_ticks(hin, dt);
                self.handle_events();
                self.age_notices(dt);
                self.check_outcome();
                self.follow_camera(gpu, dt, &Input::default());
            } else {
                self.view.update(gpu, 0.0, &Input::default());
            }
            return;
        }
        let light_tapped = self.update_lights(input, dt);
        self.update_extras(input);
        // `KeyboardState[VK_CAPITAL] & 1`: Caps Lock's toggle hides them.
        if input.pressed(KeyCode::CapsLock) {
            self.gauges_hidden = !self.gauges_hidden;
        }
        let k = self.hunt.room.options.keys;
        self.weapon_flash = (self.weapon_flash - dt).max(0.0);
        if self.update_pick_keys(input, dt, &k) {
            return;
        }
        self.update_buttons(input, &k);
        let pad = &input.pad;
        let jump = keys::held(input, k.jump) || pad.held(Pad::Jump);
        let fire = keys::held(input, k.fire) || pad.held(Pad::Fire);
        self.release_wait &= jump || fire || input.mouse_down;
        let fire = fire && !self.release_wait;
        let fire_pressed = fresh_fire(&mut self.fire_was_down, fire, keys::pressed(input, k.fire));
        let w = &self.hunt.weapons;
        if self.setup.pc.fire_reloads_empty != 0
            && fire_pressed
            && !light_tapped
            && !self.hunt.paused
            && !self.hunt.show_exit()
            && self.hunt.death.is_none()
            && w.info.get(w.current).is_some_and(|i| i.chambers())
            && w.chambered.get(w.current) == Some(&0)
        {
            self.empty_reload = Some(w.current);
        }
        self.pending.switch_mode |= !self.hunt.show_exit() && pad.pressed(Pad::FireMode);
        let mut hin = HuntInput {
            controls: self.controls(input, dt),
            fire,
            // The Modder's Edition's weapons (keys of their own here: the
            // dialect shares Look up, Strafe and Turn right).
            reload: self.pending.reload
                || keys::held(input, self.setup.pc.reload_key)
                || pad.held(Pad::Reload),
            rack: input.held(KeyCode::KeyF) || pad.held(Pad::Rack),
            switch_mode: input.held(KeyCode::KeyV) || self.pending.switch_mode,
            zoom_in: input.held(KeyCode::Equal) || input.held(KeyCode::NumpadAdd),
            zoom_out: input.held(KeyCode::Minus) || input.held(KeyCode::NumpadSubtract),
            hold_breath: self.breath_held(input, &k),
            ..self.pending
        };
        hin.controls.jump &= !self.release_wait;
        if let Some(drive) = &mut self.drive {
            drive(&mut hin, &self.hunt.player, self.view.area());
        }
        // A virtual pointer works while the hunt owns the captured mouse.
        if light_tapped {
            hin.fire = false;
        }
        self.update_map_input(input, dt, &k, &mut hin);
        self.update_hardcore(input, &k, &mut hin);
        self.run_ticks(hin, dt);
        self.handle_events();
        self.age_notices(dt);
        self.check_outcome();
        self.follow_camera(gpu, dt, input);
    }

    /// The pick keys (the mouse only looks): a short press takes the next
    /// weapon or call, holding one opens its picker (true: just opened).
    fn update_pick_keys(&mut self, input: &Input, dt: f32, k: &KeyMap) -> bool {
        let can_pick = !self.hunt.paused
            && !self.hunt.show_exit()
            && self.hunt.death.is_none()
            && !self.hunt.opts.trophy;
        if can_pick
            && !self.hunt.opts.observer
            && (input.pressed(self.pick_key()) || input.pad.pressed(Pad::NextWeapon))
        {
            self.held_pick = Some((Pick::Weapon, 0.0));
        }
        if can_pick
            && !self.hunt.opts.observer
            && (keys::pressed(input, k.change_call) || input.pad.pressed(Pad::Call))
            && !self.call_list().is_empty()
        {
            self.pick_from_pad = input.pad.pressed(Pad::Call);
            self.held_pick = Some((Pick::Call, 0.0));
        }
        if let Some((kind, t)) = self.held_pick {
            let t = t + dt;
            if !self.pick_held(input, kind) {
                self.held_pick = None;
                match kind {
                    Pick::Weapon => self.next_weapon(),
                    Pick::Call => {
                        if self.pick_from_pad {
                            self.pending.call = true;
                        } else {
                            self.pending.change_call = true;
                        }
                    }
                }
            } else if t >= HOLD_TO_PICK {
                self.held_pick = None;
                self.open_pick(kind, true);
                return true;
            } else {
                self.held_pick = Some((kind, t));
            }
        }
        false
    }

    /// The one-press keys and pad buttons: run, escape and the exit
    /// prompt, pause, crouch, the weapon, binoculars, map and calls.
    fn update_buttons(&mut self, input: &Input, k: &KeyMap) {
        self.note_input(input);
        let pressed = |vk| keys::pressed(input, vk);
        let pad = &input.pad;
        // With the exit prompt up, the pad's A is yes and B no.
        let prompt = self.hunt.show_exit();
        // The map open to teleport: the pad's D-pad and right stick move its
        // marker, ZR marks, A goes (not crouch, next call, jump).
        let map_pick = self.hunt.map_mode && self.hunt.can_teleport();
        if pressed(k.run) || (!prompt && pad.pressed(Pad::Run)) {
            self.run = !self.run;
        }
        if input.pressed(KeyCode::Escape) || pad.pressed(Pad::Exit) {
            // At the pickup zone Esc calls the ship; elsewhere it is the
            // exit prompt (which forfeits a hardcore hunt).
            let mut ev = Vec::new();
            match self.hunt.escape_calls_ship(&mut ev) {
                Some(Err(e)) => self.message = Some((e, 2.5)),
                Some(Ok(())) => {}
                None => self.hunt.press_escape(),
            }
            self.events.extend(ev);
        }
        if pad.pressed(Pad::Crouch) && !map_pick {
            self.pad_crouch = !self.pad_crouch;
        }
        // DHC OS asks in its own screens; the original prompt has its keys.
        let again = if self.dhc() {
            self.dhc_keys(input);
            false
        } else {
            let p_free = !self.key_bound(80);
            flow::prompt_keys(&mut self.hunt, input, prompt, p_free)
        };
        if self.hunt.opts.trophy {
            self.trophy_keys(input);
        } else if again {
            self.restart_hunt();
        }
        // The right mouse button draws the weapon too, unless it is bound.
        let right_draws =
            !self.hunt.map_mode && !self.key_bound(keys::VK_RBUTTON) && pressed(keys::VK_RBUTTON);
        if pressed(k.show) || right_draws || pad.pressed(Pad::Draw) {
            self.pending.toggle_weapon = true;
        }
        // Y: the next carried weapon (on the exit prompt: restart).
        const DIGITS: [KeyCode; 6] = [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
        ];
        // On the phone's menu 4 (or the pad's X) is OPTIONS, not a weapon.
        let settings_key = prompt
            && self.hex_settings()
            && (input.pressed(KeyCode::Digit4)
                || input.pressed(KeyCode::Numpad4)
                || pad.pressed(Pad::Call));
        if settings_key {
            self.want_settings();
        } else if let Some(w) = DIGITS.iter().position(|&k| input.pressed(k)) {
            self.pending.select_weapon = Some(w);
        }
        if pressed(k.binoculars) || pad.pressed(Pad::Binoculars) {
            self.pending.toggle_binoculars = true;
        }
        if self.tap_vk(input, self.setup.pc.map_key) || pad.pressed(Pad::Map) {
            self.pending.toggle_map = true;
        }
        if pressed(k.call) {
            self.pending.call = true;
        }
        if pad.pressed(Pad::NextCall) && !map_pick {
            self.pending.change_call = true;
        }
    }

    /// Which input was used last: the hints name its controls.
    pub(super) fn note_input(&mut self, input: &Input) {
        if input.pad.active() {
            self.pad_last = true;
        } else if input.last_pressed.is_some() || input.clicked || input.mouse_delta != (0.0, 0.0) {
            self.pad_last = false;
        }
        self.touch_last = input.touch_mode;
    }

    /// The open map: its gestures (they neither turn the camera nor fire),
    /// and teleporting's marker, mark and go.
    fn update_map_input(&mut self, input: &Input, dt: f32, k: &KeyMap, hin: &mut HuntInput) {
        let pad = &input.pad;
        if self.hunt.map_mode && !self.hunt.show_exit() {
            self.map_viewport
                .update(input, dt, self.setup.pc.map_zoom != 0);
            hin.controls.mouse = (0.0, 0.0);
            hin.fire = false;
        }
        if !(self.hunt.map_mode && self.hunt.can_teleport()) {
            self.map_cursor = None;
            self.teleport_pick = None;
            return;
        }
        let [mx, mz] = self.map_viewport.map_point();
        let extent = c2_formats::map::MAP_SIZE as f32 * c2_core::CELL;
        let (lo, hi) = (c2_core::collide::WALK_MIN, c2_core::collide::WALK_MAX);
        let (x, z) = ((mx * extent).clamp(lo, hi), (mz * extent).clamp(lo, hi));
        self.map_cursor = Some((x, z));
        hin.controls.mouse = (0.0, 0.0);
        hin.controls.jump = keys::held(input, k.jump);
        hin.controls.crouch = keys::held(input, k.crouch);
        hin.fire = false;
        let touch = self.map_touch_mode();
        let mut go = input.pressed(KeyCode::Enter) || pad.pressed(Pad::Jump);
        if touch {
            // A tap chooses the spot; RELOCATE goes.
            let rect = self.map_viewport.rect;
            let tap = rect.and_then(|r| map_tap(&input.taps, r, |p| self.map_viewport.point_at(p)));
            match tap {
                Some(MapTap::Spot([u, v])) => {
                    self.teleport_pick =
                        Some(((u * extent).clamp(lo, hi), (v * extent).clamp(lo, hi)));
                }
                Some(MapTap::Relocate) if self.teleport_pick.is_none() => {
                    self.message = Some(("Tap the map to choose a spot".into(), 2.0));
                }
                Some(MapTap::Relocate) => go = true,
                None => {}
            }
        } else if keys::pressed(input, k.fire) || pad.pressed(Pad::Fire) {
            self.teleport_pick = Some((x, z));
        }
        if let (Some((px, pz)), true) = (self.teleport_pick, go && !self.hunt.show_exit()) {
            let msg = match self.hunt.request_teleport(self.view.area(), px, pz) {
                Ok(()) => "Teleporting...".to_string(),
                Err(e) => e,
            };
            self.message = Some((msg, 2.0));
            self.teleport_pick = None;
        }
    }

    /// The fixed ticks this frame's time owes; one-shot inputs apply to
    /// the first only.
    pub(super) fn run_ticks(&mut self, hin: HuntInput, dt: f32) {
        // Script mods' game speed: more or fewer ticks a real second.
        let speed = crate::look::with(|l| l.time_scale);
        let dt = if speed != 1.0 {
            dt * speed.clamp(0.05, 4.0)
        } else {
            dt
        };
        let cars: Vec<Option<&Car>> = self
            .dinos
            .cars
            .iter()
            .map(|c| c.as_ref().map(|(c, _)| c))
            .collect();
        let touch_axes = self.touch.axes;
        let touch_run = self.touch.run;
        let view = &mut self.view;
        #[cfg(feature = "multiplayer")]
        let mp_seen = self.events.len();
        #[cfg(feature = "multiplayer")]
        let mut others = MP_OTHERS.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        #[cfg(feature = "multiplayer")]
        {
            others.clear();
            if let Some(obs) = self.observer.as_ref() {
                others.extend(obs.remote_hunters().iter().map(|rh| {
                    let head_y = if rh.stance == c2_multiplayer::hnet_proto::types::Stance::Crouch {
                        c2_core::player::HEAD_CROUCH
                    } else {
                        c2_core::player::HEAD_STAND
                    };
                    c2_core::dino::HunterView {
                        alpha: rh.alpha,
                        x: rh.pos[0],
                        y: rh.pos[1],
                        z: rh.pos[2],
                        head_y,
                        alive: rh.life == c2_multiplayer::hnet_proto::types::Life::Alive,
                        underwater: rh.stance
                            == c2_multiplayer::hnet_proto::types::Stance::Underwater,
                        observer: false,
                    }
                }));
            }
        }
        let events = &mut self.events;
        let prev_cam = &mut self.prev_cam;
        #[cfg(feature = "lua")]
        let message = &mut self.message;

        let mut ticks = 0u32;

        run_tick_loop(
            &mut self.acc_ms,
            &mut self.hunt,
            &mut self.empty_reload,
            &mut self.pending,
            hin,
            dt,
            |hunt, input| {
                ticks += 1;
                step_hunt(
                    hunt,
                    view,
                    &cars,
                    input,
                    events,
                    prev_cam,
                    touch_axes,
                    touch_run,
                    #[cfg(feature = "multiplayer")]
                    &others,
                    #[cfg(feature = "lua")]
                    message,
                );
            },
        );
        self.perf_ticks = ticks;

        #[cfg(feature = "multiplayer")]
        MP_OTHERS.with(|cell| {
            *cell.borrow_mut() = others;
        });

        #[cfg(feature = "multiplayer")]
        {
            let net_t0 = std::time::Instant::now();
            let mp_err = if let Some(obs) = self.observer.as_mut() {
                obs.step_events_with_area(&mut self.hunt, self.view.area(), &self.events[mp_seen..])
                    .err()
            } else {
                None
            };
            self.perf_net_ms = if self.observer.is_some() {
                net_t0.elapsed().as_secs_f32() * 1000.0
            } else {
                0.0
            };
            self.pump_session_events(dt);
            for (_, ttl) in &mut self.mp_shots {
                *ttl -= dt;
            }
            self.mp_shots.retain(|(_, ttl)| *ttl > 0.0);

            if let Some(obs) = self.observer.as_mut() {
                self.events.extend(obs.drain_events());
                for shot in obs.drain_shots_seen() {
                    self.mp_shots.push((shot, super::draw::SHOT_LIFE));
                }
                if let Some(w) = obs.world().cloned() {
                    self.apply_world_view(&w);
                }
            }

            let ended = self.observer.as_ref().and_then(|obs| {
                if let c2_multiplayer::observer::ObserverState::Ended(_, msg) = obs.state() {
                    Some(msg.clone())
                } else {
                    None
                }
            });
            if let Some(err) = mp_err {
                tracing::warn!("multiplayer session error, exiting hunt: {err}");
                self.observer = None;
                if self.hunt.death.is_none() {
                    self.flow.done = true;
                }
            } else if let Some(msg) = ended {
                tracing::warn!("multiplayer session ended, exiting hunt: {msg}");
                self.observer = None;
                if self.hunt.death.is_none() {
                    self.flow.done = true;
                }
            }
        }
    }

    #[cfg(feature = "multiplayer")]
    fn apply_world_view(&mut self, w: &c2_multiplayer::hnet_proto::interp::WorldView) {
        use c2_multiplayer::hnet_proto::types::TimeOfDay as NetTimeOfDay;
        let time = match w.time_of_day {
            NetTimeOfDay::Dawn => TimeOfDay::Dusk,
            NetTimeOfDay::Day => TimeOfDay::Day,
            NetTimeOfDay::Night => TimeOfDay::Night,
        };
        if self.view.area().time != time || self.view.area().cycle.is_some() {
            self.view.set_time_of_day(time);
        }
        self.hunt.wind.alpha = c2_core::frame::hunter_alpha(f64::from(w.wind_toward));
        self.hunt.wind.speed = w.wind_speed / 2.0;
        self.view.look_fog = w.fog_override.map(|f| (f.start as f32, f.end as f32));
        if w.view_distance > 0 {
            self.view.radius = ((w.view_distance as f32 * 16.0) / c2_core::CELL)
                .round()
                .max(1.0) as u32;
        }
    }

    /// The message and kill notice count down and go.
    pub(super) fn age_notices(&mut self, dt: f32) {
        if let Some((_, t)) = &mut self.message {
            *t -= dt;
            if *t <= 0.0 {
                self.message = None;
            }
        }
        if let Some(k) = &mut self.kill {
            k.4 -= dt;
            if k.4 <= 0.0 {
                self.kill = None;
            }
        }
        if let Some((_, t, _)) = &mut self.kill_plaque {
            *t -= dt;
            if *t <= 0.0 {
                self.kill_plaque = None;
            }
        }
    }

    /// What came of the ticks: the hunt's ending, or in DHC OS the screens
    /// following it.
    pub(super) fn check_outcome(&mut self) {
        #[cfg(feature = "multiplayer")]
        {
            self.gate_extraction();
            if self.holds_end_for_results() {
                // Left alive: the hunt is saved now, the view stays for the results.
                self.flow.bank(&mut self.hunt);
                return;
            }
        }
        #[cfg(feature = "multiplayer")]
        if self.session_death() {
            return;
        }
        let (dhc, from_menu) = (self.dhc(), self.setup.from_menu);
        let unfinished = !self.hunt.finished();
        let step = self.flow.after_ticks(&mut self.hunt, dhc, from_menu);
        // Left alive: the field goes quiet behind the recap.
        if unfinished && self.hunt.finished() && self.hunt.death.is_none() {
            self.audio.stop_all();
        }
        if self.dialog_open() {
            self.picker = None;
            self.held_pick = None;
            self.flow.screens.touch = self.touch_last;
        } else {
            // No press carries over to the next screen.
            self.pointer = Default::default();
        }
        self.apply(step);
    }

    pub(super) fn apply(&mut self, step: Option<flow::Step>) {
        match step {
            Some(flow::Step::Over) => self.audio.stop_all(),
            Some(flow::Step::Restart) => self.restart(),
            None => {}
        }
    }

    /// The camera between the last two ticks, the listener and the ship's
    /// engine with it.
    pub(super) fn follow_camera(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        self.wet.tick(self.hunt.player.underwater, dt);
        let (pos, alpha, beta) = self.hunt.camera();
        let t = self.acc_ms / TICK_MS as f32;
        self.view.cam.pos = Vec3::from(self.prev_cam).lerp(Vec3::from(pos), t);
        // Original yaw/pitch conventions are mirrored relative to the fly cam.
        self.view.cam.yaw = -alpha;
        self.view.cam.pitch = -beta;
        self.view.zoom = self.hunt.view_zoom();
        self.audio.set_camera(pos, alpha);
        let ship = &self.hunt.ship;
        let engine = (ship.state != -1).then_some(ship.pos);
        self.audio
            .set_engine(get(&self.sounds.ship, ship_sound::ENGINE), engine);
        self.view.update(gpu, dt, input);
        self.update_glare(dt);
    }
}

/// What the hunter is told on dying: how, by whom, and that the evacuation
/// is off if one was on its way.
fn death_message(kind: i32, killer: Option<&str>, cancelled: bool) -> String {
    let how = ["eaten", "drowned", "fell", "killed"];
    let how = how.get(kind as usize).unwrap_or(&"killed");
    let mut m = match killer {
        Some(name) => format!("You were {how} by {name}."),
        None => format!("You were {how}."),
    };
    if cancelled {
        m = format!("{m} {TRANSPORT_CANCELLED}");
    }
    m
}

/// Touch holds are synthesized anew each frame, so detect their edge here
/// rather than treating Frame::pressed(Fire) as a new finger every frame.
fn fresh_fire(was_down: &mut bool, down: bool, pressed: bool) -> bool {
    let fresh = (down && !*was_down) || pressed;
    *was_down = down;
    fresh
}

impl HuntView {
    /// Handles in-hunt multiplayer chat input (`T` to open, `Enter` to send, `Esc` to cancel).
    /// Returns `true` when chat input consumed this frame.
    #[cfg(feature = "multiplayer")]
    fn update_chat_input(&mut self, input: &Input) -> bool {
        let can_chat = self.observer.as_ref().is_some_and(|o| o.can_chat());
        if !can_chat {
            self.chat_open = false;
            return false;
        }
        if !self.chat_open {
            if !self.hunt.paused
                && !self.hunt.show_exit()
                && self.picker.is_none()
                && input.pressed(KeyCode::KeyT)
            {
                self.chat_open = true;
                self.chat_input.clear();
                return true;
            }
            return false;
        }
        if input.pressed(KeyCode::Escape) {
            self.chat_open = false;
            self.chat_input.clear();
            return true;
        }
        if input.pressed(KeyCode::Enter) {
            let line = self.chat_input.trim().to_owned();
            if !line.is_empty() {
                if let Some(obs) = self.observer.as_mut() {
                    if let Err(e) = obs.send_chat(&line) {
                        tracing::warn!("chat send failed: {e}");
                    }
                }
            }
            self.chat_open = false;
            self.chat_input.clear();
            return true;
        }
        if input.pressed(KeyCode::Backspace) {
            self.chat_input.pop();
        }
        for c in input.typed.chars() {
            if !c.is_control() && self.chat_input.len() + c.len_utf8() <= 200 {
                self.chat_input.push(c);
            }
        }
        true
    }
}

/// Puts a respawned session hunter at its drop point (`pos`, `alpha`; the seeded
/// landing stays when there is none) and shields it from strikes.
#[cfg(feature = "multiplayer")]
pub(super) fn respawn_at_drop_point(hunt: &mut Hunt, drop: Option<([f32; 3], f32)>) {
    hunt.opts.session = true;
    hunt.opts.apply_session_rules();
    if let Some((pos, alpha)) = drop {
        hunt.player.x = pos[0];
        hunt.player.y = pos[1];
        hunt.player.z = pos[2];
        hunt.player.alpha = alpha;
    }
    hunt.grant_respawn_shield();
}

#[cfg(test)]
mod controller_tests {
    use super::{death_message, fresh_fire};

    #[test]
    fn the_death_line_keeps_the_cancelled_transport() {
        assert_eq!(death_message(1, None, false), "You were drowned.");
        assert_eq!(
            death_message(0, Some("T-Rex"), true),
            "You were eaten by T-Rex. Transportation cancelled."
        );
    }

    #[test]
    fn holding_fire_does_not_become_a_new_press_when_the_gun_runs_empty() {
        let mut held = false;
        assert!(fresh_fire(&mut held, true, false));
        for _ in 0..60 {
            assert!(!fresh_fire(&mut held, true, false));
        }
        assert!(!fresh_fire(&mut held, false, false));
        assert!(fresh_fire(&mut held, true, false));
    }

    #[test]
    fn a_keyboard_press_and_release_between_frames_is_preserved() {
        let mut held = false;
        assert!(fresh_fire(&mut held, false, true));
        assert!(!fresh_fire(&mut held, false, false));
    }
}
