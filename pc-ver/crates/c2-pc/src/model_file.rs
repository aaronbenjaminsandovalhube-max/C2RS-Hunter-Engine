//! A character model file, read into what the renderer draws: a `.CAR`, or a
//! binary glTF (`.glb`), which may carry an HD skin (HDTEX).
//!
//! The kind is told by the file's first bytes, so a `.glb` works under the
//! name `_RES.TXT` gives, whatever its extension. A glTF model has no
//! animations (`c2_formats::gltf`): what needs an animation to be placed (a
//! weapon in the hand, a round in flight) does not read its models here.

use std::path::Path;

use c2_core::model::PreparedModel;
use c2_formats::car::{self, Car};
use c2_formats::gltf::{car_from_glb_hd, Options};

/// A character model and its render-ready form.
pub type LoadedCar = (Car, PreparedModel);

/// Model units in a glTF metre: the game's 128 units to a metre
/// (`c2_core::frame`), half of them in a file (`PreparedModel::from_mesh`
/// doubles its positions).
const GLB_SCALE: f32 = 64.0;

/// Whether `bytes` start a binary glTF: its magic and a small version number.
/// The magic is not enough, as a `.CAR` starts with its name and a converted
/// one is named "glTF model".
fn is_glb(bytes: &[u8]) -> bool {
    matches!(bytes, [b'g', b'l', b'T', b'F', _, 0, 0, 0, ..])
}

/// Reads the model at `path`.
pub fn read(path: &Path) -> anyhow::Result<LoadedCar> {
    parse(&std::fs::read(path)?)
}

/// Parses a model file. A `.CAR` is prepared by [`PreparedModel::from_mesh`],
/// as is a `.glb` whose texture is 256 or smaller; a larger one keeps its
/// size as an HD skin.
pub fn parse(bytes: &[u8]) -> anyhow::Result<LoadedCar> {
    let (car, skin) = if is_glb(bytes) {
        car_from_glb_hd(bytes, &Options { scale: GLB_SCALE })?
    } else {
        (car::parse(bytes)?, None)
    };
    let prepared = match &skin {
        Some(skin) => PreparedModel::from_mesh_hd(&car.mesh, skin),
        None => PreparedModel::from_mesh(&car.mesh),
    };
    Ok((car, prepared))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::glb_quad;

    #[test]
    fn a_large_glb_texture_reaches_the_model_at_its_own_size() {
        for (side, drawn) in [(300, 512), (512, 512), (1024, 1024), (2048, 1024)] {
            let (car, p) = parse(&glb_quad(side, |_, _| [9, 8, 7])).unwrap();
            assert_eq!(p.texture_side(), drawn, "{side}");
            assert_eq!(p.texture_rgba[..4], [9, 8, 7, 255]);
            // The car keeps the 256-wide texture for everything else.
            assert_eq!(car.mesh.texture.len(), 256 * 256);
            // A corner a metre out, in world units; the file's own UVs.
            assert_eq!(p.positions[0], [-128.0, -128.0, 0.0]);
            assert_eq!(p.faces[0].uv, [[0.0, 1.0], [1.0, 0.0], [1.0, 1.0]]);
        }
    }

    #[test]
    fn a_small_glb_texture_and_a_car_are_prepared_as_before() {
        let (car, p) = parse(&glb_quad(256, |x, y| [x as u8, y as u8, 0])).unwrap();
        assert_eq!(p, PreparedModel::from_mesh(&car.mesh));
        // Its name starts with the glTF magic; it is still a `.CAR`.
        let bytes = car::write(&car);
        assert!(bytes.starts_with(b"glTF"));
        let (again, q) = parse(&bytes).unwrap();
        assert_eq!(again, car::parse(&bytes).unwrap());
        assert_eq!(q, PreparedModel::from_mesh(&again.mesh));
    }

    #[test]
    fn a_damaged_file_is_an_error() {
        let glb = glb_quad(2, |_, _| [0; 3]);
        assert!(parse(&glb[..glb.len() / 2]).is_err());
        assert!(parse(b"glTF").is_err());
        assert!(parse(b"").is_err());
    }
}
