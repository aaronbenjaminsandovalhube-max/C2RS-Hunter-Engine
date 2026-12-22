//! One area's files: its map, terrain atlas, object and sky textures,
//! sounds and RSC, under `C2RS/{name}/`.

use anyhow::{Context, Result};
use c2_core::area::TimeOfDay;
use c2_core::color::image_to_rgba8;
use c2_core::model::PreparedModel;
use c2_core::sound::SAMPLE_RATE;
use c2_formats::cooked::{tile, write_texture, TexFormat};
use c2_vfs::Vfs;

use super::assets::downscale;
use super::cooker::Cooker;
use crate::area_sounds;

/// One area (returns whether it has water): its map and slimmed RSC,
/// terrain atlas, object textures, the
/// three skies, the overview map and its sounds, under `C2RS/{name}/`.
pub(crate) fn cook_area(c: &mut Cooker, vfs: &Vfs, name: &str) -> Result<bool> {
    c.scope = name.to_string();
    let map_path = format!("HUNTDAT/AREAS/{name}.MAP");
    // Forests denser than the original's densest are thinned, the same for
    // everyone with this pack (`thin_objects`): over the square the 3DS
    // draws objects in, as many faces at most as the original's 48 cells.
    let rsc_only = c2_core::load::area(vfs, name, TimeOfDay::Day)?.rsc;
    let mut raw = c2_formats::map::parse(&vfs.read(&map_path)?)
        .with_context(|| format!("parsing {map_path}"))?;
    let window = 2 * c.profile.object_view as usize;
    let budget = c2_core::area::ORIGINAL_FACES_48 * (window * window) as u64 / (48 * 48);
    let thinned = c2_core::area::thin_objects(&mut raw, &rsc_only, window, budget);
    drop(rsc_only);
    if thinned > 0 {
        eprintln!(
            "  {name}: {thinned} trees and plants thinned (a forest denser than the original's)"
        );
        c.add(&map_path, c2_formats::map::write(&raw));
    } else {
        c.copy(vfs, &map_path)?;
    }
    drop(raw);
    // A trophy room's own layout, an area's own snow (the phone game's,
    // ours), when it has them.
    for ext in ["SPOT", "SNOW"] {
        let f = format!("HUNTDAT/AREAS/{name}.{ext}");
        if vfs.resolve(&f).is_some() {
            c.copy(vfs, &f)?;
        }
    }
    let area = c2_core::load::area(vfs, name, TimeOfDay::Day)?;
    let water = c2_core::game::has_water(&area);
    let profile = c.profile;
    // Terrain textures in one atlas, square, power-of-two.
    let n = area.rsc.textures.len().max(1);
    let mut t = profile.terrain_tile;
    while (1024 / t) * (1024 / t) < n && t > 8 {
        t /= 2;
    }
    let mut side = t;
    while (side / t) * (side / t) < n {
        side *= 2;
    }
    let cols = side / t;
    let mut atlas = vec![0u8; side * side * 4];
    for (k, tex) in area.rsc.textures.iter().enumerate() {
        let px = downscale(&image_to_rgba8(tex, false), 128, 128, t, t);
        let (ox, oy) = ((k % cols) * t, (k / cols) * t);
        for y in 0..t {
            let d = ((oy + y) * side + ox) * 4;
            atlas[d..d + t * 4].copy_from_slice(&px[y * t * 4..(y + 1) * t * 4]);
        }
    }
    c.opaque(&format!("C2RS/{name}/TERRAIN.TX"), &atlas, side, side);
    // The overview map (GenerateMapImage) and the cloud planes.
    let map = image_to_rgba8(&c2_core::game::Hunt::map_image(&area), false);
    c.opaque(&format!("C2RS/{name}/MAP.TX"), &map, 256, 256);
    let sky_side = (profile.model_tex * 2).min(256);
    for (i, sky) in area.rsc.skies.iter().enumerate() {
        let px = downscale(&image_to_rgba8(sky, false), 256, 256, sky_side, sky_side);
        c.add(
            format!("C2RS/{name}/SKY{i}.TX"),
            write_texture(&tile(&px, sky_side, sky_side, TexFormat::Rgb565)),
        );
    }
    // One sky is loaded per hunt.
    c.count("textures", sky_side * sky_side * 2);
    for (k, o) in area.rsc.objects.iter().enumerate() {
        let p = PreparedModel::from_mesh(&o.model.mesh);
        c.model_texture(format!("C2RS/{name}/OBJ{k}.TX"), &p.texture_rgba);
        // Vertex buffer: 24 bytes per face corner.
        c.count("vertex buffers", p.faces.len() * 3 * 24);
        // Its far sprite (`LoadBMPModel`; none for ofNOBMP), at the model
        // texture's sharpness: 128x128 of the 256 is half its side.
        if o.info.flags & c2_formats::rsc::object_flags::NO_BMP == 0 {
            let sp =
                PreparedModel::from_mesh(&c2_core::model::sprite_mesh(&o.model.mesh, &o.sprite));
            let s = c2_formats::rsc::SPRITE_SIZE;
            let crop: Vec<u8> = sp
                .texture_rgba
                .chunks(256 * 4)
                .take(s)
                .flat_map(|row| row[..s * 4].iter().copied())
                .collect();
            let side = (profile.model_tex / 2).clamp(16, s);
            let px = downscale(&crop, s, s, side, side);
            c.picture(&format!("C2RS/{name}/SPR{k}.TX"), &px, side, side);
        }
    }
    // The RSC without what is now in the .TX files or only the PC uses:
    // terrain and object textures, sounds (kept as empty sounds).
    let mut rsc = area.rsc;
    rsc.textures = Vec::new();
    for o in &mut rsc.objects {
        o.model.mesh.texture = Vec::new();
    }
    // Sounds are a third or more of an area's linear memory, so they are
    // fitted to the profile's share (`area_sounds`).
    let randoms: Vec<Vec<u8>> = rsc.random_sounds.iter_mut().map(std::mem::take).collect();
    let loops: Vec<Vec<u8>> = rsc
        .ambients
        .iter_mut()
        .map(|a| std::mem::take(&mut a.pcm))
        .collect();
    let (randoms, loops) =
        area_sounds::fit(randoms, loops, SAMPLE_RATE, profile.area_sound_kb * 1024);
    // A sound an area uses for several slots goes in once: the others
    // are `.SAME` files naming it, and the 3DS shares its memory.
    let slots: Vec<(String, &[u8])> = randoms
        .iter()
        .enumerate()
        .map(|(k, pcm)| (format!("R{k}"), pcm.as_slice()))
        .chain(
            loops
                .iter()
                .enumerate()
                .map(|(k, pcm)| (format!("A{k}"), pcm.as_slice())),
        )
        .collect();
    let same = area_sounds::same_as(&slots.iter().map(|s| s.1).collect::<Vec<_>>());
    for ((slot, pcm), same) in slots.iter().zip(same) {
        match same {
            Some(first) if c.sound_on => c.add(
                format!("C2RS/SND/{name}/{slot}.SAME"),
                slots[first].0.clone().into_bytes(),
            ),
            Some(_) => {}
            None => c.sound(&format!("{name}/{slot}"), pcm, SAMPLE_RATE, 1, 16),
        }
    }
    c.add(
        format!("HUNTDAT/AREAS/{name}.RSC"),
        c2_formats::rsc::write(&rsc),
    );
    c.add(
        format!("C2RS/{name}/INFO.TXT"),
        format!("terrain_tile = {t}\natlas_cols = {cols}\nterrain_count = {n}\n").into_bytes(),
    );
    Ok(water)
}
