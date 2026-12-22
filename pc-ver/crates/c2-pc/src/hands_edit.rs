//! `c2-pc hands <GAME_DIR|HUNTDAT|dir|file.car>`: the weapon hands editor.
//! Each weapon model is shown with the parts gun-only views hide (the DHC
//! OS armoury file, guns held in VR) tinted red; a click on a mesh piece
//! hides or shows it. Every change is saved at once to the player's own
//! rules file ([`user_path`]), whose entry for a model replaces the game's
//! `_HANDS.TXT` rules for it (`c2_formats::hands`), and the model's rules
//! are printed for a mod's `_HANDS.TXT`.

use std::path::{Path, PathBuf};

use anyhow::Result;
use c2_core::hands::{pieces, toggle_piece, HandMask, Source};
use c2_core::model::{car_anim_duration_ms, pose_car, PreparedModel};
use c2_formats::car::Car;
use c2_formats::hands::{Hands, Model, Rule, USER_FILE};
use glam::{Mat4, Vec3};
use winit::keyboard::KeyCode;

use crate::camera::{projection, OrbitCam};
use crate::gpu::Gpu;
use crate::input::Input;
use crate::render::{FrameParams, Globals, GpuModel, Instance, ModelRenderer};
use crate::scene::Scene;

/// The player's weapon hand rules (in the user data folder).
pub(crate) fn user_path() -> PathBuf {
    crate::save::data_dir().join(USER_FILE)
}

/// The player's rules (none: no file, or unreadable).
pub(crate) fn read_user() -> Hands {
    std::fs::read(user_path())
        .map(|b| Hands::parse(&b))
        .unwrap_or_default()
}

/// The `_HANDS.TXT` beside `path` (a game folder, its `HUNTDAT`, a folder or
/// file in it): the first found going up at most three folders.
fn game_rules(path: &Path) -> Hands {
    let name = c2_formats::hands::PATH;
    let short = name.trim_start_matches("HUNTDAT/");
    path.ancestors()
        .filter(|d| d.is_dir())
        .take(4)
        .find_map(|d| {
            crate::area_view::find_file(d, short).or_else(|| crate::area_view::find_file(d, name))
        })
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| Hands::parse(&b))
        .unwrap_or_default()
}

/// The `.CAR` files at `path`: its `WEAPONS` folder's when it has one.
pub fn list_weapons(path: &Path) -> Result<Vec<PathBuf>> {
    let dir = [path.to_path_buf(), path.join("HUNTDAT")]
        .iter()
        .find_map(|d| crate::area_view::find_file(d, "WEAPONS"))
        .unwrap_or_else(|| path.to_path_buf());
    let files: Vec<PathBuf> = crate::model_view::list_models(&dir)?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("car")))
        .collect();
    anyhow::ensure!(!files.is_empty(), "no .CAR files under {}", dir.display());
    Ok(files)
}

/// Texture layers: the model's own, the hidden tint, the pointed-at tint.
const LAYERS: usize = 3;

fn tinted(rgba: &[u8], add: [f32; 3]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        for (c, a) in px.iter_mut().zip(add) {
            *c = (f32::from(*c) * 0.5 + a).min(255.0) as u8;
        }
    }
    out
}

struct Loaded {
    car: Car,
    /// `sha256:<hex>` of the file.
    id: String,
    /// The file, relative to the folder the editor was opened on.
    note: String,
    piece_of: Vec<u32>,
    /// The mesh face of each prepared face (faces with bad vertices drop).
    valid: Vec<usize>,
    base: PreparedModel,
    /// The rules in use: the player's for this model, else the game's.
    rules: Vec<Rule>,
    /// Whether the player's file has an entry for this model.
    own: bool,
    mask: HandMask,
    posed: Vec<[f32; 3]>,
    /// Shown, hidden and pointed-at faces.
    models: [GpuModel; LAYERS],
    renderer: ModelRenderer,
}

impl Loaded {
    fn read(gpu: &Gpu, globals: &Globals, path: &Path, root: &Path, game: &Hands) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let car = c2_formats::car::parse(&bytes)?;
        let id = c2_mods::recipe::sha256(&bytes);
        let note = path
            .strip_prefix(root)
            .ok()
            .filter(|p| !p.as_os_str().is_empty())
            .or(path.file_name().map(Path::new))
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let user = read_user();
        // An entry the instance's build marked outranks the player's file.
        let own = user.names(&id) && !game.from_instance(&id);
        let source = if own { &user } else { game };
        let rules: Vec<Rule> = source.rules_for(&id).copied().collect();
        let base = PreparedModel::from_mesh(&car.mesh);
        let n = car.mesh.vertices.len() as i64;
        let valid = (0..car.mesh.faces.len())
            .filter(|&k| {
                car.mesh.faces[k]
                    .v
                    .iter()
                    .all(|&i| (0..n).contains(&i64::from(i)))
            })
            .collect();
        let textures = [
            base.texture_rgba.clone(),
            tinted(&base.texture_rgba, [128.0, 0.0, 0.0]),
            tinted(&base.texture_rgba, [128.0, 112.0, 0.0]),
        ];
        let renderer =
            ModelRenderer::new(gpu, globals, &[&textures[0], &textures[1], &textures[2]]);
        let mask = HandMask::with_rules(&car.mesh, &rules);
        let none = PreparedModel {
            positions: Vec::new(),
            faces: Vec::new(),
            texture_rgba: Vec::new(),
        };
        let empty = || GpuModel::new(gpu, &none, Vec::new());
        Ok(Loaded {
            piece_of: pieces(&car.mesh),
            posed: base.positions.clone(),
            car,
            id,
            note,
            valid,
            base,
            rules,
            own,
            mask,
            models: [empty(), empty(), empty()],
            renderer,
        })
    }

    /// The models for the current mask, `hover` piece and `preview`
    /// (hidden faces left out).
    fn rebuild(&mut self, gpu: &Gpu, hover: Option<u32>, preview: bool) {
        let mut faces: [Vec<c2_core::model::PreparedFace>; LAYERS] = Default::default();
        for (j, &k) in self.valid.iter().enumerate() {
            let hidden = self.mask.hides(k);
            if preview && hidden {
                continue;
            }
            let layer = if hover.is_some() && self.piece_of.get(k).copied() == hover {
                2
            } else {
                usize::from(hidden)
            };
            if let Some(f) = self.base.faces.get(j) {
                faces[layer].push(*f);
            }
        }
        self.models = faces.map(|faces| {
            let m = GpuModel::new(
                gpu,
                &PreparedModel {
                    positions: self.base.positions.clone(),
                    faces,
                    texture_rgba: Vec::new(),
                },
                Vec::new(),
            );
            m.set_pose(gpu, &self.posed);
            m
        });
    }

    /// The piece under the ray `from` + t·`dir` (nearest face hit), leaving
    /// out hidden faces in the preview.
    fn pick(&self, from: Vec3, dir: Vec3, preview: bool) -> Option<u32> {
        let at = |i: i32| {
            usize::try_from(i)
                .ok()
                .and_then(|i| self.posed.get(i))
                .map(|p| Vec3::from(*p))
        };
        let mut best: Option<(f32, usize)> = None;
        for &k in &self.valid {
            if preview && self.mask.hides(k) {
                continue;
            }
            let f = &self.car.mesh.faces[k];
            let (Some(a), Some(b), Some(c)) = (at(f.v[0]), at(f.v[1]), at(f.v[2])) else {
                continue;
            };
            if let Some(t) = ray_triangle(from, dir, a, b, c) {
                if best.is_none_or(|(bt, _)| t < bt) {
                    best = Some((t, k));
                }
            }
        }
        best.and_then(|(_, k)| self.piece_of.get(k).copied())
    }

    /// Bones of piece `p`'s vertices, as `a-b` (lowest to highest).
    fn bones(&self, p: u32) -> String {
        let mesh = &self.car.mesh;
        let (lo, hi) = self
            .valid
            .iter()
            .filter(|&&k| self.piece_of.get(k) == Some(&p))
            .flat_map(|&k| mesh.faces[k].v)
            .filter_map(|v| usize::try_from(v).ok().and_then(|v| mesh.vertices.get(v)))
            .fold((i16::MAX, i16::MIN), |(lo, hi), v| {
                (lo.min(v.owner), hi.max(v.owner))
            });
        match (lo, hi) {
            (lo, hi) if lo > hi => String::new(),
            (lo, hi) if lo == hi => format!("bone {lo}"),
            (lo, hi) => format!("bones {lo}-{hi}"),
        }
    }
}

/// Möller–Trumbore, both sides: the distance along `dir` to the triangle.
fn ray_triangle(from: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = from - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 0.0).then_some(t)
}

pub struct HandsEdit {
    root: PathBuf,
    files: Vec<PathBuf>,
    index: usize,
    game: Hands,
    loaded: Option<Loaded>,
    error: Option<String>,
    /// The last save's outcome.
    status: String,
    globals: Globals,
    cam: OrbitCam,
    anim: usize,
    time_ms: f32,
    paused: bool,
    /// Hidden faces left out, as gun-only views draw the model.
    preview: bool,
    hover: Option<u32>,
    /// Where the left button went down (a click picks if it stays put).
    press: Option<(f32, f32)>,
    screen: (u32, u32),
    /// Window pixels to click on the first frame (`--click`, scripted edits
    /// and screenshots).
    clicks: Vec<(f32, f32)>,
}

impl HandsEdit {
    pub fn new(gpu: &Gpu, root: PathBuf, files: Vec<PathBuf>, clicks: Vec<(f32, f32)>) -> Self {
        let game = game_rules(&root);
        let mut s = Self {
            root,
            files,
            index: 0,
            game,
            loaded: None,
            error: None,
            status: String::new(),
            globals: Globals::new(gpu),
            cam: OrbitCam {
                target: Vec3::ZERO,
                dist: 1000.0,
                yaw: 0.6,
                pitch: 0.3,
            },
            anim: 0,
            time_ms: 0.0,
            paused: true,
            preview: false,
            hover: None,
            press: None,
            screen: (1280, 720),
            clicks,
        };
        s.load(gpu);
        s
    }

    fn load(&mut self, gpu: &Gpu) {
        let path = &self.files[self.index];
        self.hover = None;
        self.status.clear();
        match Loaded::read(gpu, &self.globals, path, &self.root, &self.game) {
            Ok(mut l) => {
                if self.anim >= l.car.animations.len() {
                    self.anim = 0;
                }
                self.time_ms = 0.0;
                l.posed = self.pose(&l);
                let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                for p in &l.posed {
                    lo = lo.min(Vec3::from(*p));
                    hi = hi.max(Vec3::from(*p));
                }
                if lo.x <= hi.x {
                    self.cam.target = (lo + hi) * 0.5;
                    self.cam.dist = (hi - lo).length().max(50.0) * 0.9;
                }
                tracing::info!(
                    "{}: {} ({:?}, {} faces hidden)",
                    path.display(),
                    l.id,
                    l.mask.source,
                    l.mask.hidden_faces()
                );
                l.rebuild(gpu, None, self.preview);
                self.loaded = Some(l);
                self.error = None;
            }
            Err(e) => {
                tracing::warn!("{}: {e:#}", path.display());
                self.loaded = None;
                self.error = Some(format!("{e:#}"));
            }
        }
    }

    fn pose(&self, l: &Loaded) -> Vec<[f32; 3]> {
        l.car
            .animations
            .get(self.anim)
            .and_then(|a| {
                let d = car_anim_duration_ms(a).max(1) as f32;
                pose_car(a, l.car.mesh.vertices.len(), (self.time_ms % d) as u32)
            })
            .unwrap_or_else(|| l.base.positions.clone())
    }

    fn view_proj(&self) -> Mat4 {
        let aspect = self.screen.0.max(1) as f32 / self.screen.1.max(1) as f32;
        projection(aspect, self.cam.dist * 10.0 + 1000.0, 1.0) * self.cam.view()
    }

    /// The piece under window pixel `at`.
    fn pick(&self, at: (f32, f32)) -> Option<u32> {
        let l = self.loaded.as_ref()?;
        let (w, h) = (self.screen.0.max(1) as f32, self.screen.1.max(1) as f32);
        let (x, y) = (at.0 / w * 2.0 - 1.0, 1.0 - at.1 / h * 2.0);
        let inv = self.view_proj().inverse();
        let near = inv.project_point3(Vec3::new(x, y, 0.0));
        let far = inv.project_point3(Vec3::new(x, y, 1.0));
        l.pick(near, (far - near).normalize_or_zero(), self.preview)
    }

    /// Turns piece `p` over and saves.
    fn toggle(&mut self, gpu: &Gpu, p: u32) {
        let Some(l) = &mut self.loaded else { return };
        l.rules = toggle_piece(&l.car.mesh, &l.piece_of, &l.rules, p);
        l.own = true;
        self.save(gpu);
    }

    /// Back to the game's rules for this model (the player's entry goes).
    fn reset(&mut self, gpu: &Gpu) {
        let Some(l) = &mut self.loaded else { return };
        l.rules = self.game.rules_for(&l.id).copied().collect();
        l.own = false;
        self.save(gpu);
    }

    /// Writes the player's file with this model's rules (no entry when they
    /// are the game's), prints them, and redraws.
    fn save(&mut self, gpu: &Gpu) {
        let Some(l) = &mut self.loaded else { return };
        let sorted = |r: &[Rule]| {
            let mut r: Vec<String> = r.iter().map(|r| format!("{r:?}")).collect();
            r.sort();
            r.dedup();
            r
        };
        let game: Vec<Rule> = self.game.rules_for(&l.id).copied().collect();
        if sorted(&l.rules) == sorted(&game) {
            l.own = false;
        }
        let mut user = read_user();
        if l.own {
            user.set(&l.id, Some(&l.note), l.rules.clone());
        } else {
            user.remove(&l.id);
        }
        let path = user_path();
        let text = user.write(
            "Weapon hands: the parts of weapon models that gun-only views hide.\n\
             Written by `c2-pc hands`; an entry here replaces the game's\n\
             _HANDS.TXT rules for that model. Same form as _HANDS.TXT.",
        );
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, text));
        self.status = match written {
            Ok(()) if l.own => "saved".into(),
            Ok(()) => "the game's rules".into(),
            Err(e) => {
                tracing::warn!("{}: {e}", path.display());
                format!("NOT SAVED: {e}")
            }
        };
        let block = Hands {
            models: vec![Model {
                id: l.id.clone(),
                note: l.note.clone(),
                instance: false,
                rules: l.rules.clone(),
            }],
        };
        println!("{}", block.write("").trim_end());
        l.mask = HandMask::with_rules(&l.car.mesh, &l.rules);
        l.rebuild(gpu, self.hover, self.preview);
    }
}

impl Scene for HandsEdit {
    fn title(&self) -> String {
        let file = self.files[self.index]
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let head = format!(
            "c2rs hands [{}/{}] {file}",
            self.index + 1,
            self.files.len()
        );
        let Some(l) = &self.loaded else {
            let err = self.error.as_deref().unwrap_or("not loaded");
            return format!("{head} — ERROR: {err}");
        };
        let source = match l.mask.source {
            Source::Override if l.own => "your rules".to_string(),
            Source::Override => "the game's _HANDS.TXT".to_string(),
            Source::VanillaRig(n) => format!("original hand rig x{n}"),
            Source::Unrecognised => "not recognised, nothing hidden".to_string(),
        };
        let pieces = l.piece_of.iter().max().map_or(0, |m| m + 1);
        let hover = self.hover.map_or(String::new(), |p| {
            let shown = l
                .valid
                .iter()
                .any(|&k| l.piece_of.get(k) == Some(&p) && !l.mask.hides(k));
            format!(
                " — piece {p} ({}), click to {}",
                l.bones(p),
                if shown { "hide" } else { "show" }
            )
        });
        let status = if self.status.is_empty() {
            String::new()
        } else {
            format!(" — {}", self.status)
        };
        format!(
            "{head} — {source}; {pieces} pieces, {}/{} faces hidden{}{hover}{status}",
            l.mask.hidden_faces(),
            l.car.mesh.faces.len(),
            if self.preview { " (gun only)" } else { "" },
        )
    }

    fn update(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        if input.dragging || input.scroll != 0.0 {
            self.cam.update(input);
        }
        let n = self.files.len();
        if input.pressed(KeyCode::BracketRight) || input.pressed(KeyCode::PageDown) {
            self.index = (self.index + 1) % n;
            self.load(gpu);
        }
        if input.pressed(KeyCode::BracketLeft) || input.pressed(KeyCode::PageUp) {
            self.index = (self.index + n - 1) % n;
            self.load(gpu);
        }
        if input.pressed(KeyCode::Space) {
            self.paused = !self.paused;
        }
        let mut redraw = false;
        if input.pressed(KeyCode::KeyH) {
            self.preview = !self.preview;
            redraw = true;
        }
        if input.pressed(KeyCode::KeyR) {
            self.reset(gpu);
        }
        let Some(l) = &self.loaded else { return };
        let anims = l.car.animations.len();
        if anims > 0 {
            if input.pressed(KeyCode::KeyN) {
                self.anim = (self.anim + 1) % anims;
                self.time_ms = 0.0;
            }
            if input.pressed(KeyCode::KeyP) {
                self.anim = (self.anim + anims - 1) % anims;
                self.time_ms = 0.0;
            }
        }
        if !self.paused {
            self.time_ms += dt * 1000.0;
        }
        let posed = self.pose(l);
        // Click: the button goes up near where it went down.
        if input.clicked {
            self.press = input.cursor;
        }
        let click = if input.mouse_down {
            None
        } else {
            self.press.take().filter(|p| {
                input
                    .cursor
                    .is_some_and(|c| (c.0 - p.0).hypot(c.1 - p.1) < 5.0)
            })
        };
        let Some(l) = &mut self.loaded else { return };
        l.posed = posed;
        for m in &l.models {
            m.set_pose(gpu, &l.posed);
        }
        let hover = input.cursor.and_then(|c| self.pick(c));
        if let Some(p) = click.and_then(|c| self.pick(c)) {
            self.hover = hover;
            self.toggle(gpu, p);
            return;
        }
        if hover != self.hover || redraw {
            self.hover = hover;
            if let Some(l) = &mut self.loaded {
                l.rebuild(gpu, self.hover, self.preview);
            }
        }
    }

    fn clear_color(&self) -> [f64; 3] {
        [0.16, 0.18, 0.21]
    }

    fn prepare(&mut self, gpu: &Gpu, screen: (u32, u32)) {
        self.screen = screen;
        for at in std::mem::take(&mut self.clicks) {
            match self.pick(at) {
                Some(p) => self.toggle(gpu, p),
                None => println!("--click {},{}: no piece there", at.0, at.1),
            }
        }
    }

    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        self.screen = screen;
        let aspect = screen.0.max(1) as f32 / screen.1.max(1) as f32;
        let proj = projection(aspect, self.cam.dist * 10.0 + 1000.0, 1.0);
        let Some(l) = &mut self.loaded else { return };
        self.globals.write(
            gpu,
            &FrameParams {
                view: self.cam.view(),
                proj,
                eye: self.cam.eye(),
                fog_rgb: [0.0; 3],
                fog: (1e9, 2e9),
                daylight: [0.0, 1.0, 0.0],
                stars: false,
                night_vision: 0.0,
                ambient: 1.0,
                flashlight: false,
                narrow_flashlight: false,
                time_s: 0.0,
                brightness: 1.0,
                night_grey: 0.0,
                absorb: [1.0; 3],
                sky: Default::default(),
                mirror: None,
                look: Default::default(),
            },
        );
        let inst = |layer: u32| Instance {
            dither: 0.0,
            offset: [0.0; 3],
            turns: 0.0,
            light: 1.0,
            layer,
        };
        let insts = [[inst(0)], [inst(1)], [inst(2)]];
        let [a, b, c] = &l.models;
        l.renderer.draw(
            gpu,
            pass,
            &self.globals,
            &[(a, &insts[0]), (b, &insts[1]), (c, &insts[2])],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_hits_a_triangle_from_either_side() {
        let (a, b, c) = (Vec3::ZERO, Vec3::X, Vec3::Y);
        let at = Vec3::new(0.25, 0.25, 0.0);
        let front = ray_triangle(at + Vec3::Z * 5.0, -Vec3::Z, a, b, c);
        let back = ray_triangle(at - Vec3::Z * 3.0, Vec3::Z, a, b, c);
        assert_eq!(front, Some(5.0));
        assert_eq!(back, Some(3.0));
        assert_eq!(ray_triangle(at + Vec3::Z, Vec3::Z, a, b, c), None, "behind");
        let off = Vec3::new(0.8, 0.8, 5.0);
        assert_eq!(ray_triangle(off, -Vec3::Z, a, b, c), None, "outside");
    }

    #[test]
    fn the_tint_keeps_alpha() {
        let t = tinted(&[100, 200, 255, 7], [128.0, 0.0, 0.0]);
        assert_eq!(t, vec![178, 100, 127, 7]);
    }
}
