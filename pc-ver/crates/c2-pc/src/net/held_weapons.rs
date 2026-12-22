//! The weapon in a remote hunter's hand.
//!
//! The weapon models are the first-person view models the game already
//! loads (`HUNTDAT/WEAPONS/*.CAR`, or the files the recipe's `_RES.TXT`
//! names), read from the player's install when the hunt loads and never
//! copied. The hunter's own arms and gloves in each model are left out, as
//! the armoury's and VR's (`c2_core::hands`: the original hand rig, or the
//! game's `_HANDS.TXT` under the player's rules), so the figure's arms hold
//! the gun alone. Each is posed once in its ready pose and placed at the
//! figure's right hand by [`place`]. A view model is built for a camera, so
//! its size and the grip point do not fit a hand: each gun has a [`Grip`]
//! (a `grip` rule of `_HANDS.TXT` under the usual precedence, else the
//! original gun's built-in value, else [`Grip::DEFAULT`]); the built-in
//! values are estimates and need an eyes-on check against real models.

use std::collections::BTreeMap;
use std::path::Path;

use c2_core::area::Area;
use c2_core::game::{weapon_anim, WeaponInfo};
use c2_core::model::{pose_car, PreparedModel};
use c2_formats::hands::{Grip, Hands};
use c2_formats::res_txt::WeaponDef;
use c2_multiplayer::hnet_proto::figure::FigureClip;
use c2_multiplayer::hnet_proto::types::{Life, Ref, WeaponState};
use c2_multiplayer::rig::{hand_basis, Hand};
use glam::Vec3;

use crate::area_view::find_file;
use crate::gpu::Gpu;
use crate::render::{Globals, GpuModel, Instance, ModelRenderer, ShadowRenderer};

/// The gun a scoped weapon's hunter holds instead: the game's rifle, a
/// plain gun file. Used for every scoped weapon until a per-weapon stand-in
/// is needed.
const SCOPED_STAND_IN: &str = "rifle.car";

/// Default hunter height in C2RS units (`200 * 1.2402 m`), used when no
/// hunter rig height is provided (e.g. unit tests).
const DEFAULT_HUNTER_HEIGHT: f32 = 248.04;

/// A weapon's ready-pose model.
struct HeldModel {
    prepared: PreparedModel,
    /// The ready pose, in the view model's own space (`-z` ahead, `+y` up).
    pose: Vec<[f32; 3]>,
    /// Where it sits in the hand.
    grip: Grip,
    /// Size/grip class of the weapon (one-handed sidearm vs. two-handed).
    class: c2_core::hands::WeaponClass,
}

/// One GPU model per hunter, with the weapon it was made for.
type HeldGpu = BTreeMap<u8, (usize, GpuModel)>;

pub struct HeldWeapons {
    models: Vec<Option<HeldModel>>,
    gpu: Option<(ModelRenderer, HeldGpu)>,
    scratch: Vec<[f32; 3]>,
}

/// Optional ground-shadow target for classic blob shadows of held weapons.
pub struct BlobShadowTarget<'a> {
    pub shadows: &'a mut ShadowRenderer,
    pub area: &'a Area,
    pub eye: [f32; 3],
    pub shadow_max: f32,
    pub sun_k: f32,
}

impl HeldWeapons {
    /// Reads every weapon model `defs` names from `huntdat`, without the
    /// hunter's hands, normalizing barrel-axis scale against `hunter_height`;
    /// `None` when none loads.
    pub fn load(huntdat: &Path, defs: &[WeaponDef], hunter_height: f32) -> Option<Self> {
        let dir = find_file(huntdat, "WEAPONS").unwrap_or_else(|| huntdat.join("WEAPONS"));
        let hands = crate::menu::read_hands(huntdat);
        let h = if hunter_height.is_finite() && hunter_height > 1.0 {
            hunter_height
        } else {
            DEFAULT_HUNTER_HEIGHT
        };
        let models: Vec<Option<HeldModel>> = defs
            .iter()
            .map(|d| held_model(&dir, d, &hands, h))
            .collect();
        models.iter().any(Option::is_some).then(|| Self {
            models,
            gpu: None,
            scratch: Vec::new(),
        })
    }

    /// Weapon class for slot `idx`, if loaded.
    pub fn weapon_class(&self, idx: usize) -> Option<c2_core::hands::WeaponClass> {
        self.models
            .get(idx)
            .and_then(|m| m.as_ref().map(|m| m.class))
    }

    /// Draws each hunter's weapon at its hand: `hands` is the hunters drawn
    /// as the figure, with the offset, heading, light and hand of each.
    /// When `sun_pos` is `Some`, applies per-vertex directional sun shading.
    /// When `blob_shadows` is `Some`, appends posed weapon shadows to the
    /// shared [`ShadowRenderer`].
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        refs: &[Ref],
        hands: &[HeldAt],
        sun_pos: Option<[f32; 3]>,
        mut blob_shadows: Option<BlobShadowTarget<'_>>,
    ) {
        let parts = self.gpu.get_or_insert_with(|| {
            let blank = vec![0u8; 256 * 256 * 4];
            let textures: Vec<&[u8]> = self
                .models
                .iter()
                .map(|m| {
                    m.as_ref()
                        .map_or(blank.as_slice(), |m| m.prepared.texture_rgba.as_slice())
                })
                .collect();
            (ModelRenderer::new(gpu, globals, &textures), BTreeMap::new())
        });
        parts.1.retain(|p, _| hands.iter().any(|h| h.player == *p));
        let mut insts: Vec<(u8, [Instance; 1])> = Vec::new();
        for h in hands {
            let Some(idx) = holds(h.weapon, h.state, refs) else {
                continue;
            };
            let Some(Some(m)) = self.models.get(idx) else {
                continue;
            };
            place(&m.pose, &h.hand, m.grip, &mut self.scratch);
            let entry = parts.1.entry(h.player);
            let model = match entry {
                std::collections::btree_map::Entry::Occupied(o) if o.get().0 == idx => o.into_mut(),
                e => {
                    let v = GpuModel::new(gpu, &m.prepared, Vec::new());
                    match e {
                        std::collections::btree_map::Entry::Occupied(mut o) => {
                            o.insert((idx, v));
                            o.into_mut()
                        }
                        std::collections::btree_map::Entry::Vacant(v2) => v2.insert((idx, v)),
                    }
                }
            };
            if let Some(sun) = sun_pos {
                let vlights = super::hunter_figures::posed_vertex_lights(
                    &self.scratch,
                    &m.prepared.faces,
                    h.turns,
                    sun,
                );
                model.1.set_lighting(gpu, vlights, &self.scratch);
            } else {
                model.1.set_pose(gpu, &self.scratch);
            }
            if let Some(ref mut target) = blob_shadows {
                if c2_core::dino::shadow::in_range(target.eye, h.offset, target.shadow_max) {
                    let first_texel = m
                        .prepared
                        .texture_rgba
                        .first_chunk::<3>()
                        .copied()
                        .unwrap_or_default();
                    let area = target.area;
                    let flat = self.scratch.iter().map(|&v| {
                        super::hunter_figures::project_blob_shadow_vertex(
                            v,
                            h.offset,
                            h.turns,
                            target.sun_k,
                            |x, z| area.land_height(x, z),
                        )
                    });
                    target.shadows.add(
                        &model.1,
                        flat,
                        first_texel,
                        c2_core::dino::shadow::HUNTER_ALPHA,
                    );
                }
            }
            insts.push((
                h.player,
                [Instance {
                    dither: 0.0,
                    offset: h.offset,
                    turns: h.turns,
                    light: h.light,
                    layer: idx as u32,
                }],
            ));
        }
        let batches: Vec<(&GpuModel, &[Instance])> = insts
            .iter()
            .filter_map(|(p, i)| Some((&parts.1.get(p)?.1, i.as_slice())))
            .collect();
        if !batches.is_empty() {
            parts.0.draw(gpu, pass, globals, &batches);
        }
    }
}

/// Weapon `def`'s model from `dir` (the game's `WEAPONS`) without the
/// hunter's hands, in its ready pose; none when the file is missing or
/// broken (logged) or has no ready pose. A scoped weapon (`optic`) is held
/// as [`SCOPED_STAND_IN`]: its own file is the scope's overlay, with no gun
/// in it (`docs/DECISIONS.md`, multiplayer held weapons).
fn held_model(dir: &Path, def: &WeaponDef, hands: &Hands, hunter_height: f32) -> Option<HeldModel> {
    let mut info = WeaponInfo::from_def(def);
    if info.optic {
        info = WeaponInfo::from_def(&WeaponDef {
            file: Some(SCOPED_STAND_IN.into()),
            ..Default::default()
        });
    }
    let path = find_file(dir, &info.file)?;
    let car = crate::menu::arm_car(&path, hands)?;
    let id = c2_mods::recipe::sha256(&std::fs::read(&path).ok()?);
    let slot = info.anim_of(weapon_anim::FIRE).unwrap_or(weapon_anim::FIRE);
    // The mask drops faces only: the vertices, and so the pose, are the
    // model's.
    let pose = pose_car(car.animations.get(slot)?, car.mesh.vertices.len(), 0)?;
    let bounds = c2_core::hands::gun_only_bounds(&car.mesh, &pose);
    let extents = bounds.map(|(mn, mx)| [mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]]);
    let class = extents
        .map(c2_core::hands::classify_weapon_extents)
        .unwrap_or_else(|| c2_core::hands::weapon_class(&info.file));
    let grip = if let Some(rule_grip) = hands.grip(&id) {
        rule_grip
    } else if let Some(b) = bounds {
        match c2_core::hands::vanilla_grip(&info.file) {
            Some(mut vg) if c2_core::hands::grip_inside_bounds(vg, b) => {
                vg.scale =
                    c2_core::hands::normalized_scale_percent(b.1[2] - b.0[2], hunter_height, class);
                vg
            }
            _ => c2_core::hands::procedural_grip(b, hunter_height, class),
        }
    } else {
        c2_core::hands::vanilla_grip(&info.file).unwrap_or(Grip::DEFAULT)
    };
    Some(HeldModel {
        prepared: PreparedModel::from_mesh(&car.mesh),
        pose,
        grip,
        class,
    })
}

/// Whether a remote hunter should render a held weapon. Dead, dying, or
/// non-alive hunters drop/hide their weapon.
pub fn should_hold_weapon(life: Life, clip: FigureClip) -> bool {
    life == Life::Alive && !matches!(clip, FigureClip::Die | FigureClip::Dead)
}

/// One drawn hunter's weapon, with where its figure stands.
#[derive(Clone, Copy)]
pub struct HeldAt {
    pub player: u8,
    pub weapon: Ref,
    pub state: WeaponState,
    pub hand: Hand,
    pub offset: [f32; 3],
    pub turns: f32,
    pub light: f32,
}

/// The weapon slot a hunter holds out: the weapon's position in the id
/// table's weapons (`refs`), while the weapon is drawn, ready, aimed or
/// being reloaded.
pub fn holds(weapon: Ref, state: WeaponState, refs: &[Ref]) -> Option<usize> {
    match state {
        WeaponState::Drawing
        | WeaponState::Ready
        | WeaponState::Aiming
        | WeaponState::Reloading => refs.iter().position(|r| *r == weapon && !r.is_none()),
        _ => None,
    }
}

/// `pose` (a view model: `-z` ahead, `+y` up, `+x` to the side) put at
/// `hand` in the figure's model space, scaled and gripped as `grip` says,
/// pointing along the arm.
pub fn place(pose: &[[f32; 3]], hand: &Hand, grip: Grip, out: &mut Vec<[f32; 3]>) {
    let (forward, up_by, scale) = (grip.forward as f32, grip.up as f32, grip.factor());
    let (r, u, f) = hand_basis(hand.forward);
    let (right, up, f) = (Vec3::from(r), Vec3::from(u), Vec3::from(f));
    let base = Vec3::from(hand.pos);
    out.clear();
    out.extend(pose.iter().map(|v| {
        let local = Vec3::new(v[0], v[1] - up_by, -v[2] - forward) * scale;
        (base + right * local.x + up * local.y + f * local.z).to_array()
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{original_game, Scratch};
    use c2_core::hands::VANILLA_RIG;
    use c2_formats::car::{Animation, Car};
    use c2_formats::model::{Face, Mesh, Vertex};

    fn hand() -> Hand {
        Hand {
            pos: [10.0, 100.0, 0.0],
            forward: [1.0, 0.0, 0.0],
        }
    }

    #[test]
    fn the_weapon_points_along_the_arm_from_the_hand() {
        let mut out = Vec::new();
        let g = Grip::DEFAULT;
        let (f, u) = (g.forward as f32, g.up as f32);
        place(&[[0.0, u, -f], [0.0, u, -f - 100.0]], &hand(), g, &mut out);
        // The grip is at the wrist; 100 units of barrel run ahead (+x).
        assert!((Vec3::from(out[0]) - Vec3::from(hand().pos)).length() < 1e-4);
        let d = Vec3::from(out[1]) - Vec3::from(out[0]);
        assert!(
            (d - Vec3::new(100.0 * g.factor(), 0.0, 0.0)).length() < 1e-3,
            "{d:?}"
        );
    }

    #[test]
    fn the_default_grip_is_the_first_fit() {
        // The constants the held guns began with: 150 forward, 35 below,
        // 0.55 times the view model's size.
        assert_eq!(
            Grip::DEFAULT,
            Grip {
                forward: 150,
                up: -35,
                scale: 55
            }
        );
        assert_eq!(Grip::DEFAULT.factor(), 0.55);
    }

    #[test]
    fn a_grip_moves_and_scales_the_gun() {
        let g = Grip {
            forward: 200,
            up: -60,
            scale: 100,
        };
        let mut out = Vec::new();
        place(
            &[[0.0, -60.0, -200.0], [3.0, -50.0, -300.0]],
            &hand(),
            g,
            &mut out,
        );
        assert!((Vec3::from(out[0]) - Vec3::from(hand().pos)).length() < 1e-4);
        // 100 along the barrel (+x), 10 up, 3 to the side, at full size.
        let d = Vec3::from(out[1]) - Vec3::from(out[0]);
        assert!(
            (d.x - 100.0).abs() < 1e-3 && (d.y - 10.0).abs() < 1e-3,
            "{d:?}"
        );
    }

    #[test]
    fn an_arm_pointing_straight_up_still_gives_a_basis() {
        let mut out = Vec::new();
        let up = Hand {
            pos: [0.0; 3],
            forward: [0.0, 1.0, 0.0],
        };
        place(&[[1.0, 0.0, 0.0]], &up, Grip::DEFAULT, &mut out);
        assert!(out[0].iter().all(|c| c.is_finite()));
    }

    #[test]
    fn only_a_weapon_that_is_out_is_drawn() {
        let refs = [Ref(5), Ref(9)];
        assert_eq!(holds(Ref(9), WeaponState::Ready, &refs), Some(1));
        assert_eq!(holds(Ref(9), WeaponState::None, &refs), None);
        assert_eq!(holds(Ref(9), WeaponState::Holstering, &refs), None);
        assert_eq!(holds(Ref(7), WeaponState::Ready, &refs), None);
        assert_eq!(holds(Ref::NONE, WeaponState::Ready, &refs), None);
    }

    fn def(file: &str) -> WeaponDef {
        WeaponDef {
            file: Some(file.into()),
            ..Default::default()
        }
    }

    /// Bones `first..` with `counts` vertices, joined by one strip of faces.
    fn part(m: &mut Mesh, first: i16, counts: &[usize]) {
        let start = m.vertices.len();
        for (k, &n) in counts.iter().enumerate() {
            for _ in 0..n {
                let i = m.vertices.len() as f32;
                m.vertices.push(Vertex {
                    x: i % 2.0,
                    y: i,
                    z: i % 5.0,
                    owner: first + k as i16,
                    hide: 0,
                });
            }
        }
        for i in start as i32..m.vertices.len() as i32 - 2 {
            m.faces.push(Face {
                v: [i, i + 1, i + 2],
                tu: [0; 3],
                tv: [0; 3],
                flags: 0,
                dmask: 0,
                distant: 0,
                next: 0,
                group: 0,
                reserved: [0; 12],
            });
        }
    }

    #[test]
    fn place_preserves_positive_determinant_orientation() {
        // Transform a right-handed unit tetrahedron and verify signed volume > 0.
        let mut out = Vec::new();
        let g = Grip {
            forward: 0,
            up: 0,
            scale: 100,
        };
        place(
            &[
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            &hand(),
            g,
            &mut out,
        );
        let o = Vec3::from(out[0]);
        let e1 = Vec3::from(out[1]) - o;
        let e2 = Vec3::from(out[2]) - o;
        let e3 = Vec3::from(out[3]) - o;
        let det = e1.dot(e2.cross(e3));
        assert!(det > 0.5, "expected positive determinant, got {det}");
    }

    #[test]
    fn dead_and_dying_hunters_do_not_hold_weapons() {
        assert!(should_hold_weapon(Life::Alive, FigureClip::Aim));
        assert!(should_hold_weapon(Life::Alive, FigureClip::Walk));
        assert!(!should_hold_weapon(Life::Alive, FigureClip::Die));
        assert!(!should_hold_weapon(Life::Alive, FigureClip::Dead));
        assert!(!should_hold_weapon(Life::Dead, FigureClip::Idle));
        assert!(!should_hold_weapon(Life::Spectating, FigureClip::Aim));
    }

    #[test]
    fn a_held_weapon_leaves_out_the_hunters_hands() {
        // The original hand rig (bones 0-22) and a gun (bone 23), with the
        // draw and fire clips the ready pose is read from.
        let mut mesh = Mesh::default();
        part(&mut mesh, 0, &VANILLA_RIG);
        let rig_faces = mesh.faces.len();
        part(&mut mesh, 23, &[40]);
        let gun_faces = mesh.faces.len() - rig_faces;
        let n = mesh.vertices.len();
        let clip = Animation {
            name_raw: [0; 32],
            kps: 10,
            frames: 1,
            data: vec![0; n * 3],
        };
        let car = Car {
            name_raw: [0; 32],
            mesh,
            animations: vec![clip.clone(), clip],
            sounds: vec![],
            anim_sounds: None,
            trailing: Vec::new(),
        };
        let dir = Scratch::new("held-weapon");
        std::fs::write(dir.path().join("GUN.CAR"), c2_formats::car::write(&car)).unwrap();

        let held = held_model(
            dir.path(),
            &def("gun.car"),
            &Hands::default(),
            DEFAULT_HUNTER_HEIGHT,
        )
        .unwrap();
        assert_eq!(held.prepared.faces.len(), gun_faces, "the gun alone");
        assert_eq!(held.pose.len(), n, "every vertex posed, as the model's");

        // A `keep all` rule for the file keeps the hands.
        let bytes = std::fs::read(dir.path().join("GUN.CAR")).unwrap();
        let rules = format!("model {}\nkeep all\n", c2_mods::recipe::sha256(&bytes));
        let whole = held_model(
            dir.path(),
            &def("gun.car"),
            &Hands::parse(rules.as_bytes()),
            DEFAULT_HUNTER_HEIGHT,
        );
        assert_eq!(whole.unwrap().prepared.faces.len(), car.mesh.faces.len());
    }

    /// Writes `mesh` as the car file `name` in `dir`, with a draw and a fire
    /// clip over every vertex.
    fn write_car(dir: &Path, name: &str, mesh: Mesh) {
        let n = mesh.vertices.len();
        let clip = Animation {
            name_raw: [0; 32],
            kps: 10,
            frames: 1,
            data: vec![0; n * 3],
        };
        let car = Car {
            name_raw: [0; 32],
            mesh,
            animations: vec![clip.clone(), clip],
            sounds: vec![],
            anim_sounds: None,
            trailing: Vec::new(),
        };
        std::fs::write(dir.join(name), c2_formats::car::write(&car)).unwrap();
    }

    #[test]
    fn a_scoped_weapon_is_held_as_the_rifle() {
        // The rifle is a hand rig with a gun (bone 23). The sniper's file is
        // a flat scope overlay (one quad on the same bone), which must not be
        // drawn in the hand.
        let dir = Scratch::new("held-scoped");
        let mut rifle = Mesh::default();
        part(&mut rifle, 0, &VANILLA_RIG);
        part(&mut rifle, 23, &[40]);
        write_car(dir.path(), "RIFLE.CAR", rifle);
        let mut overlay = Mesh::default();
        part(&mut overlay, 23, &[4]);
        write_car(dir.path(), "SNIPER.CAR", overlay);

        let rifle = held_model(
            dir.path(),
            &def("rifle.car"),
            &Hands::default(),
            DEFAULT_HUNTER_HEIGHT,
        )
        .unwrap();
        let sniper = WeaponDef {
            optic: Some(1.0),
            ..def("sniper.car")
        };
        let held = held_model(
            dir.path(),
            &sniper,
            &Hands::default(),
            DEFAULT_HUNTER_HEIGHT,
        )
        .unwrap();
        assert_eq!(held.prepared.faces.len(), rifle.prepared.faces.len());
        assert_eq!(held.pose.len(), rifle.pose.len());
        assert_eq!(held.grip, rifle.grip, "held with the rifle's grip");
        assert_eq!(
            (held.grip.forward, held.grip.up),
            (
                c2_core::hands::vanilla_grip("rifle.car").unwrap().forward,
                c2_core::hands::vanilla_grip("rifle.car").unwrap().up,
            )
        );
    }

    #[test]
    fn a_grip_comes_from_the_rules_then_the_originals_then_the_default() {
        let dir = Scratch::new("held-grip");
        let mut gun = Mesh::default();
        part(&mut gun, 0, &VANILLA_RIG);
        part(&mut gun, 23, &[40]);
        write_car(dir.path(), "PISTOL.CAR", gun.clone());
        // Another file, with other content (rules are by content).
        part(&mut gun, 24, &[10]);
        write_car(dir.path(), "LEVER.CAR", gun);
        let none = Hands::default();
        let grip = |file: &str, hands: &Hands| {
            held_model(dir.path(), &def(file), hands, DEFAULT_HUNTER_HEIGHT)
                .unwrap()
                .grip
        };
        // No data of its own: the old constants. An original gun: its own.
        assert_eq!(grip("lever.car", &none), Grip::DEFAULT);
        assert_eq!(
            grip("pistol.car", &none),
            c2_core::hands::vanilla_grip("pistol.car").unwrap()
        );
        assert_ne!(grip("pistol.car", &none), Grip::DEFAULT);
        // A rule for the file's content wins over both.
        let id = c2_mods::recipe::sha256(&std::fs::read(dir.path().join("PISTOL.CAR")).unwrap());
        let over = Hands::parse(format!("model {id}\ngrip 120 -10 80\n").as_bytes());
        let want = Grip {
            forward: 120,
            up: -10,
            scale: 80,
        };
        assert_eq!(grip("pistol.car", &over), want);
        assert_eq!(
            grip("lever.car", &over),
            Grip::DEFAULT,
            "another file's rule"
        );
    }

    #[test]
    fn the_original_weapons_are_held_without_hands() {
        let Some(game) = original_game("the_original_weapons_are_held_without_hands") else {
            return;
        };
        let dir = find_file(&game, "HUNTDAT")
            .and_then(|h| find_file(&h, "WEAPONS"))
            .expect("the game's HUNTDAT/WEAPONS");
        for file in ["pistol.car", "shotgun.car", "dbsgun.car", "rifle.car"] {
            let path = find_file(&dir, file).expect(file);
            let whole = c2_formats::car::parse(&std::fs::read(&path).unwrap()).unwrap();
            let whole = PreparedModel::from_mesh(&whole.mesh).faces.len();
            let held =
                held_model(&dir, &def(file), &Hands::default(), DEFAULT_HUNTER_HEIGHT).expect(file);
            assert!(
                held.prepared.faces.len() < whole,
                "{file}: {} of {whole} faces drawn",
                held.prepared.faces.len()
            );
        }
        // The crossbow has no arms: it is held whole.
        let path = find_file(&dir, "x_bow.car").expect("x_bow.car");
        let whole = c2_formats::car::parse(&std::fs::read(&path).unwrap()).unwrap();
        let held = held_model(
            &dir,
            &def("x_bow.car"),
            &Hands::default(),
            DEFAULT_HUNTER_HEIGHT,
        )
        .expect("x_bow.car");
        assert_eq!(
            held.prepared.faces.len(),
            PreparedModel::from_mesh(&whole.mesh).faces.len()
        );
        // The sniper's file is its scope overlay: it is held as the rifle.
        let sniper = WeaponDef {
            optic: Some(1.0),
            ..def("sniper.car")
        };
        let rifle = held_model(
            &dir,
            &def("rifle.car"),
            &Hands::default(),
            DEFAULT_HUNTER_HEIGHT,
        )
        .unwrap();
        let held = held_model(&dir, &sniper, &Hands::default(), DEFAULT_HUNTER_HEIGHT).unwrap();
        assert_eq!(held.prepared.faces.len(), rifle.prepared.faces.len());
    }

    /// A held gun must sit in the hands: its centre within an arm's
    /// length of the hand, in the armed pose, for every original gun.
    #[test]
    fn the_original_guns_sit_in_the_hands() {
        let Some(game) = original_game("the_original_guns_sit_in_the_hands") else {
            return;
        };
        let huntdat = find_file(&game, "HUNTDAT").expect("HUNTDAT");
        let dir = find_file(&huntdat, "WEAPONS").expect("WEAPONS");
        let hunter = find_file(&huntdat, "HUNTER1.CAR").expect("HUNTER1.CAR");
        let mesh = c2_formats::car::parse(&std::fs::read(hunter).unwrap())
            .unwrap()
            .mesh;
        let rig = c2_multiplayer::rig::HunterRig::from_mesh(&mesh).expect("rig");
        let mut body = Vec::new();
        let hand = rig.pose_hand_into(
            c2_multiplayer::hnet_proto::figure::FigureClip::Aim,
            0,
            &mut body,
        );
        // An arm is about 0.4 of the height long.
        let arm = rig.height() * 0.4;
        for file in [
            "pistol.car",
            "shotgun.car",
            "dbsgun.car",
            "rifle.car",
            "x_bow.car",
        ] {
            let held = held_model(&dir, &def(file), &Hands::default(), rig.height()).expect(file);
            let mut out = Vec::new();
            place(&held.pose, &hand, held.grip, &mut out);
            let n = out.len() as f32;
            let centre = out.iter().fold(Vec3::ZERO, |a, v| a + Vec3::from(*v) / n);
            let d = (centre - Vec3::from(hand.pos)).length();
            assert!(
                d < arm,
                "{file}: gun centre {d:.0} from the hand, arm {arm:.0}"
            );
        }
    }
}
