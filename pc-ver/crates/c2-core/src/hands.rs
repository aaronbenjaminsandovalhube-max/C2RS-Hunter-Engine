//! The hunter's hands and arms in first-person weapon models: which faces
//! a view that shows the gun alone hides (the DHC OS armoury file's model,
//! a gun held in VR). A weapon `.CAR` is arms and gun in one mesh; the
//! mask is worked out beside it and never changes the model, so the hunt's
//! first-person weapon and its animations are untouched.
//!
//! - **Recognised:** the original game's hand rig ([`VANILLA_RIG`]), found
//!   by its complete signature: 23 bones with consecutive numbers whose
//!   vertex counts are exactly the rig's, in order. The pistol has two.
//!   Mods that reuse the original hands keep the signature.
//! - **Overrides** (`HUNTDAT/_HANDS.TXT`, `c2_formats::hands`), per model
//!   by the `sha256:` of its file, add or remove bones and pieces.
//! - **Anything else** keeps the whole model: nothing is hidden unless it
//!   was recognised or an override says so.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use c2_formats::hands::{Grip, Hands, Part, Rule};
use c2_formats::model::Mesh;

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

/// The original hand rig: vertices per bone, in bone order (the sleeve,
/// then the palm and finger pieces). Every original weapon with hands has
/// it (`RIFLE`, `SHOTGUN`, `DBSGUN`; the pistol twice); the crossbow and
/// the scope overlay have none.
pub const VANILLA_RIG: [usize; 23] = [
    29, 6, 16, 1, 5, 6, 11, 1, 3, 3, 7, 1, 1, 1, 6, 1, 2, 3, 7, 2, 6, 11, 3,
];

/// The Anachronous two-arm 23-bone hand rig signature measured from
/// `rifle2arm10` in Blender.
pub const ANACHRONOUS_RIG: [usize; 23] = [
    58, 11, 22, 12, 8, 9, 18, 2, 4, 9, 9, 4, 8, 7, 17, 7, 18, 4, 8, 3, 7, 13, 6,
];

const KNOWN_RIGS: [[usize; 23]; 2] = [VANILLA_RIG, ANACHRONOUS_RIG];

/// What decided a model's mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The model's override rules.
    Override,
    /// This many copies of the original hand rig.
    VanillaRig(usize),
    /// Not recognised: nothing is hidden.
    Unrecognised,
}

/// The first bone of each copy of the original hand rig in `mesh`
/// (ascending). A copy is 23 bones numbered `o..o+23`, each with exactly
/// the rig's vertex count; a bone with more or fewer vertices (gun parts
/// rigged to a hand bone, a remodelled hand) breaks the match, and then
/// nothing is assumed.
pub fn vanilla_hands(mesh: &Mesh) -> Vec<i16> {
    let mut count: BTreeMap<i16, usize> = BTreeMap::new();
    for v in &mesh.vertices {
        *count.entry(v.owner).or_default() += 1;
    }
    let mut out = Vec::new();
    let mut next = i16::MIN;
    for &o in count.keys() {
        if o < next {
            continue;
        }
        let whole = KNOWN_RIGS.iter().any(|rig| {
            rig.iter().enumerate().all(|(k, &n)| {
                i16::try_from(k)
                    .ok()
                    .and_then(|k| o.checked_add(k))
                    .is_some_and(|b| count.get(&b) == Some(&n))
            })
        });
        if whole {
            out.push(o);
            next = o.saturating_add(VANILLA_RIG.len() as i16);
        }
    }
    out
}

/// Each face's piece: faces joined by a shared vertex, or by vertices at
/// exactly the same place (a texture seam's split vertices), are one
/// piece. Pieces are numbered from 0 in the order of their first face, so
/// the numbers are the same every time the model is read.
pub fn pieces(mesh: &Mesh) -> Vec<u32> {
    let n = mesh.vertices.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let join = |p: &mut Vec<usize>, a: usize, b: usize| {
        let (a, b) = (root(p, a), root(p, b));
        if a != b {
            p[a.max(b)] = a.min(b);
        }
    };
    let mut at: BTreeMap<[u32; 3], usize> = BTreeMap::new();
    for (i, v) in mesh.vertices.iter().enumerate() {
        let key = [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
        match at.get(&key) {
            Some(&j) => join(&mut parent, i, j),
            None => {
                at.insert(key, i);
            }
        }
    }
    let valid = |f: &c2_formats::model::Face| -> Option<[usize; 3]> {
        let mut out = [0; 3];
        for (o, &v) in out.iter_mut().zip(&f.v) {
            *o = usize::try_from(v).ok().filter(|&v| v < n)?;
        }
        Some(out)
    };
    for f in &mesh.faces {
        if let Some([a, b, c]) = valid(f) {
            join(&mut parent, a, b);
            join(&mut parent, a, c);
        }
    }
    // Faces with a vertex out of range are pieces of their own.
    let mut number: BTreeMap<usize, u32> = BTreeMap::new();
    let mut out = Vec::with_capacity(mesh.faces.len());
    for (k, f) in mesh.faces.iter().enumerate() {
        let key = match valid(f) {
            Some([a, ..]) => root(&mut parent, a),
            None => n + k,
        };
        let next = number.len() as u32;
        out.push(*number.entry(key).or_insert(next));
    }
    out
}

/// `rules` for `mesh` with piece `piece` turned over (the hands editor's
/// click): hidden, if any of its faces showed; else shown. Earlier rules
/// for that piece are replaced, and none is added when the rest of the
/// rules already give it the new state. `piece_of` is [`pieces`]`(mesh)`.
pub fn toggle_piece(mesh: &Mesh, piece_of: &[u32], rules: &[Rule], piece: u32) -> Vec<Rule> {
    let faces: Vec<usize> = (0..piece_of.len())
        .filter(|&k| piece_of[k] == piece)
        .collect();
    let mask = HandMask::with_rules(mesh, rules);
    let hide = !faces.iter().all(|&k| mask.hides(k));
    let mut out: Vec<Rule> = rules
        .iter()
        .copied()
        .filter(|r| {
            !matches!(r, Rule::Drop(Part::Piece(p)) | Rule::Keep(Part::Piece(p)) if *p == piece)
        })
        .collect();
    let mask = HandMask::with_rules(mesh, &out);
    if !faces.iter().all(|&k| mask.hides(k) == hide) {
        out.push(if hide {
            Rule::Drop(Part::Piece(piece))
        } else {
            Rule::Keep(Part::Piece(piece))
        });
    }
    out
}

/// Weapon size class for third-person barrel-axis normalization relative
/// to the hunter's height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponClass {
    /// Sidearms such as `pistol.car` (`0.18 * H_hunter`).
    Sidearm,
    /// Long guns such as `dbsgun.car`, `shotgun.car`, `rifle.car`, and the
    /// scoped rifle stand-in (`0.44 * H_hunter`).
    LongGun,
    /// Crossbow (`x_bow.car`, `0.32 * H_hunter` on barrel axis, ignoring
    /// wider lateral bow limbs).
    Crossbow,
}

impl WeaponClass {
    /// Target barrel-axis length as a fraction of the hunter's height,
    /// calibrated against the third-person Poacher rifle (`0.378× H_hunter`).
    pub const fn target_ratio(self) -> f32 {
        match self {
            Self::Sidearm => 0.18,
            Self::LongGun => 0.44,
            Self::Crossbow => 0.32,
        }
    }
}

/// Classifies a weapon model filename into its third-person normalization
/// class (case ignored).
pub fn weapon_class(file: &str) -> WeaponClass {
    match file.to_ascii_lowercase().as_str() {
        "pistol.car" => WeaponClass::Sidearm,
        "x_bow.car" => WeaponClass::Crossbow,
        _ => WeaponClass::LongGun,
    }
}

/// `(min, max)` bounds of `pose`, measured strictly over finite vertex
/// positions referenced by visible faces in `mesh.faces` (so unreferenced
/// vertices left behind after stripping hand rigs never skew the AABB).
/// Returns `None` when no valid visible vertices exist or the barrel-axis
/// extent (`dz`) is zero.
pub fn gun_only_bounds(mesh: &Mesh, pose: &[[f32; 3]]) -> Option<([f32; 3], [f32; 3])> {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for face in &mesh.faces {
        for &idx in &face.v {
            let Ok(i) = usize::try_from(idx) else {
                continue;
            };
            let Some(p) = pose.get(i) else {
                continue;
            };
            if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
                for k in 0..3 {
                    min[k] = min[k].min(p[k]);
                    max[k] = max[k].max(p[k]);
                }
            }
        }
    }
    let valid = min.iter().all(|v| v.is_finite())
        && max.iter().all(|v| v.is_finite())
        && (max[2] - min[2]) > 1e-4;
    valid.then_some((min, max))
}

/// `[dx, dy, dz]` (width, height/up, barrel length) extents of `pose`,
/// measured strictly over finite vertex positions referenced by visible faces
/// in `mesh.faces` (so unreferenced vertices left behind after stripping hand
/// rigs never skew the AABB). Returns `None` when no valid visible vertices
/// exist or the barrel-axis extent (`dz`) is zero.
pub fn gun_only_extents(mesh: &Mesh, pose: &[[f32; 3]]) -> Option<[f32; 3]> {
    gun_only_bounds(mesh, pose)
        .map(|(min, max)| [max[0] - min[0], max[1] - min[1], max[2] - min[2]])
}

/// Procedurally derives a third-person [`Grip`] anchor `(forward, up, scale)`
/// from a gun-only AABB `(min, max)` in `pose_car` space (`-z` ahead, `+y` up)
/// and weapon class, so modded weapons whose mesh origin differs from vanilla
/// sit flush in the hunter's palm instead of floating forward of the hand.
pub fn procedural_grip(
    bounds: ([f32; 3], [f32; 3]),
    hunter_height: f32,
    class: WeaponClass,
) -> Grip {
    let (min, max) = bounds;
    let min_fwd = -max[2];
    let dz = max[2] - min[2];
    let dy = max[1] - min[1];
    let (t_fwd, t_up) = match class {
        WeaponClass::Sidearm => (0.21_f32, 0.29_f32),
        WeaponClass::LongGun => (0.35_f32, 0.48_f32),
        WeaponClass::Crossbow => (0.22_f32, 0.55_f32),
    };
    let limit = Grip::LIMIT as f32;
    let forward = (min_fwd + t_fwd * dz).round().clamp(-limit, limit) as i32;
    let up = (min[1] + t_up * dy).round().clamp(-limit, limit) as i32;
    let scale = normalized_scale_percent(dz, hunter_height, class);
    Grip { forward, up, scale }
}

/// Whether `grip`'s `(forward, up)` anchor lies inside the gun-only AABB
/// `(min, max)` in `pose_car` space (`-z` ahead, `+y` up).
pub fn grip_inside_bounds(grip: Grip, bounds: ([f32; 3], [f32; 3])) -> bool {
    let min_fwd = -bounds.1[2];
    let max_fwd = -bounds.0[2];
    let fwd = grip.forward as f32;
    let up = grip.up as f32;
    fwd >= min_fwd && fwd <= max_fwd && up >= bounds.0[1] && up <= bounds.1[1]
}

/// Filename-independent weapon classification from gun-only `[dx, dy, dz]`
/// extents (width, height/up, barrel length).
pub fn classify_weapon_extents(extents: [f32; 3]) -> WeaponClass {
    let [dx, dy, dz] = extents;
    if !dz.is_finite() || dz <= 1e-4 {
        return WeaponClass::LongGun;
    }
    if dx / dz >= 0.70 {
        WeaponClass::Crossbow
    } else if dy / dz >= 0.45 {
        WeaponClass::Sidearm
    } else {
        WeaponClass::LongGun
    }
}

/// Barrel-axis (`z`) extent of `pose`, measured strictly over vertices
/// referenced by visible faces in `mesh.faces` (so unreferenced vertices left
/// behind after stripping hand rigs never skew the AABB).
/// Returns `None` when no valid visible vertices exist or extent is zero.
pub fn gun_only_barrel_extent(mesh: &Mesh, pose: &[[f32; 3]]) -> Option<f32> {
    gun_only_extents(mesh, pose).map(|e| e[2])
}

/// Scale percentage (clamped to [`Grip::SCALE`]) that normalizes a weapon's
/// barrel-axis extent to `class.target_ratio() * hunter_height`.
pub fn normalized_scale_percent(barrel_extent: f32, hunter_height: f32, class: WeaponClass) -> u32 {
    if !barrel_extent.is_finite() || barrel_extent <= 1e-4 || !hunter_height.is_finite() {
        return Grip::DEFAULT.scale;
    }
    let pct = ((class.target_ratio() * hunter_height / barrel_extent) * 100.0).round();
    if !pct.is_finite() || pct < 0.0 {
        return Grip::DEFAULT.scale;
    }
    (pct as u32).clamp(*Grip::SCALE.start(), *Grip::SCALE.end())
}

/// Where each original gun sits in a hand when shown held (a remote
/// hunter's gun), by its file in `HUNTDAT/WEAPONS` (case ignored); none for
/// a file the original game does not have, which holds as [`Grip::DEFAULT`]
/// unless a `grip` rule says otherwise.
///
/// Offsets measured in Blender rest/ready poses and converted to C2RS
/// `pose_car` units (`1.0 Blender m = 200 C2RS units`, `-z` ahead, `+y` up).
/// Scales match the 3-class barrel-axis ratios calibrated against
/// `HUNTER1.CAR` (`H_hunter = 248.04` C2RS units) and the third-person
/// Poacher reference: `0.18×` sidearm, `0.44×` long gun, `0.32×` crossbow.
pub fn vanilla_grip(file: &str) -> Option<Grip> {
    let (forward, up, scale) = match file.to_ascii_lowercase().as_str() {
        "pistol.car" => (219, -60, 35),
        "dbsgun.car" => (110, -22, 25),
        "shotgun.car" => (180, -38, 24),
        "rifle.car" => (180, -40, 24),
        "x_bow.car" => (54, -16, 55),
        _ => return None,
    };
    Some(Grip { forward, up, scale })
}

/// Which faces of a weapon model a gun-only view hides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandMask {
    /// Per face of the mesh: hidden.
    hidden: Vec<bool>,
    /// The first bone of each recognised hand rig.
    pub hands: Vec<i16>,
    pub source: Source,
}

impl HandMask {
    /// The mask of `mesh`, the model whose file is `id` (`sha256:<hex>`),
    /// under `overrides`. Without rules for it, the recognised hand rigs
    /// are hidden, or nothing.
    ///
    /// With rules: `keep all` starts from nothing hidden, else from the
    /// recognised rigs. Hidden bones are those plus `drop owner` less
    /// `keep owner`; a face is hidden when all its vertices belong to
    /// hidden bones, or its piece is dropped, unless its piece is kept.
    pub fn new(mesh: &Mesh, id: &str, overrides: &Hands) -> Self {
        let rules: Vec<Rule> = overrides.rules_for(id).copied().collect();
        Self::with_rules(mesh, &rules)
    }

    /// The mask of `mesh` under its own `rules` (as [`HandMask::new`]).
    pub fn with_rules(mesh: &Mesh, rules: &[Rule]) -> Self {
        let hands = vanilla_hands(mesh);
        let keep_all = rules.contains(&Rule::KeepAll);
        let mut owners: Vec<i16> = if keep_all {
            Vec::new()
        } else {
            hands
                .iter()
                .flat_map(|&o| (0..VANILLA_RIG.len() as i16).map(move |k| o.saturating_add(k)))
                .collect()
        };
        let (mut drop_pieces, mut keep_pieces) = (Vec::new(), Vec::new());
        for r in rules {
            match *r {
                Rule::Drop(Part::Owner(o)) => owners.push(o),
                Rule::Drop(Part::Piece(p)) => drop_pieces.push(p),
                Rule::Keep(Part::Piece(p)) => keep_pieces.push(p),
                Rule::Keep(Part::Owner(_)) | Rule::KeepAll | Rule::MenuArt | Rule::Grip(_) => {}
            }
        }
        owners.retain(|o| !rules.contains(&Rule::Keep(Part::Owner(*o))));
        let piece_of = if drop_pieces.is_empty() && keep_pieces.is_empty() {
            Vec::new()
        } else {
            pieces(mesh)
        };
        let owner_of = |v: i32| {
            usize::try_from(v)
                .ok()
                .and_then(|v| mesh.vertices.get(v))
                .map(|v| v.owner)
        };
        let hidden = mesh
            .faces
            .iter()
            .enumerate()
            .map(|(k, f)| {
                let by_bone =
                    f.v.iter()
                        .all(|&v| owner_of(v).is_some_and(|o| owners.contains(&o)));
                let piece = piece_of.get(k);
                let dropped = piece.is_some_and(|p| drop_pieces.contains(p));
                let kept = piece.is_some_and(|p| keep_pieces.contains(p));
                (by_bone || dropped) && !kept
            })
            .collect();
        let only_grip = rules.iter().all(|r| matches!(r, Rule::Grip(_)));
        let source = match (only_grip, hands.len()) {
            (false, _) => Source::Override,
            (true, 0) => Source::Unrecognised,
            (true, n) => Source::VanillaRig(n),
        };
        HandMask {
            hidden,
            hands,
            source,
        }
    }

    /// Whether face `k` is hidden.
    pub fn hides(&self, k: usize) -> bool {
        self.hidden.get(k).copied().unwrap_or(false)
    }

    /// How many faces are hidden.
    pub fn hidden_faces(&self) -> usize {
        self.hidden.iter().filter(|h| **h).count()
    }

    /// `mesh` without the hidden faces: a copy for drawing the gun alone.
    /// Its vertices, texture and their order are the model's, so the
    /// model's animations pose it unchanged.
    pub fn apply(&self, mesh: &Mesh) -> Mesh {
        Mesh {
            vertices: mesh.vertices.clone(),
            faces: mesh
                .faces
                .iter()
                .enumerate()
                .filter(|(k, _)| !self.hides(*k))
                .map(|(_, f)| *f)
                .collect(),
            texture: mesh.texture.clone(),
        }
    }

    /// The rest position of each recognised hand (the middle of its
    /// vertices, in the model's own units): where a held gun's grip is.
    pub fn hand_centres(&self, mesh: &Mesh) -> Vec<[f32; 3]> {
        self.hands
            .iter()
            .filter_map(|&o| {
                let end = o.saturating_add(VANILLA_RIG.len() as i16);
                let mut sum = [0.0f32; 3];
                let mut n = 0.0f32;
                for v in mesh.vertices.iter().filter(|v| (o..end).contains(&v.owner)) {
                    sum[0] += v.x;
                    sum[1] += v.y;
                    sum[2] += v.z;
                    n += 1.0;
                }
                (n > 0.0).then(|| sum.map(|s| s / n))
            })
            .collect()
    }
}

impl Default for HandMask {
    /// Nothing hidden.
    fn default() -> Self {
        HandMask {
            hidden: vec![],
            hands: vec![],
            source: Source::Unrecognised,
        }
    }
}

#[cfg(test)]
mod tests;
