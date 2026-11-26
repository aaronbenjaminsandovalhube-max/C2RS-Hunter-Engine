//! Synthetic files the Wii U host tests load: models and a flat map. The
//! test declares `mod install;` itself.
#![allow(clippy::expect_used, dead_code)]

use c2_formats::car::{self, Animation, Car};
use c2_formats::map::{self, Map, CELLS, HALF_CELLS};
use c2_formats::model::{Mesh, Vertex};
use c2_formats::rsc::{self, Rsc};

/// A model that loads, told from every other by its vertex's `x`.
pub fn tagged(tag: u8) -> Vec<u8> {
    let mut name_raw = [0u8; 32];
    name_raw[..5].copy_from_slice(b"stand");
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![Vertex {
                x: f32::from(tag),
                y: 0.0,
                z: 0.0,
                owner: 0,
                hide: 0,
            }],
            faces: vec![],
            texture: vec![],
        },
        // Enough for any animation index an AI or a weapon asks for.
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

/// A flat, dry map a hunt can start on.
pub fn area() -> (Vec<u8>, Vec<u8>) {
    let map = Map {
        height: vec![10; CELLS],
        texture1: vec![0; CELLS],
        texture2: vec![0; CELLS],
        objects: vec![c2_core::area::NO_OBJECT; CELLS],
        flags: vec![0; CELLS],
        light: [vec![128; CELLS], vec![128; CELLS], vec![128; CELLS]],
        water: vec![0; CELLS],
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
        fogs: vec![],
        random_sounds: vec![],
        ambients: vec![],
        waters: vec![],
    };
    (map::write(&map), rsc::write(&rsc))
}

pub fn info() -> crate::install::Info {
    crate::install::Info {
        areas: vec!["AREA1".into()],
        ..Default::default()
    }
}
