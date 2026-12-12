//! What the headset uploads against the shaders that read it, as naga parses
//! them: sizes, offsets and vertex inputs, then the values, on the CPU and
//! (ignored, needing a Vulkan GPU) drawn off screen.

use std::mem::{offset_of, size_of};

use anyhow::Result;
use ash::vk;
use c2_core::area::{Area, TimeOfDay};
use c2_core::CELL;
use glam::{Mat4, Vec3};

use super::{floats, ground_light, terrain_cells, Globals};
use crate::gpu::tests::with_device;
use crate::objects::{Objects, INSTANCE_BYTES, MODEL_ATTRIBUTES, VERTEX_BYTES};
use crate::offscreen_tests::{billboard, Offscreen};
use crate::sky::{Sky, SUN_ATTRIBUTES, SUN_VERTEX_BYTES};
use crate::terrain_chunks::{CHUNK_ATTRIBUTES, CHUNK_BYTES, CHUNK_CELLS, CHUNK_VERTICES};

const COMMON: &str = include_str!("../../c2-pc/src/shaders/common.wgsl");
const TERRAIN: &str = include_str!("../../c2-pc/src/shaders/terrain.wgsl");
const TERRAIN_VR: &str = include_str!("../shaders/terrain_vr.wgsl");
const MODEL: &str = include_str!("../../c2-pc/src/shaders/model.wgsl");
const MODEL_VR: &str = include_str!("../shaders/model_vr.wgsl");
const SKY: &str = include_str!("../../c2-pc/src/shaders/sky.wgsl");

const TIMES: [TimeOfDay; 3] = [TimeOfDay::Dusk, TimeOfDay::Day, TimeOfDay::Night];

fn parse(src: &str) -> naga::Module {
    naga::front::wgsl::parse_str(src).expect("shader parses")
}

#[test]
fn globals_match_the_shader_field_for_field() {
    macro_rules! fields {
        ($($f:ident),*) => {
            [$((stringify!($f), offset_of!(Globals, $f))),*]
        };
    }
    let ours = fields!(
        view_proj, proj, cam_pos, fog_color, fog, misc, daylight, torch, water, sun, moon, reflect,
        lit, shade, sky_k, look
    );
    let module = parse(COMMON);
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, t)| match &t.inner {
            naga::TypeInner::Struct { members, span } if t.name.as_deref() == Some("Globals") => {
                Some((members, *span))
            }
            _ => None,
        })
        .expect("no Globals struct in common.wgsl");
    let theirs: Vec<(&str, usize)> = members
        .iter()
        .map(|m| (m.name.as_deref().unwrap_or(""), m.offset as usize))
        .collect();
    assert_eq!(theirs, ours);
    assert_eq!(span as usize, size_of::<Globals>());

    // `bytes` writes every field, each at its offset.
    let mut g = Globals::default();
    let mark = |a: &mut [f32], v: f32| a.fill(v);
    mark(&mut g.view_proj, 1.0);
    mark(&mut g.proj, 2.0);
    for (i, a) in [
        &mut g.cam_pos,
        &mut g.fog_color,
        &mut g.fog,
        &mut g.misc,
        &mut g.daylight,
        &mut g.torch,
        &mut g.water,
        &mut g.sun,
        &mut g.moon,
        &mut g.reflect,
        &mut g.lit,
        &mut g.shade,
        &mut g.sky_k,
        &mut g.look,
    ]
    .into_iter()
    .enumerate()
    {
        mark(a, 3.0 + i as f32);
    }
    let bytes = g.bytes();
    assert_eq!(bytes.len(), size_of::<Globals>());
    for (i, (name, offset)) in ours.iter().enumerate() {
        assert_eq!(
            bytes[*offset..offset + 4],
            floats(&[1.0 + i as f32]),
            "{name}"
        );
    }
}

/// A flat area whose three light maps differ, from `TIMES`'s `levels`
/// around the middle of the map and 10 elsewhere.
fn lit_area(time: TimeOfDay, levels: [u8; 3]) -> Area {
    let mut area = Area::flat(0);
    area.time = time;
    for (map, level) in area.map.light.iter_mut().zip(levels) {
        map.fill(10);
        for y in 480..544 {
            map[y * 1024 + 480..y * 1024 + 544].fill(level);
        }
    }
    area
}

fn eye_globals(area: &Area) -> Globals {
    Globals::new(
        area,
        Mat4::IDENTITY,
        Mat4::IDENTITY,
        Vec3::ZERO,
        [0.1, 0.2, 0.3],
        1000.0,
        2.0,
    )
}

#[test]
fn a_hunts_globals_have_the_optional_effects_off() {
    for (k, time) in TIMES.into_iter().enumerate() {
        let g = eye_globals(&lit_area(time, [51, 102, 204]));
        let weights: [f32; 3] = std::array::from_fn(|i| f32::from(u8::from(i == k)));
        assert_eq!(g.daylight, [weights[0], weights[1], weights[2], 0.0]);
        let night_vision = f32::from(u8::from(time == TimeOfDay::Night));
        assert_eq!(g.misc, [night_vision, 2.0, 1.0, 1.0]);
        assert_eq!(g.fog, [600.0, 1000.0, 0.0, 0.0]);
        assert_eq!(g.torch, [0.0, 0.0, -1.0, 0.0]);
        assert_eq!(g.water, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!(g.reflect, [0.0; 4]);
        // No script mod's weather: off.
        assert_eq!([g.lit, g.shade, g.sky_k, g.look], [[0.0; 4]; 4]);
        for (v, from) in [(g.sun, time), (g.moon, TimeOfDay::Night)] {
            let d = Vec3::from(from.sun_pos()).normalize();
            assert_eq!(v, d.extend(0.0).to_array());
        }
    }
}

fn word(bytes: &[u8], i: usize) -> u32 {
    u32::from_ne_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("four bytes"))
}

/// The element stride of the storage array `name`.
fn stride(src: &str, name: &str) -> usize {
    let module = parse(src);
    let (_, var) = module
        .global_variables
        .iter()
        .find(|(_, v)| v.name.as_deref() == Some(name))
        .expect("no such binding");
    match module.types[var.ty].inner {
        naga::TypeInner::Array { stride, .. } => stride as usize,
        _ => panic!("{name} is not an array"),
    }
}

#[test]
fn map_records_match_the_shaders() {
    let mut area = lit_area(TimeOfDay::Night, [51, 102, 204]);
    let i = 500 * 1024 + 501;
    area.map.height[i] = 7;
    area.map.texture1[i] = 3;
    area.map.flags[i] = 0x10;
    let cells = area.map.height.len();

    let src = format!("{COMMON}\n{TERRAIN}\n{TERRAIN_VR}");
    let terrain = terrain_cells(&area);
    assert_eq!(terrain.len(), cells * stride(&src, "cells"));
    let record: [u32; 4] = std::array::from_fn(|k| word(&terrain, i * 4 + k));
    // Height, the hunt's time's light, water, its phase.
    let phase = u32::from(area.water_phase(501, 500));
    assert_eq!(record[0], 7 | 204 << 8 | 255 << 16 | phase << 24);
    assert_eq!(record[1], 3 | 0x10 << 16);
    assert_eq!(record[2], 51 | 102 << 8 | 204 << 16);
    assert!(record[3] & 0xffff < 1024 && record[3] >> 16 < 1024);

    let src = format!("{COMMON}\n{MODEL}\n{MODEL_VR}");
    let ground = ground_light(&area);
    assert_eq!(ground.len(), cells * stride(&src, "ground"));
    assert_eq!(word(&ground, i), 51 | 102 << 8 | 204 << 16);
    assert_eq!(word(&ground, 0), 10 | 10 << 8 | 10 << 16);
}

/// `entry`'s vertex inputs: location, scalar kind and component count.
fn inputs(src: &str, entry: &str) -> Vec<(u32, naga::ScalarKind, u32)> {
    fn add(
        module: &naga::Module,
        binding: Option<&naga::Binding>,
        ty: naga::Handle<naga::Type>,
        out: &mut Vec<(u32, naga::ScalarKind, u32)>,
    ) {
        match (binding, &module.types[ty].inner) {
            (Some(&naga::Binding::Location { location, .. }), inner) => out.push(match *inner {
                naga::TypeInner::Scalar(s) => (location, s.kind, 1),
                naga::TypeInner::Vector { size, scalar } => (location, scalar.kind, size as u32),
                _ => panic!("location {location}: not a scalar or vector"),
            }),
            (None, naga::TypeInner::Struct { members, .. }) => {
                for m in members {
                    add(module, m.binding.as_ref(), m.ty, out);
                }
            }
            _ => {} // Built-ins.
        }
    }
    let module = parse(src);
    let entry = module
        .entry_points
        .iter()
        .find(|e| e.name == entry)
        .expect("no such entry point");
    let mut out = Vec::new();
    for a in &entry.function.arguments {
        add(&module, a.binding.as_ref(), a.ty, &mut out);
    }
    out.sort_by_key(|i| i.0);
    out
}

#[test]
fn vertex_attributes_match_the_shaders_inputs() {
    use naga::ScalarKind::{Float, Sint, Uint};
    let described = |attributes: &[vk::VertexInputAttributeDescription], strides: &[u32]| {
        let mut end = vec![0; strides.len()];
        let out: Vec<_> = attributes
            .iter()
            .map(|a| {
                let (kind, n) = match a.format {
                    vk::Format::R32_SFLOAT => (Float, 1),
                    vk::Format::R32G32_SFLOAT => (Float, 2),
                    vk::Format::R32G32B32_SFLOAT => (Float, 3),
                    vk::Format::R32G32B32A32_SFLOAT => (Float, 4),
                    vk::Format::R32_UINT => (Uint, 1),
                    vk::Format::R32G32B32A32_SINT => (Sint, 4),
                    f => panic!("format {f:?}"),
                };
                // Packed, in order.
                assert_eq!(a.offset, end[a.binding as usize], "{}", a.location);
                end[a.binding as usize] += n * 4;
                (a.location, kind, n)
            })
            .collect();
        assert_eq!(end, strides);
        out
    };
    let model = format!("{COMMON}\n{MODEL}\n{MODEL_VR}");
    assert_eq!(
        inputs(&model, "vs"),
        described(&MODEL_ATTRIBUTES, &[VERTEX_BYTES, INSTANCE_BYTES])
    );
    let sky = format!("{COMMON}\n{SKY}");
    assert_eq!(
        inputs(&sky, "vs_sun"),
        described(&SUN_ATTRIBUTES, &[SUN_VERTEX_BYTES])
    );
    assert!(inputs(&sky, "vs_sky").is_empty());
    let terrain = format!("{COMMON}\n{TERRAIN}\n{TERRAIN_VR}");
    for entry in ["vs_ground", "vs_water"] {
        assert_eq!(
            inputs(&terrain, entry),
            described(&CHUNK_ATTRIBUTES, &[CHUNK_BYTES]),
            "{entry}"
        );
    }
}

/// `lod_cell` splits a vertex index into cells of 6 vertices and a chunk's
/// cells into rows: the draw's vertex count and the chunks' spacing follow.
#[test]
fn chunks_have_the_shaders_shape() {
    use naga::{BinaryOperator as Op, Expression, Literal};
    let module = parse(&format!("{COMMON}\n{TERRAIN}\n{TERRAIN_VR}"));
    let (_, lod_cell) = module
        .functions
        .iter()
        .find(|(_, f)| f.name.as_deref() == Some("lod_cell"))
        .expect("no lod_cell in terrain.wgsl");
    let by = |wanted: Op| -> Vec<u32> {
        let e = &lod_cell.expressions;
        e.iter()
            .filter_map(|(_, x)| match *x {
                Expression::Binary { op, right, .. } if op == wanted => match e[right] {
                    Expression::Literal(Literal::U32(n)) => Some(n),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    };
    assert_eq!(by(Op::Modulo), [CHUNK_CELLS]);
    assert_eq!(by(Op::Divide), [6, CHUNK_CELLS]);
    assert_eq!(CHUNK_VERTICES, CHUNK_CELLS * CHUNK_CELLS * 6);
}

/// The sky and a ground-lit object through the headset's own pipelines and
/// globals, at each time of day.
#[test]
#[ignore = "needs a Vulkan GPU"]
fn the_sky_and_ground_light_follow_the_time_of_day() -> Result<()> {
    const SIZE: u32 = 64;
    // Per time: the ground light, then the colours expected (sRGB undone) of
    // a white sky and of a white object under that light.
    let expected = [
        // Under the ground's floor, so lit as 64 (`MIN_TERRAIN_LIGHT`).
        (51, [255, 255, 255], [13, 13, 13]),
        (102, [255, 255, 255], [34, 34, 34]),
        // Night vision: (G/8, G, G/8).
        (204, [2, 255, 2], [2, 154, 2]),
    ];
    with_device(|gpu| {
        for (time, (_, sky_colour, lit)) in TIMES.into_iter().zip(expected) {
            let mut area = lit_area(time, expected.map(|e| e.0));
            area.rsc.skies = std::array::from_fn(|_| vec![0x7fff; 256 * 256]);
            area.rsc.objects = vec![billboard()];
            area.map.objects[512 * 1024 + 512] = 0;
            let at = Vec3::from(area.placements().next().expect("the object").pos);
            assert_eq!(at.x, 512.0 * CELL + 128.0);
            let eye = at + Vec3::Z * 1500.0;
            let view = Mat4::from_translation(-eye);
            let proj = glam::camera::rh::proj::directx::perspective(
                std::f32::consts::FRAC_PI_2,
                1.0,
                16.0,
                30_000.0,
            );
            let globals = Globals::new(&area, view, proj, eye, [0.0; 3], 20_000.0, 0.0);
            let target = Offscreen::new(gpu, SIZE, &globals)?;
            let mut objects = Objects::new(gpu, &area, target.render_pass, target.set_layout)?;
            let mut sky = match Sky::new(gpu, &area, None, target.render_pass, target.set_layout) {
                Ok(s) => s,
                Err(e) => {
                    objects.destroy(gpu);
                    return Err(e);
                }
            };
            objects.prepare(0, eye, 74, 0.0);
            let pixels = target.draw([255, 0, 255, 255], |cmd| {
                sky.draw(gpu, cmd, 0, 0, target.set);
                objects.draw(gpu, cmd, 0, target.set);
            });
            sky.destroy(gpu);
            objects.destroy(gpu);
            let pixels = pixels?;
            let check = |x: u32, y: u32, want: [u8; 3], what: &str| {
                let i = ((y * SIZE + x) * 4) as usize;
                let got = &pixels[i..i + 3];
                assert!(
                    got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 1),
                    "{time:?} {what}: {got:?}, expected {want:?}"
                );
            };
            check(SIZE / 2, 2, sky_colour, "sky");
            check(SIZE / 2, SIZE / 2, lit, "ground-lit object");
        }
        Ok(())
    })
}
