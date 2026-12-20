//! The 2D parts: the bottom screen during a hunt (weapon picker | map |
//! call picker, all touch, with status lines and buttons under the map) and
//! the top-screen overlays (pause, the leave prompt, binocular read-out).
//! With DHC OS on, its screens (`debrief`) take the place of the pause and
//! the prompt.
//!
//! ```text
//! 0      72                      248     320
//! +------+------------------------+-------+ 0
//! | WPN  |                        | CALL  |
//! | WPN  |          map           | CALL  |
//! | ...  |   (tap: zoom in/out)   | ...   |
//! |      +------------------------+       | 176
//! |      | status, message        |       |
//! |      | [Binoculars] [ Pause ] |       | 240
//! +------+------------------------+-------+
//! ```

use c2_core::game::radar::{RadarKind, MYSTERY_PIXELS};
use c2_core::game::{HealthBar, Hunt, HEALTH_BAR_ALPHA, HEALTH_BAR_BACK};
use c2_core::CELL;
use c2_vfs::Vfs;

use crate::classic_end;
use crate::debrief::scene;
use crate::draw2d::{inside, Canvas, Rgba, WHITE};
use crate::gpu::{Gpu, Texture, BOTTOM_H, TOP_H, TOP_W};
use crate::hunt::Game;

mod debrief;
mod extras;
mod mission_hud;

const LEFT_W: f32 = 72.0;
const RIGHT_X: f32 = 248.0;
const MAP: [f32; 4] = [LEFT_W, 0.0, RIGHT_X - LEFT_W, 176.0];
const WPN_SLOT: f32 = 58.0;
const CALL_SLOT: f32 = 60.0;
/// Buttons under the map: (x, y, w, h).
const AMMO: [f32; 4] = [74.0, 212.0, 52.0, 24.0];
const BINOC: [f32; 4] = [130.0, 212.0, 60.0, 24.0];
const PAUSE: [f32; 4] = [194.0, 212.0, 52.0, 24.0];
const RED: Rgba = [230, 40, 30, 255];
/// Map pixels shown across the map panel when zoomed in (1 pixel = 4 cells).
const LOCAL_SPAN: f32 = 64.0;
/// With teleporting on, the map's zoom button (a tap elsewhere teleports).
const MAP_ZOOM: [f32; 4] = [MAP[0] + MAP[2] - 22.0, MAP[1] + MAP[3] - 22.0, 20.0, 20.0];
const YELLOW: Rgba = [250, 215, 40, 255];
/// With a teleport spot picked: go there.
const CONFIRM: [f32; 4] = [MAP[0] + 3.0, MAP[1] + 3.0, 72.0, 20.0];

/// The map's view: world units per map pixel's origin `(ox, oy)` (map
/// pixels, 4 cells each) and screen pixels per map pixel; zoomed in, it
/// follows the hunter.
fn map_view(game: &Game, local: bool) -> (f32, f32, f32) {
    let p = &game.hunt.player;
    let px = |v: f32| v / (4.0 * CELL);
    let span = if local { LOCAL_SPAN } else { 256.0 };
    let (ox, oy) = if local {
        let cl = |v: f32| (px(v) - span / 2.0).clamp(0.0, 256.0 - span);
        (cl(p.x), cl(p.z))
    } else {
        (0.0, 0.0)
    };
    (ox, oy, MAP[2] / span)
}

const GREEN: Rgba = [0, 176, 0, 255];
const GREY: Rgba = [150, 150, 150, 255];
const GOLD: Rgba = [240, 200, 70, 255];
const PANEL: Rgba = [24, 32, 24, 255];
const HILITE: Rgba = [60, 110, 60, 255];

/// What a tap on the bottom screen asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tap {
    Weapon(usize),
    /// Select this call (AI); calls if it was already selected.
    Call(i32),
    MapZoom,
    /// Put the teleport circle on this spot (world x, z), teleporting on.
    MapPoint(f32, f32),
    /// Teleport to the circle.
    TeleportConfirm,
    Binoculars,
    Pause,
    /// Use an extra ammo refill.
    Resupply,
    /// Multi ammo: load the other kind (lethal / tranquilizer).
    AmmoSwitch,
    /// Switch the gun's firing mode (semi / full auto).
    ModeSwitch,
    /// Advanced observer: fly or walk; stop or start time.
    Fly,
    TimeStop,
    /// DHC OS: the trophy room's leave button.
    LeaveRoom,
    /// DHC OS off: the death prompt's way to the main menu.
    MainMenu,
    /// A mission hunt: open the mission status screen.
    MissionHud,
    /// The mission status screen's Back.
    MissionBack,
}

pub struct Ui {
    c: Canvas,
    map: Option<Texture>,
    /// Carried weapons: (index, picture).
    weapons: Vec<(usize, Option<Texture>)>,
    /// Calls of the hunted animals: (call id = 10 + menu slot, icon).
    calls: Vec<(i32, Option<Texture>)>,
    pub map_local: bool,
    /// Settings: the mobile game's map look; teleporting by the map.
    map_mobile: bool,
    teleport: bool,
    /// The teleport spot picked (world x, z), waiting for Confirm.
    pub teleport_pick: Option<(f32, f32)>,
    /// The trophy room: area names (map n at n - 1) and weapon names, for
    /// the plaque.
    trophy_names: Option<(Vec<String>, Vec<String>)>,
    /// The phone's scope mask (`C2RS/SCOPE.TX`, the cook's
    /// `--phone-pictures scope`): its left half, drawn mirrored.
    scope: Option<Texture>,
    /// This frame's DHC OS screen, and its countdown to leaving.
    pub screen: Option<scene::Scene>,
    pub banner: Option<Vec<scene::Item>>,
    /// A mission hunt: the hunt screen or the mission status screen.
    pub mission_view: c2_core::game::HudView,
    /// The save notice's lower edge: above the hint bar when it shows.
    notice_bottom: f32,
}

/// Whether the phone's scope mask covers the view (the weapon model hidden
/// under it, as the PC's phone layout does).
pub fn masked(hunt: &Hunt) -> bool {
    hunt.weapons.optic_mode && hunt.scope_cross()
}

pub fn load(vfs: &Vfs, path: &str) -> Option<Texture> {
    Texture::new(&c2_formats::cooked::parse_texture(&vfs.read(path).ok()?).ok()?)
}

impl Ui {
    pub fn new(vfs: &Vfs, game: &Game) -> Self {
        let weapons = if game.hunt.opts.observer || game.setup.trophy() {
            Vec::new()
        } else {
            game.setup
                .carried()
                .into_iter()
                .map(|i| (i, load(vfs, &format!("C2RS/WPNPIC{i}.TX"))))
                .collect()
        };
        let calls = (10..128)
            .filter(|&ai| usize::try_from(ai).is_ok_and(|a| game.hunt.opts.targets.has(a)))
            .filter(|&ai| game.setup.callable(ai))
            .map(|ai| (ai, load(vfs, &format!("C2RS/CALL{ai}.TX"))))
            .collect();
        let trophy_names = game.setup.trophy().then(|| {
            let areas = (1..=16)
                .map(|n| crate::menu::title(vfs, &format!("AREA{n}.TXT"), format!("Area {n}")))
                .collect();
            let weapons = crate::rules::Rules::load(vfs)
                .map(|r| {
                    r.hunt(
                        "TROPHY",
                        c2_core::area::TimeOfDay::Day,
                        c2_formats::bits::Bits::NONE,
                    )
                    .res
                    .weapons
                    .iter()
                    .map(|w| w.name.clone().unwrap_or_default())
                    .collect()
                })
                .unwrap_or_default();
            (areas, weapons)
        });
        Self {
            c: Canvas::new(load(vfs, "C2RS/FONT.TX")),
            map: load(vfs, &format!("C2RS/{}/MAP.TX", game.setup.area)),
            weapons,
            calls,
            map_local: true,
            map_mobile: game.setup.map_mobile,
            teleport: game.hunt.can_teleport(),
            teleport_pick: None,
            trophy_names,
            scope: load(vfs, "C2RS/SCOPE.TX"),
            screen: None,
            banner: None,
            mission_view: Default::default(),
            notice_bottom: TOP_H as f32,
        }
    }

    /// What a tap at bottom-screen pixel (x, y) means.
    pub fn tap(&self, game: &Game, x: f32, y: f32) -> Option<Tap> {
        if game.setup.dhc_terminal && game.hunt.opts.trophy && scene::leave_room(x, y) {
            return Some(Tap::LeaveRoom);
        }
        if !game.setup.dhc_terminal && classic_end::menu_tap(&game.hunt, x, y) {
            return Some(Tap::MainMenu);
        }
        if self.screen.is_none() {
            if let Some(t) = mission_hud::tap(self.mission_view, &game.hunt, x, y) {
                return t;
            }
        }
        if let Some(t) = extras::tap(&game.hunt, x, y) {
            return Some(t);
        }
        if x < LEFT_W {
            let i = (y / self.wpn_slot()) as usize;
            return self.weapons.get(i).map(|w| Tap::Weapon(w.0));
        }
        if x >= RIGHT_X {
            let i = (y / CALL_SLOT) as usize;
            return self.calls.get(i).map(|c| Tap::Call(c.0));
        }
        if inside(MAP, x, y) {
            if self.teleport_pick.is_some() && inside(CONFIRM, x, y) {
                return Some(Tap::TeleportConfirm);
            }
            if self.teleport && !inside(MAP_ZOOM, x, y) {
                let (ox, oy, k) = map_view(game, self.map_local);
                let w = |s: f32, o: f32, m: f32| (o + (s - m) / k) * 4.0 * CELL;
                return Some(Tap::MapPoint(w(x, ox, MAP[0]), w(y, oy, MAP[1])));
            }
            return Some(Tap::MapZoom);
        }
        let [ammo, binoc, pause] = extras::buttons(&game.hunt);
        if inside(ammo, x, y) {
            return Some(Tap::Resupply);
        }
        if inside(binoc, x, y) {
            return Some(Tap::Binoculars);
        }
        if inside(pause, x, y) {
            return Some(Tap::Pause);
        }
        None
    }

    /// Height of a weapon card: 58, less when more than four are carried.
    fn wpn_slot(&self) -> f32 {
        WPN_SLOT.min(BOTTOM_H as f32 / self.weapons.len().max(1) as f32)
    }

    /// The save notice, over both screens' drawing: call last.
    pub fn draw_save_notice(&mut self, gpu: &mut Gpu) {
        crate::save_notice::draw(&mut self.c, gpu, self.notice_bottom);
    }

    /// Call once per frame before drawing.
    pub fn new_frame(&mut self) {
        self.c.new_frame();
    }

    /// The bottom screen for this frame.
    pub fn draw_bottom(&mut self, gpu: &mut Gpu, game: &Game, message: Option<&str>) {
        let h = &game.hunt;
        gpu.begin_2d(Some([0, 0, 0]));
        if let Some(s) = self.screen.take() {
            self.draw_items(gpu, &s.bottom);
            self.screen = Some(s);
            return;
        }
        if h.opts.trophy {
            self.draw_trophy(gpu, game, message);
            return;
        }
        if self.mission_view.now(h.mission_hud_shown()) == c2_core::game::HudView::Status {
            mission_hud::draw(&mut self.c, gpu, h);
            return;
        }
        let c = &mut self.c;

        // Panels and highlights.
        c.rect([0.0, 0.0, LEFT_W, BOTTOM_H as f32], PANEL);
        c.rect([RIGHT_X, 0.0, 320.0 - RIGHT_X, BOTTOM_H as f32], PANEL);
        let w = &h.weapons;
        let drawn = w.pose().is_some();
        let slot = WPN_SLOT.min(BOTTOM_H as f32 / self.weapons.len().max(1) as f32);
        for (k, (i, _)) in self.weapons.iter().enumerate() {
            if *i == w.current && drawn {
                c.rect(
                    [2.0, k as f32 * slot + 1.0, LEFT_W - 4.0, slot - 2.0],
                    HILITE,
                );
            }
        }
        for (k, (ai, _)) in self.calls.iter().enumerate() {
            if *ai == h.target_call {
                let r = [
                    RIGHT_X + 2.0,
                    k as f32 * CALL_SLOT + 1.0,
                    320.0 - RIGHT_X - 4.0,
                    CALL_SLOT - 2.0,
                ];
                c.rect(r, HILITE);
            }
        }
        let [ammo, binoc, pause] = extras::buttons(h);
        for (r, on) in [(ammo, false), (binoc, h.bin_mode), (pause, h.paused)] {
            c.rect(r, if on { HILITE } else { PANEL });
        }
        extras::panels(c, h);
        c.flush(gpu);

        // Weapon pictures, names and shots left; with more than four
        // weapons, smaller pictures and no names (the name's line goes to
        // the picture: six weapons, 27 px high instead of 19).
        let named = slot >= WPN_SLOT;
        let pic_h = (slot - if named { 21.0 } else { 13.0 }).min(37.0);
        let pic_w = pic_h * 64.0 / 37.0;
        for (k, (i, t)) in self.weapons.iter().enumerate() {
            let y = k as f32 * slot;
            if let Some(t) = t {
                c.image(
                    gpu,
                    t,
                    [(LEFT_W - pic_w) / 2.0, y + 3.0, pic_w, pic_h],
                    [0.0, 0.0, 1.0, 37.0 / 64.0],
                    WHITE,
                );
            }
            let y = y + pic_h - 37.0;
            if named {
                let name: String = w
                    .info
                    .get(*i)
                    .map_or("?", |x| x.name.as_str())
                    .chars()
                    .take(9)
                    .collect();
                c.text(gpu, 4.0, y + 41.0, 1.0, WHITE, &name);
            }
            let y = if named { y } else { y - 8.0 };
            let col = if *i == w.current && drawn {
                WHITE
            } else {
                GREY
            };
            c.text(gpu, 4.0, y + 49.0, 1.0, col, &extras::count(h, *i));
        }

        // Call icons.
        for (k, (_, t)) in self.calls.iter().enumerate() {
            if let Some(t) = t {
                let y = k as f32 * CALL_SLOT;
                c.image(
                    gpu,
                    t,
                    [RIGHT_X + 4.0, y + 4.0, 64.0, 52.0],
                    [0.0, 0.0, 1.0, 52.0 / 64.0],
                    WHITE,
                );
            }
        }

        draw_map(
            c,
            gpu,
            game,
            self.map.as_ref(),
            self.map_local,
            self.map_mobile,
        );
        if self.teleport {
            c.rect(MAP_ZOOM, PANEL);
            c.flush(gpu);
            let z = if self.map_local { "-" } else { "+" };
            c.text_c(gpu, MAP_ZOOM[0] + 10.0, MAP_ZOOM[1] + 6.0, 1.0, WHITE, z);
            // The spot picked: a circle, and Confirm.
            if let Some((wx, wz)) = self.teleport_pick {
                let (ox, oy, k) = map_view(game, self.map_local);
                let s = |w: f32, o: f32, m: f32| m + (w / (4.0 * CELL) - o) * k;
                let (sx, sy) = (s(wx, ox, MAP[0]), s(wz, oy, MAP[1]));
                for i in 0..24 {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    let (x, y) = (sx + a.cos() * 6.0, sy + a.sin() * 6.0);
                    if inside(MAP, x, y) {
                        c.rect([x - 1.0, y - 1.0, 2.0, 2.0], YELLOW);
                    }
                }
                c.rect(CONFIRM, HILITE);
                c.flush(gpu);
                c.text_c(
                    gpu,
                    CONFIRM[0] + CONFIRM[2] / 2.0,
                    CONFIRM[1] + 6.0,
                    1.0,
                    WHITE,
                    "Confirm",
                );
            }
            let t = &game.hunt.teleport;
            let status = match (t.pending, t.cooldown, self.teleport_pick) {
                (Some((_, ms)), _, _) => format!("Teleport in {}s", (ms + 999) / 1000),
                (None, ms, _) if ms > 0 => format!("Teleport: {}s", (ms + 999) / 1000),
                (None, _, Some(_)) => "Confirm, or tap elsewhere".into(),
                _ => "Tap the map: teleport".into(),
            };
            c.text(
                gpu,
                MAP[0] + 3.0,
                MAP[1] + MAP[3] - 10.0,
                1.0,
                YELLOW,
                &status,
            );
        }

        // Status under the map.
        let cx = MAP[0] + MAP[2] / 2.0;
        let prompt = classic_end::status(h).filter(|_| !game.setup.dhc_terminal);
        let state = if let Some(prompt) = prompt {
            prompt.to_string()
        } else if h.death.is_some() {
            "You are dead...".to_string()
        } else if h.player.underwater {
            "Underwater".to_string()
        } else if game.run {
            "Running".to_string()
        } else if let Some(s) = &h.survival {
            match s.wave {
                0 => format!("Get ready  Kills: {}", h.kills.len()),
                n => format!("Wave {n}  Kills: {}", h.kills.len()),
            }
        } else {
            format!("Bagged: {}", h.successes)
        };
        c.text_c(gpu, cx, 180.0, 1.0, WHITE, &state);
        let slim = extras::slim(h);
        if let Some(m) = message {
            // Beside the ammo switch when there is one.
            let (mx, n) = if slim { (189.0, 14) } else { (cx, 22) };
            let m: String = m.chars().take(n).collect();
            c.text_c(gpu, mx, 194.0, 1.0, GREEN, &m);
        }
        let left = game.resupplies;
        let col = if left > 0 { WHITE } else { GREY };
        let ammo_x = if slim { 0.0 } else { -4.0 };
        c.text_c(
            gpu,
            ammo[0] + ammo[2] / 2.0 + ammo_x,
            ammo[1] + 8.0,
            1.0,
            col,
            "Ammo",
        );
        if left > 0 {
            // The refills left, as a red badge.
            c.disc(ammo[0] + ammo[2] - 6.0, ammo[1] + 4.0, 7.0, RED);
            c.flush(gpu);
            c.text_c(
                gpu,
                ammo[0] + ammo[2] - 6.0,
                ammo[1],
                1.0,
                WHITE,
                &left.to_string(),
            );
        }
        let (bt, pt) = if slim {
            ("Bino", "Wait")
        } else {
            ("Binocs", "Pause")
        };
        c.text_c(
            gpu,
            binoc[0] + binoc[2] / 2.0,
            binoc[1] + 8.0,
            1.0,
            WHITE,
            bt,
        );
        c.text_c(
            gpu,
            pause[0] + pause[2] / 2.0,
            pause[1] + 8.0,
            1.0,
            WHITE,
            pt,
        );
        extras::labels(c, gpu, h);
        mission_hud::button(c, gpu, h);
    }

    /// Overlays on the top screen, after the world. `debug` (fps, memory)
    /// shows while paused.
    /// `kill`: the last kill's species name and points, shown for a while
    /// in the bottom right.
    /// The trophy room's bottom screen: the plaque of the trophy in front
    /// (in place of the map), its buttons, and a question waiting.
    fn draw_trophy(&mut self, gpu: &mut Gpu, game: &Game, message: Option<&str>) {
        let h = &game.hunt;
        let c = &mut self.c;
        c.rect([0.0, 0.0, 320.0, BOTTOM_H as f32], PANEL);
        c.flush(gpu);
        c.text_c(gpu, 160.0, 8.0, 1.0, GOLD, "Trophy room");
        let body = h
            .trophy_body
            .and_then(|s| h.room.bodies.get(s))
            .filter(|b| b.ctype != 0);
        let mut y = 28.0;
        let mut line = |c: &mut Canvas, t: &str, col: Rgba| {
            c.text(gpu, 12.0, y, 1.0, col, t);
            y += 14.0;
        };
        match body {
            Some(b) => {
                let sp = h.herd.species.get(b.ctype.max(0) as usize).map(|s| &s.info);
                let name = sp.map_or_else(String::new, |i| i.name.clone());
                let (mass, len) = sp.map_or((0.0, 0.0), |i| (i.mass, i.length));
                let us = h.room.options.sys != 0;
                let sc = b.scale;
                let (weight, length, range) = if us {
                    (
                        format!("{:.2} t", mass * sc * sc / 0.907),
                        format!("{:.2} ft", len * sc / 0.3),
                        format!("{:.0} ft", b.range / 0.3),
                    )
                } else {
                    (
                        format!("{:.2} T", mass * sc * sc),
                        format!("{:.2} m", len * sc),
                        format!("{:.0} m", b.range),
                    )
                };
                let (areas, weapons) = self.trophy_names.clone().unwrap_or_default();
                let area = usize::try_from(b.area() - 1)
                    .ok()
                    .and_then(|i| areas.get(i).cloned())
                    .unwrap_or_else(|| "-".into());
                let weapon = weapons
                    .get(b.weapon.max(0) as usize)
                    .cloned()
                    .unwrap_or_default();
                let (d, m, yr) = (b.date & 255, (b.date >> 10) & 255, b.date >> 20);
                line(c, &name, WHITE);
                if b.locked() {
                    line(c, "Locked", GOLD);
                }
                line(c, &format!("Weight {weight}   Length {length}"), GREY);
                line(c, &format!("Weapon {weapon}"), GREY);
                line(c, &format!("Range {range}   Score {}", b.score), GREY);
                line(c, &format!("Area {area}"), GREY);
                if b.date != 0 {
                    line(c, &format!("Date {d}.{m}.{yr}"), GREY);
                }
            }
            None => line(c, "Walk up to a trophy to read it.", GREY),
        }
        let (prompt, col) = match game.ask {
            Some(crate::hunt::TrophyAsk::Remove) => ("Remove this trophy?  A yes, B no", GOLD),
            Some(crate::hunt::TrophyAsk::Lock) if body.is_some_and(|b| b.locked()) => {
                ("Unlock this trophy?  A yes, B no", GOLD)
            }
            Some(crate::hunt::TrophyAsk::Lock) => ("Lock it (no removing)?  A / B", GOLD),
            None if body.is_some() => ("L/R move  Down remove  Right lock", WHITE),
            None => ("", WHITE),
        };
        c.text_c(gpu, 160.0, 176.0, 1.0, col, prompt);
        if let Some(m) = message {
            let m: String = m.chars().take(38).collect();
            c.text_c(gpu, 160.0, 192.0, 1.0, GREEN, &m);
        }
        if game.setup.dhc_terminal {
            self.draw_leave_room(gpu);
            return;
        }
        let leave = if h.exit_prompt {
            "Leave? A yes, B no"
        } else {
            "START: leave"
        };
        c.text_c(gpu, 160.0, 220.0, 1.0, GREY, leave);
    }

    pub fn draw_top(
        &mut self,
        gpu: &mut Gpu,
        game: &Game,
        hunt: &Hunt,
        debug: &str,
        kill: Option<(&str, i32)>,
        scope: Option<([f32; 3], f32)>,
    ) {
        gpu.begin_2d(None);
        self.notice_bottom = TOP_H as f32;
        // A DHC OS screen leaves out the notices under it.
        let open = self.screen.is_some();
        let kill = kill.filter(|_| !open);
        let c = &mut self.c;
        let cx = TOP_W as f32 / 2.0;
        // A teleport under way: its countdown.
        if let Some((_, ms)) = hunt.teleport.pending.filter(|_| !open) {
            let t = format!("Teleporting in {}", (ms + 999) / 1000);
            c.text_c(gpu, cx, 40.0, 2.0, YELLOW, &t);
        }
        // The phone's scope: the mask as tall as the screen, black beyond,
        // its own cross-hairs in the middle.
        if let Some(t) = self.scope.as_ref().filter(|_| masked(hunt)) {
            // `c2_mods::mobile::SCOPE_W` x `SCOPE_H`.
            let (hw, h) = (180.0, 240.0);
            let (u, v) = (hw / 256.0, h / 256.0);
            c.image(gpu, t, [cx - hw, 0.0, hw, h], [0.0, 0.0, u, v], WHITE);
            c.image(gpu, t, [cx, 0.0, hw, h], [u, 0.0, 0.0, v], WHITE);
            let side = (cx - hw).max(0.0);
            c.rect([0.0, 0.0, side, h], [0, 0, 0, 255]);
            c.rect([cx + hw, 0.0, side, h], [0, 0, 0, 255]);
            c.flush(gpu);
        } else if let Some((p, fovy)) = scope.filter(|_| hunt.scope_cross()) {
            // Scope cross-hairs at the view model's aim point
            // (`DrawOpticCross`), projected like the world (camera space,
            // vertical field `fovy`).
            let cy = TOP_H as f32 / 2.0;
            let f = 1.0 / (fovy / 2.0).tan();
            if p[2] < 0.0 {
                let sx = cx + p[0] / -p[2] * f / (cx / cy) * cx;
                let sy = cy - p[1] / -p[2] * f * cy;
                if (cx - sx).abs() <= cx && (cy - sy).abs() <= cy / 2.0 {
                    let w = TOP_W as f32 / 12.0;
                    let col = hunt.scope_cross_rgba();
                    c.rect([sx - w, sy, 2.0 * w, 1.0], col);
                    c.rect([sx, sy - w, 1.0, 2.0 * w], col);
                    c.flush(gpu);
                }
            }
        }
        if let Some((name, score)) = kill {
            let name: String = name.chars().take(18).collect();
            let w = 8.0 * name.len().max(10) as f32 + 16.0;
            let (x, y) = (TOP_W as f32 - w - 6.0, 240.0 - 42.0);
            c.rect([x, y, w, 36.0], [0, 0, 0, 200]);
            c.flush(gpu);
            c.text(gpu, x + 8.0, y + 6.0, 1.0, WHITE, &name);
            c.text(
                gpu,
                x + 8.0,
                y + 20.0,
                1.0,
                [240, 200, 70, 255],
                &format!("+{score} pts"),
            );
        }
        if hunt.paused {
            if !open {
                c.text_c(gpu, cx, 104.0, 2.0, WHITE, "PAUSED");
                c.text_c(gpu, cx, 128.0, 1.0, WHITE, "SELECT to resume");
            }
            for (i, l) in debug.lines().enumerate() {
                c.text(gpu, 4.0, 4.0 + 10.0 * i as f32, 1.0, WHITE, l);
            }
        }
        if hunt.show_exit() && !game.setup.dhc_terminal {
            let [title, answers, restart] = classic_end::prompt_lines(hunt);
            c.text_c(gpu, cx, 104.0, 2.0, WHITE, title);
            c.text_c(gpu, cx, 128.0, 1.0, WHITE, answers);
            c.text_c(gpu, cx, 142.0, 1.0, WHITE, restart);
        }
        // The controls (the PC's hint bar), over the bottom of the view;
        // none over a notice, a question or the binoculars' readout.
        let life = hunt.life_info(&game.area).filter(|_| !open);
        if game.setup.hints
            && !open
            && kill.is_none()
            && life.is_none()
            && hunt.health > 0
            && !hunt.paused
            && !hunt.show_exit()
        {
            let lines = hints(game, hunt);
            let top = 240.0 - 6.0 - 12.0 * lines.len() as f32;
            self.notice_bottom = top - 4.0;
            c.rect(
                [0.0, top - 4.0, TOP_W as f32, 240.0 - top + 4.0],
                [0, 0, 0, 160],
            );
            c.flush(gpu);
            for (i, parts) in lines.iter().enumerate() {
                let w: usize = parts
                    .iter()
                    .map(|(b, a)| b.len() + a.len() + 3)
                    .sum::<usize>()
                    - 2;
                let mut x = cx - w as f32 * 4.0;
                for (b, a) in parts {
                    // The button gold, what it does white.
                    c.text(gpu, x, top + 12.0 * i as f32, 1.0, GOLD, b);
                    x += (b.len() + 1) as f32 * 8.0;
                    c.text(gpu, x, top + 12.0 * i as f32, 1.0, WHITE, a);
                    x += (a.len() + 2) as f32 * 8.0;
                }
            }
        }
        // Binoculars: what's in the cross-hairs (`Render_LifeInfo`).
        if let Some(li) = life {
            let x = cx + 8.0;
            let lines = [
                li.name.clone(),
                format!("Weight: {:.2}T", li.weight),
                format!("Distance: {}m", (li.distance * 3.0 / 64.0) as i32 / 3),
            ];
            for (i, l) in lines.iter().enumerate() {
                c.text(gpu, x, 160.0 + 10.0 * i as f32, 1.0, GREEN, l);
            }
        }
        // Last, over the scope's mask too, as the original draws it. Under
        // water as well: there is no breath bar here.
        if let Some(bar) = hunt.health_bar().filter(|_| !open) {
            draw_health_bar(c, bar);
        }
        c.flush(gpu);
        if let Some(banner) = self.banner.take() {
            self.draw_items(gpu, &banner);
        }
        if let Some(s) = self.screen.take() {
            self.draw_items(gpu, &s.top);
            self.screen = Some(s);
        }
    }
}

/// The health bar, top right of the top screen (`RenderHealthBar`).
fn draw_health_bar(c: &mut Canvas, bar: HealthBar) {
    let at = bar.rects(TOP_W as f32, TOP_H as f32);
    let colour = |[r, g, b]: [u8; 3]| [r, g, b, HEALTH_BAR_ALPHA];
    c.rect(at.back, colour(HEALTH_BAR_BACK));
    c.rect(at.fill, colour(bar.rgb()));
}

/// The hint bar's lines (button, action), each at most 50 characters (the
/// top screen's width).
fn hints(game: &Game, hunt: &Hunt) -> Vec<Vec<(&'static str, &'static str)>> {
    use crate::settings::CrouchKey;
    if hunt.opts.trophy {
        return vec![vec![("START", "Leave")]];
    }
    let mut first = Vec::new();
    if !hunt.weapons.info.is_empty() {
        first.extend([("R", "Fire"), ("Right", "Holster"), ("Down", "Next gun")]);
    }
    if hunt.survival.is_none() {
        first.push(("ZR", "Call"));
    }
    let mut second = match game.setup.crouch_key {
        CrouchKey::Zl => vec![("L", "Jump"), ("ZL", "Crouch")],
        CrouchKey::L => vec![("L", "Jump, hold: Crouch")],
        CrouchKey::DpadUp => vec![("L", "Jump"), ("Up", "Run/Crouch")],
    };
    second.extend([("Left", "Binoculars"), ("START", "Menu")]);
    vec![first, second]
        .into_iter()
        .filter(|l| !l.is_empty())
        .collect()
}

/// The area map (`DrawHMap`) with the view-range circle, the hunter and the
/// animals in range. Zoomed in, it follows the hunter.
fn draw_map(
    c: &mut Canvas,
    gpu: &mut Gpu,
    game: &Game,
    map: Option<&Texture>,
    local: bool,
    mobile: bool,
) {
    let h = &game.hunt;
    let p = &h.player;
    // World units per map pixel: 4 cells.
    let px = |v: f32| v / (4.0 * CELL);
    let span = if local { LOCAL_SPAN } else { 256.0 };
    let (ox, oy, k) = map_view(game, local);
    let to_screen = |mx: f32, my: f32| (MAP[0] + (mx - ox) * k, MAP[1] + (my - oy) * k);
    if let Some(t) = map {
        let uv = [
            ox / 256.0,
            oy / 256.0,
            (ox + span) / 256.0,
            (oy + span) / 256.0,
        ];
        c.image(gpu, t, MAP, uv, WHITE);
    }
    let (hx, hy) = to_screen(px(p.x), px(p.z));
    let r = px(h.opts.view_r as f32 * CELL) * k;
    if mobile {
        // The mobile game's: what the hunter sees as a yellow slice of the
        // view range circle (the top screen's 90 degrees), kept on the map.
        let half = std::f32::consts::FRAC_PI_4;
        let rim = |a: f32| {
            let (s, co) = (p.alpha + a).sin_cos();
            [
                (hx + s * r).clamp(MAP[0], MAP[0] + MAP[2]),
                (hy - co * r).clamp(MAP[1], MAP[1] + MAP[3]),
            ]
        };
        let fill = [YELLOW[0], YELLOW[1], YELLOW[2], 110];
        // Its rounded edge along the circle; the fan closes its rim, so the
        // centre as the last point adds nothing.
        let mut edge: Vec<[f32; 2]> = (0..=12)
            .map(|i| rim(-half + 2.0 * half * i as f32 / 12.0))
            .collect();
        edge.push([hx, hy]);
        c.fan([hx, hy], &edge, fill, fill);
    }
    let mut dot = |x: f32, y: f32, s: f32, col: Rgba| {
        if inside(MAP, x, y) {
            c.rect([x - s / 2.0, y - s / 2.0, s, s], col);
        }
    };
    // View range circle.
    // Yellow and a line in the mobile look, the original's green dots else.
    let (n, ring) = if mobile {
        (96, YELLOW)
    } else {
        (48, [0, 144, 0, 255])
    };
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        dot(hx + a.cos() * r, hy + a.sin() * r, 1.5, ring);
    }
    // Animals within view range, and with the radar everything it marks
    // (`Hunt::radar_dot`, shared with the other front ends): the hunted
    // ones green, authored marks in their colour (a "?" when `Mystery`),
    // other huntable ones (spawned anyway) blue, the rest pale; a tracker
    // hit in its colour.
    let range = h.opts.view_r as f32 * CELL;
    for ch in &h.herd.chars {
        let (dx, dz) = (ch.pos[0] - p.x, ch.pos[2] - p.z);
        let marked = h.radar_dot(ch, false);
        let in_range = dx * dx + dz * dz <= range * range;
        if let Some(d) = marked.filter(|d| d.kind == RadarKind::Tracked) {
            let (x, y) = to_screen(px(ch.pos[0]), px(ch.pos[2]));
            let rgb = d.rgb.unwrap_or_default();
            dot(x, y, 4.0, [rgb[0], rgb[1], rgb[2], 255]);
            continue;
        }
        if ch.health <= 0 || !(in_range || marked.is_some() && h.opts.radar) {
            continue;
        }
        let (x, y) = to_screen(px(ch.pos[0]), px(ch.pos[2]));
        let no_call = h
            .call_bit(ch)
            .is_some_and(|b| h.opts.no_call_bonus.has(b as usize));
        match marked {
            Some(d) if d.rgb.is_some() => {
                let rgb = d.rgb.unwrap_or_default();
                let col = [rgb[0], rgb[1], rgb[2], 255];
                if d.mystery {
                    for (gx, gy) in MYSTERY_PIXELS {
                        dot(x + gx as f32 * 1.5, y + gy as f32 * 1.5, 1.5, col);
                    }
                } else {
                    dot(x, y, 4.0, col);
                }
            }
            Some(d) if d.kind == RadarKind::Picked && no_call => {
                // An even ring (2 px) reads as one marker, not two dots.
                dot(x, y, 8.0, [250, 200, 60, 255]);
                dot(x, y, 4.0, [60, 140, 255, 255]);
            }
            Some(d) if d.kind == RadarKind::Picked => dot(x, y, 4.0, [0, 248, 0, 255]),
            Some(_) => dot(x, y, 4.0, [60, 140, 255, 255]),
            None => dot(x, y, 3.0, [190, 190, 120, 255]),
        }
    }
    // The hunter, with a tick showing where he looks (the mobile look: a
    // yellow dot, its cone above, and a yellow frame).
    if mobile {
        dot(hx, hy, 4.0, YELLOW);
        let [x, y, w, hh] = MAP;
        for r in [
            [x, y, w, 2.0],
            [x, y + hh - 2.0, w, 2.0],
            [x, y, 2.0, hh],
            [x + w - 2.0, y, 2.0, hh],
        ] {
            c.rect(r, YELLOW);
        }
    } else {
        dot(hx, hy, 4.0, [248, 0, 0, 255]);
        let (s, co) = p.alpha.sin_cos();
        for i in 1..4 {
            let d = i as f32 * 2.5;
            dot(hx + s * d, hy - co * d, 2.0, [248, 80, 80, 255]);
        }
    }
    c.flush(gpu);
}
