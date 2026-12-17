//! Dedicated synthetic base for multiplayer conformance tests.
//!
//! Provides the canonical 1024 x 1024 synthetic map (`H[cy][cx] = 64 + tri(cx, 12) + tri(cy, 20)`,
//! reverse bit `0x0010` where `(7*cx + 3*cy) % 5 == 0`) and the three `dh:` species with
//! 6, 8, and 4 animation clips matching `tests/conformance/README.md`.

use std::collections::BTreeMap;

use c2_core::area::{Area, TimeOfDay, NO_OBJECT, NO_WATER};
use c2_core::dino::Herd;
use c2_core::game::{Hunt, HuntOptions, Weapons};
use c2_core::player::Player;
use c2_core::rng::MsRand;
use c2_formats::bits::Bits;
use c2_formats::car::{Animation, Car};
use c2_formats::map::{Map, CELLS, HALF_CELLS};
use c2_formats::model::{Mesh, Vertex};
use c2_formats::rsc::Rsc;
use c2_formats::sav::{Save, TrophyItem};
use hnet_proto::ground::{Grid, Rule, Terrain, GRID_SIZE};
use hnet_proto::msg::{IdKind, IdTable, SoundMode};
use hnet_proto::types::Ref;

use crate::Error;

/// The `FMap` bit that marks a reversed cell diagonal in C2RS / PC maps.
const REVERSE_FLAG: u16 = 0x0010;

/// Species definitions in the dedicated synthetic base: `(id, clip_count)`.
pub const SYNTHETIC_SPECIES: [(&str, usize); 3] = [
    ("dh:parasaurolophus", 6),
    ("dh:velociraptor", 8),
    ("dh:dimorphodon", 4),
];

/// Expected hash of the canonical synthetic grid (NETWORK 3.3).
pub const SYNTHETIC_GRID_HASH: &str =
    "46e7502f841d8649585fb8867436f5bde0531f18836c410b61b12573a1d29201";

/// Dedicated synthetic base holding a C2RS [`Area`], [`Car`] models, and [`Hunt`].
pub struct SyntheticBase {
    /// C2RS area built from the canonical synthetic grid.
    pub area: Area,
    /// Synthetic `.CAR` models for the 3 species (6, 8, 4 clips).
    pub cars: Vec<Car>,
    /// C2RS hunt whose `herd` holds the multiplayer puppets.
    pub hunt: Hunt,
    /// Shared-protocol terrain (`Rule::M` over the grid extracted from `area.map`).
    pub terrain: Terrain,
}

/// Mapping from wire `Ref`s to C2RS `ctype` indices and `dh:` species names.
#[derive(Debug, Default)]
pub struct SpeciesMap {
    by_ref: BTreeMap<u16, SpeciesEntry>,
    by_ctype: BTreeMap<usize, SpeciesEntry>,
}

#[derive(Debug, Clone)]
struct SpeciesEntry {
    id: String,
    ctype: usize,
    derived_sounds: bool,
}

impl SyntheticBase {
    /// Builds the dedicated synthetic base in memory.
    pub fn new() -> Result<Self, Error> {
        let map = synthetic_map();
        let grid = grid_from_map(&map)?;
        let rsc = empty_rsc();
        let area = Area::new(map, rsc, TimeOfDay::Day);
        let cars: Vec<Car> = SYNTHETIC_SPECIES
            .iter()
            .map(|(name, clips)| synthetic_car(name, *clips))
            .collect();
        let hunt = Hunt::new(
            &area,
            Player::new(&area, (512, 512)),
            Herd::default(),
            Weapons::new(Vec::new(), Vec::new(), Bits::default(), false),
            MsRand::new(1),
            HuntOptions::default(),
            Save {
                player_name_raw: [0; 128],
                reg_number: 0,
                score: 0,
                rank: 0,
                last: Default::default(),
                total: Default::default(),
                bodies: [TrophyItem::default(); 24],
                options: Default::default(),
            },
        );
        let terrain = Terrain {
            grid,
            rule: Rule::M,
        };
        Ok(Self {
            area,
            cars,
            hunt,
            terrain,
        })
    }

    /// Binds a session's [`IdTable`] to the synthetic base's `ctype`s and validates clip counts.
    pub fn bind_ids(&self, ids: &IdTable) -> Result<SpeciesMap, Error> {
        let mut map = SpeciesMap::default();
        for (idx, entry) in ids.entries.iter().enumerate() {
            if entry.kind != IdKind::Species {
                continue;
            }
            let id = entry.id.as_str();
            let Some(ctype) = SYNTHETIC_SPECIES.iter().position(|(name, _)| *name == id) else {
                return Err(Error::Species {
                    id: id.to_owned(),
                    detail: "unknown species in synthetic base".to_owned(),
                });
            };
            let expected_clips = self.cars[ctype].animations.len();
            let wire_clips = entry.species.as_ref().map_or(0, |s| s.clips.len());
            if wire_clips != expected_clips {
                return Err(Error::Species {
                    id: id.to_owned(),
                    detail: format!(
                        "expected {expected_clips} clips in Car model, wire table has {wire_clips}"
                    ),
                });
            }
            let derived_sounds = entry
                .species
                .as_ref()
                .is_some_and(|s| s.sounds == SoundMode::Derived);
            let info = SpeciesEntry {
                id: id.to_owned(),
                ctype,
                derived_sounds,
            };
            map.by_ref.insert(idx as u16, info.clone());
            map.by_ctype.insert(ctype, info);
        }
        Ok(map)
    }
}

impl SpeciesMap {
    /// Binds a session's [`IdTable`] against an ordered list of species identifiers
    /// (indexed by C2RS `ctype`), returning the map and any unknown species [`Ref`]s.
    pub fn bind_with_unknown(ids: &IdTable, species_ids: &[&str]) -> (Self, Vec<Ref>) {
        let mut map = Self::default();
        let mut unknown = Vec::new();
        for (idx, entry) in ids.entries.iter().enumerate() {
            if entry.kind != IdKind::Species {
                continue;
            }
            let r = Ref(idx as u16);
            let Some(ctype) = species_ids.iter().position(|&id| id == entry.id.as_str()) else {
                unknown.push(r);
                continue;
            };
            let derived_sounds = entry
                .species
                .as_ref()
                .is_some_and(|s| s.sounds == SoundMode::Derived);
            let info = SpeciesEntry {
                id: entry.id.to_string(),
                ctype,
                derived_sounds,
            };
            map.by_ref.insert(r.0, info.clone());
            map.by_ctype.insert(ctype, info);
        }
        (map, unknown)
    }

    /// C2RS `ctype` for a wire species `Ref`.
    pub fn ctype_for(&self, r: Ref) -> Option<usize> {
        self.by_ref.get(&r.0).map(|e| e.ctype)
    }

    /// Content id for a C2RS `ctype`.
    pub fn id_for_ctype(&self, ctype: usize) -> Option<&str> {
        self.by_ctype.get(&ctype).map(|e| e.id.as_str())
    }

    /// Whether the species derives clip sounds from clip changes/wraps (`sounds == 0`).
    pub fn derived_sounds(&self, ctype: usize) -> bool {
        self.by_ctype.get(&ctype).is_some_and(|e| e.derived_sounds)
    }
}

/// Builds the canonical synthetic `Map` (`CELLS` = 1024 x 1024).
pub fn synthetic_map() -> Map {
    fn tri(v: usize, p: usize) -> usize {
        ((v / 2 + p) % (2 * p)).abs_diff(p)
    }

    let mut height = vec![0u8; CELLS];
    let mut flags = vec![0u16; CELLS];
    for cy in 0..GRID_SIZE {
        for cx in 0..GRID_SIZE {
            let idx = cy * GRID_SIZE + cx;
            height[idx] = (64 + tri(cx, 12) + tri(cy, 20)) as u8;
            if (7 * cx + 3 * cy) % 5 == 0 {
                flags[idx] = REVERSE_FLAG;
            }
        }
    }

    Map {
        height,
        texture1: vec![0; CELLS],
        texture2: vec![0; CELLS],
        objects: vec![NO_OBJECT; CELLS],
        flags,
        light: [vec![128; CELLS], vec![128; CELLS], vec![128; CELLS]],
        water: vec![NO_WATER; CELLS],
        object_height: vec![0; CELLS],
        fogs: vec![0; HALF_CELLS],
        ambient: vec![0; HALF_CELLS],
    }
}

/// Extracts an `hnet_proto::ground::Grid` from a C2RS `Map`.
pub fn grid_from_map(map: &Map) -> Result<Grid, Error> {
    let reverse: Vec<u8> = map
        .flags
        .iter()
        .map(|&f| u8::from((f & REVERSE_FLAG) != 0))
        .collect();
    Grid::new(&map.height, &reverse)
        .ok_or_else(|| Error::Dump("map does not have 1024 x 1024 cells".to_owned()))
}

fn empty_rsc() -> Rsc {
    Rsc {
        fade_rgb: [[0; 3]; 3],
        trans_rgb: [[0; 3]; 3],
        textures: vec![vec![0; 128 * 128]],
        objects: vec![],
        skies: [vec![0; 256 * 256], vec![0; 256 * 256], vec![0; 256 * 256]],
        sky_map: vec![0; 128 * 128],
        fogs: vec![],
        random_sounds: vec![],
        ambients: vec![],
        waters: vec![],
    }
}

fn synthetic_car(name: &str, clip_count: usize) -> Car {
    let mut name_raw = [0u8; 32];
    let bytes = name.as_bytes();
    let len = bytes.len().min(32);
    name_raw[..len].copy_from_slice(&bytes[..len]);

    let mut anim_name = [0u8; 32];
    anim_name[..4].copy_from_slice(b"clip");

    Car {
        name_raw,
        mesh: Mesh {
            vertices: vec![Vertex {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                owner: 0,
                hide: 0,
            }],
            faces: vec![],
            texture: vec![],
        },
        animations: (0..clip_count)
            .map(|_| Animation {
                name_raw: anim_name,
                kps: 10,
                frames: 2,
                data: vec![0; 6],
            })
            .collect(),
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    }
}
