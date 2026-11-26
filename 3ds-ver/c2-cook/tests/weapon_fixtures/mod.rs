//! Synthetic games for the per-hunt weapon model tests: real `.CAR`, `.MAP`
//! and `.RSC` bytes our own writers make, so the cooker can cook them.
#![allow(clippy::expect_used, dead_code)]

use std::path::{Path, PathBuf};

use c2_formats::car::{self, Animation, Car, Sound, ANIFX_SLOTS};
use c2_formats::map::{self, Map, CELLS, HALF_CELLS};
use c2_formats::model::{Face, Mesh, Vertex};
use c2_formats::rsc::{self, Rsc};

/// A model: `skin` colours its texture; `body` sets its mesh, animations,
/// animation table and sounds. Two models of one body differ by skin alone.
pub fn model(skin: u8, body: u8) -> Vec<u8> {
    let verts = 3 + usize::from(body);
    let vertex = |i: usize| Vertex {
        x: (i + usize::from(body)) as f32,
        y: i as f32,
        z: 0.0,
        owner: 0,
        hide: 0,
    };
    let mut name_raw = [0u8; 32];
    name_raw[..5].copy_from_slice(b"model");
    let animations = (0..4 + usize::from(body % 3))
        .map(|a| Animation {
            name_raw,
            kps: 10 + i32::from(body),
            frames: 2 + a,
            data: vec![i16::from(body) * 100 + a as i16; (2 + a) * verts * 3],
        })
        .collect::<Vec<_>>();
    // Sound `k` is `k + 1` times as long, so no two bodies' sound sets match.
    let sounds = (0..3 + usize::from(body % 2))
        .map(|k| Sound {
            name_raw,
            pcm: (0..(k + 1) * 256)
                .flat_map(|s| ((s as i16).wrapping_mul(i16::from(body) + 7)).to_le_bytes())
                .collect(),
        })
        .collect::<Vec<_>>();
    let mut table = [-1i32; ANIFX_SLOTS];
    for (a, t) in table.iter_mut().take(animations.len()).enumerate() {
        *t = ((a + usize::from(body)) % sounds.len()) as i32;
    }
    car::write(&Car {
        name_raw,
        mesh: Mesh {
            vertices: (0..verts).map(vertex).collect(),
            faces: vec![Face {
                v: [0, 1, 2],
                tu: [0, 200, 0],
                tv: [0, 0, 3],
                flags: 0,
                dmask: 0,
                distant: 0,
                next: 0,
                group: 0,
                reserved: [0; 12],
            }],
            // Opaque 1555 texels, one colour per skin.
            texture: vec![0x8000 | (u16::from(skin) * 0x0421); 256 * 4],
        },
        animations,
        sounds,
        anim_sounds: Some(table),
        trailing: Vec::new(),
    })
}

/// A flat, dry map and its resources.
fn area() -> (Vec<u8>, Vec<u8>) {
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

pub fn write(root: &Path, path: &str, data: &[u8]) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

/// A weapon definition: its model and `(header, body)` conditional blocks.
pub struct Gun {
    pub name: &'static str,
    pub file: &'static str,
    pub conds: &'static [(&'static str, &'static str)],
}

pub const fn gun(
    name: &'static str,
    file: &'static str,
    conds: &'static [(&'static str, &'static str)],
) -> Gun {
    Gun { name, file, conds }
}

fn definition(g: &Gun) -> String {
    let conds: String = g
        .conds
        .iter()
        .map(|(h, body)| format!(" {h} {{\n  {body}\n }}\n"))
        .collect();
    format!(
        "{{\n name = '{}'\n file = '{}'\n shots = 6\n reload = 1\n power = 1\n{conds}}}\n",
        g.name, g.file
    )
}

/// A game folder named `tag`: `areas` maps, `guns` (the first `listed` on
/// its menu) and the model files `models` (`file`, skin, body).
pub fn game(
    root: &Path,
    tag: &str,
    areas: usize,
    guns: &[Gun],
    listed: usize,
    models: &[(&str, u8, u8)],
) -> PathBuf {
    let dir = root.join(tag);
    let prices = |weapons: usize| {
        let mut s = String::from("prices {\n start = 100\n");
        s += &" area = 7\n".repeat(areas);
        s += " dino = 5\n";
        s += &" weapon = 5\n".repeat(weapons);
        s + " acces = 0\n}\n"
    };
    let weapons: String = guns.iter().map(definition).collect();
    let res = format!(
        "weapons {{\n{weapons}}}\ncharacters {{\n{{\n name = 'Hunter'\n file = 'hunter.car'\n \
         ai = 0\n}}\n}}\nspawntable {{\n spawngroup {{\n  spawnmax = 3\n }}\n}}\n{}.\n",
        prices(guns.len())
    );
    let named: String = guns[..listed]
        .iter()
        .map(|g| format!("{{\n name = '{}'\n power = 1\n prec = 1.0\n}}\n", g.name))
        .collect();
    let menu = format!(
        "weapons {{\n{named}}}\ncharacters {{\n}}\n{}.\n",
        prices(listed)
    );
    write(&dir, "HUNTDAT/_RES.TXT", res.as_bytes());
    write(&dir, "HUNTDAT/_MENU.TXT", menu.as_bytes());
    write(&dir, "HUNTDAT/hunter.car", &model(1, 1));
    for (file, skin, body) in models {
        write(
            &dir,
            &format!("HUNTDAT/WEAPONS/{file}"),
            &model(*skin, *body),
        );
    }
    let (map, rsc) = area();
    for a in 1..=areas {
        write(&dir, &format!("HUNTDAT/AREAS/AREA{a}.MAP"), &map);
        write(&dir, &format!("HUNTDAT/AREAS/AREA{a}.RSC"), &rsc);
    }
    dir
}

/// A scratch folder, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("c2-cook-wm-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
