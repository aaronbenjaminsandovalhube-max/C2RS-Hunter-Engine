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

use c2_core::game::{weapon_anim, WeaponInfo};
use c2_core::model::{pose_car, PreparedModel};
use c2_formats::hands::{Grip, Hands};
use c2_formats::res_txt::WeaponDef;
use c2_multiplayer::hnet_proto::types::{Ref, WeaponState};
use c2_multiplayer::rig::Hand;
use glam::Vec3;

use crate::area_view::find_file;
use crate::gpu::Gpu;
use crate::render::{Globals, GpuModel, Instance, ModelRenderer};

/// Object light, as the characters'.
const LIGHT: f32 = 210.0 / 255.0;
/// The gun a scoped weapon's hunter holds instead: the game's rifle, a
/// plain gun file. Used for every scoped weapon until a per-weapon stand-in
/// is needed.
const SCOPED_STAND_IN: &str = "rifle.car";

/// A weapon's ready-pose model.
struct HeldModel {
    prepared: PreparedModel,
    /// The ready pose, in the view model's own space (`-z` ahead, `+y` up).
    pose: Vec<[f32; 3]>,
    /// Where it sits in the hand.
    grip: Grip,
}

/// One GPU model per hunter, with the weapon it was made for.
type HeldGpu = BTreeMap<u8, (usize, GpuModel)>;

pub struct HeldWeapons {
    models: Vec<Option<HeldModel>>,
    gpu: Option<(ModelRenderer, HeldGpu)>,
    scratch: Vec<[f32; 3]>,
}

impl HeldWeapons {
    /// Reads every weapon model `defs` names from `huntdat`, without the
    /// hunter's hands; `None` when none loads.
    pub fn load(huntdat: &Path, defs: &[WeaponDef]) -> Option<Self> {
        let dir = find_file(huntdat, "WEAPONS").unwrap_or_else(|| huntdat.join("WEAPONS"));
        let hands = crate::menu::read_hands(huntdat);
        let models: Vec<Option<HeldModel>> =
            defs.iter().map(|d| held_model(&dir, d, &hands)).collect();
        models.iter().any(Option::is_some).then(|| Self {
            models,
            gpu: None,
            scratch: Vec::new(),
        })
    }

    /// Draws each hunter's weapon at its hand: `hands` is the hunters drawn
    /// as the figure, with the offset, heading and hand of each.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        refs: &[Ref],
        hands: &[HeldAt],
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
            model.1.set_pose(gpu, &self.scratch);
            insts.push((
                h.player,
                [Instance {
                    dither: 0.0,
                    offset: h.offset,
                    turns: h.turns,
                    light: LIGHT,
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
fn held_model(dir: &Path, def: &WeaponDef, hands: &Hands) -> Option<HeldModel> {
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
    let grip = hands
        .grip(&id)
        .or_else(|| c2_core::hands::vanilla_grip(&info.file))
        .unwrap_or(Grip::DEFAULT);
    let slot = info.anim_of(weapon_anim::FIRE).unwrap_or(weapon_anim::FIRE);
    // The mask drops faces only: the vertices, and so the pose, are the
    // model's.
    let pose = pose_car(car.animations.get(slot)?, car.mesh.vertices.len(), 0)?;
    Some(HeldModel {
        prepared: PreparedModel::from_mesh(&car.mesh),
        pose,
        grip,
    })
}

/// One drawn hunter's weapon, with where its figure stands.
pub struct HeldAt {
    pub player: u8,
    pub weapon: Ref,
    pub state: WeaponState,
    pub hand: Hand,
    pub offset: [f32; 3],
    pub turns: f32,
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
    let f = Vec3::from(hand.forward).normalize_or_zero();
    let f = if f == Vec3::ZERO { Vec3::X } else { f };
    let mut up = Vec3::Y - f * f.dot(Vec3::Y);
    if up.length_squared() < 1e-6 {
        up = Vec3::X - f * f.dot(Vec3::X);
    }
    let up = up.normalize();
    let right = f.cross(up);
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

        let held = held_model(dir.path(), &def("gun.car"), &Hands::default()).unwrap();
        assert_eq!(held.prepared.faces.len(), gun_faces, "the gun alone");
        assert_eq!(held.pose.len(), n, "every vertex posed, as the model's");

        // A `keep all` rule for the file keeps the hands.
        let bytes = std::fs::read(dir.path().join("GUN.CAR")).unwrap();
        let rules = format!("model {}\nkeep all\n", c2_mods::recipe::sha256(&bytes));
        let whole = held_model(dir.path(), &def("gun.car"), &Hands::parse(rules.as_bytes()));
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

        let rifle = held_model(dir.path(), &def("rifle.car"), &Hands::default()).unwrap();
        let sniper = WeaponDef {
            optic: Some(1.0),
            ..def("sniper.car")
        };
        let held = held_model(dir.path(), &sniper, &Hands::default()).unwrap();
        assert_eq!(held.prepared.faces.len(), rifle.prepared.faces.len());
        assert_eq!(held.pose.len(), rifle.pose.len());
        assert_eq!(held.grip, rifle.grip, "held with the rifle's grip");
        assert_eq!(
            held.grip,
            c2_core::hands::vanilla_grip("rifle.car").unwrap()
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
        let grip =
            |file: &str, hands: &Hands| held_model(dir.path(), &def(file), hands).unwrap().grip;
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
            let held = held_model(&dir, &def(file), &Hands::default()).expect(file);
            assert!(
                held.prepared.faces.len() < whole,
                "{file}: {} of {whole} faces drawn",
                held.prepared.faces.len()
            );
        }
        // The crossbow has no arms: it is held whole.
        let path = find_file(&dir, "x_bow.car").expect("x_bow.car");
        let whole = c2_formats::car::parse(&std::fs::read(&path).unwrap()).unwrap();
        let held = held_model(&dir, &def("x_bow.car"), &Hands::default()).unwrap();
        assert_eq!(
            held.prepared.faces.len(),
            PreparedModel::from_mesh(&whole.mesh).faces.len()
        );
        // The sniper's file is its scope overlay: it is held as the rifle.
        let sniper = WeaponDef {
            optic: Some(1.0),
            ..def("sniper.car")
        };
        let rifle = held_model(&dir, &def("rifle.car"), &Hands::default()).unwrap();
        let held = held_model(&dir, &sniper, &Hands::default()).unwrap();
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
            let held = held_model(&dir, &def(file), &Hands::default()).expect(file);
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
