//! The PC's world shaders, checked without a GPU: they parse and validate as
//! the renderer assembles them, and none reads a storage buffer, which some
//! drivers lack in the vertex stage (Mesa's r600; `docs/DECISIONS.md`
//! 2026-11-21). The map data goes through textures instead.

use super::shadow::SHADOW_WGSL;
use super::terrain::TERRAIN_WGSL;
use super::*;

/// Every source `shader()` builds, and the composite's, by label.
fn world_shaders() -> [(&'static str, String); 7] {
    [
        ("shadows", shader_source(SHADOW_WGSL)),
        (
            "streaks",
            shader_source(include_str!("shaders/streaks.wgsl")),
        ),
        ("terrain", shader_source(TERRAIN_WGSL)),
        ("model", shader_source(MODEL_WGSL)),
        ("sky", shader_source(include_str!("shaders/sky.wgsl"))),
        (
            "particles",
            shader_source(include_str!("shaders/particles.wgsl")),
        ),
        (
            "rt composite",
            include_str!("shaders/rt_composite.wgsl").into(),
        ),
    ]
}

#[test]
fn world_shaders_validate_and_read_no_storage_buffers() {
    for (label, src) in world_shaders() {
        let module = naga::front::wgsl::parse_str(&src)
            .unwrap_or_else(|e| panic!("{label}: {}", e.emit_to_string(&src)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        for (_, var) in module.global_variables.iter() {
            assert!(
                !matches!(var.space, naga::AddressSpace::Storage { .. }),
                "{label}: `{}` is a storage buffer; vertex-stage map data must be a texture",
                var.name.as_deref().unwrap_or("?")
            );
        }
    }
}

/// The look's gates (`common.wgsl`: `overhauled`, `pretty_water`) reach the
/// shaders only with what they need on, and change no other field.
#[test]
fn the_look_flags_are_off_unless_all_they_need_is_on() {
    use crate::rt::Look;

    let of = |active, day_cycle, pretty| {
        GlobalsData::new(&FrameParams {
            view: Mat4::IDENTITY,
            proj: Mat4::IDENTITY,
            eye: Vec3::ZERO,
            fog_rgb: [0.0; 3],
            fog: (0.0, 1.0),
            daylight: [0.0, 1.0, 0.0],
            stars: false,
            night_vision: 0.0,
            ambient: 1.0,
            flashlight: false,
            narrow_flashlight: false,
            time_s: 0.0,
            brightness: 1.0,
            night_grey: 0.0,
            absorb: [1.0; 3],
            sky: Default::default(),
            mirror: None,
            look: Look::new(active, day_cycle, pretty),
        })
    };
    let flags = |d: &GlobalsData| (d.moon[3], d.water[3]);
    let off = of(false, true, false);
    assert_eq!(flags(&off), (0.0, 0.0));
    for plain in [of(false, true, true), of(true, false, true)] {
        assert_eq!(bytemuck::bytes_of(&off), bytemuck::bytes_of(&plain));
    }
    assert_eq!(flags(&of(true, true, false)), (1.0, 0.0));
    let mut on = of(true, true, true);
    assert_eq!(flags(&on), (1.0, 1.0));
    (on.moon[3], on.water[3]) = (0.0, 0.0);
    assert_eq!(bytemuck::bytes_of(&off), bytemuck::bytes_of(&on));
}

/// The GL backend translates each entry point to GLSL ES when the pipeline is
/// built, and GLSL lacks some of WGSL (`textureLoad` from a depth texture).
#[test]
fn world_shaders_translate_to_glsl() {
    use naga::back::glsl;

    for (label, src) in world_shaders() {
        let module = naga::front::wgsl::parse_str(&src)
            .unwrap_or_else(|e| panic!("{label}: {}", e.emit_to_string(&src)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let options = glsl::Options {
            version: glsl::Version::Embedded {
                version: 310,
                is_webgl: false,
            },
            ..Default::default()
        };
        for entry in &module.entry_points {
            let pipeline = glsl::PipelineOptions {
                shader_stage: entry.stage,
                entry_point: entry.name.clone(),
                multiview: None,
            };
            let mut out = String::new();
            glsl::Writer::new(
                &mut out,
                &module,
                &info,
                &options,
                &pipeline,
                Default::default(),
            )
            .and_then(|mut writer| writer.write())
            .unwrap_or_else(|e| panic!("{label}: {}: {e}", entry.name));
        }
    }
}

#[test]
#[ignore = "requires an available wgpu adapter"]
fn guarded_turns_a_shader_error_into_an_error() -> anyhow::Result<()> {
    let (gpu, _) = Gpu::offscreen((8, 8))?;
    let built = gpu.guarded("a broken shader", || {
        Ok(shader(
            &gpu,
            "broken",
            "fn f() -> u32 { return undefined_name; }",
        ))
    });
    let e = built.expect_err("the shader error is returned, not raised");
    assert!(format!("{e:#}").contains("a broken shader"), "{e:#}");
    // Nothing is left on the scope stack: later work raises as usual.
    let fine = gpu.guarded("a fine step", || Ok(()));
    assert!(fine.is_ok());
    Ok(())
}
