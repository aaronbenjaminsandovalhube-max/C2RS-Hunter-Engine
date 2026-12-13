//! `c2-pc script-test --synthetic`: a small game made by our own writers,
//! so the conformance tests run where there are no game files (CI). One
//! flat, dry map, one weapon and one plant eater with the Parasaurolophus'
//! AI; its model is a single point with enough animations for any AI. The
//! map has a fog volume and a water type for the weather's tests, which no
//! cell uses.

use std::path::Path;

use anyhow::{Context, Result};
use c2_formats::car::{self, Animation, Car};
use c2_formats::map::{self, Map, CELLS, HALF_CELLS};
use c2_formats::model::{Mesh, Vertex};
use c2_formats::rsc::{self, Rsc};

const RES: &str = "weapons {
{
 name = 'Pistol'
 file = 'pistol.car'
 power = 1
 prec = 1
 loud = 1
 rate = 1
 shots = 6
}
}
characters {
{
 name = 'Synthosaurus'
 file = 'synth.car'
 ai = 10
 health = 100
 mass = 1
 length = 4
 radius = 64
 basescore = 10
 smell = 0.5
 hear = 0.5
 look = 0.5
 scale0 = 800
 scaleA = 600
}
}
prices {
 start = 100
 area = 10
 dino = 20
 weapon = 5
}
.
";

/// A model of one point, with 24 two-frame animations.
fn model() -> Vec<u8> {
    let mut name_raw = [0u8; 32];
    name_raw[..5].copy_from_slice(b"stand");
    car::write(&Car {
        name_raw: [0; 32],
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
        animations: (0..24)
            .map(|_| Animation {
                name_raw,
                kps: 10,
                frames: 2,
                data: vec![0; 6],
            })
            .collect(),
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

/// A flat map with no water and no objects; one fog volume and one water
/// type that no cell has.
fn area() -> (Vec<u8>, Vec<u8>) {
    let map = Map {
        height: vec![10; CELLS],
        texture1: vec![0; CELLS],
        texture2: vec![0; CELLS],
        objects: vec![c2_core::area::NO_OBJECT; CELLS],
        flags: vec![0; CELLS],
        light: [vec![128; CELLS], vec![128; CELLS], vec![128; CELLS]],
        water: vec![c2_core::area::NO_WATER; CELLS],
        object_height: vec![0; CELLS],
        fogs: vec![0; HALF_CELLS],
        ambient: vec![0; HALF_CELLS],
    };
    let rsc = Rsc {
        fade_rgb: [[0; 3]; 3],
        trans_rgb: [[0; 3]; 3],
        textures: vec![vec![0; 128 * 128]],
        objects: vec![],
        skies: [vec![0; 256 * 256], vec![0; 256 * 256], vec![0; 256 * 256]],
        sky_map: vec![0; 128 * 128],
        fogs: vec![rsc::Fog {
            rgb: 0x0080_8080,
            y_begin: 20.0,
            mortal: 0,
            transp: 0.5,
            f_limit: 100.0,
        }],
        random_sounds: vec![],
        ambients: vec![],
        waters: vec![rsc::Water {
            texture_index: 0,
            level: 5,
            transp: 0.5,
            fog_rgb: 0,
        }],
    };
    (map::write(&map), rsc::write(&rsc))
}

/// Writes the game into `dir` (a new folder).
pub fn write(dir: &Path) -> Result<()> {
    let (map, rsc) = area();
    let model = model();
    let files: [(&str, &[u8]); 5] = [
        ("HUNTDAT/_RES.TXT", RES.as_bytes()),
        ("HUNTDAT/synth.car", &model),
        ("HUNTDAT/WEAPONS/pistol.car", &model),
        ("HUNTDAT/AREAS/AREA1.MAP", &map),
        ("HUNTDAT/AREAS/AREA1.RSC", &rsc),
    ];
    for (name, bytes) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}
