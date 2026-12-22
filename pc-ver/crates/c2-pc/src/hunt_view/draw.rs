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
        let draw_start = std::time::Instant::now();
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
        self.perf_draw_ms = draw_start.elapsed().as_secs_f32() * 1000.0;
        self.draw_debug_hud(screen, scale, &mut sprites);
        if self.view.rt_frame(aspect).is_some() {
            // RT MODE composites the world first; the HUD goes on after.
            self.late = sprites;
        } else {
            self.hud.draw(gpu, pass, screen, &sprites);
        }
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
        // The survival's box stays under the rounds' top left place, so it
        // is measured before the phone's touch layout moves them.
        let ammo_end = self.ammo_bottom(&sprites[ammo_start..]);
        self.touch_rounds_to_corner(&mut sprites[ammo_start..], scale);
        part.part("ammo", &self.hud, sprites);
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
        #[cfg(feature = "multiplayer")]
        self.draw_remote_hunter_names(screen, scale, aspect, sprites);
        part.part("health", &self.hud, sprites);
        self.draw_crosshair_dot(screen, sprites);
        part.part("crosshair", &self.hud, sprites);
        #[cfg(feature = "multiplayer")]
        self.draw_chat(screen, scale, sprites);
        #[cfg(feature = "multiplayer")]
        self.draw_session_hud(screen, scale, sprites);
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

    /// Whether the figures (other hunters and the local legs) take Overhauled
    /// graphics' look this frame (`rt::figures_look`).
    #[cfg(feature = "multiplayer")]
    pub(super) fn figures_look(&self) -> bool {
        crate::rt::figures_look(self.observer.is_some(), self.view.rt_sky, self.view.look())
    }

    /// Water reflections: the area and the animals mirrored in the water,
    /// before the frame (`AreaView::draw_reflection`). Not the hunter's own
    /// things: effects, rounds, gauges and the weapon in hand.
    pub(super) fn draw_mirror(&mut self, gpu: &Gpu, screen: (u32, u32)) {
        if self.blacked_out() || self.hunt.player.underwater {
            return;
        }
        // Other hunters are mirrored with Overhauled graphics' figure look only.
        #[cfg(feature = "multiplayer")]
        let overhauled = self.figures_look();
        let (dinos, hunt, tints) = (&mut self.dinos, &self.hunt, &self.look.tints);
        #[cfg(feature = "multiplayer")]
        let (observer, mp_figures) = (self.observer.as_ref(), &mut self.mp_figures);
        #[cfg(feature = "multiplayer")]
        let sun_pos = self.view.sun_pos();
        let eye = self.view.cam.pos.to_array();
        let max = self.view.radius as f32 * c2_core::CELL;
        self.view
            .draw_reflection(gpu, screen, &mut |gpu, pass, globals, frustum, area| {
                #[cfg(not(feature = "multiplayer"))]
                let _ = area;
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
                #[cfg(feature = "multiplayer")]
                if let Some((obs, f)) = observer.zip(mp_figures.as_mut()).filter(|_| overhauled) {
                    let refs = obs
                        .hunter()
                        .map(|h| h.weapon_refs())
                        .or_else(|| obs.host().map(|h| h.weapon_refs()))
                        .unwrap_or(&[]);
                    f.draw(
                        gpu,
                        pass,
                        globals,
                        obs.remote_hunters(),
                        refs,
                        eye,
                        frustum,
                        crate::net::hunter_figures::HunterDrawEnv {
                            area: Some(area),
                            sun_pos: Some(sun_pos),
                            blob_shadows: false,
                            shadow_max: max,
                            update_state: false,
                        },
                    );
                }
            });
    }

    /// RT MODE's shadow maps: the area and the animals drawn from the light
    /// (`AreaView::draw_shadow_maps`).
    pub(super) fn draw_shadows(&mut self, gpu: &Gpu) {
        if self.blacked_out() {
            return;
        }
        let (dinos, hunt, tints) = (&mut self.dinos, &self.hunt, &self.look.tints);
        #[cfg(feature = "multiplayer")]
        let (observer, mp_figures) = (self.observer.as_ref(), &mut self.mp_figures);
        let eye = self.view.cam.pos.to_array();
        let max = self.view.radius as f32 * c2_core::CELL;
        self.view
            .draw_shadow_maps(gpu, &mut |gpu, pass, globals, frustum, area| {
                #[cfg(not(feature = "multiplayer"))]
                let _ = area;
                let seen = crate::dinos::Seen {
                    eye,
                    max,
                    frustum,
                    outline: &|_| None,
                    tints,
                };
                dinos.draw(gpu, pass, globals, &hunt.herd, &hunt.ship, seen, None);
                #[cfg(feature = "multiplayer")]
                if let Some((obs, f)) = observer.zip(mp_figures.as_mut()) {
                    let refs = obs
                        .hunter()
                        .map(|h| h.weapon_refs())
                        .or_else(|| obs.host().map(|h| h.weapon_refs()))
                        .unwrap_or(&[]);
                    f.draw(
                        gpu,
                        pass,
                        globals,
                        obs.remote_hunters(),
                        refs,
                        eye,
                        frustum,
                        crate::net::hunter_figures::HunterDrawEnv {
                            area: Some(area),
                            sun_pos: None,
                            blob_shadows: false,
                            shadow_max: max,
                            update_state: false,
                        },
                    );
                }
            });
    }

    /// The area with the animals, effects, rounds in flight, the gauges and
    /// the weapon in hand.
    fn draw_world(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, aspect: f32) {
        let p = &self.hunt.player;
        let light = self.view.area().weapon_light(p.x, p.z);
        #[cfg(feature = "multiplayer")]
        let sun_pos = self.view.sun_pos();
        #[cfg(feature = "multiplayer")]
        let figures = self.figures_look();
        let (dinos, weapons, hunt, effects) = (
            &mut self.dinos,
            &mut self.weapons,
            &self.hunt,
            &mut self.effects,
        );
        #[cfg(feature = "multiplayer")]
        if let Some(f) = self.mp_figures.as_mut() {
            f.set_view(
                crate::net::hunter_figures::figure_range(self.view.radius),
                figures,
            );
        }
        #[cfg(feature = "multiplayer")]
        let (observer, mp_streaks, mp_shots, mp_figures, debug_rig_gizmo) = (
            self.observer.as_ref(),
            &mut self.mp_streaks,
            &self.mp_shots,
            &mut self.mp_figures,
            self.debug_rig_gizmo,
        );
        let (tints, snow_shown) = (&self.look.tints, self.look.snow_shown);
        // A followed creature's camera: no hands, no gauges.
        let first_person = !self.look.following;
        let shown = gauges::Gauges::shown(hunt, self.gauges_hidden)
            && self.setup.pc.hide_hud == 0
            && first_person;
        // On the phone's touch layout the rounds sit in the bottom corner:
        // the compass rises clear of them.
        let lift = if self.touch.on {
            gauges::TOUCH_LIFT
        } else {
            0.0
        };
        let mut gauges = self.gauges.as_mut().filter(|_| shown);
        let gauge_looks = crate::look::with(|l| {
            ["wind", "compass"].map(|n| Some(l.hud(n)).filter(|h| *h != Default::default()))
        });
        let screen = self.screen;
        let eye = self.view.cam.pos.to_array();
        let view = self.view.cam.view();
        let max = self.view.radius as f32 * c2_core::CELL;
        // The original's `SHADOWS3D`, from the hunter's save.
        // RT MODE's shadow maps replace them only when the dynamic day cycle
        // is actually running them (docs/DECISIONS.md, Overhauled graphics phase 6).
        let shadows = crate::dinos::blob_shadows(
            hunt.room.options.shadows != 0,
            self.view.rt_shadows_active(),
        );
        // The player's own legs, looking down on foot in both single player
        // (with Overhauled graphics' look) and multiplayer (with Overhauled
        // graphics, `figures_look`; built with the `multiplayer` feature that
        // provides the rig).
        #[cfg(feature = "multiplayer")]
        let legs_shown = figures
            && first_person
            && hunt.death.is_none()
            && !hunt.bin_mode
            && hunt.zoom() <= 1.0
            && !hunt.player.swim
            && !hunt.player.underwater;
        #[cfg(feature = "multiplayer")]
        let feet = {
            // The interpolated camera, down to the ground.
            let p = &hunt.player;
            [eye[0], eye[1] - (p.eye()[1] - p.y), eye[2]]
        };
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
                let shadow_opt = shadows.then_some(crate::dinos::Shadows {
                    area,
                    tranq: hunt.opts.tranq,
                });
                dinos.draw(gpu, pass, globals, &hunt.herd, &hunt.ship, seen, shadow_opt);
                #[cfg(feature = "multiplayer")]
                let drawn_hunters = observer.map_or_else(Vec::new, |obs| {
                    mp_figures.as_mut().map_or_else(Vec::new, |f| {
                        let refs = obs
                            .hunter()
                            .map(|h| h.weapon_refs())
                            .or_else(|| obs.host().map(|h| h.weapon_refs()))
                            .unwrap_or(&[]);
                        f.draw(
                            gpu,
                            pass,
                            globals,
                            obs.remote_hunters(),
                            refs,
                            eye,
                            frustum,
                            crate::net::hunter_figures::HunterDrawEnv {
                                area: Some(area),
                                sun_pos: Some(sun_pos),
                                blob_shadows: shadows,
                                shadow_max: max,
                                update_state: true,
                            },
                        )
                    })
                });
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
                        lift,
                    );
                }
                #[cfg(feature = "multiplayer")]
                if legs_shown {
                    if let Some(f) = mp_figures.as_mut() {
                        f.draw_legs(
                            gpu,
                            pass,
                            globals,
                            crate::net::hunter_figures::LocalLegs {
                                player: &hunt.player,
                                feet,
                                beta: hunt.camera().2,
                                area: Some(area),
                            },
                        );
                    }
                }
                if first_person {
                    weapons.draw(gpu, pass, globals, hunt, view, light, aspect);
                }
                #[cfg(feature = "multiplayer")]
                if let Some(obs) = observer {
                    // Hunters drawn as the model keep no marker.
                    let mut hunter_streaks = if drawn_hunters.is_empty() {
                        build_remote_hunter_streaks(obs.remote_hunters())
                    } else {
                        let rest: Vec<_> = obs
                            .remote_hunters()
                            .iter()
                            .filter(|h| !drawn_hunters.contains(&h.player))
                            .cloned()
                            .collect();
                        build_remote_hunter_streaks(&rest)
                    };
                    if debug_rig_gizmo {
                        if let Some(f) = mp_figures.as_ref() {
                            hunter_streaks.extend(f.debug_gizmo_streaks());
                        }
                    }
                    let shot_streaks = build_remote_shot_streaks(mp_shots);
                    if !hunter_streaks.is_empty() || !shot_streaks.is_empty() {
                        let streaks = mp_streaks.get_or_insert_with(|| {
                            crate::render::StreakRenderer::new(gpu, globals)
                        });
                        streaks.draw(gpu, pass, globals, &hunter_streaks, &shot_streaks);
                    }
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
    /// APK base with the player's switch on. Bullets are top left, or on the
    /// phone's touch layout in a bottom corner (`touch_rounds_to_corner`).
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

#[cfg(feature = "multiplayer")]
impl HuntView {
    /// Projects remote hunter names into HUD space above their heads.
    fn draw_remote_hunter_names(
        &self,
        screen: (u32, u32),
        scale: f32,
        aspect: f32,
        out: &mut Vec<Sprite>,
    ) {
        let Some(obs) = &self.observer else {
            return;
        };
        if self.blacked_out() {
            return;
        }
        let far = self.view.radius as f32 * c2_core::CELL;
        let vp = crate::camera::projection(aspect, far, self.hunt.zoom()) * self.view.cam.view();
        for rh in obs.remote_hunters() {
            if matches!(
                rh.life,
                c2_multiplayer::hnet_proto::types::Life::None
                    | c2_multiplayer::hnet_proto::types::Life::Loading
                    | c2_multiplayer::hnet_proto::types::Life::Spectating
            ) {
                continue;
            }
            let world = if let Some(head) = self
                .mp_figures
                .as_ref()
                .and_then(|f| f.head_world(rh.player))
            {
                // Anchor above posed CarBone_3 cranium world position.
                glam::Vec4::new(head[0], head[1] + 28.0, head[2], 1.0)
            } else {
                let head_y = match rh.stance {
                    c2_multiplayer::hnet_proto::types::Stance::Crouch => 135.0,
                    _ => 205.0,
                };
                glam::Vec4::new(rh.pos[0], rh.pos[1] + head_y, rh.pos[2], 1.0)
            };
            let clip = vp * world;
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            if ndc.x.abs() > 1.05 || ndc.y.abs() > 1.05 || !(0.0..=1.0).contains(&ndc.z) {
                continue;
            }
            let sx = (ndc.x * 0.5 + 0.5) * screen.0 as f32;
            let sy = (0.5 - ndc.y * 0.5) * screen.1 as f32;
            let color = if rh.life == c2_multiplayer::hnet_proto::types::Life::Dead {
                [0.85, 0.35, 0.35, 0.9]
            } else {
                [0.9, 0.95, 0.75, 0.95]
            };
            let px = 8.0 * scale;
            let w = self.hud.label_width(px, &rh.name);
            out.extend(
                self.hud
                    .label(sx - w * 0.5, sy - 10.0 * scale, px, color, &rh.name),
            );
        }
    }

    /// Renders recent multiplayer chat lines and the active chat prompt (`T` to type).
    fn draw_chat(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        let Some(obs) = &self.observer else {
            return;
        };
        let log = obs.chat_log();
        let shown = log.len().min(6);
        if shown == 0 && !self.chat_open {
            return;
        }
        let line_h = 12.0 * scale;
        let x = 12.0 * scale;
        let bottom = screen.1 as f32 - 36.0 * scale;
        let rows = shown + usize::from(self.chat_open);
        let box_h = rows as f32 * line_h + 8.0 * scale;
        let box_w = (460.0 * scale).min(screen.0 as f32 - 24.0 * scale);
        let top = bottom - box_h;
        if self.chat_open {
            out.extend(
                self.hud
                    .rect(x - 4.0 * scale, top, box_w, box_h, [0.0, 0.0, 0.0, 0.55]),
            );
        }
        let start = log.len() - shown;
        for (i, line) in log[start..].iter().enumerate() {
            let y = top + 4.0 * scale + i as f32 * line_h;
            let formatted = format!("{}: {}", line.sender, line.text);
            out.extend(
                self.hud
                    .text(x, y, scale, [0.85, 0.95, 0.85, 1.0], &formatted),
            );
        }
        if self.chat_open {
            let y = top + 4.0 * scale + shown as f32 * line_h;
            let prompt = format!("> {}_", self.chat_input);
            out.extend(self.hud.text(x, y, scale, [1.0, 0.95, 0.55, 1.0], &prompt));
        }
    }
}

impl HuntView {
    /// Renders the F3 performance/network diagnostics overlay (and unobtrusive
    /// connection-problem warning badge when the overlay is closed).
    #[cfg_attr(not(feature = "multiplayer"), allow(unused_mut, unused_variables))]
    fn draw_debug_hud(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if !self.debug_hud {
            #[cfg(feature = "multiplayer")]
            if let Some(obs) = &self.observer {
                if let c2_multiplayer::stats::NetStats::Client(c) = obs.net_stats() {
                    if c.connection_problem {
                        let badge = "NET!";
                        let pad = 4.0 * scale;
                        let w = badge.len() as f32 * 8.0 * scale + pad * 2.0;
                        let h = 8.0 * scale + pad * 2.0;
                        let x = (screen.0 as f32 - w - 8.0 * scale).max(8.0 * scale);
                        let y = 8.0 * scale;
                        out.extend(self.hud.rect(x, y, w, h, [0.45, 0.08, 0.08, 0.8]));
                        out.extend(self.hud.text(
                            x + pad,
                            y + pad,
                            scale,
                            [1.0, 0.45, 0.35, 1.0],
                            badge,
                        ));
                    }
                }
            }
            return;
        }

        let normal = [0.88, 0.94, 0.86, 1.0];
        let accent = [1.0, 0.92, 0.55, 1.0];
        let warn = [1.0, 0.42, 0.35, 1.0];

        let active_herd = self
            .hunt
            .herd
            .chars
            .iter()
            .filter(|c| c.health > 0 && c.ai >= 10)
            .count();

        let mut lines: Vec<(String, [f32; 4])> = vec![
            (
                format!(
                    "{:.0} FPS  step {:.1}ms  net {:.1}ms  draw {:.1}ms",
                    self.view.fps, self.perf_step_ms, self.perf_net_ms, self.perf_draw_ms
                ),
                accent,
            ),
            (
                format!(
                    "ticks {}  herd {}/{}",
                    self.perf_ticks,
                    active_herd,
                    self.hunt.herd.chars.len()
                ),
                normal,
            ),
        ];

        #[cfg(feature = "multiplayer")]
        if let Some(obs) = &self.observer {
            use c2_multiplayer::stats::NetStats;
            match obs.net_stats() {
                NetStats::Client(c) => {
                    lines.push((
                        format!(
                            "RTT {:.0}ms (+-{:.0})  loss {:.1}%  tx/rx {:.1}/{:.1} kbps",
                            c.rtt_ms, c.rttvar_ms, c.loss_pct, c.tx_kbps, c.rx_kbps
                        ),
                        normal,
                    ));
                    lines.push((
                        format!(
                            "D {:.0}ms  jit {:.1}ms  snap {:.1}% ({:.0}ms)  tracked {}",
                            c.interp_delay_ms,
                            c.jitter_ms,
                            c.snap_loss_pct,
                            c.snap_interval_ms,
                            c.tracked_creatures
                        ),
                        normal,
                    ));
                    if c.connection_problem || c.host_overloaded {
                        let msg = match (c.connection_problem, c.host_overloaded) {
                            (true, true) => "WARN: CONNECTION PROBLEM + HOST OVERLOADED",
                            (true, false) => "WARN: CONNECTION PROBLEM",
                            (false, true) => "WARN: HOST OVERLOADED",
                            _ => "",
                        };
                        lines.push((msg.to_owned(), warn));
                    }
                }
                NetStats::Host(h) => {
                    lines.push((
                        format!(
                            "HOST {}Hz  up {}/{} B/s{}",
                            h.snapshot_rate_hz,
                            h.upload_bps,
                            h.upload_cap_bps,
                            if h.overloaded { " [OVERLOAD]" } else { "" }
                        ),
                        if h.overloaded { warn } else { accent },
                    ));
                    for p in h.peers.iter().take(6) {
                        lines.push((
                            format!(
                                "P{} {}  RTT {:.0}ms  loss {:.1}%  bud {}B  resync {}",
                                p.player, p.name, p.rtt_ms, p.loss_pct, p.budget_bytes, p.resyncs
                            ),
                            normal,
                        ));
                    }
                }
            }
        }

        let char_w = 8.0 * scale;
        let line_h = 10.0 * scale;
        let pad = 6.0 * scale;
        let max_chars = lines
            .iter()
            .map(|(l, _)| l.chars().count())
            .max()
            .unwrap_or(0);
        let box_w = (max_chars as f32 * char_w + pad * 2.0).min(screen.0 as f32 - 16.0 * scale);
        let box_h = lines.len() as f32 * line_h + pad * 2.0;
        let box_x = (screen.0 as f32 - box_w - 8.0 * scale).max(8.0 * scale);
        let box_y = 8.0 * scale;

        out.extend(
            self.hud
                .rect(box_x, box_y, box_w, box_h, [0.0, 0.0, 0.0, 0.65]),
        );
        for (i, (line, col)) in lines.iter().enumerate() {
            let y = box_y + pad + i as f32 * line_h;
            out.extend(self.hud.text(box_x + pad, y, scale, *col, line));
        }
    }
}

/// Whether a game with (`kit`) or without the phone's kit counts its rounds
/// in numbers; only the phone's game offers the choice.
fn ammo_is_count(kit: bool, s: &crate::settings::PcSettings) -> bool {
    kit && s.ammo_count != 0
}

/// Widths of the fallback remote-hunter marker. A streak's width is in
/// screen units (two per frame height), not world units, so these are small
/// shares of the frame: the marker stays a thin figure at any distance.
#[cfg(feature = "multiplayer")]
const HUNTER_BODY_W: f32 = 0.010;
#[cfg(feature = "multiplayer")]
const HUNTER_HEAD_W: f32 = 0.016;
#[cfg(feature = "multiplayer")]
const HUNTER_AIM_W: f32 = 0.003;

/// A small marker for each remote hunter, for when no hunter model can be
/// drawn: a thin body with a head dot and a short aim tick, or a short red
/// bar for a dead one. Nameplates are drawn apart.
#[cfg(feature = "multiplayer")]
fn build_remote_hunter_streaks(
    hunters: &[c2_multiplayer::hunter::RemoteHunter],
) -> Vec<crate::render::Streak> {
    use c2_multiplayer::hnet_proto::types::{Life, Stance};
    let mut out = Vec::new();
    for rh in hunters {
        if matches!(rh.life, Life::None | Life::Loading | Life::Spectating) {
            continue;
        }
        let [x, y, z] = rh.pos;
        // The hunter's heading on the ground: C2RS looks along (sin a, -cos a).
        let (sa, ca) = rh.alpha.sin_cos();
        let fwd = [sa, -ca];
        if rh.life == Life::Dead {
            let (dx, dz) = (fwd[0] * 40.0, fwd[1] * 40.0);
            out.push(crate::render::Streak {
                a: [x - dx, y + 10.0, z - dz],
                wa: HUNTER_BODY_W,
                b: [x + dx, y + 10.0, z + dz],
                wb: HUNTER_BODY_W,
                colour: [0.65, 0.25, 0.25, 0.8],
            });
            continue;
        }
        let height = if rh.stance == Stance::Crouch {
            115.0
        } else {
            175.0
        };
        out.push(crate::render::Streak {
            a: [x, y, z],
            wa: HUNTER_BODY_W,
            b: [x, y + height * 0.85, z],
            wb: HUNTER_BODY_W,
            colour: [0.35, 0.65, 0.35, 0.8],
        });
        out.push(crate::render::Streak {
            a: [x, y + height * 0.85, z],
            wa: HUNTER_HEAD_W,
            b: [x, y + height, z],
            wb: HUNTER_HEAD_W,
            colour: [0.85, 0.72, 0.58, 0.85],
        });
        // A short tick the way he looks (beta is positive looking down).
        let eye_y = y + height * 0.92;
        let cp = rh.beta.cos();
        let tick = 35.0;
        out.push(crate::render::Streak {
            a: [x, eye_y, z],
            wa: HUNTER_AIM_W,
            b: [
                x + fwd[0] * cp * tick,
                eye_y - rh.beta.sin() * tick,
                z + fwd[1] * cp * tick,
            ],
            wb: HUNTER_AIM_W,
            colour: [0.9, 0.85, 0.5, 0.7],
        });
    }
    out
}

#[cfg(all(test, feature = "multiplayer"))]
mod marker_tests {
    use super::*;
    use c2_multiplayer::hnet_proto::types::{Gear, Life, Ref, Stance, WeaponState};

    fn hunter(life: Life) -> c2_multiplayer::hunter::RemoteHunter {
        c2_multiplayer::hunter::RemoteHunter {
            player: 1,
            name: "p".into(),
            pos: [1000.0, 50.0, 2000.0],
            alpha: 1.0,
            beta: 0.0,
            stance: Stance::Stand,
            life,
            health: 100,
            weapon: Ref::NONE,
            weapon_state: WeaponState::None,
            gear: Gear::default(),
            speed: 0,
            figure: None,
        }
    }

    #[test]
    fn the_marker_is_thin_in_screen_units_and_short_in_the_world() {
        for life in [Life::Alive, Life::Dead] {
            let streaks = build_remote_hunter_streaks(&[hunter(life)]);
            assert!(!streaks.is_empty());
            for s in streaks {
                // A width is a share of two frame heights: well under a tenth.
                assert!(s.wa <= 0.02 && s.wb <= 0.02, "{s:?}");
                let len: f32 = (0..3)
                    .map(|i| (s.a[i] - s.b[i]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                assert!(len <= 200.0, "{s:?}");
            }
        }
    }

    #[test]
    fn unspawned_hunters_get_no_marker() {
        assert!(build_remote_hunter_streaks(&[hunter(Life::Loading)]).is_empty());
    }
}

/// How long a remote shot's tracer is kept (seconds); the update loop
/// starts each shot's time to live at this.
#[cfg(feature = "multiplayer")]
pub(crate) const SHOT_LIFE: f32 = 0.25;
/// The muzzle flash is the first part of the shot's life (seconds).
#[cfg(feature = "multiplayer")]
const FLASH_LIFE: f32 = 0.07;
/// The flash starts this far ahead of the shot's origin (the eye) and runs
/// this long, in world units.
#[cfg(feature = "multiplayer")]
const FLASH_START: f32 = 40.0;
#[cfg(feature = "multiplayer")]
const FLASH_LENGTH: f32 = 70.0;
/// Streak widths are two per frame height, so these are thin and keep their
/// look at any distance and view angle (the streak shader faces the camera).
#[cfg(feature = "multiplayer")]
const FLASH_WIDTH: f32 = 0.03;
#[cfg(feature = "multiplayer")]
const TRACER_WIDTH: f32 = 0.004;
/// The tracer is faint beside the flash.
#[cfg(feature = "multiplayer")]
const TRACER_STRENGTH: f32 = 0.3;

/// A remote hunter's shots: a short muzzle flash at the gun and a thin faint
/// tracer along the shot. Both are camera-facing streaks of a fixed screen
/// width, so they do not depend on the viewing angle.
#[cfg(feature = "multiplayer")]
fn build_remote_shot_streaks(
    shots: &[(c2_multiplayer::hnet_proto::msg::ShotSeen, f32)],
) -> Vec<crate::render::Streak> {
    let mut out = Vec::new();
    for (shot, ttl) in shots {
        let u = shot.origin.to_units();
        let (ax, az) = c2_core::frame::local(f64::from(u[0]), f64::from(u[2]));
        let a = [ax, u[1], az];
        let alpha = c2_core::frame::hunter_alpha(f64::from(shot.yaw.to_degrees()));
        let beta = f64::from(shot.pitch.to_degrees()).to_radians() as f32;
        let cp = beta.cos();
        let dir = [alpha.cos() * cp, beta.sin(), alpha.sin() * cp];
        let at = |d: f32| [a[0] + dir[0] * d, a[1] + dir[1] * d, a[2] + dir[2] * d];
        let b = if let Some(imp) = shot.impacts.first() {
            let iu = imp.point.to_units();
            let (bx, bz) = c2_core::frame::local(f64::from(iu[0]), f64::from(iu[2]));
            [bx, iu[1], bz]
        } else {
            at(4000.0)
        };
        let life = (*ttl / SHOT_LIFE).clamp(0.0, 1.0);
        let flash = ((*ttl - (SHOT_LIFE - FLASH_LIFE)) / FLASH_LIFE).clamp(0.0, 1.0);
        if flash > 0.0 {
            out.push(crate::render::Streak {
                a: at(FLASH_START),
                wa: FLASH_WIDTH,
                b: at(FLASH_START + FLASH_LENGTH),
                wb: FLASH_WIDTH * 0.2,
                colour: [1.0, 0.85, 0.4, flash],
            });
        }
        out.push(crate::render::Streak {
            a: at(FLASH_START + FLASH_LENGTH),
            wa: TRACER_WIDTH,
            b,
            wb: TRACER_WIDTH * 0.5,
            colour: [1.0, 0.88, 0.45, life * TRACER_STRENGTH],
        });
    }
    out
}

#[cfg(all(test, feature = "multiplayer"))]
mod shot_streak_tests {
    use super::*;
    use c2_multiplayer::hnet_proto::msg::ShotSeen;

    fn seen() -> ShotSeen {
        use c2_multiplayer::hnet_proto::msg::Ammo;
        use c2_multiplayer::hnet_proto::types::{Heading, Pitch, Pos, Ref};
        ShotSeen {
            hunt: 0,
            shooter: 1,
            shot: 1,
            fire_time: Default::default(),
            weapon: Ref(1),
            ammo: Ammo::Regular,
            origin: Pos::from_units(100.0, 10.0, 100.0),
            yaw: Heading::from_degrees(30.0),
            pitch: Pitch::from_degrees(0.0),
            impacts: Vec::new(),
        }
    }

    #[test]
    fn a_shot_is_a_thin_tracer_and_a_short_flash() {
        let streaks = build_remote_shot_streaks(&[(seen(), SHOT_LIFE)]);
        assert_eq!(streaks.len(), 2);
        for s in &streaks {
            // Two units are the frame's height: nothing may be a big share.
            assert!(s.wa <= 0.05 && s.wb <= 0.05, "{s:?}");
        }
        assert!(streaks[1].colour[3] <= TRACER_STRENGTH + 1e-6);
    }

    #[test]
    fn the_flash_ends_early_and_the_tracer_fades() {
        let late = build_remote_shot_streaks(&[(seen(), 0.1)]);
        assert_eq!(late.len(), 1);
        assert!(late[0].colour[3] < TRACER_STRENGTH);
        assert!(build_remote_shot_streaks(&[(seen(), 0.0)])[0].colour[3] == 0.0);
    }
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
