//! The hunt's frame: the world, then the HUD's layers in order.

use super::*;

impl HuntView {
    /// The world pass (unless blacked out), then the HUD sprites, later
    /// layers over earlier ones.
    pub(super) fn draw_frame(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        screen: (u32, u32),
    ) {
        self.screen = screen;
        let aspect = screen.0.max(1) as f32 / screen.1.max(1) as f32;
        let p = &self.hunt.player;
        let pc = &self.setup.pc;
        let effects = pc.modern_underwater != 0;
        // The original's underwater fog takes the water's colour too, as
        // `FogsList[127]` does, with or without the tints.
        let tinted = pc.pretty_underwater != 0
            || pc.modern_water_tint != 0
            || effects
            || pc.original_underwater_fog != 0;
        let fog = (p.underwater && tinted)
            .then(|| self.view.area().water_mean_rgb(p.x, p.z))
            .flatten();
        // Underwater effects: the water's colour turned blue, so the wall
        // of fog at a short view distance is one too.
        let fog = fog.map(|c| {
            if effects {
                crate::water_tint::blued(c)
            } else {
                c
            }
        });
        // The depth tint: the fog and the wash darken in the water's hue.
        let depth = if fog.is_some() && pc.modern_water_tint != 0 {
            self.water_depth()
        } else {
            None
        };
        let fog = fog.map(|c| crate::water_tint::deepened(c, depth.unwrap_or(0.0)));
        self.view.underwater_fog = fog;
        self.view.water_depth = depth.unwrap_or(0.0);
        if !self.blacked_out() {
            self.draw_world(gpu, pass, aspect);
            self.draw_weather(gpu, pass);
            if let Some(drops) = self
                .wet
                .drops()
                .filter(|_| effects && crate::render::DROPLETS_ENABLED)
            {
                self.droplets.draw(gpu, pass, aspect, drops);
            }
        }

        // HUD at an integer scale of the original's 640x480 layout.
        let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
        let mut sprites = Vec::new();
        // `RenderFSRect(0x80000000 + CurFogColor)`: half-strength water tint.
        if let Some(c) = fog {
            let k = self.view.brightness;
            let alpha = depth.map_or(0.5, crate::water_tint::wash_alpha);
            let tint = [c[0] * k, c[1] * k, c[2] * k, alpha];
            sprites.extend(
                self.hud
                    .rect(0.0, 0.0, screen.0 as f32, screen.1 as f32, tint),
            );
        }
        self.look_seen(screen, aspect);
        self.draw_glare(screen, &mut sprites);
        if self.hud_hidden() {
            self.draw_bare_hud(screen, scale, aspect, &mut sprites);
        } else {
            self.draw_full_hud(screen, scale, aspect, &mut sprites);
        }
        self.hud.draw(gpu, pass, screen, &sprites);
    }

    /// The HUD's layers in order, later over earlier.
    fn draw_full_hud(
        &mut self,
        screen: (u32, u32),
        scale: f32,
        aspect: f32,
        sprites: &mut Vec<Sprite>,
    ) {
        // Script mods' HUD: each part hidden, moved or scaled after it
        // draws (`hud_look`); none changed, all as drawn.
        let mut part = hud_look::Placer::new(screen, sprites);
        self.draw_breath(screen, scale, sprites);
        part.part("breath", &self.hud, sprites);
        self.draw_optics(screen, sprites);
        part.part("binoculars", &self.hud, sprites);
        let ammo_start = sprites.len();
        // A survival's ammunition never runs out: nothing to show.
        if !self.ammo_as_count() && self.hunt.survival.is_none() {
            sprites.extend(self.weapons.hud_sprites(&self.hud, &self.hunt, scale));
        }
        part.part("ammo", &self.hud, sprites);
        let ammo_end = self.ammo_bottom(&sprites[ammo_start..]);
        if !self.dialog_open() {
            self.draw_kill_notice(screen, scale, sprites);
        }
        part.part("kill", &self.hud, sprites);
        self.draw_survival(sprites, ammo_end, screen, scale);
        part.part("survive", &self.hud, sprites);
        self.draw_teleport_countdown(screen, scale, sprites);
        part.part("evacuation", &self.hud, sprites);
        self.draw_hardcore(screen, scale, sprites);
        part.part("hardcore", &self.hud, sprites);
        self.draw_life_info(screen, scale, sprites);
        self.draw_scope_cross(screen, scale, aspect, sprites);
        part.part("binoculars", &self.hud, sprites);
        self.draw_map(screen, scale, sprites);
        part.part("map", &self.hud, sprites);
        self.draw_call_icon(screen, scale, sprites);
        part.part("call", &self.hud, sprites);
        self.draw_trophy_banner(screen, scale, sprites);
        self.draw_plaque(screen, scale, sprites);
        part.part("trophy", &self.hud, sprites);
        // The buttons' backs, under the compass and the buttons.
        self.draw_touch_panels(sprites);
        part.part("touch", &self.hud, sprites);
        self.draw_kit_hud(screen, sprites, part.parts());
        part.skip(sprites);
        self.draw_picker(screen, scale, sprites);
        self.draw_picker_hint(screen, scale, sprites);
        part.part("keyhints", &self.hud, sprites);
        self.draw_trophy_prompt(screen, scale, sprites);
        part.skip(sprites);
        self.draw_prompts(screen, scale, sprites, part.parts());
        part.skip(sprites);
        self.draw_touch(sprites);
        part.part("touch", &self.hud, sprites);
        self.draw_lights(sprites, scale);
        part.part("lights", &self.hud, sprites);
        // Over the map and the call icon, as the original draws it last.
        self.draw_health_bar(screen, sprites);
        part.part("health", &self.hud, sprites);
        self.draw_crosshair_dot(screen, sprites);
        part.part("crosshair", &self.hud, sprites);
        self.draw_dialog(screen, sprites);
    }

    /// The HUD hidden (`PcSettings::hide_hud`; the wind indicator and
    /// compass, models drawn with the world, go in `draw_world`): only what is a way to the
    /// menu, and the screens the player opens or a prompt asks of them.
    /// Left out: the breath and health bars, ammunition, kill notice, survival and hardcore boxes and ship line,
    /// teleport count, life info, the radar and compass, call icon, trophy
    /// banner and plaque, the kit's buttons but its menu tab, its hexagons
    /// and notice line, the touch controls (their areas still answer), the
    /// light buttons and the control hints. Kept: an open map or weapon or
    /// call picker (hidden, the player would be choosing blind), the binocular
    /// and scope masks and cross-hairs (the view through them, not HUD: the
    /// phone kit hides the gun behind its mask), the trophy
    /// room's question, the pause and exit prompts and their hints, the
    /// DHC OS screens with their MENU tab, and the death and end screens.
    fn draw_bare_hud(
        &mut self,
        screen: (u32, u32),
        scale: f32,
        aspect: f32,
        sprites: &mut Vec<Sprite>,
    ) {
        let mut part = hud_look::Placer::new(screen, sprites);
        self.draw_optics(screen, sprites);
        self.draw_scope_cross(screen, scale, aspect, sprites);
        part.part("binoculars", &self.hud, sprites);
        if self.hunt.map_mode {
            self.draw_map(screen, scale, sprites);
        }
        part.part("map", &self.hud, sprites);
        // The exit prompt's forfeit warning (the rest of it hides too).
        self.draw_hardcore(screen, scale, sprites);
        part.part("hardcore", &self.hud, sprites);
        self.draw_kit_hud(screen, sprites, part.parts());
        part.skip(sprites);
        self.draw_picker(screen, scale, sprites);
        self.draw_picker_hint(screen, scale, sprites);
        part.part("keyhints", &self.hud, sprites);
        self.draw_trophy_prompt(screen, scale, sprites);
        part.skip(sprites);
        self.draw_prompts(screen, scale, sprites, part.parts());
        part.skip(sprites);
        if self.hunt.map_mode {
            self.draw_touch(sprites);
        }
        part.part("touch", &self.hud, sprites);
        self.draw_dialog(screen, sprites);
    }

    /// The crosshair dot (`PcSettings::crosshair_dot`): a small white dot
    /// with a thin dark rim at the view's middle, in every look. It is part of
    /// the HUD, so the hidden HUD has none (`draw_bare_hud` does not draw
    /// it), and the binoculars, the scope (their own cross-hairs), the map,
    /// the pickers, the menus and a dead hunter have none either.
    pub(super) fn draw_crosshair_dot(&self, screen: (u32, u32), out: &mut Vec<Sprite>) {
        if !self.dot_shown() {
            return;
        }
        out.extend(dot_sprites(&self.hud, screen));
    }

    /// Whether the dot is drawn this frame.
    pub(super) fn dot_shown(&self) -> bool {
        let h = &self.hunt;
        self.setup.pc.crosshair_dot != 0
            && !self.hud_hidden()
            && h.death.is_none()
            && !h.opts.trophy
            && !h.paused
            && !h.show_exit()
            && !h.map_mode
            && !h.bin_mode
            && !(h.weapons.optic_mode && h.zoom() > 1.0)
            && self.picker.is_none()
            && !self.dialog_open()
    }

    /// The player hides the HUD.
    pub(super) fn hud_hidden(&self) -> bool {
        self.setup.pc.hide_hud != 0
    }

    /// Water reflections: the area and the animals mirrored in the water,
    /// before the frame (`AreaView::draw_reflection`). Not the hunter's own
    /// things: effects, rounds, gauges and the weapon in hand.
    pub(super) fn draw_mirror(&mut self, gpu: &Gpu, screen: (u32, u32)) {
        if self.blacked_out() || self.hunt.player.underwater {
            return;
        }
        let (dinos, hunt, tints) = (&mut self.dinos, &self.hunt, &self.look.tints);
        let eye = self.view.cam.pos.to_array();
        let max = self.view.radius as f32 * c2_core::CELL;
        self.view
            .draw_reflection(gpu, screen, &mut |gpu, pass, globals, frustum, _| {
                // The mirrored eye is straight under the camera: the same
                // reach on the ground plane.
                let seen = crate::dinos::Seen {
                    eye,
                    max,
                    frustum,
                    outline: &|_| None,
                    tints,
                };
                // No shadows: they lie on ground the mirror cuts away
                // or hides under water.
                dinos.draw(gpu, pass, globals, &hunt.herd, &hunt.ship, seen, None);
            });
    }

    /// The area with the animals, effects, rounds in flight, the gauges and
    /// the weapon in hand.
    fn draw_world(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, aspect: f32) {
        let p = &self.hunt.player;
        let light = self.view.area().weapon_light(p.x, p.z);
        let (dinos, weapons, hunt, effects) = (
            &mut self.dinos,
            &mut self.weapons,
            &self.hunt,
            &mut self.effects,
        );
        let (tints, snow_shown) = (&self.look.tints, self.look.snow_shown);
        // A followed creature's camera: no hands, no gauges.
        let first_person = !self.look.following;
        let shown = gauges::Gauges::shown(hunt, self.gauges_hidden)
            && self.setup.pc.hide_hud == 0
            && first_person;
        let mut gauges = self.gauges.as_mut().filter(|_| shown);
        let gauge_looks = crate::look::with(|l| {
            ["wind", "compass"].map(|n| Some(l.hud(n)).filter(|h| *h != Default::default()))
        });
        let screen = self.screen;
        let eye = self.view.cam.pos.to_array();
        let view = self.view.cam.view();
        let max = self.view.radius as f32 * c2_core::CELL;
        // The original's `SHADOWS3D`, from the hunter's save.
        let shadows = hunt.room.options.shadows != 0;
        self.view.draw_with(
            gpu,
            pass,
            aspect,
            &mut |gpu, pass, globals, frustum, area| {
                let outline = |i| hunt.binocular_outline(i);
                let seen = crate::dinos::Seen {
                    eye,
                    max,
                    frustum,
                    outline: &outline,
                    tints,
                };
                let shadows = shadows.then_some(crate::dinos::Shadows {
                    area,
                    tranq: hunt.opts.tranq,
                });
                dinos.draw(gpu, pass, globals, &hunt.herd, &hunt.ship, seen, shadows);
                effects.draw(gpu, pass, globals, &hunt.effects, snow_shown);
                weapons.draw_rounds(gpu, pass, globals, hunt);
                if let Some(g) = gauges.as_mut() {
                    g.draw(
                        gpu,
                        pass,
                        globals,
                        hunt,
                        view,
                        aspect,
                        (screen, gauge_looks),
                    );
                }
                if first_person {
                    weapons.draw(gpu, pass, globals, hunt, view, light, aspect);
                }
            },
        );
    }

    /// The phone kit's binocular or scope mask, alive only.
    fn draw_optics(&self, screen: (u32, u32), out: &mut Vec<Sprite>) {
        let Some(k) = &self.kit else {
            return;
        };
        if self.hunt.death.is_none() {
            if self.hunt.bin_mode {
                k.binoculars(&self.hud, screen, out);
            } else if self.hunt.weapons.optic_mode && self.hunt.zoom() > 1.0 {
                k.scope(&self.hud, screen, out);
            }
        }
    }

    /// The last kill's four lines: name, points, range, how.
    pub(super) fn kill_lines(&self) -> Option<[String; 4]> {
        let (name, score, range, tranq, _, night_bonus) = self.kill.as_ref()?;
        let us = self.hunt.room.options.sys != 0;
        let dist = if us {
            format!("Range: {:.0} ft", range / 0.3)
        } else {
            format!("Range: {range:.0} m")
        };
        Some([
            name.clone(),
            if *night_bonus != 0 {
                format!("+{score} points (night +{night_bonus}%)")
            } else {
                format!("+{score} points")
            },
            dist,
            if *tranq {
                "Tranquilized (+25%, no trophy)".to_string()
            } else {
                "Killed".to_string()
            },
        ])
    }

    /// The last kill: a box in the bottom right.
    fn draw_kill_notice(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        let Some(lines) = self.kill_lines() else {
            return;
        };
        if self.dhc() {
            let rect = self.kill_notice_rect(&lines, screen, scale);
            self.draw_dhc_kill_notice(&lines, rect, scale, out);
            return;
        }
        if let Some(k) = &self.kit {
            let lines: Vec<_> = lines
                .into_iter()
                .enumerate()
                .map(|(i, l)| (l, if i == 1 { GOLD } else { LIGHT }))
                .collect();
            k.kill_notice(&self.hud, screen, &lines, out);
            return;
        }
        let px = 8.0 * scale;
        let w = lines
            .iter()
            .map(|l| self.hud.label_width(px, l))
            .fold(0.0, f32::max)
            + 16.0 * scale;
        let h = (lines.len() as f32 * 12.0 + 12.0) * scale;
        let (x, y) = (
            screen.0 as f32 - w - 12.0 * scale,
            screen.1 as f32 - h - 12.0 * scale,
        );
        out.extend(self.hud.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.7]));
        for (i, l) in lines.iter().enumerate() {
            let c = if i == 1 {
                [0.95, 0.85, 0.2, 1.0]
            } else {
                [0.9, 0.9, 0.9, 1.0]
            };
            let ly = y + (6.0 + 12.0 * i as f32) * scale;
            out.extend(self.hud.label(x + 8.0 * scale, ly, px, c, l));
        }
    }

    /// A teleport under way: its countdown, centre top.
    fn draw_teleport_countdown(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if let Some((_, ms)) = self.hunt.teleport.pending {
            let px = 16.0 * scale.max(1.0).round();
            let t = format!("Teleporting in {}", (ms + 999) / 1000);
            let w = self.hud.label_width(px, &t);
            let (x, y) = ((screen.0 as f32 - w) / 2.0, screen.1 as f32 * 0.15);
            out.extend(self.hud.label(x, y, px, [1.0, 0.85, 0.1, 1.0], &t));
        }
    }

    /// Binoculars: what's in the cross-hairs (`Render_LifeInfo`).
    fn draw_life_info(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        let Some(li) = self
            .hunt
            .life_info_with_range(self.view.area(), self.view.radius as i32)
        else {
            return;
        };
        let green = [0.0, 0.69, 0.0, 1.0];
        let x = screen.0 as f32 / 2.0 + screen.0 as f32 / 64.0;
        let y = screen.1 as f32 / 2.0 + screen.1 as f32 / 6.8;
        let imperial = self.hunt.room.options.sys != 0;
        let lines = if imperial {
            [
                li.name.clone(),
                format!("Weight: {:.2}t", li.weight / 0.907),
                format!("Distance: {}ft", (li.distance * 3.0 / 64.0) as i32),
            ]
        } else {
            [
                li.name.clone(),
                format!("Weight: {:.2}T", li.weight),
                format!("Distance: {}m", (li.distance * 3.0 / 64.0) as i32 / 3),
            ]
        };
        for (i, l) in lines.iter().enumerate() {
            out.extend(
                self.hud
                    .text(x, y + 16.0 * scale * i as f32, scale, green, l),
            );
        }
    }

    /// How deep the camera is in the water over it, 0..1
    /// (`water_tint::depth_factor`); `None` out of water.
    fn water_depth(&self) -> Option<f32> {
        let (eye, _, _) = self.hunt.camera();
        let area = self.view.area();
        let cell = |v: f32| (v / c2_core::CELL).max(0.0) as usize;
        let surface = area.water_level(cell(eye[0]), cell(eye[2]))?;
        let floor = area.land_height(eye[0], eye[2]);
        Some(crate::water_tint::depth_factor(surface, eye[1], floor))
    }

    /// Breath bar while underwater: the original drowns by draining health,
    /// so the bar shows the health left. It fades out quickly when nearly gone.
    /// Out of the water the health bar shows instead (`draw_health_bar`).
    fn draw_breath(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if !self.hunt.player.underwater || self.hunt.health <= 0 {
            return;
        }
        let full = self.hunt.rules.max_health.max(1);
        let left = (self.hunt.health as f32 / full as f32).clamp(0.0, 1.0);
        let alpha = (left / BREATH_FADE_BELOW).min(1.0);
        let (w, h) = (screen.0 as f32 * 0.25, 6.0 * scale);
        let (x, y) = ((screen.0 as f32 - w) / 2.0, screen.1 as f32 * 0.9);
        out.extend(self.hud.rect(x, y, w * left, h, [1.0, 1.0, 1.0, alpha]));
    }

    /// Scope cross-hairs at the view model's aim point (`DrawOpticCross`).
    fn draw_scope_cross(&self, screen: (u32, u32), scale: f32, aspect: f32, out: &mut Vec<Sprite>) {
        if !self.hunt.scope_cross() {
            return;
        }
        let Some(p) = self.weapons.aim_point else {
            return;
        };
        let far = self.view.radius as f32 * c2_core::CELL;
        let view = self.view.cam.view();
        let vp = crate::camera::projection(aspect, far * 1.5, self.hunt.view_zoom()) * view;
        let c = vp * glam::Vec4::new(p[0], p[1], p[2], 1.0);
        if c.w > 0.0 {
            let sx = (c.x / c.w + 1.0) * 0.5 * screen.0 as f32;
            let sy = (1.0 - c.y / c.w) * 0.5 * screen.1 as f32;
            let (cx, cy) = (screen.0 as f32 / 2.0, screen.1 as f32 / 2.0);
            if (cx - sx).abs() <= cx && (cy - sy).abs() <= cy / 2.0 {
                let w = screen.0 as f32 / 12.0;
                let col = self.hunt.scope_cross_rgba().map(|c| f32::from(c) / 255.0);
                out.extend(self.hud.rect(sx - w, sy, 2.0 * w, scale, col));
                out.extend(self.hud.rect(sx, sy - w, scale, 2.0 * w, col));
            }
        }
    }

    /// The selected call's icon (top right) after pressing change-call.
    fn draw_call_icon(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if self.hunt.call_icon_time <= 0 {
            return;
        }
        let i = (self.hunt.target_call - 10).max(0) as usize;
        if let Some((id, w)) = self
            .call_imgs
            .get(i)
            .copied()
            .flatten()
            .and_then(|id| self.hud.image(id).map(|im| (id, im.w as f32)))
        {
            out.push(Sprite::new(
                id,
                screen.0 as f32 - (10.0 + w) * scale,
                7.0 * scale,
                scale,
            ));
        }
    }

    /// The phone kit's hunt screen: its buttons (with the ammo count and
    /// heading), the hexagon of a call or weapon just picked, and a notice.
    fn draw_kit_hud(&self, screen: (u32, u32), out: &mut Vec<Sprite>, parts: &hud_look::Parts) {
        let Some(k) = &self.kit else {
            return;
        };
        let h = &self.hunt;
        let quiet =
            h.paused || h.show_exit() || h.map_mode || self.picker.is_some() || self.dialog_open();
        let bare = self.hud_hidden();
        if h.death.is_none() && !h.opts.trophy && !quiet {
            let st = Buttons {
                // The touch layout has it at the weapon button instead.
                ammo: h
                    .weapons
                    .pose()
                    .filter(|_| self.ammo_as_count() && !self.touch.on)
                    .map(|_| self.kit_ammo()),
                heading: h.player.alpha,
                touch: self.touch.on.then(|| self.touch_geom()),
                menu_only: bare,
            };
            let start = out.len();
            let [ammo, compass] = k.buttons(&self.hud, screen, st, out);
            // Script mods' HUD, last part first (each hides by truncating).
            if !parts.is_empty() {
                hud_look::place(parts, "menu", &self.hud, screen, out, compass);
                let tail = out.split_off(compass);
                hud_look::place(parts, "compass", &self.hud, screen, out, ammo);
                let mid = out.split_off(ammo);
                hud_look::place(parts, "ammo", &self.hud, screen, out, start);
                out.extend(mid);
                out.extend(tail);
            }
        }
        if bare {
            return;
        }
        // The call just picked: its animal in a hexagon, as the
        // phone's (its name when there's no picture).
        let pic = (h.call_icon_time > 0)
            .then(|| {
                let i = (h.target_call - 10).max(0) as usize;
                self.call_pics.get(i).copied().flatten()
            })
            .flatten();
        if pic.is_some() && !quiet {
            k.hexes(&self.hud, screen, &[(pic, true)], out);
        } else if self.weapon_flash > 0.0 && !quiet {
            let w = k.weapon_picture(h.weapons.target);
            k.hexes(&self.hud, screen, &[(w, true)], out);
        }
        let call = (h.call_icon_time > 0 && pic.is_none())
            .then(|| self.call_name())
            .flatten()
            .map(|n| format!("Call: {n}"));
        let note = match (&self.message, &h.survival) {
            (Some((m, _)), None) => Some(m.as_str()),
            _ => call.as_deref(),
        };
        if let Some(m) = note {
            k.notify(&self.hud, screen, m, out);
        }
    }

    /// The ammunition shows as a count (6/6) instead of bullet pictures: an
    /// APK base with the player's switch on. Either way it is top left.
    fn ammo_as_count(&self) -> bool {
        ammo_is_count(self.kit.is_some(), &self.setup.pc)
    }

    /// The kit's ammo count for the weapon in hand.
    pub(super) fn kit_ammo(&self) -> String {
        let w = &self.hunt.weapons;
        let cur = w.current;
        let left = w.shots_left[cur];
        if w.multi_ammo() {
            let (l, t) = w.kinds(cur);
            format!("{l}L / {t}T")
        } else if w.info[cur].chambers() {
            // The dialect's: chambered / the reserve.
            format!("{} / {left}", w.chambered[cur])
        } else {
            match w.ammo_mag.get(cur) {
                Some(&m) if m > 0 => format!("{} / {left}", w.info[cur].shots),
                _ => left.to_string(),
            }
        }
    }
}

/// The dot's quads, centred exactly on the view's middle: its side grows
/// with the screen, each side's parity matched to the screen's so the centre
/// is a pixel boundary, not half way into one.
pub(super) fn dot_sprites(hud: &Hud, screen: (u32, u32)) -> Vec<Sprite> {
    let side = (screen.1 as f32 / 180.0).round().max(3.0) as u32;
    let fit = |n: u32, total: u32| {
        if (total ^ n) & 1 == 0 {
            n
        } else {
            n + 1
        }
    };
    let (w, h) = (fit(side, screen.0), fit(side, screen.1));
    let at = |n: u32, total: u32| ((total - n) / 2) as f32;
    let mut out = Vec::new();
    // Dark rim, then the light dot: readable on light and dark ground.
    out.extend(hud.rect(
        at(w + 2, screen.0),
        at(h + 2, screen.1),
        (w + 2) as f32,
        (h + 2) as f32,
        [0.0, 0.0, 0.0, 0.8],
    ));
    out.extend(hud.rect(
        at(w, screen.0),
        at(h, screen.1),
        w as f32,
        h as f32,
        [1.0, 1.0, 1.0, 1.0],
    ));
    out
}

/// Whether a game with (`kit`) or without the phone's kit counts its rounds
/// in numbers; only the phone's game offers the choice.
fn ammo_is_count(kit: bool, s: &crate::settings::PcSettings) -> bool {
    kit && s.ammo_count != 0
}

/// The breath bar starts to fade out below this share of full health.
const BREATH_FADE_BELOW: f32 = 0.25;

#[cfg(test)]
mod ammo_tests {
    use super::ammo_is_count;
    use crate::settings::PcSettings;

    #[test]
    fn the_count_replaces_the_bullets_only_in_an_apk_base_with_the_switch_on() {
        let off = PcSettings::default();
        let on = PcSettings {
            ammo_count: 1,
            ..off
        };
        assert!(!ammo_is_count(true, &off));
        assert!(ammo_is_count(true, &on));
        assert!(!ammo_is_count(false, &on));
    }
}
