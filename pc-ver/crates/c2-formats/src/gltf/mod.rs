//! glTF models, converted into the `.CAR` model type (`Car`), as the phone
//! import converts its models (`mobile::car_from`). Everything after the
//! conversion (renderer, cooker, consoles) is unchanged.
//!
//! Supported: a binary `.glb` whose one buffer is its `BIN` chunk; triangle
//! primitives with `POSITION` and `TEXCOORD_0` as `FLOAT`, and `UNSIGNED_BYTE`,
//! `UNSIGNED_SHORT` or `UNSIGNED_INT` indices; node transforms; one base-colour
//! texture as an embedded PNG. Skins, animations and normals are ignored: the
//! result is a rest-pose mesh with no animations.
//!
//! Refused with an error: external `.gltf` files and `uri` buffers or images,
//! JPEG, KTX2 and other images, sparse accessors, any `extensionsRequired`
//! (Draco, meshopt, Basis), non-triangle primitives, and more than one texture.
//!
//! The frame: glTF is right-handed, +Y up, in metres. The `z` axis is flipped
//! (the winding is swapped with it, so front faces stay front) and positions
//! are multiplied by [`Options::scale`]. The input is untrusted: every index and
//! length is checked against the buffer, and file-declared counts are capped
//! (`limits`) before they size an allocation.

mod accessors;
mod convert;
mod image;
mod parse;
#[cfg(test)]
mod tests;

pub use convert::{car_from_glb, car_from_glb_hd, Options};

use crate::error::{FormatError, FormatErrorKind};

/// A malformed or unsupported file: `context` names what was read, `msg` why.
pub(crate) fn bad(offset: usize, context: &str, msg: impl Into<String>) -> FormatError {
    FormatError {
        offset,
        context: context.into(),
        kind: FormatErrorKind::Syntax(msg.into()),
    }
}

/// Input that ends before `needed` more bytes.
pub(crate) fn short(offset: usize, context: &str, needed: usize) -> FormatError {
    FormatError {
        offset,
        context: context.into(),
        kind: FormatErrorKind::UnexpectedEof { needed },
    }
}
