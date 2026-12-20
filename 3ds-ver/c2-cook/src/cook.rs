//! Cooking the game into the pack's files: the per-model entries
//! (`cooker`), each area's files (`area`), and the picture and sound
//! helpers they share (`assets`).

mod area;
mod assets;
mod cooker;

pub(crate) use area::cook_area;
#[cfg(test)]
pub(crate) use assets::{
    downscale, model_texture_px, model_texture_side, square_middle, to_mono16,
};
pub(crate) use assets::{fit, font, phone_pictures};
pub(crate) use cooker::Cooker;
