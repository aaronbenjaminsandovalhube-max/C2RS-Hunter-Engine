//! What script mods change about how the game looks and sounds, in the
//! game's own terms, and what they need to know of the screen and the
//! input. The scripts' host (`scripts`, the `lua` feature) writes it; the
//! hunt view and the menus read it each frame and write back what they
//! drew and what the player holds.
//!
//! Without script mods (or without the feature) nobody writes it, and
//! every reader finds [`Look::default`]: the game exactly as it is.

// Without the feature, what only the scripts read is never read.
#![cfg_attr(not(feature = "lua"), allow(dead_code))]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod weather;

#[cfg_attr(not(feature = "lua"), allow(unused_imports))]
pub(crate) use weather::{draw_weather, map_weather};

thread_local! {
    static LOOK: RefCell<Look> = RefCell::new(Look::default());
}

/// Runs `f` on the look. Not from inside another `with`.
pub(crate) fn with<R>(f: impl FnOnce(&mut Look) -> R) -> R {
    LOOK.with_borrow_mut(f)
}

/// The parts of the HUD scripts can hide, move and scale: name, what it
/// is, whether it can be moved and scaled. The first ten are the HD
/// edition's names; `credits` has no part here and changes nothing.
pub(crate) const HUD_PARTS: &[(&str, &str, bool)] = &[
    (
        "menu",
        "the phone's MENU button (Esc and hud.openMenu still open the menu)",
        false,
    ),
    ("health", "the health bar (shown while hurt)", true),
    ("ammo", "the weapon and its ammo", true),
    (
        "credits",
        "the credits earned in this hunt (not shown in this edition)",
        true,
    ),
    ("compass", "the compass", true),
    ("trophy", "the trophy banner and plaque after a kill", true),
    ("survive", "Survival's time, score and wave", true),
    ("evacuation", "the teleport and evacuation countdown", true),
    ("keyhints", "the key hints and pickers", true),
    (
        "binoculars",
        "the binoculars' and scopes' sight and their target's details",
        false,
    ),
    ("wind", "the wind indicator", true),
    ("map", "the map and the radar", true),
    ("call", "the hunting call's icon", true),
    ("crosshair", "the crosshair dot", false),
    ("breath", "the breath bar under water", true),
    ("kill", "the last kill's notice", true),
    (
        "hardcore",
        "the hardcore hunt's box, the ship's line and the forfeit warning",
        true,
    ),
    (
        "touch",
        "the touch controls (hidden, they still answer)",
        true,
    ),
    ("lights", "the flashlight and night vision buttons", true),
];

/// The weather scripts made, as the game draws it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sky {
    /// Where the distance fog starts and where it is complete (units).
    pub fog: (f32, f32),
    /// The clear colour: the sky's, and the distance fog's (0 to 1).
    pub clear_rgb: [f32; 3],
    /// Factors on the map's own light: the sun's on everything lit (the
    /// ground, objects, creatures, the hunter), the shadows'.
    pub sun: [f32; 3],
    pub shadow: [f32; 3],
    /// Factors on the sky plane's colour and opacity.
    pub sky_plane: [f32; 4],
    /// A factor on the clouds' speed.
    pub clouds_speed: f32,
    /// Clouds over the whole sky in the clear colour, 0 to 1.
    pub cover: f32,
    /// Rain around the hunter, 0 to 1 (slanted by the wind).
    pub rain: f32,
    /// Snowfall, 0 to 1 (1: 2048 flakes, Ice Age's density).
    pub snow: f32,
    /// A lightning flash, 0 to 1 (already in the colours above).
    pub flash: f32,
    /// How far the world is drawn (units); `None`: the player's option.
    pub view_distance: Option<f32>,
    /// The map's water types (`rsc.waters`, in order): colour (0 to 1)
    /// and opacity (0 to 1).
    pub waters: Vec<([f32; 3], f32)>,
}

/// How a HUD part is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HudLook {
    pub shown: bool,
    /// Pixels from its own place, x right and y down.
    pub dx: f32,
    pub dy: f32,
    /// 1: its own size (0.25 to 4).
    pub scale: f32,
}

impl Default for HudLook {
    fn default() -> Self {
        Self {
            shown: true,
            dx: 0.0,
            dy: 0.0,
            scale: 1.0,
        }
    }
}

/// A sound a script plays, decoded (16-bit samples, as the game's own).
#[derive(Debug, Clone)]
pub(crate) struct Sound {
    pub samples: Arc<[i16]>,
    pub rate: u32,
    pub channels: u16,
    /// Where in the world (the game's frame); `None`: for the hunter.
    pub at: Option<[f32; 3]>,
    /// 0 to 1.
    pub volume: f32,
    /// How far it carries (units).
    pub radius: f32,
}

/// The camera of the last frame drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScreenCamera {
    /// Projection times view (the game's frame), column-major.
    pub view_proj: [[f32; 4]; 4],
    /// The screen's size, pixels.
    pub width: f32,
    pub height: f32,
}

/// What the player holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Held {
    /// Key names as the scripts' `key` event gives them ("A", "Space").
    pub keys: HashSet<String>,
    /// Pixels from the window's top left.
    pub mouse: (f32, f32),
    pub left: bool,
    pub right: bool,
    pub middle: bool,
}

/// See the module.
#[derive(Debug, Clone)]
pub(crate) struct Look {
    /// The weather to draw; `None`: the map's own.
    pub sky: Option<Sky>,
    /// Lightning bolts to draw from now on (x, z in the game's frame); the
    /// hunt view takes them.
    pub bolts: Vec<[f32; 2]>,
    /// Thunder to play now, by the strike's distance (units); the hunt
    /// view's audio takes them.
    pub thunder: Vec<f32>,
    /// Strikes the scripts made (x, z in the shared frame), for a hosted
    /// session to tell its clients; the hunt view takes them.
    pub struck: Vec<[f64; 2]>,
    /// HUD parts scripts changed, by name ([`HUD_PARTS`]).
    pub hud: HashMap<String, HudLook>,
    /// Creatures' tints by character uid: r, g, b and strength, 0 to 1.
    pub tints: HashMap<u32, [f32; 4]>,
    /// The creature the camera follows (character uid) and how far behind
    /// it (units).
    pub follow: Option<(u32, f32)>,
    /// What the last frame drew of each creature, by character uid:
    /// drawn, distance to the camera (units).
    pub seen: HashMap<u32, (bool, f32)>,
    /// The game's speed (1: its own; 0.05 to 4).
    pub time_scale: f32,
    /// The map's ambient sounds (the zone's loop, the random ones), a
    /// factor of their own volume.
    pub ambience: f32,
    /// Sounds to play; the hunt view's audio (or the menus') takes them.
    pub sounds: Vec<Sound>,
    /// Rain and thunder sounds of the mods (`rain.wav`, `thunder.wav` in a
    /// mod's folder), in place of the game's made ones.
    pub rain_sound: Option<Arc<Sound>>,
    pub thunder_sound: Option<Arc<Sound>>,
    /// The hunt view's camera, each frame it draws.
    pub camera: Option<ScreenCamera>,
    /// How far the hunt view draws (units) and where its fog starts (a
    /// fraction of that), set when a hunt's view is made.
    pub view: Option<(f32, f32)>,
    /// What the player holds, each frame.
    pub held: Held,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            sky: None,
            bolts: Vec::new(),
            thunder: Vec::new(),
            struck: Vec::new(),
            hud: HashMap::new(),
            tints: HashMap::new(),
            follow: None,
            seen: HashMap::new(),
            time_scale: 1.0,
            ambience: 1.0,
            sounds: Vec::new(),
            rain_sound: None,
            thunder_sound: None,
            camera: None,
            view: None,
            held: Held::default(),
        }
    }
}

impl Look {
    /// How HUD part `name` is drawn.
    pub(crate) fn hud(&self, name: &str) -> HudLook {
        self.hud.get(name).copied().unwrap_or_default()
    }
}

impl ScreenCamera {
    /// Where world point `p` is on the screen (pixels from the top left);
    /// `None` behind the camera.
    pub(crate) fn project(&self, p: [f32; 3]) -> Option<(f32, f32)> {
        let m = glam::Mat4::from_cols_array_2d(&self.view_proj);
        let c = m * glam::Vec4::new(p[0], p[1], p[2], 1.0);
        if c.w <= 1e-6 {
            return None;
        }
        let (x, y) = (c.x / c.w, c.y / c.w);
        Some(((x + 1.0) * 0.5 * self.width, (1.0 - y) * 0.5 * self.height))
    }
}

/// The map's own look of water type `i` (`rsc.waters`), as [`Sky::waters`]
/// gives it: its texture's mean colour (as `Area::water_mean_rgb`), and
/// its RSC depth coefficient as the opacity, `transp` clamped to 0..1. A
/// script's opacity `o` is drawn as `transp = o`; while a sky gives a water
/// these values, it is drawn as the map has it.
pub(crate) fn map_water(area: &c2_core::area::Area, i: usize) -> Option<([f32; 3], f32)> {
    let w = area.rsc.waters.get(i)?;
    let tex = area
        .rsc
        .textures
        .get(usize::try_from(w.texture_index).ok()?);
    let mid = tex.map_or(0, |t| c2_core::effects::texture_mid_color(t));
    let rgb = [16, 8, 0].map(|s| ((mid >> s) & 0xff) as f32 / 255.0);
    Some((rgb, w.transp.clamp(0.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_projects_to_the_pixel_it_is_drawn_at() {
        let view = glam::camera::rh::view::look_to_mat4(
            glam::Vec3::ZERO,
            glam::Vec3::NEG_Z,
            glam::Vec3::Y,
        );
        let proj = crate::camera::projection(2.0, 10000.0, 1.0);
        let cam = ScreenCamera {
            view_proj: (proj * view).to_cols_array_2d(),
            width: 800.0,
            height: 400.0,
        };
        let (x, y) = cam.project([0.0, 0.0, -100.0]).unwrap();
        assert!((x - 400.0).abs() < 1e-3 && (y - 200.0).abs() < 1e-3);
        // Up and right of the middle: up and right on the screen.
        let (x, y) = cam.project([10.0, 10.0, -100.0]).unwrap();
        assert!(x > 400.0 && y < 200.0);
        assert_eq!(cam.project([0.0, 0.0, 100.0]), None);
    }
}
