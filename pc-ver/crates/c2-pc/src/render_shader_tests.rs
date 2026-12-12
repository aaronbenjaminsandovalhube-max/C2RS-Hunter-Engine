//! The PC's world shaders, checked without a GPU: they parse and validate as
//! the renderer assembles them, and none reads a storage buffer, which some
//! drivers lack in the vertex stage (Mesa's r600; `docs/DECISIONS.md`
//! 2026-11-21). The map data goes through textures instead.

use super::shadow::SHADOW_WGSL;
use super::terrain::TERRAIN_WGSL;
use super::*;

/// Every source `shader()` builds, by label.
fn world_shaders() -> [(&'static str, String); 6] {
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
