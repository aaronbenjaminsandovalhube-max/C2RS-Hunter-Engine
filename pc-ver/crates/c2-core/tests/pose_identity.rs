//! `pose` also drives the hit tests, so optimising it may not change a bit of
//! its output. `reference` is the straightforward form of
//! `CreateChMorphedModel`; both are run over varied inputs.

use c2_core::dino::pose::{self, Rig};
use c2_core::dino::{anim, reach, Character, PMORPH_TIME};
use c2_core::model::car_anim_duration_ms;
use c2_core::rng::MsRand;
use c2_formats::car::{Animation, Car};
use c2_formats::model::{Mesh, Vertex};

/// The same maths as the library: without `std` it uses `libm`, whose last
/// bits differ from the platform's.
#[cfg(feature = "std")]
fn sin_cos(a: f32) -> (f32, f32) {
    a.sin_cos()
}
#[cfg(not(feature = "std"))]
fn sin_cos(a: f32) -> (f32, f32) {
    libm::sincosf(a)
}
#[cfg(feature = "std")]
fn sin(a: f32) -> f32 {
    a.sin()
}
#[cfg(not(feature = "std"))]
fn sin(a: f32) -> f32 {
    libm::sinf(a)
}
#[cfg(feature = "std")]
fn cos(a: f32) -> f32 {
    a.cos()
}
#[cfg(not(feature = "std"))]
fn cos(a: f32) -> f32 {
    libm::cosf(a)
}

fn frame(car: &Car, phase: usize, ftime: i32) -> Option<(&[i16], usize, f32)> {
    let a = car.animations.get(phase)?;
    let vc = car.mesh.vertices.len();
    if a.frames == 0 || a.data.len() < a.frames * vc * 3 {
        return None;
    }
    let t = car_anim_duration_ms(a).max(1) as i64;
    let cur = (a.frames as i64 - 1) * i64::from(ftime.max(0)) * 256 / t;
    let f0 = ((cur >> 8) as usize).min(a.frames - 1);
    let k2 = (cur & 0xff) as f32 / 256.0;
    Some((&a.data, f0, k2))
}

fn sample(data: &[i16], f0: usize, frames_vc: (usize, usize), k2: f32, v: usize) -> [f32; 3] {
    let (frames, vc) = frames_vc;
    let f1 = (f0 + 1).min(frames - 1);
    let (k1, k2) = ((1.0 - k2) / 8.0, k2 / 8.0);
    let a = (f0 * vc + v) * 3;
    let b = (f1 * vc + v) * 3;
    let m = |k: usize| f32::from(data[a + k]) * k1 + f32::from(data[b + k]) * k2;
    [m(0), m(1), -m(2)]
}

fn reference(c: &Character, car: &Car, rig: Rig<'_>) -> Option<Vec<[f32; 3]>> {
    let vc = car.mesh.vertices.len();
    let (phase, prev_phase) = (anim(rig.anims, c.phase), anim(rig.anims, c.prev_phase));
    let (data, f0, k2) = frame(car, phase, c.ftime)?;
    let frames = car.animations[phase].frames;
    let pmorph = c.phase != c.prev_phase && c.pp_morph_time < PMORPH_TIME;
    let prev = if pmorph {
        frame(car, prev_phase, c.prev_pf_time).map(|f| (f, car.animations[prev_phase].frames))
    } else {
        None
    };
    let pmk1 = c.pp_morph_time as f32 / PMORPH_TIME as f32;
    let pmk2 = 1.0 - pmk1;

    let scale = c.scale;
    let bend = if rig.dont_bend { 0.0 } else { c.bend };
    let (sb, cb) = (sin(c.beta) * scale, cos(c.beta) * scale);
    let (sg, cg) = sin_cos(c.gamma);
    let vertex = |v| {
        let [mut x, mut y, mut z] = sample(data, f0, (frames, vc), k2, v);
        if let Some(((pd, pf0, pk2), pframes)) = prev {
            let [px, py, pz] = sample(pd, pf0, (pframes, vc), pk2, v);
            x = x * pmk1 + px * pmk2;
            y = y * pmk1 + py * pmk2;
            z = z * pmk1 + pz * pmk2;
        }
        let mut zz = z;
        let mut xx = cg * x - sg * y;
        let yy = cg * y + sg * x;
        let fi = if z > 0.0 {
            (z / 240.0).min(1.0)
        } else {
            (z / 380.0).max(-1.0)
        } * bend;
        let (bs, bc) = sin_cos(fi);
        let bx = bc * xx - bs * zz;
        let bz = bc * zz + bs * xx;
        zz = bz;
        xx = bx;
        [xx * scale, cb * yy - sb * zz, cb * zz + sb * yy]
    };
    Some((0..vc).map(vertex).collect())
}

/// A number in `-limit..limit`.
fn spread(rng: &mut MsRand, limit: f32) -> f32 {
    (rng.rand() as f32 / 16384.0 - 1.0) * limit
}

fn pick<T: Copy>(rng: &mut MsRand, from: &[T]) -> T {
    from[rng.rand() as usize % from.len()]
}

/// Coordinates (in eighths) with plenty of zeros, both bend ends exactly
/// (240 and -380 units) and their neighbours, and large values.
fn coordinate(rng: &mut MsRand) -> i16 {
    match rng.rand() % 3 {
        0 => pick(
            rng,
            &[
                0, 1, -1, 1919, 1920, 1921, -1919, -1920, -1921, 3039, 3040, 3041, -3040,
            ],
        ),
        1 => spread(rng, 4000.0) as i16,
        _ => spread(rng, 32000.0) as i16,
    }
}

fn car(rng: &mut MsRand, vertices: usize) -> Car {
    let animations = (0..3)
        .map(|_| {
            let frames = 1 + rng.rand() as usize % 4;
            Animation {
                name_raw: [0; 32],
                kps: 1 + rng.rand() % 20,
                frames,
                data: (0..frames * vertices * 3)
                    .map(|_| coordinate(rng))
                    .collect(),
            }
        })
        .collect();
    let rest = Vertex {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        owner: 0,
        hide: 0,
    };
    Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![rest; vertices],
            ..Default::default()
        },
        animations,
        sounds: vec![],
        anim_sounds: None,
        trailing: vec![],
    }
}

fn character(rng: &mut MsRand) -> Character {
    let angle = |rng: &mut MsRand| match rng.rand() % 4 {
        0 => 0.0,
        1 => -0.0,
        2 => spread(rng, 0.7),
        _ => spread(rng, 7.0),
    };
    Character {
        // One past the last animation: an invalid clip.
        phase: rng.rand() as usize % 4,
        prev_phase: rng.rand() as usize % 4,
        ftime: rng.rand() % 3000 - 100,
        prev_pf_time: rng.rand() % 3000 - 100,
        pp_morph_time: pick(rng, &[0, 1, 64, 128, 255, PMORPH_TIME, 1000]),
        scale: pick(rng, &[1.0, 0.5, 1.37, 4.0]),
        beta: angle(rng),
        gamma: angle(rng),
        bend: angle(rng),
        ..Default::default()
    }
}

fn bits(v: Option<&[[f32; 3]]>) -> Option<Vec<[u32; 3]>> {
    v.map(|v| v.iter().map(|p| p.map(f32::to_bits)).collect())
}

#[test]
fn pose_is_bit_identical_to_the_reference() {
    let mut rng = MsRand::new(0xC2);
    let mut out = Vec::new();
    let (mut posed, mut blended, mut bent, mut straight) = (0, 0, 0, 0);
    for n in 0..4000 {
        let car = car(&mut rng, 1 + n % 64);
        let c = character(&mut rng);
        let rig = Rig {
            anims: pick(&mut rng, &[&[][..], &[2, 0, 1][..]]),
            dont_bend: rng.rand() % 4 == 0,
        };
        let expected = reference(&c, &car, rig);
        let expected = bits(expected.as_deref());
        assert_eq!(
            bits(pose::pose(&c, &car, rig).as_deref()),
            expected,
            "case {n}"
        );
        assert_eq!(
            bits(pose::pose_into(&c, &car, rig, &mut out)),
            expected,
            "case {n}, reused storage"
        );
        if expected.is_some() {
            posed += 1;
            blended += usize::from(c.phase != c.prev_phase && c.pp_morph_time < PMORPH_TIME);
            if rig.dont_bend || c.bend == 0.0 {
                straight += 1;
            } else {
                bent += 1;
            }
        }
    }
    // The inputs reach every path.
    assert!(posed > 1000 && blended > 300 && bent > 300 && straight > 300);
}

/// Culling by `reach` must never drop an animal that has a vertex in view.
#[test]
fn no_pose_reaches_past_the_draw_radius() {
    let mut rng = MsRand::new(0xC3);
    for n in 0..2000 {
        let car = car(&mut rng, 1 + n % 32);
        let c = character(&mut rng);
        let Some(posed) = pose::pose(&c, &car, Rig::default()) else {
            continue;
        };
        let model = reach::model_reach(&car);
        let radius = reach::draw_radius(model, c.scale);
        for [x, y, z] in posed {
            let far = (x * x + y * y + z * z).sqrt();
            // Rounding aside, within the model's own reach at this scale.
            assert!(far <= model * c.scale * 1.0001, "case {n}: {far}");
            assert!(far < radius, "case {n}: {far} >= {radius}");
        }
    }
}

#[test]
fn reach_covers_the_rest_pose_twice_over_and_never_shrinks() {
    let mut rng = MsRand::new(1);
    let mut model = car(&mut rng, 1);
    model.mesh.vertices[0].x = 100.0;
    model.animations.clear();
    // Loaded at 200 units; twice that.
    assert_eq!(reach::model_reach(&model), 400.0);
    model.animations.push(Animation {
        name_raw: [0; 32],
        kps: 1,
        frames: 1,
        data: vec![0, 0, -8000],
    });
    assert_eq!(reach::model_reach(&model), 1000.0);
    assert_eq!(reach::draw_radius(1000.0, 2.0), 2000.0 + c2_core::CELL);
    assert_eq!(reach::draw_radius(1000.0, 0.5), 1000.0 + c2_core::CELL);
}
