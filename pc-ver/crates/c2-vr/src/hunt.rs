//! The hunt's simulation in the headset: `c2_core::game::Hunt`, the same
//! as the PC's, ticked every 10 ms (`c2-pc hunt_view.rs: TICK_MS`) with the
//! hunter where the head is. The menu's setup picks the area, time of day,
//! animals, observer mode and the weapons (held as `held.rs` says); there
//! are no calls in VR yet.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Result};
use c2_core::area::Area;
use c2_core::dino::{pose, DinoInfo, Herd, PlaceOptions, Species};
use c2_core::game::{GameEvent, Hunt, HuntInput, HuntOptions, WeaponAnims, WeaponInfo, Weapons};
use c2_core::model::PreparedModel;
use c2_core::player::Player;
use c2_core::rng::MsRand;
use c2_core::CELL;
use c2_formats::bits::Bits;
use c2_formats::car::{self, Car};
use c2_formats::res_txt::ResTxt;
use c2_formats::rules::Rules;
use glam::Vec3;

use crate::animals::Posed;

const TICK_MS: f32 = 10.0;
/// `RenderCharacterPost` draws characters with a fixed light of 210.
const CHAR_LIGHT: f32 = 210.0 / 255.0;

/// `name` (a file name or a relative path, either slash) in `dir`, each
/// part matched ignoring case (`c2-pc area_view.rs: find_file`).
pub(crate) fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut cur = dir.to_path_buf();
    let mut any = false;
    for part in name
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
    {
        cur = crate::panel::find_ci(&cur, part)?;
        any = true;
    }
    any.then_some(cur)
}

/// The game's characters (`_RES.TXT` and their `.CAR`s), read once.
pub struct Roster {
    pub species: Vec<Species>,
    /// Per species; `None` if its `.CAR` didn't load.
    pub cars: Vec<Option<(Car, PreparedModel)>>,
    /// `_PREDATION.TXT` (an instance setting), when the game has one.
    pub predation: Option<Vec<u8>>,
    /// Bounded fleeing's limits (`_FLEE.TXT` or the built-in ones), when
    /// the player asked for it (`c2-vr play --bounded-flee`).
    pub flee: Option<Box<c2_core::dino::flee::FleeTable>>,
    /// The game's weapons as held guns, arms left out (`guns.rs`); none
    /// where a model doesn't load.
    pub guns: Vec<Option<crate::guns::HeldGun>>,
    /// Per gun: metres to one of its prepared units (`guns::scales`).
    pub gun_scales: Vec<f32>,
    /// The weapons' definitions and animation times (`_RES.TXT`'s order).
    pub weapon_infos: Vec<WeaponInfo>,
    pub weapon_anims: Vec<WeaponAnims>,
}

impl Roster {
    /// From the first of `huntdat` (overlays first) with a `_RES.TXT`.
    pub fn load(huntdat: &[PathBuf], bounded_flee: bool) -> Result<Self> {
        let (dir, res) = huntdat
            .iter()
            .find_map(|d| Some((d, find_file(d, "_RES.TXT")?)))
            .ok_or_else(|| anyhow!("no _RES.TXT in the game's HUNTDAT"))?;
        let res = ResTxt::parse(&String::from_utf8_lossy(&std::fs::read(&res)?))?.to_data();
        let (mut species, mut cars) = (Vec::new(), Vec::new());
        for def in &res.characters {
            let info = DinoInfo::from_def(def);
            let car = huntdat
                .iter()
                .chain(std::iter::once(dir))
                .find_map(|d| find_file(d, &info.file))
                .and_then(|p| match std::fs::read(&p).map(|d| car::parse(&d)) {
                    Ok(Ok(c)) => Some(c),
                    Ok(Err(e)) => {
                        println!("{}: {e}", p.display());
                        None
                    }
                    Err(e) => {
                        println!("{}: {e}", p.display());
                        None
                    }
                });
            let empty = Car {
                name_raw: [0; 32],
                mesh: Default::default(),
                animations: vec![],
                sounds: vec![],
                anim_sounds: None,
                trailing: Vec::new(),
            };
            species.push(Species::new(info, car.as_ref().unwrap_or(&empty)));
            cars.push(car.map(|c| {
                let p = PreparedModel::from_mesh(&c.mesh);
                (c, p)
            }));
        }
        // Menu prices: predation ranks the animals by them.
        let menu = huntdat
            .iter()
            .find_map(|d| find_file(d, "_MENU.TXT"))
            .or_else(|| find_file(dir, "_RES.TXT"))
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|d| ResTxt::parse(&String::from_utf8_lossy(&d)).ok())
            .map(|r| c2_formats::menu_txt::MenuData::from_res(&r));
        if let Some(menu) = &menu {
            c2_core::game::price_species(&mut species, menu);
        }
        let predation = huntdat
            .iter()
            .find_map(|d| find_file(d, "_PREDATION.TXT"))
            .and_then(|p| std::fs::read(p).ok());
        let flee = bounded_flee.then(|| {
            let bytes = huntdat
                .iter()
                .find_map(|d| find_file(d, "_FLEE.TXT"))
                .and_then(|p| std::fs::read(p).ok());
            c2_core::dino::flee::FleeTable::load(bytes.as_deref(), &species)
        });
        let guns = crate::guns::load(huntdat, &res);
        println!("{}", crate::guns::summary(&guns));
        let weapon_infos: Vec<WeaponInfo> = res.weapons.iter().map(WeaponInfo::from_def).collect();
        let weapon_anims = weapon_infos
            .iter()
            .zip(&guns)
            .map(|(i, g)| {
                g.as_ref()
                    .map_or_else(WeaponAnims::default, |g| WeaponAnims::from_car(i, &g.car))
            })
            .collect();
        Ok(Self {
            species,
            cars,
            predation,
            flee,
            gun_scales: crate::guns::scales(&guns),
            guns,
            weapon_infos,
            weapon_anims,
        })
    }

    /// The prepared models, a texture layer each (`animals::Animals`): the
    /// characters', then the guns' ([`Roster::gun_model`]).
    pub fn models(&self) -> Vec<Option<&PreparedModel>> {
        self.cars
            .iter()
            .map(|c| c.as_ref().map(|(_, p)| p))
            .chain(self.guns.iter().map(|g| g.as_ref().map(|g| &g.model)))
            .collect()
    }

    /// Weapon `k`'s model among [`Roster::models`].
    pub fn gun_model(&self, k: usize) -> usize {
        self.cars.len() + k
    }

    /// Weapon `k` held where `place` puts it, posed for drawing.
    pub fn posed_gun(&self, k: usize, place: &crate::held::Place) -> Option<Posed> {
        let g = self.guns.get(k)?.as_ref()?;
        Some(Posed {
            model: self.gun_model(k),
            positions: g
                .model
                .positions
                .iter()
                .map(|p| place.point(Vec3::from(*p)).to_array())
                .collect(),
            offset: [0.0; 3],
            turns: 0.0,
            light: CHAR_LIGHT,
        })
    }
}

/// The hunt's options: the original's defaults (VR reads no player
/// settings), with the instance's locks.
fn options(targets: Bits, observer: bool, locks: &Rules) -> HuntOptions {
    let mut opts = HuntOptions {
        targets,
        observer,
        ..Default::default()
    };
    opts.apply_content_locks(locks);
    opts
}

/// A hunt going on.
pub struct HuntWorld {
    pub hunt: Hunt,
    acc_ms: f32,
    /// Each character's place before the last tick (drawn between it and
    /// now, as the PC's camera is: ticks and frames don't line up).
    prev: Vec<[f32; 3]>,
    events: Vec<GameEvent>,
}

impl HuntWorld {
    /// A new hunt with the hunter at world (`x`, `z`): `targets` a bit per
    /// AI (none: the original's random mix); an observer's animals ignore
    /// the hunter. `locks` are the instance's on blood and the death
    /// animation; `weapons` a bit per weapon carried.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        area: &Area,
        roster: &Roster,
        x: f32,
        z: f32,
        seed: u32,
        targets: Bits,
        observer: bool,
        locks: &Rules,
        weapons: Bits,
    ) -> Self {
        let cell = ((x / CELL) as u16, (z / CELL) as u16);
        let mut player = Player::new(area, cell);
        (player.x, player.z) = (x, z);
        let mut rng = MsRand::new(seed);
        let mut herd = Herd {
            species: roster.species.clone(),
            chars: Vec::new(),
            demo_index: None,
            ..Default::default()
        };
        herd.predation = roster
            .predation
            .as_deref()
            .and_then(|b| c2_core::dino::predation::load(b, &herd.species));
        herd.flee = roster.flee.clone();
        let room = c2_core::profile::new_player("", 0, 0);
        herd.place(
            area,
            (x, z),
            &mut rng,
            PlaceOptions {
                density: room.options.dens,
                opt_agres: room.options.agres,
                targets,
                max_ambient: None,
            },
        );
        println!(
            "Placed {} animals{}.",
            herd.chars.len(),
            if observer {
                " (observer: they ignore you)"
            } else {
                ""
            }
        );
        let opts = options(targets, observer, locks);
        let weapons = Weapons::new(
            roster.weapon_infos.clone(),
            roster.weapon_anims.clone(),
            weapons,
            false,
        );
        let hunt = Hunt::new(area, player, herd, weapons, rng, opts, room);
        Self {
            prev: hunt.herd.chars.iter().map(|c| c.pos).collect(),
            hunt,
            acc_ms: 0.0,
            events: Vec::new(),
        }
    }

    /// The hunter is dead and the death animation is off: nothing is shown.
    pub fn blacked_out(&self) -> bool {
        self.hunt.death.is_some() && !self.hunt.opts.death_anim
    }

    /// Advances the hunt by `dt` seconds with the hunter's head at `head`
    /// (world) looking along `heading` (0 looks to -z), and the hands'
    /// `input` (what is pressed this frame goes to the first tick only).
    pub fn step(
        &mut self,
        area: &Area,
        roster: &Roster,
        head: Vec3,
        heading: f32,
        dt: f32,
        mut input: HuntInput,
    ) {
        let cars: Vec<Option<&Car>> = roster
            .cars
            .iter()
            .map(|c| c.as_ref().map(|(c, _)| c))
            .collect();
        self.acc_ms = (self.acc_ms + dt * 1000.0).min(250.0);
        while self.acc_ms >= TICK_MS {
            let p = &mut self.hunt.player;
            (p.x, p.z) = (head.x, head.z);
            // The PC's camera yaw is -alpha.
            p.alpha = -heading;
            (p.vspeed, p.sspeed) = (0.0, 0.0);
            self.prev.clear();
            self.prev.extend(self.hunt.herd.chars.iter().map(|c| c.pos));
            self.hunt
                .tick(area, &cars, &input, TICK_MS as i32, &mut self.events);
            input.toggle_weapon = false;
            input.select_weapon = None;
            self.events.clear();
            self.acc_ms -= TICK_MS;
        }
    }

    /// The characters within `radius` (world units) of `eye`, posed.
    pub fn posed(&self, roster: &Roster, eye: Vec3, radius: f32) -> Vec<Posed> {
        let t = self.acc_ms / TICK_MS;
        let herd = &self.hunt.herd;
        let mut out = Vec::new();
        for (i, c) in herd.chars.iter().enumerate() {
            let pos = match self.prev.get(i) {
                Some(&p) if herd.chars.len() == self.prev.len() => {
                    Vec3::from(p).lerp(Vec3::from(c.pos), t)
                }
                _ => Vec3::from(c.pos),
            };
            let d = pos - eye;
            if d.x * d.x + d.z * d.z > radius * radius {
                continue;
            }
            let Some(Some((car, prepared))) = roster.cars.get(c.ctype) else {
                continue;
            };
            let rig = herd
                .species
                .get(c.ctype)
                .map(Species::rig)
                .unwrap_or_default();
            out.push(Posed {
                model: c.ctype,
                positions: pose::pose(c, car, rig).unwrap_or_else(|| prepared.positions.clone()),
                offset: pos.to_array(),
                turns: pose::quarter_turns(c),
                light: CHAR_LIGHT,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vr_hunt_obeys_the_instances_locks() {
        let free = options(Bits::NONE, false, &Rules::default());
        assert!(free.blood && free.death_anim);
        let locked = Rules::parse(b"lock blood 0\nlock death_animation 0\n");
        let o = options(Bits::NONE, false, &locked);
        assert!(!o.blood && !o.death_anim);
    }
}
