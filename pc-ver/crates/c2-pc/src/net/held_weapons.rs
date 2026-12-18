//! The weapon in a remote hunter's hand.
//!
//! The weapon models are the first-person view models the game already
//! loads (`HUNTDAT/WEAPONS/*.CAR`, or the files the recipe's `_RES.TXT`
//! names), read from the player's install when the hunt loads and never
//! copied. Each is posed once in its ready pose and placed at the figure's
//! right hand by [`place`]. A view model is built for a camera, so its size
//! and the grip point do not fit a hand: the constants below are the
//! approximation, and need an eyes-on check against real models.

use std::collections::BTreeMap;
use std::path::Path;

use c2_core::game::{weapon_anim, WeaponInfo};
use c2_core::model::{pose_car, PreparedModel};
use c2_formats::res_txt::WeaponDef;
use c2_multiplayer::hnet_proto::types::{Ref, WeaponState};
use c2_multiplayer::rig::Hand;
use glam::Vec3;

use crate::area_view::find_file;
use crate::gpu::Gpu;
use crate::render::{Globals, GpuModel, Instance, ModelRenderer};

/// A view model is drawn close to the camera and large; this brings it to
/// the hand's size (the rig's units are the renderer's).
pub const HELD_SCALE: f32 = 0.55;
/// The weapon's origin sits this far along the arm from the wrist, and this
/// far above it (both in the weapon's own units, before [`HELD_SCALE`]).
pub const HELD_FORWARD: f32 = 20.0;
pub const HELD_UP: f32 = 10.0;
/// Object light, as the characters'.
const LIGHT: f32 = 210.0 / 255.0;

/// A weapon's ready-pose model.
struct HeldModel {
    prepared: PreparedModel,
    /// The ready pose, in the view model's own space (`+z` ahead, `+y` up).
    pose: Vec<[f32; 3]>,
}

/// One GPU model per hunter, with the weapon it was made for.
type HeldGpu = BTreeMap<u8, (usize, GpuModel)>;

pub struct HeldWeapons {
    models: Vec<Option<HeldModel>>,
    gpu: Option<(ModelRenderer, HeldGpu)>,
    scratch: Vec<[f32; 3]>,
}

impl HeldWeapons {
    /// Reads every weapon model `defs` names from `huntdat`; `None` when
    /// none loads.
    pub fn load(huntdat: &Path, defs: &[WeaponDef]) -> Option<Self> {
        let dir = find_file(huntdat, "WEAPONS").unwrap_or_else(|| huntdat.join("WEAPONS"));
        let models: Vec<Option<HeldModel>> = defs
            .iter()
            .map(|d| {
                let info = WeaponInfo::from_def(d);
                let path = find_file(&dir, &info.file)?;
                let car = std::fs::read(&path)
                    .map_err(anyhow::Error::from)
                    .and_then(|b| Ok(c2_formats::car::parse(&b)?))
                    .map_err(|e| tracing::warn!("held weapon {}: {e:#}", path.display()))
                    .ok()?;
                let slot = info.anim_of(weapon_anim::FIRE).unwrap_or(weapon_anim::FIRE);
                let pose = pose_car(car.animations.get(slot)?, car.mesh.vertices.len(), 0)?;
                Some(HeldModel {
                    prepared: PreparedModel::from_mesh(&car.mesh),
                    pose,
                })
            })
            .collect();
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
            place(&m.pose, &h.hand, &mut self.scratch);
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

/// `pose` (a view model: `+z` ahead, `+y` up, `+x` to the side) put at
/// `hand` in the figure's model space, scaled by [`HELD_SCALE`] with the
/// grip at [`HELD_FORWARD`] and [`HELD_UP`], pointing along the arm.
pub fn place(pose: &[[f32; 3]], hand: &Hand, out: &mut Vec<[f32; 3]>) {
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
        let local = Vec3::new(v[0], v[1] - HELD_UP, v[2] - HELD_FORWARD) * HELD_SCALE;
        (base + right * local.x + up * local.y + f * local.z).to_array()
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hand() -> Hand {
        Hand {
            pos: [10.0, 100.0, 0.0],
            forward: [1.0, 0.0, 0.0],
        }
    }

    #[test]
    fn the_weapon_points_along_the_arm_from_the_hand() {
        let mut out = Vec::new();
        place(
            &[
                [0.0, HELD_UP, HELD_FORWARD],
                [0.0, HELD_UP, HELD_FORWARD + 100.0],
            ],
            &hand(),
            &mut out,
        );
        // The grip is at the wrist; 100 units of barrel run ahead (+x).
        assert!((Vec3::from(out[0]) - Vec3::from(hand().pos)).length() < 1e-4);
        let d = Vec3::from(out[1]) - Vec3::from(out[0]);
        assert!(
            (d - Vec3::new(100.0 * HELD_SCALE, 0.0, 0.0)).length() < 1e-3,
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
        place(&[[1.0, 0.0, 0.0]], &up, &mut out);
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
}
