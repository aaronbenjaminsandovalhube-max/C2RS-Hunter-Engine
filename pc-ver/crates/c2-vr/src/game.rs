//! The game in the headset: the menu, then where it leads.
//!
//! The menu (`menus`, on the `panel`) stands in the first area's abandoned
//! military camp (the satellite dish's base), in front of wherever the
//! player faces when it shows; walking is off there. From it:
//!
//! - HUNT, the setup, then the hunt: the chosen area at the chosen time,
//!   from one of its landing spots, among the chosen animals (`hunt`; an
//!   observer's ignore you), with the weapons picked held in the hand
//!   (`held`).
//! - TROPHY: the trophy room (empty: trophies aren't drawn yet).
//! - QUIT.
//!
//! Away from the menu, + or - returns to it, as does dying (after the
//! original's 12 s; with the death animation locked off, the view goes black
//! and the menu comes at once). - in the menu quits. The right stick click
//! recentres (`xr`: standing height from the head; here the menu in front
//! again).

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Result};
use ash::vk;
use c2_core::CELL;
use c2_formats::rules::Rules;
use glam::Vec3;

use crate::canvas::Canvas;
use crate::gpu::Gpu;
use crate::health_bar::HealthHud;
use crate::held::{self, Holster, Place};
use crate::hunt::{HuntWorld, Roster};
use crate::menus::{Action, Launch, Menus};
use crate::panel::{self, Panel, Placement};
use crate::scene::{Buzz, Frame, MakeScene, Next, Scene};
use crate::terrain::{self, TerrainScene};

/// Where the menu stands: AREA1's camp, south of the bunker, looking north
/// to it and the dish (cells; heading 0 looks to -z).
const CAMP: (f32, f32, f32) = (645.5, 302.7, 0.0);
/// The trophy room's start (`c2-pc hunt_view.rs`: `Player::new(area, (76,
/// 70))`).
const TROPHY_START: (f32, f32, f32) = (76.5, 70.5, 0.0);

/// The game's folders.
#[derive(Clone, Debug)]
pub struct Game {
    /// `HUNTDAT` folders, the base's last (overlays, latest first, before
    /// it): a file is taken from the first that has it.
    pub huntdat: Vec<PathBuf>,
    /// Bounded fleeing (`--bounded-flee`; off: the original's).
    pub bounded_flee: bool,
    /// The gun goes in the left hand (`--left-handed`).
    pub left_handed: bool,
    /// The instance's locks on blood and the death animation
    /// ([`crate::rules`]).
    pub locks: Rules,
}

impl Game {
    /// The game at `base` with `overlays` laid over it (latest last).
    pub fn new(base: &Path, overlays: &[PathBuf]) -> Result<Self> {
        let huntdat = overlays
            .iter()
            .rev()
            .chain(std::iter::once(&base.to_path_buf()))
            .filter_map(|d| panel::find_ci(d, "HUNTDAT"))
            .collect::<Vec<_>>();
        if huntdat.is_empty() {
            return Err(anyhow!("{}: no HUNTDAT folder", base.display()));
        }
        Ok(Self {
            huntdat,
            bounded_flee: false,
            left_handed: false,
            locks: Rules::default(),
        })
    }

    fn area(&self, name: &str) -> Result<PathBuf> {
        self.huntdat
            .iter()
            .find_map(|h| panel::find_ci(&panel::find_ci(h, "AREAS")?, name))
            .ok_or_else(|| anyhow!("no HUNTDAT/AREAS/{name}"))
    }
}

fn clock_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.subsec_nanos() | 1)
}

/// The menu at the camp.
pub fn menu(game: Game) -> Result<MakeScene> {
    let map = game.area("AREA1.MAP")?;
    let area = terrain::load(&map)?;
    let sun = crate::sky::load_sun(&map, area.time);
    let menus = Menus::load(&game.huntdat)?;
    Ok(Box::new(move |gpu, format| {
        let mut terrain = TerrainScene::new(gpu, format, area, sun)?;
        terrain.walking = false;
        let panel = match Panel::new(gpu, terrain.render_pass()) {
            Ok(p) => p,
            Err(e) => {
                terrain.destroy(gpu);
                return Err(e);
            }
        };
        let mut scene = GameScene::new(terrain, game, CAMP);
        scene.menu = Some(Menu {
            panel,
            menus,
            canvas: Canvas::default(),
        });
        Ok(Box::new(scene) as _)
    }))
}

/// The hunt `launch` asks for, from one of the area's landing spots.
fn hunt(game: Game, launch: Launch) -> Result<MakeScene> {
    let area = terrain::load_at(&launch.map, launch.time)?;
    let sun = crate::sky::load_sun(&launch.map, area.time);
    let roster = Roster::load(&game.huntdat, game.bounded_flee)?;
    let seed = clock_seed();
    let (lx, ly) = area
        .landings
        .get(seed as usize % area.landings.len().max(1))
        .copied()
        .unwrap_or((512, 512));
    println!(
        "Hunt: {} at {:?}{}",
        launch.map.display(),
        launch.time,
        if launch.observer { ", observer" } else { "" }
    );
    Ok(Box::new(move |gpu, format| {
        let mut terrain = TerrainScene::new(gpu, format, area, sun)?;
        // The characters' models and the guns'.
        if let Err(e) = terrain.add_animals(gpu, &roster.models()) {
            terrain.destroy(gpu);
            return Err(e);
        }
        let health = match HealthHud::new(gpu, terrain.render_pass()) {
            Ok(h) => h,
            Err(e) => {
                terrain.destroy(gpu);
                return Err(e);
            }
        };
        let start = (f32::from(lx) + 0.5, f32::from(ly) + 0.5, 0.0);
        let left_handed = game.left_handed;
        let mut scene = GameScene::new(terrain, game, start);
        scene.holster = Holster::new(left_handed);
        scene.health = Some(health);
        scene.roster = Some(roster);
        scene.launch = Some((launch, seed));
        Ok(Box::new(scene) as _)
    }))
}

/// The trophy room; leaving it is the menu again.
fn trophy_room(game: Game) -> Result<MakeScene> {
    let map = game.area("TROPHY.MAP")?;
    let area = terrain::load(&map)?;
    let sun = crate::sky::load_sun(&map, area.time);
    Ok(Box::new(move |gpu, format| {
        let terrain = TerrainScene::new(gpu, format, area, sun)?;
        Ok(Box::new(GameScene::new(terrain, game, TROPHY_START)) as _)
    }))
}

/// The menu's pieces (the camp's scene only).
struct Menu {
    panel: Panel,
    menus: Menus,
    canvas: Canvas,
}

pub struct GameScene {
    terrain: TerrainScene,
    menu: Option<Menu>,
    /// The hunt's health bar (the hunt's scene only).
    health: Option<HealthHud>,
    game: Game,
    /// Cells and heading the head is put at.
    start: (f32, f32, f32),
    /// Where the panel stands; `None`: put it in front on the next frame
    /// (and the head at `start`).
    placed: Option<Placement>,
    /// The game's characters, and the hunt among them.
    roster: Option<Roster>,
    world: Option<HuntWorld>,
    /// The hunt to start once the head is placed (and its seed).
    launch: Option<(Launch, u32)>,
    /// The hands holding the gun (the hunt's scene).
    holster: Holster,
    next: Option<Next>,
}

impl GameScene {
    fn new(terrain: TerrainScene, game: Game, start: (f32, f32, f32)) -> Self {
        Self {
            terrain,
            menu: None,
            health: None,
            game,
            start,
            placed: None,
            roster: None,
            world: None,
            launch: None,
            holster: Holster::default(),
            next: None,
        }
    }

    /// Back to the menu.
    fn leave(&mut self) {
        let make = menu(self.game.clone());
        self.load("menu", make);
    }

    /// Loads `make` (or says why not and stays).
    fn load(&mut self, what: &str, make: Result<MakeScene>) {
        self.next = Some(match make {
            Ok(m) => Next::Load(m),
            Err(e) => {
                println!("The {what} didn't load: {e:#}");
                Next::Stay
            }
        });
    }
}

impl Scene for GameScene {
    fn render_pass(&self) -> vk::RenderPass {
        self.terrain.render_pass()
    }

    fn eye_targets(&mut self, gpu: &Gpu, extent: vk::Extent2D) -> Result<[Vec<vk::ImageView>; 2]> {
        self.terrain.eye_targets(gpu, extent)
    }

    fn record(&mut self, gpu: &Gpu, f: &Frame) -> Result<()> {
        if self.menu.is_some() && f.input.recenter {
            self.placed = None;
        }
        if self.placed.is_none() {
            let (x, z, heading) = self.start;
            self.terrain.place_head(f, x * CELL, z * CELL, heading);
            self.placed = Some(Placement::facing(f.head(), f.eyes[0].rot * Vec3::NEG_Z));
        }
        let place = self
            .placed
            .unwrap_or_else(|| Placement::facing(f.head(), Vec3::NEG_Z));
        match self.menu.as_mut() {
            Some(m) => match m.menus.update(&f.input, |r| place.pick(r)) {
                Action::None => {}
                Action::Hunt(l) => {
                    let make = hunt(self.game.clone(), l);
                    self.load("hunt", make);
                }
                Action::Trophy => {
                    let make = trophy_room(self.game.clone());
                    self.load("trophy room", make);
                }
                Action::Quit => self.next = Some(Next::Quit),
            },
            None => {
                let died = self.world.as_ref().and_then(|w| w.hunt.outcome()).is_some();
                if died {
                    println!("You died: back to the menu.");
                }
                if died || f.input.back || f.input.pad.pressed(c2_pad::Action::Pause) {
                    self.leave();
                }
            }
        }
        self.terrain.move_player(f);
        let (head, heading) = self.terrain.head(f);
        if let (Some((l, seed)), Some(r)) = (self.launch.take(), &self.roster) {
            self.world = Some(HuntWorld::new(
                self.terrain.area(),
                r,
                head.x,
                head.z,
                seed,
                l.targets,
                l.observer,
                &self.game.locks,
                l.weapons,
            ));
        }
        let posed = match (&mut self.world, &self.roster) {
            (Some(w), Some(r)) => {
                let (ask, pose) = self.holster.read(f);
                let weapons = &mut w.hunt.weapons;
                if ask.next && weapons.state == c2_core::game::WeaponState::Hidden {
                    if let Some(n) = held::next_carried(weapons) {
                        (weapons.current, weapons.target) = (n, n);
                    }
                }
                let k = weapons.current;
                let gun = r
                    .guns
                    .get(k)
                    .and_then(Option::as_ref)
                    .filter(|g| g.holdable() && weapons.carried(k));
                let place = gun.map(|g| Place {
                    pos: self.terrain.world(pose.pos, f.floor),
                    rot: self.terrain.yaw_rot() * pose.rot,
                    scale: r.gun_scales.get(k).copied().unwrap_or(1.0) * terrain::UNITS_PER_M,
                    grip: g.grip.unwrap_or(Vec3::ZERO),
                });
                let mut input = held::input(ask, weapons);
                input.aim = gun.zip(place).map(|(g, p)| p.aim(g));
                w.step(self.terrain.area(), r, head, heading, f.dt, input);
                self.holster.after(w.hunt.shots_made);
                let mut posed = w.posed(r, head, self.terrain.view_range());
                if ask.out {
                    posed.extend(place.and_then(|p| r.posed_gun(k, &p)));
                }
                posed
            }
            _ => Vec::new(),
        };
        // Dead with the death animation off: black at once, then the menu.
        if self.world.as_ref().is_some_and(HuntWorld::blacked_out) {
            if self.next.is_none() {
                println!("You died: back to the menu.");
                self.leave();
            }
            self.terrain.draw_black(gpu, f);
            return Ok(());
        }
        match &mut self.menu {
            Some(m) => {
                if m.menus.take_dirty() {
                    m.menus.compose(&mut m.canvas);
                    m.panel.upload(gpu, f.cmd, f.slot, &m.canvas);
                }
                let model = {
                    let t = &self.terrain;
                    place.model(|p| t.world(p, f.floor))
                };
                let pointer = m.menus.pointer();
                let panel = &m.panel;
                let mut overlay = |gpu: &Gpu, cmd, _eye, view_proj: glam::Mat4| {
                    panel.draw(gpu, cmd, view_proj * model, pointer);
                };
                self.terrain.draw(gpu, f, &posed, Some(&mut overlay))
            }
            None => {
                let bar = self.world.as_ref().and_then(|w| w.hunt.health_bar());
                let t = &self.terrain;
                let placed = self
                    .health
                    .as_mut()
                    .and_then(|h| h.place(bar, f.head(), f.eyes[0].rot, |p| t.world(p, f.floor)));
                match (&self.health, placed) {
                    (Some(h), Some(placed)) => {
                        let mut overlay = |gpu: &Gpu, cmd, _eye, view_proj: glam::Mat4| {
                            h.draw(gpu, cmd, view_proj, &placed);
                        };
                        self.terrain.draw(gpu, f, &posed, Some(&mut overlay))
                    }
                    _ => self.terrain.draw(gpu, f, &posed, None),
                }
            }
        }
    }

    fn destroy(&mut self, gpu: &Gpu) {
        if let Some(m) = self.menu.as_mut() {
            m.panel.destroy(gpu);
        }
        if let Some(h) = self.health.as_mut() {
            h.destroy(gpu);
        }
        self.terrain.destroy(gpu);
    }

    fn handles_back(&self) -> bool {
        self.menu.is_none()
    }

    fn haptics(&mut self) -> [Option<Buzz>; 2] {
        self.holster.take_buzz()
    }

    fn next(&mut self) -> Next {
        self.next.take().unwrap_or(Next::Stay)
    }
}
