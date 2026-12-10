//! The shadows map objects cast on the ground, drawn into the terrain light
//! maps once as an area is loaded (`Resources.cpp: RenderLightMap`; the same
//! in the Modder's Edition). The `.MAP` light maps hold no object shadows.
//!
//! The original loads and shades only the hunt's light map. Each loaded one is
//! shaded here with its own time of day, so a dynamic-time hunt blends the
//! three sets of shadows with the light.

use c2_formats::map::{Map, CELLS, MAP_SIZE};
use c2_formats::rsc::{Object, ObjectInfo};

use super::{idx, TimeOfDay};

/// No shadow takes the light below this (`AddShadow`).
const SHADOW_FLOOR: i32 = 32;
/// Limits for broken mod data, far past any real object (the widest circle
/// among the mods checked has radius 5400).
const MAX_CIRCLE_RADIUS: i32 = 64 * 256;
const MAX_LINE_LENGTH: i32 = 64 * 256;

/// Shades every light map that is loaded (a lean load keeps only one). Call
/// after `create_tmap`, which removes landing marks and unknown objects.
pub(super) fn render_light_maps(map: &mut Map, models: &[Object]) {
    let times = [TimeOfDay::Dusk, TimeOfDay::Day, TimeOfDay::Night];
    for (light, time) in map.light.iter_mut().zip(times) {
        render_light_map(light, &map.objects, models, time);
    }
}

/// `Resources.cpp: RenderLightMap` for one time of day. The map's outermost
/// cells cast nothing.
fn render_light_map(light: &mut [u8], objects: &[u16], models: &[Object], time: TimeOfDay) {
    if light.len() != CELLS || objects.len() != CELLS {
        return;
    }
    for y in 1..MAP_SIZE - 1 {
        for x in 1..MAP_SIZE - 1 {
            if let Some(o) = models.get(usize::from(objects[idx(x, y)])) {
                object_shadow(light, (x as i32, y as i32), &o.info, time);
            }
        }
    }
}

/// One object's shadow: a patch at its foot, a line along the diagonal away
/// from the light, and a circle (the crown) past it. Dawn shadows have the
/// longer line; at night they fall the other way.
fn object_shadow(light: &mut [u8], (x, y): (i32, i32), info: &ObjectInfo, time: TimeOfDay) {
    // `LoadResources` rounds the length down to whole 128s.
    let length = (info.line_length / 128 * 128).clamp(-MAX_LINE_LENGTH, MAX_LINE_LENGTH);
    let step = if time == TimeOfDay::Night { -1 } else { 1 };
    let cells = length / if time == TimeOfDay::Day { 128 } else { 70 };
    let (wx, wz) = (x * 256 + 128, y * 256 + 128);
    if cells > 0 {
        let d = info.line_intensity.saturating_mul(2);
        shadow_circle(light, wx, wz, 256, d);
    }
    for i in 1..cells {
        add_shadow(light, x + i * step, y + i * step, info.line_intensity);
    }
    let reach = length * 2 * step;
    shadow_circle(
        light,
        wx + reach,
        wz + reach,
        info.circle_radius.saturating_mul(2),
        info.circle_intensity.saturating_mul(4),
    );
}

/// `Resources.cpp: RenderShadowCircle`: darkens the vertices within `radius`
/// of world (x, z) by `depth`, fading linearly to nothing at the rim.
fn shadow_circle(light: &mut [u8], x: i32, z: i32, radius: i32, depth: i32) {
    // The original divides by the radius; none of its centres reach a vertex
    // with a radius of 0.
    if radius <= 0 {
        return;
    }
    let radius = radius.min(MAX_CIRCLE_RADIUS);
    let (cx, cy) = (x / 256, z / 256);
    let cr = 1 + radius / 256;
    for vy in cy - cr..=cy + cr {
        for vx in cx - cr..=cx + cr {
            // Within the radius limit these squares fit 32 bits, which
            // matters on the consoles.
            let (dx, dz) = (vx * 256 - x, vy * 256 - z);
            let r = (dx * dx + dz * dz).unsigned_abs().isqrt() as i32;
            if r > radius {
                continue;
            }
            let d = depth.saturating_mul(radius - r) / radius;
            add_shadow(light, vx, vy, d);
        }
    }
}

/// `Resources.cpp: AddShadow`. A vertex already darker than the floor is
/// raised to it, even by a shadow of depth 0.
fn add_shadow(light: &mut [u8], x: i32, y: i32, depth: i32) {
    let size = MAP_SIZE as i32;
    if x < 0 || y < 0 || x >= size || y >= size {
        return;
    }
    if let Some(l) = light.get_mut(idx(x as usize, y as usize)) {
        *l = i32::from(*l).saturating_sub(depth).clamp(SHADOW_FLOOR, 255) as u8;
    }
}

#[cfg(test)]
#[path = "shadows_tests.rs"]
mod tests;
