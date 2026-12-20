//! Golden hashes of every model-texture path at today's 256x256 size, on
//! synthetic input (no game data): `PreparedModel::from_mesh` for `.CAR` /
//! `.3DF` / `.RSC` meshes and distance sprites, and the phone import
//! (`mobile::car_from`: decode, nearest-neighbour resample to 256 columns,
//! RGB555, see-through faces) at several source sizes.
//!
//! HDTEX (`docs/TEST-INVENTORY.md`, "Model texture goldens") must leave
//! every hash here unchanged: the 256 path stays byte-identical. A changed hash
//! means vanilla or imported output changed; explain it in `DECISIONS.md`
//! before updating the table. The real-data counterpart is
//! `c2-mods/tests/real_model_textures.rs`.
#![allow(clippy::expect_used)]

use c2_core::model::{sprite_mesh, PreparedModel, MODEL_TEXTURE_SIZE};
use c2_formats::model::{face_flags, Face, Mesh, Vertex, TEXTURE_WIDTH};
use c2_formats::{car, mobile, rsc::SPRITE_SIZE};

/// FNV-1a, 64-bit: small, stable, no dependency.
fn fnv(bytes: impl IntoIterator<Item = u8>) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn hash_u16(t: &[u16]) -> String {
    fnv(t.iter().flat_map(|v| v.to_le_bytes()))
}

/// Vertex indices, UVs (exact `f32` bits) and flags of the prepared faces.
fn hash_faces(p: &PreparedModel) -> String {
    fnv(p.faces.iter().flat_map(|f| {
        let mut b = Vec::new();
        f.v.iter().for_each(|v| b.extend(v.to_le_bytes()));
        f.uv.iter()
            .flatten()
            .for_each(|c| b.extend(c.to_bits().to_le_bytes()));
        b.extend(f.flags.to_le_bytes());
        b
    }))
}

/// Integer UVs and flags of a `.CAR` mesh's faces (what the import writes).
fn hash_car_faces(m: &Mesh) -> String {
    fnv(m.faces.iter().flat_map(|f| {
        let mut b = Vec::new();
        f.tu.iter()
            .chain(&f.tv)
            .for_each(|c| b.extend(c.to_le_bytes()));
        b.extend(f.flags.to_le_bytes());
        b
    }))
}

/// xorshift32: the same pseudo-random texels on every machine.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

/// `rows` rows of RGB555 texels, with key texels (0) and opaque black
/// sprinkled in.
fn texels(rows: usize, seed: u32) -> Vec<u16> {
    let mut r = Rng(seed);
    (0..rows * TEXTURE_WIDTH)
        .map(|i| match i % 37 {
            0 => 0,
            1 => 0x8000,
            _ => (r.next() & 0x7fff) as u16,
        })
        .collect()
}

/// A 4x4 grid of quads (32 faces) over the whole texture, UVs in the
/// file's integer texels (0..=255), `flags` on every face.
fn grid_mesh(texture: Vec<u16>, flags: impl Fn(usize) -> u16) -> Mesh {
    let at = [0, 64, 128, 192, 255];
    let mut vertices = Vec::new();
    for y in 0..5 {
        for x in 0..5 {
            vertices.push(Vertex {
                x: x as f32 * 10.0,
                y: y as f32 * 10.0,
                z: (x + y) as f32,
                owner: 0,
                hide: 0,
            });
        }
    }
    let mut faces = Vec::new();
    for cy in 0..4 {
        for cx in 0..4 {
            let i = |x: usize, y: usize| (y * 5 + x) as i32;
            let (u0, u1, v0, v1) = (at[cx], at[cx + 1], at[cy], at[cy + 1]);
            for (v, tu, tv) in [
                (
                    [i(cx, cy), i(cx + 1, cy), i(cx + 1, cy + 1)],
                    [u0, u1, u1],
                    [v0, v0, v1],
                ),
                (
                    [i(cx, cy), i(cx + 1, cy + 1), i(cx, cy + 1)],
                    [u0, u1, u0],
                    [v0, v1, v1],
                ),
            ] {
                let n = faces.len();
                faces.push(Face {
                    v,
                    tu,
                    tv,
                    flags: flags(n),
                    dmask: 0,
                    distant: 0,
                    next: 0,
                    group: 0,
                    reserved: [0; 12],
                });
            }
        }
    }
    Mesh {
        vertices,
        faces,
        texture,
    }
}

/// A `.3dn` of [`grid_mesh`]'s geometry (no flags: the import sets them).
fn grid_3dn() -> Vec<u8> {
    let m = grid_mesh(Vec::new(), |_| 0);
    let mut d = Vec::new();
    for n in [m.vertices.len() as i32, m.faces.len() as i32, 0] {
        d.extend(n.to_le_bytes());
    }
    d.extend([0; 36]); // name (empty) and reserved
    for v in &m.vertices {
        for c in [v.x, v.y, v.z] {
            d.extend(c.to_le_bytes());
        }
        d.extend([0; 4]);
    }
    for f in &m.faces {
        for i in f.v {
            d.extend(i.to_le_bytes());
        }
        for k in 0..3 {
            d.extend((f.tu[k] as u16).to_le_bytes());
            d.extend((f.tv[k] as u16).to_le_bytes());
        }
        d.extend(0u16.to_le_bytes());
        d.extend([0; 26]);
    }
    d
}

/// RGBA pixels, top row first: a clear dim top-left quarter (faces there
/// become see-through), a clear but bright column band (keeps its colour),
/// opaque black texels, and noise.
fn rgba(w: usize, h: usize, seed: u32) -> Vec<[u8; 4]> {
    let mut r = Rng(seed);
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let n = r.next().to_le_bytes();
            px.push(if x < w / 4 && y < h / 4 {
                [n[0] % 40, n[1] % 40, n[2] % 40, 0]
            } else if (w / 2..w / 2 + w / 16).contains(&x) {
                [200 | n[0], 200 | n[1], 200 | n[2], n[3] % 128]
            } else if (x + y) % 29 == 0 {
                [0, 0, 0, 255]
            } else {
                [n[0], n[1], n[2], 255]
            });
        }
    }
    px
}

fn crt(w: usize, h: usize, bpp: u8, px: &[[u8; 4]]) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend((w as u16).to_le_bytes());
    d.extend((h as u16).to_le_bytes());
    d.push(bpp);
    for p in px {
        d.extend(&p[..usize::from(bpp / 8)]);
    }
    d
}

/// A 32-bit raw TGA, bottom row first (the default origin).
fn tga(w: usize, h: usize, px: &[[u8; 4]]) -> Vec<u8> {
    let mut d = vec![0, 0, 2];
    d.extend([0; 9]);
    d.extend((w as u16).to_le_bytes());
    d.extend((h as u16).to_le_bytes());
    d.extend([32, 8]);
    for y in (0..h).rev() {
        for p in &px[y * w..y * w + w] {
            d.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    d
}

struct Apk {
    texture_path: &'static str,
    texture: Vec<u8>,
}

impl mobile::Assets for Apk {
    fn get(&self, path: &str) -> Option<Vec<u8>> {
        match path {
            "assets/models/characters/golden.3dn" => Some(grid_3dn()),
            p if p == self.texture_path => Some(self.texture.clone()),
            _ => None,
        }
    }
}

fn import(texture_path: &'static str, texture: Vec<u8>) -> car::Car {
    let cat = mobile::Cat {
        model: "golden.3dn".into(),
        ..Default::default()
    };
    mobile::car_from(
        &cat,
        &Apk {
            texture_path,
            texture,
        },
    )
    .expect("synthetic import")
}

/// Compares `got` with `want`; on a difference prints the whole table as
/// it is now, ready to paste, and fails.
fn check(got: &[(String, String)], want: &[(&str, &str)]) {
    let differ = got.len() != want.len()
        || got
            .iter()
            .zip(want)
            .any(|((gk, gv), (wk, wv))| gk != wk || gv != wv);
    if differ {
        for ((k, v), w) in got
            .iter()
            .zip(want.iter().map(Some).chain(std::iter::repeat(None)))
        {
            let mark = match w {
                Some((wk, wv)) if wk == k && wv == v => "",
                _ => "  // CHANGED",
            };
            eprintln!("    (\"{k}\", \"{v}\"),{mark}");
        }
        panic!(
            "model texture output changed (table above). The 256x256 path must stay \
             byte-identical; see docs/TEST-INVENTORY.md, \"Model texture goldens\"."
        );
    }
}

#[test]
fn model_texture_size_is_256() {
    // HDTEX may add larger buckets beside it; this default must not move.
    assert_eq!(TEXTURE_WIDTH, 256, "c2_formats::model::TEXTURE_WIDTH");
    assert_eq!(
        MODEL_TEXTURE_SIZE, 256,
        "c2_core::model::MODEL_TEXTURE_SIZE"
    );
    assert_eq!(SPRITE_SIZE, 128, "c2_formats::rsc::SPRITE_SIZE");
}

const PREPARED: &[(&str, &str)] = &[
    ("full-256/rgba", "4833a1bae241067c"),
    ("full-256/faces", "c7bbf867726a2aa5"),
    ("opacity-256/rgba", "ee8ba40e0be4146c"),
    ("opacity-256/faces", "12f5b10007085065"),
    ("short-64/rgba", "998f3655120f6358"),
    ("short-64/faces", "7d858ac98389c695"),
    ("tall-300/rgba", "30e86f1143cf2f1e"),
    ("tall-300/faces", "c7bbf867726a2aa5"),
    ("untextured/rgba", "9c735bed0a722325"),
    ("untextured/faces", "c7bbf867726a2aa5"),
    ("sprite/rgba", "2a3ab84ed1dc4d85"),
    ("sprite/faces", "d6518cf15ae0a737"),
];

#[test]
fn prepared_models_match_their_golden_hashes() {
    use face_flags::{DOUBLE_SIDE, OPACITY, TRANSPARENT};
    let cases: [(&str, Mesh); 6] = [
        ("full-256", grid_mesh(texels(256, 1), |_| 0)),
        (
            "opacity-256",
            grid_mesh(texels(256, 2), |n| match n % 4 {
                0 => OPACITY,
                1 => TRANSPARENT,
                2 => DOUBLE_SIDE,
                _ => 0,
            }),
        ),
        ("short-64", grid_mesh(texels(64, 3), |_| OPACITY)),
        ("tall-300", grid_mesh(texels(300, 4), |_| 0)),
        ("untextured", grid_mesh(Vec::new(), |_| 0)),
        (
            "sprite",
            sprite_mesh(
                &grid_mesh(Vec::new(), |_| 0),
                &texels(SPRITE_SIZE * SPRITE_SIZE / TEXTURE_WIDTH, 5),
            ),
        ),
    ];
    let mut got = Vec::new();
    for (name, mesh) in &cases {
        let p = PreparedModel::from_mesh(mesh);
        assert_eq!(
            p.texture_rgba.len(),
            MODEL_TEXTURE_SIZE * MODEL_TEXTURE_SIZE * 4,
            "{name}: prepared texture is 256x256 RGBA8"
        );
        got.push((format!("{name}/rgba"), fnv(p.texture_rgba.iter().copied())));
        got.push((format!("{name}/faces"), hash_faces(&p)));
    }
    check(&got, PREPARED);
}

const IMPORTED: &[(&str, &str)] = &[
    ("crt32-256x256/car-texture", "a1ad648e8c978b32"),
    ("crt32-256x256/car-faces", "5f18860ee2ed25f5"),
    ("crt32-256x256/rgba", "43830b21109c465d"),
    ("crt32-256x256/faces", "8fb5d5fa20865951"),
    ("crt32-512x512/car-texture", "3017283afb9b61df"),
    ("crt32-512x512/car-faces", "06ba2b247ce9b8e5"),
    ("crt32-512x512/rgba", "a550695f48949823"),
    ("crt32-512x512/faces", "67d17b1ba2da5cd5"),
    ("crt32-1024x1024/car-texture", "5a485773e80ae285"),
    ("crt32-1024x1024/car-faces", "da09b2374ed95a7d"),
    ("crt32-1024x1024/rgba", "5a76f6b2fa0a3596"),
    ("crt32-1024x1024/faces", "37064bd3b7d116dd"),
    ("crt32-128x128/car-texture", "9dd9f65ae3c3df45"),
    ("crt32-128x128/car-faces", "af4d648251e9795d"),
    ("crt32-128x128/rgba", "284ada16abc29445"),
    ("crt32-128x128/faces", "774a2d74f8769e89"),
    ("crt32-512x256/car-texture", "7180fe8093aabfac"),
    ("crt32-512x256/car-faces", "066d16ab3b065c08"),
    ("crt32-512x256/rgba", "8e55315d044b1a35"),
    ("crt32-512x256/faces", "4441b50f42c21114"),
    ("crt32-256x512/car-texture", "39f02f45b2ce6f7f"),
    ("crt32-256x512/car-faces", "2d45f8757c9d6cfd"),
    ("crt32-256x512/rgba", "76f8838c79baded9"),
    ("crt32-256x512/faces", "5b9cb62075e4f5fd"),
    ("crt32-300x200/car-texture", "7d0f9566a3eaf277"),
    ("crt32-300x200/car-faces", "af4d648251e9795d"),
    ("crt32-300x200/rgba", "7a91c560dfcff7a2"),
    ("crt32-300x200/faces", "774a2d74f8769e89"),
    ("crt24-512x512/car-texture", "590124495aaddd9e"),
    ("crt24-512x512/car-faces", "5ec844ee0d2af3c5"),
    ("crt24-512x512/rgba", "64531fcbbdf1f82e"),
    ("crt24-512x512/faces", "c7bbf867726a2aa5"),
    ("tga32-256x256/car-texture", "5b3a8dcac9a1fef8"),
    ("tga32-256x256/car-faces", "1a6af98888a3326d"),
    ("tga32-256x256/rgba", "05c54d94c61054d8"),
    ("tga32-256x256/faces", "d6a47431c74ae215"),
];

#[test]
fn phone_imports_match_their_golden_hashes() {
    const CRT: &str = "assets/textures/characters/golden.crt";
    const TGA: &str = "assets/textures/characters/golden.tga";
    // (label, file, bytes, rows of the `.CAR` texture: `h * 256 / w`).
    let mut cases: Vec<(String, &'static str, Vec<u8>, usize)> = Vec::new();
    for (w, h) in [
        (256, 256),
        (512, 512),
        (1024, 1024),
        (128, 128),
        (512, 256),
        (256, 512),
        (300, 200),
    ] {
        let px = rgba(w, h, (w * 7 + h) as u32);
        cases.push((
            format!("crt32-{w}x{h}"),
            CRT,
            crt(w, h, 32, &px),
            h * 256 / w,
        ));
    }
    cases.push((
        "crt24-512x512".into(),
        CRT,
        crt(512, 512, 24, &rgba(512, 512, 9)),
        256,
    ));
    cases.push((
        "tga32-256x256".into(),
        TGA,
        tga(256, 256, &rgba(256, 256, 11)),
        256,
    ));

    let mut got = Vec::new();
    for (label, path, data, rows) in cases {
        let c = import(path, data);
        assert_eq!(
            c.mesh.texture.len(),
            rows * TEXTURE_WIDTH,
            "{label}: the .CAR texture is 256 wide, {rows} rows"
        );
        let p = PreparedModel::from_mesh(&c.mesh);
        got.push((format!("{label}/car-texture"), hash_u16(&c.mesh.texture)));
        got.push((format!("{label}/car-faces"), hash_car_faces(&c.mesh)));
        got.push((format!("{label}/rgba"), fnv(p.texture_rgba.iter().copied())));
        got.push((format!("{label}/faces"), hash_faces(&p)));
    }
    check(&got, IMPORTED);
}

/// The import's resample is nearest-neighbour from the top-left texel of
/// each source block, not an average: stated directly, so a filter change
/// fails here with a readable message as well as in the hashes.
#[test]
fn phone_import_resample_is_nearest_neighbour() {
    let rgb555 = |p: [u8; 4]| {
        ((u16::from(p[0] >> 3) << 10) | (u16::from(p[1] >> 3) << 5) | u16::from(p[2] >> 3)).max(1)
    };
    for (w, h) in [(512, 512), (1024, 1024), (128, 128), (512, 256)] {
        let px = rgba(w, h, 77);
        let c = import("assets/textures/characters/golden.crt", crt(w, h, 32, &px));
        let rows = h * 256 / w;
        for y in (0..rows).step_by(5) {
            for x in (0..256).step_by(3) {
                let (sx, sy) = (x * w / 256, y * w / 256);
                let src = px[sy.min(h - 1) * w + sx];
                if src[3] < 128 {
                    continue; // the see-through rule, pinned by the hashes
                }
                assert_eq!(
                    c.mesh.texture[y * 256 + x],
                    rgb555(src),
                    "{w}x{h}: texel ({x}, {y}) is not source ({sx}, {sy})"
                );
            }
        }
    }
}
