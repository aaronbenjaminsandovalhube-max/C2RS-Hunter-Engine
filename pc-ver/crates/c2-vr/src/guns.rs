//! Guns held in VR (GAMEPLAN "Hands-on hunting"): each weapon's `.CAR`
//! drawn without the hunter's arms, which the tracked hands replace. The
//! arms are found by `c2_core::hands` (the original hand rig, or the
//! game's `_HANDS.TXT` overrides under the player's) and left out of a
//! copy of the mesh; the game's file and the flat game's first-person
//! weapon are untouched.
//!
//! Each weapon gets a [`VrKind`]: a real 3D gun that can be held, a
//! picture (a scope weapon, whose flat game shows the scope overlay; a
//! `menu art` rule; a flat model, as some mods ship a sprite), or a 3D
//! gun whose arms weren't found (drawn whole, its arms would float in
//! front of the player's own hands). Only the first is offered in VR.
//! The crossbow has no arms in its model at all, so a bow (`fall`) whose
//! rig isn't recognised is held whole.

use std::path::{Path, PathBuf};

use c2_core::game::WeaponInfo;
use c2_core::hands::{HandMask, Source, VANILLA_RIG};
use c2_core::model::PreparedModel;
use c2_formats::car::Car;
use c2_formats::hands::Hands;
use c2_formats::res_txt::ResData;
use glam::Vec3;

/// What a weapon is in VR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VrKind {
    /// A 3D gun that can be held: its arms were left out (or it has none).
    Model,
    /// Only a picture: a scope weapon, a `menu art` rule or a flat model.
    Picture,
    /// A 3D gun whose arms weren't found.
    NoArms,
}

impl VrKind {
    /// Why it can't be held, for the hunt setup screen (empty when it can).
    pub fn reason(self) -> &'static str {
        match self {
            VrKind::Model => "",
            VrKind::Picture => "Picture only",
            VrKind::NoArms => "Arms not found",
        }
    }
}

/// One weapon as held in VR.
pub struct HeldGun {
    pub name: String,
    /// The gun without the arms, in the prepared models' units
    /// (`PreparedModel::from_mesh`). Its vertices are the model's, so the
    /// model's animations pose it.
    pub model: PreparedModel,
    /// The weapon's animations (none drawn yet: VR has no reloading).
    pub car: Car,
    /// Where the hand that holds the grip rests (prepared units); none
    /// when no hand was recognised.
    pub grip: Option<Vec3>,
    /// The end of the barrel (prepared units): where shots start.
    pub muzzle: Option<Vec3>,
    /// The longest side of a recognised hand (prepared units), which
    /// gives the gun its real size; none without a recognised hand.
    pub hand_size: Option<f32>,
    /// What decided which parts were left out.
    pub source: Source,
    pub kind: VrKind,
}

/// A point in the model's file units as the prepared models place it
/// (`x * 2, y * 2, z * -2`, `model.rs: from_mesh`).
fn prepared(p: [f32; 3]) -> Vec3 {
    Vec3::new(p[0] * 2.0, p[1] * 2.0, -p[2] * 2.0)
}

impl HeldGun {
    /// `car` (the weapon `info`, whose file is `id`, `sha256:<hex>`)
    /// prepared to hold, under `overrides`.
    pub fn new(info: &WeaponInfo, car: Car, id: &str, overrides: &Hands) -> Self {
        let mask = HandMask::new(&car.mesh, id, overrides);
        let shown = mask.apply(&car.mesh);
        let gun: Vec<Vec3> = c2_core::dhc::specimen::used_points(
            &shown
                .vertices
                .iter()
                .map(|v| [v.x, v.y, v.z])
                .collect::<Vec<_>>(),
            &shown.faces,
        )
        .into_iter()
        .map(prepared)
        .collect();
        // A bow's model has no arms: held whole.
        let armless = mask.source == Source::Unrecognised && info.fall;
        let kind = if info.optic || overrides.menu_art(id) || flat(&gun) {
            VrKind::Picture
        } else if mask.source == Source::Unrecognised && !armless {
            VrKind::NoArms
        } else {
            VrKind::Model
        };
        // The grip: of the recognised hands, the one nearest the gun's
        // middle (the pistol's other hand supports it from the side);
        // without one, where a hand would hold the stock.
        let mid = gun.iter().fold(Vec3::ZERO, |s, p| s + *p) / gun.len().max(1) as f32;
        let grip = mask
            .hand_centres(&car.mesh)
            .into_iter()
            .map(prepared)
            .min_by(|a, b| a.distance(mid).total_cmp(&b.distance(mid)))
            .or_else(|| (kind == VrKind::Model).then(|| stock_grip(&gun)).flatten());
        let hand_size = mask.hands.first().and_then(|&o| hand_size(&car.mesh, o));
        HeldGun {
            name: info.name.clone(),
            model: PreparedModel::from_mesh(&shown),
            car,
            grip,
            muzzle: muzzle(&gun),
            hand_size,
            source: mask.source,
            kind,
        }
    }

    /// Whether it can be held in VR.
    pub fn holdable(&self) -> bool {
        self.kind == VrKind::Model
    }
}

/// Whether the points lie in a plane (a picture on a quad), or are too
/// few to be a model.
fn flat(points: &[Vec3]) -> bool {
    let Some((lo, hi)) = bounds(points) else {
        return true;
    };
    let size = hi - lo;
    points.len() < 4 || size.min_element() <= size.max_element() * 0.001
}

fn bounds(points: &[Vec3]) -> Option<(Vec3, Vec3)> {
    let first = *points.first()?;
    Some(
        points
            .iter()
            .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))),
    )
}

/// The muzzle: the middle of the points at the front end (prepared models
/// face -Z), within 3% of the gun's length.
fn muzzle(points: &[Vec3]) -> Option<Vec3> {
    let (lo, hi) = bounds(points)?;
    let reach = (hi.z - lo.z) * 0.03;
    let front: Vec<Vec3> = points
        .iter()
        .copied()
        .filter(|p| p.z <= lo.z + reach)
        .collect();
    Some(front.iter().fold(Vec3::ZERO, |s, p| s + *p) / front.len().max(1) as f32)
}

/// Where a hand holds a gun with no hands in its model: a quarter of the
/// way from the back, in the middle, low (under the stock).
fn stock_grip(points: &[Vec3]) -> Option<Vec3> {
    let (lo, hi) = bounds(points)?;
    let z = hi.z - (hi.z - lo.z) * 0.25;
    let slab = (hi.z - lo.z) * 0.08;
    let near: Vec<Vec3> = points
        .iter()
        .copied()
        .filter(|p| (p.z - z).abs() <= slab)
        .collect();
    let (nlo, nhi) = bounds(&near).unwrap_or((lo, hi));
    Some(Vec3::new(
        (nlo.x + nhi.x) * 0.5,
        nlo.y + (nhi.y - nlo.y) * 0.3,
        z,
    ))
}

/// The longest side of the hand rig starting at bone `o`, without its
/// first bone (the forearm), in prepared units.
fn hand_size(mesh: &c2_formats::model::Mesh, o: i16) -> Option<f32> {
    let end = o.saturating_add(VANILLA_RIG.len() as i16);
    let points: Vec<Vec3> = mesh
        .vertices
        .iter()
        .filter(|v| v.owner > o && v.owner < end)
        .map(|v| prepared([v.x, v.y, v.z]))
        .collect();
    let (lo, hi) = bounds(&points)?;
    let size = (hi - lo).max_element();
    (size > 0.0).then_some(size)
}

/// A real hand, wrist to fingertip, in metres.
const HAND_M: f32 = 0.19;

/// The size of each of `guns`, in metres per prepared unit: from its own
/// hand, else the middle of the others', else the flat game's (the world's
/// units, which the first-person weapon shares).
pub fn scales(guns: &[Option<HeldGun>]) -> Vec<f32> {
    let mut known: Vec<f32> = guns
        .iter()
        .flatten()
        .filter_map(|g| g.hand_size)
        .map(|s| HAND_M / s)
        .collect();
    known.sort_by(f32::total_cmp);
    let fallback = known
        .get(known.len() / 2)
        .copied()
        .unwrap_or(1.0 / crate::terrain::UNITS_PER_M);
    guns.iter()
        .map(|g| {
            g.as_ref()
                .and_then(|g| g.hand_size)
                .map_or(fallback, |s| HAND_M / s)
        })
        .collect()
}

/// The player's own rules file (`c2-pc hands` writes it): `hands.txt` in
/// the user data folder, found as `c2-pc`'s `save::data_dir` finds it.
fn user_hands() -> Hands {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    base.map(|b| b.join("c2rs").join(c2_formats::hands::USER_FILE))
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| Hands::parse(&b))
        .unwrap_or_default()
}

/// The rules of the first `_HANDS.TXT` in `huntdat`, under the player's
/// `user` (but not under the instance's entries the build marked).
fn overrides(huntdat: &[PathBuf], user: &Hands) -> Hands {
    huntdat
        .iter()
        .find_map(|d| {
            crate::hunt::find_file(d, c2_formats::hands::PATH.trim_start_matches("HUNTDAT/"))
        })
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| Hands::parse(&b))
        .unwrap_or_default()
        .with_user(user)
}

/// The game's weapons (`res`'s, in order) as held guns, read from the
/// first of `huntdat` (overlays first) that has each file; the overrides
/// from the first `_HANDS.TXT`, under the player's own. None where a
/// weapon's model doesn't load.
pub fn load(huntdat: &[PathBuf], res: &ResData) -> Vec<Option<HeldGun>> {
    let overrides = overrides(huntdat, &user_hands());
    res.weapons
        .iter()
        .map(|d| {
            let info = WeaponInfo::from_def(d);
            let path = huntdat.iter().find_map(|h| {
                let dir = crate::hunt::find_file(h, "WEAPONS")?;
                crate::hunt::find_file(&dir, &info.file)
            })?;
            read(&info, &path, &overrides)
        })
        .collect()
}

fn read(info: &WeaponInfo, path: &Path, overrides: &Hands) -> Option<HeldGun> {
    let bytes = std::fs::read(path).ok()?;
    match c2_formats::car::parse(&bytes) {
        Ok(car) => Some(HeldGun::new(
            info,
            car,
            &c2_mods::recipe::sha256(&bytes),
            overrides,
        )),
        Err(e) => {
            println!("{}: {e}", path.display());
            None
        }
    }
}

/// One line on what was prepared: each gun and what it is in VR.
pub fn summary(guns: &[Option<HeldGun>]) -> String {
    let parts: Vec<String> = guns
        .iter()
        .flatten()
        .map(|g| {
            let how = match (g.kind, g.source) {
                (VrKind::Picture, _) => "picture only, not holdable".to_string(),
                (VrKind::NoArms, _) => "arms not found, not holdable".to_string(),
                (VrKind::Model, Source::VanillaRig(n)) => format!("{n} hand(s) left out"),
                (VrKind::Model, Source::Override) => "parts left out by _HANDS.TXT".to_string(),
                (VrKind::Model, Source::Unrecognised) => "no arms, held whole".to_string(),
            };
            format!("{} ({how}, {} faces)", g.name.trim(), g.model.faces.len())
        })
        .collect();
    format!("VR guns: {}", parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_core::hands::VANILLA_RIG;
    use c2_formats::model::{Face, Mesh, Vertex};

    /// Bones `first..` with `counts` vertices, one strip of faces, at `x`.
    fn part(m: &mut Mesh, first: i16, counts: &[usize], x: f32) {
        let start = m.vertices.len();
        for (k, &n) in counts.iter().enumerate() {
            for _ in 0..n {
                let i = m.vertices.len() as f32;
                m.vertices.push(Vertex {
                    x: x + i % 2.0 * 0.5,
                    y: i,
                    z: 1.0 + i % 5.0,
                    owner: first + k as i16,
                    hide: 0,
                });
            }
        }
        for i in start..m.vertices.len() - 2 {
            let i = i as i32;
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

    fn info(name: &str, optic: bool, fall: bool) -> WeaponInfo {
        WeaponInfo::from_def(&c2_formats::res_txt::WeaponDef {
            name: Some(name.into()),
            optic: Some(if optic { 1.0 } else { 0.0 }),
            fall: Some(fall as i32),
            ..Default::default()
        })
    }

    /// A box of `n` points `size` long (along z), with faces over them all.
    fn boxy(m: &mut Mesh, owner: i16, size: [f32; 3]) {
        let start = m.vertices.len() as i32;
        for k in 0..8 {
            m.vertices.push(Vertex {
                x: if k & 1 == 0 { 0.0 } else { size[0] },
                y: if k & 2 == 0 { 0.0 } else { size[1] },
                z: if k & 4 == 0 { 0.0 } else { size[2] },
                owner,
                hide: 0,
            });
        }
        for f in [
            [0, 1, 2],
            [1, 3, 2],
            [4, 5, 6],
            [5, 7, 6],
            [0, 4, 1],
            [1, 4, 5],
        ] {
            m.faces.push(Face {
                v: f.map(|v| start + v),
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

    fn car(mesh: Mesh) -> Car {
        Car {
            name_raw: [0; 32],
            mesh,
            animations: vec![],
            sounds: vec![],
            anim_sounds: None,
            trailing: Vec::new(),
        }
    }

    #[test]
    fn the_pistol_is_held_by_the_hand_on_its_grip() {
        // The original pistol's layout: a hand on the grip (bones 0-22),
        // the gun (23-25), the supporting hand off to the side (26-48).
        let mut m = Mesh::default();
        part(&mut m, 0, &VANILLA_RIG, 1.0);
        part(&mut m, 23, &[136, 52, 8], 0.0);
        part(&mut m, 26, &VANILLA_RIG, -30.0);
        let g = HeldGun::new(
            &info("Pistol", false, false),
            car(m.clone()),
            "sha256:aa",
            &Hands::default(),
        );
        assert!(g.holdable());
        assert!(g.hand_size.is_some());
        assert_eq!(g.source, Source::VanillaRig(2));
        assert_eq!(g.model.faces.len(), 136 + 52 + 8 - 2);
        let grip = g.grip.unwrap();
        assert!(
            (grip.x - 2.5).abs() < 0.1,
            "the grip hand (x = 1 and up), in prepared units: {grip}"
        );
        assert_eq!(g.car.mesh, m, "the model kept whole for its animations");
    }

    #[test]
    fn a_gun_without_a_recognised_rig_is_not_holdable() {
        let mut m = Mesh::default();
        part(&mut m, 0, &[300], 0.0);
        part(&mut m, 0, &[120], -20.0);
        let lever = info("Lever action", false, false);
        let g = HeldGun::new(&lever, car(m.clone()), "sha256:bb", &Hands::default());
        assert!(!g.holdable());
        assert_eq!(g.kind, VrKind::NoArms);
        assert_eq!(g.grip, None);
        assert_eq!(g.model.faces.len(), m.faces.len(), "drawn whole");
        // With an override naming its arm piece, it is.
        let h = Hands::parse(b"model sha256:bb\ndrop piece 1\n");
        let g = HeldGun::new(&lever, car(m), "sha256:bb", &h);
        assert!(g.holdable());
        assert_eq!(g.model.faces.len(), 298);
        assert!(summary(&[Some(g), None]).contains("Lever action (parts left out"));
    }

    #[test]
    fn the_crossbow_has_no_arms_and_is_held_whole() {
        // A stock and a bow, no hand rig: a bow (`fall`) is held whole.
        let mut m = Mesh::default();
        boxy(&mut m, 0, [4.0, 6.0, 60.0]);
        boxy(&mut m, 1, [40.0, 2.0, 3.0]);
        let g = HeldGun::new(
            &info("Crossbow", false, true),
            car(m.clone()),
            "sha256:cc",
            &Hands::default(),
        );
        assert_eq!(g.kind, VrKind::Model);
        assert_eq!(g.source, Source::Unrecognised);
        assert_eq!(g.model.faces.len(), m.faces.len(), "nothing left out");
        let grip = g.grip.expect("a grip under the stock");
        let muzzle = g.muzzle.unwrap();
        assert!(muzzle.z < grip.z, "the muzzle is in front (-Z) of the grip");
        assert!(summary(&[Some(g)]).contains("held whole"));
        // The same model without the bow flag is a gun whose arms are lost.
        let g = HeldGun::new(
            &info("Mystery", false, false),
            car(m),
            "sha256:cc",
            &Hands::default(),
        );
        assert_eq!(g.kind, VrKind::NoArms);
        assert_eq!(g.grip, None);
    }

    #[test]
    fn pictures_are_told_from_models() {
        let mut gun = Mesh::default();
        part(&mut gun, 0, &VANILLA_RIG, 1.0);
        boxy(&mut gun, 23, [3.0, 8.0, 50.0]);
        // A scope weapon: the flat game shows a picture (the scope overlay).
        let g = HeldGun::new(
            &info("Sniper", true, false),
            car(gun.clone()),
            "sha256:dd",
            &Hands::default(),
        );
        assert_eq!((g.kind, g.kind.reason()), (VrKind::Picture, "Picture only"));
        // A `menu art` rule marks the same.
        let h = Hands::parse(b"model sha256:dd\nmenu art\n");
        let g = HeldGun::new(
            &info("Rifle", false, false),
            car(gun.clone()),
            "sha256:dd",
            &h,
        );
        assert_eq!(g.kind, VrKind::Picture);
        // A flat model (a sprite on a quad) too.
        let mut sprite = Mesh::default();
        boxy(&mut sprite, 0, [30.0, 10.0, 0.0]);
        let g = HeldGun::new(
            &info("Sprite gun", false, true),
            car(sprite),
            "sha256:ee",
            &Hands::default(),
        );
        assert_eq!(g.kind, VrKind::Picture);
        // The real 3D gun is a model.
        let g = HeldGun::new(
            &info("Rifle", false, false),
            car(gun),
            "sha256:dd",
            &Hands::default(),
        );
        assert_eq!(g.kind, VrKind::Model);
        assert_eq!(g.kind.reason(), "");
    }

    #[test]
    fn guns_are_sized_by_their_hands() {
        let mut m = Mesh::default();
        part(&mut m, 0, &VANILLA_RIG, 1.0);
        boxy(&mut m, 23, [3.0, 8.0, 50.0]);
        let with_hand = HeldGun::new(
            &info("Rifle", false, false),
            car(m),
            "sha256:ff",
            &Hands::default(),
        );
        let size = with_hand.hand_size.unwrap();
        let mut bow = Mesh::default();
        boxy(&mut bow, 0, [4.0, 6.0, 60.0]);
        let bow = HeldGun::new(
            &info("Crossbow", false, true),
            car(bow),
            "sha256:cc",
            &Hands::default(),
        );
        let s = scales(&[Some(with_hand), None, Some(bow)]);
        assert_eq!(s[0], HAND_M / size);
        assert_eq!(s[2], s[0], "a gun without hands borrows the others' size");
        assert_eq!(s[1], s[0]);
        assert_eq!(scales(&[None]), vec![1.0 / crate::terrain::UNITS_PER_M]);
    }

    #[test]
    fn the_instances_rules_outrank_the_players_in_vr() {
        let dir = std::env::temp_dir().join(format!("c2-vr-hands-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("_HANDS.TXT"),
            "model sha256:aa\nscope instance\ndrop piece 1\nmodel sha256:bb\ndrop piece 2\n",
        )
        .unwrap();
        let user = Hands::parse(b"model sha256:aa\nkeep all\nmodel sha256:bb\nkeep all\n");
        let h = overrides(std::slice::from_ref(&dir), &user);
        std::fs::remove_dir_all(&dir).ok();
        assert!(!h
            .rules_for("sha256:aa")
            .any(|r| *r == c2_formats::hands::Rule::KeepAll));
        assert!(h
            .rules_for("sha256:bb")
            .any(|r| *r == c2_formats::hands::Rule::KeepAll));
    }
}
