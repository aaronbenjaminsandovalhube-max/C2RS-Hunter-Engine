//! `Cooker`: the pack's entries, each model, sound and picture as it is
//! written, and the linear and main memory the 3DS will take for them.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use c2_core::color::image_to_rgba8;
use c2_core::model::PreparedModel;
use c2_core::sound::SAMPLE_RATE;
use c2_formats::cooked::{tile, write_texture, TexFormat};
use c2_formats::limits::MAX_SOUND_BYTES;
use c2_vfs::Vfs;

use super::assets::{fit, model_texture_px, model_texture_side, to_mono16};
use crate::Profile;

/// Every other frame of each animation, timing kept (the engine blends
/// between frames, so motion stays smooth, with less detail).
fn halve_frames(car: &mut c2_formats::car::Car) {
    let n = car.mesh.vertices.len() * 3;
    for a in &mut car.animations {
        if a.frames < 4 || n == 0 {
            continue;
        }
        let keep = a.frames.div_ceil(2);
        let mut data = Vec::with_capacity(keep * n);
        for f in (0..a.frames).step_by(2) {
            if let Some(fr) = a.data.get(f * n..(f + 1) * n) {
                data.extend_from_slice(fr);
            }
        }
        // Same length: frames / kps.
        a.kps = ((i64::from(a.kps) * keep as i64 + a.frames as i64 / 2) / a.frames as i64).max(1)
            as i32;
        a.frames = data.len() / n;
        a.data = data;
    }
}

fn anim_bytes(car: &c2_formats::car::Car) -> usize {
    car.animations.iter().map(|a| a.data.len() * 2).sum()
}

pub(crate) struct Cooker {
    pub(crate) profile: &'static Profile,
    pub(crate) entries: Vec<(String, Vec<u8>)>,
    /// Linear memory by scope ("hunt" = every hunt, "AREAn", "char{i}",
    /// "wpn{i}", "menu") and kind, KiB.
    pub(crate) linear: BTreeMap<String, BTreeMap<&'static str, usize>>,
    /// The scope `add_linear` counts into.
    pub(crate) scope: String,
    /// Sounds go in as 16-bit mono at this rate.
    pub(crate) sound_rate: u32,
    /// False for `--no-sound`: no sound goes in the pack.
    pub(crate) sound_on: bool,
    /// Main memory a loaded model takes, by scope, KiB (about its cooked
    /// file).
    pub(crate) heap: BTreeMap<String, usize>,
    /// Face corners of the model cooked in each scope: one animal of it
    /// takes a vertex buffer that long while it is drawn (`inst.*`).
    pub(crate) corners: BTreeMap<String, usize>,
}

impl Cooker {
    pub(crate) fn add(&mut self, name: impl Into<String>, data: Vec<u8>) {
        self.entries.push((name.into(), data));
    }

    /// A game file, copied as the engine reads it.
    pub(crate) fn copy(&mut self, vfs: &Vfs, path: &str) -> Result<()> {
        let d = vfs.read(path).with_context(|| format!("reading {path}"))?;
        self.add(path, d);
        Ok(())
    }

    /// A model file without what the 3DS gets elsewhere: its texture (now a
    /// `.TX`) and its sounds' samples (kept as empty sounds, so indices
    /// hold; the samples go to `C2RS/SND/{snd}{k}.PCM`).
    pub(crate) fn car(&mut self, vfs: &Vfs, path: &str, snd: &str) -> Result<Vec<u8>> {
        self.car_as(vfs, path, path, snd)
    }

    /// [`Cooker::car`], packed as `name` rather than under its own path.
    pub(crate) fn car_as(
        &mut self,
        vfs: &Vfs,
        path: &str,
        name: &str,
        snd: &str,
    ) -> Result<Vec<u8>> {
        let mut car =
            c2_formats::car::parse(&vfs.read(path)?).with_context(|| format!("parsing {path}"))?;
        let prepared = PreparedModel::from_mesh(&car.mesh);
        self.corners
            .insert(self.scope.clone(), prepared.faces.len() * 3);
        let rgba = prepared.texture_rgba;
        car.mesh.texture = Vec::new();
        let before = anim_bytes(&car);
        while anim_bytes(&car) > self.profile.anim_kb * 1024 {
            let was = anim_bytes(&car);
            halve_frames(&mut car);
            if anim_bytes(&car) >= was {
                break;
            }
        }
        if anim_bytes(&car) < before {
            println!(
                "  {path}: animations {:.1} -> {:.1} MiB (fewer frames)",
                before as f32 / 1048576.0,
                anim_bytes(&car) as f32 / 1048576.0
            );
        }
        for (k, s) in car.sounds.iter_mut().enumerate() {
            let pcm = std::mem::take(&mut s.pcm);
            self.sound(&format!("{snd}{k}"), &pcm, SAMPLE_RATE, 1, 16);
        }
        let bytes = c2_formats::car::write(&car);
        // Parsed, a model is a little bigger than its file.
        *self.heap.entry(self.scope.clone()).or_default() += bytes.len() * 5 / 4 / 1024;
        self.add(name, bytes);
        Ok(rgba)
    }

    /// A sound as `C2RS/SND/{name}.PCM` (raw 16-bit mono at `sound_rate`).
    pub(crate) fn sound(&mut self, name: &str, pcm: &[u8], rate: u32, channels: u16, bits: u16) {
        if !self.sound_on {
            return;
        }
        let out = to_mono16(pcm, rate, channels, bits, self.sound_rate);
        if out.is_empty() {
            if !pcm.is_empty() {
                println!(
                    "  {name}: sound left out ({} bytes at {rate} Hz convert to nothing or to over {} MiB)",
                    pcm.len(),
                    MAX_SOUND_BYTES >> 20
                );
            }
            return;
        }
        self.count("sounds", out.len());
        self.add(format!("C2RS/SND/{name}.PCM"), out);
    }

    /// A `.WAV` from the game, if there.
    pub(crate) fn wav(&mut self, vfs: &Vfs, path: &str, name: &str) {
        let Some(w) = vfs
            .read(path)
            .ok()
            .and_then(|d| c2_formats::wav::parse(&d).ok())
        else {
            return;
        };
        let f = w.format.unwrap_or(c2_formats::wav::WavFormat::VANILLA);
        self.sound(name, &w.pcm, f.sample_rate, f.channels, f.bits);
    }

    /// A 2D picture, already sized, as an RGBA5551 texture.
    pub(crate) fn picture(&mut self, name: &str, rgba: &[u8], w: usize, h: usize) {
        let t = tile(rgba, w, h, TexFormat::Rgba5551);
        self.count("textures", t.data.len());
        self.add(name, write_texture(&t));
    }

    /// Counts `bytes` of linear memory of `kind` in the current scope.
    pub(crate) fn count(&mut self, kind: &'static str, bytes: usize) {
        *self
            .linear
            .entry(self.scope.clone())
            .or_default()
            .entry(kind)
            .or_default() += bytes / 1024;
    }

    /// An RGB565 texture (terrain, sky, map) from RGBA8.
    pub(crate) fn opaque(&mut self, name: &str, rgba: &[u8], w: usize, h: usize) {
        let t = tile(rgba, w, h, TexFormat::Rgb565);
        self.count("textures", t.data.len());
        self.add(name, write_texture(&t));
    }

    /// A menu picture (357x208 in the original) fitted to `w` wide, on a
    /// `w` x `w` canvas.
    pub(crate) fn menu_picture(&mut self, vfs: &Vfs, file: &str, name: &str, w: usize) {
        self.picture_at(vfs, &format!("HUNTDAT/MENU/PICS/{file}"), name, w);
    }

    /// [`Cooker::menu_picture`] from any `path`; whether it was read.
    pub(crate) fn picture_at(&mut self, vfs: &Vfs, path: &str, name: &str, w: usize) -> bool {
        let Ok(data) = vfs.read(path) else {
            return false;
        };
        let p = match c2_formats::tga::parse_console(&data) {
            Ok(p) => p,
            Err(e) => {
                // A file that is there but cannot be used (a picture over
                // the console size ceiling, an unsupported TGA type) is
                // reported, not dropped silently.
                eprintln!("  menu picture left out: {path}: {e}");
                return false;
            }
        };
        let px = image_to_rgba8(&p.pixels, false);
        let h = (w * p.height / p.width.max(1)).min(w);
        self.picture(name, &fit(&px, p.width, p.height, w, h, w, w), w, w);
        true
    }

    /// A menu picture of a model (as `menu_picture` lays one out: 128 wide,
    /// 357:208, on a 128 x 128 canvas), drawn at twice the size and
    /// averaged down.
    pub(crate) fn portrait(&mut self, vfs: &Vfs, path: &str, name: &str) {
        let Some(car) = vfs
            .read(path)
            .ok()
            .and_then(|d| c2_formats::car::parse(&d).ok())
        else {
            return;
        };
        let (w, h) = (256, 256 * 208 / 357);
        let Some(px) = c2_formats::portrait::render(&car.mesh, w, h, 0.6) else {
            return;
        };
        self.picture(name, &fit(&px, w, h, 128, h / 2, 128, 128), 128, 128);
    }

    /// A model texture (a square RGBA8 picture: the games' 256x256, or an HD
    /// skin up to 1024x1024) at the profile's size.
    pub(crate) fn model_texture(&mut self, name: String, rgba: &[u8]) {
        let (px, side) = model_texture_px(rgba, self.profile.model_tex);
        let src = model_texture_side(rgba);
        if src > 256 {
            // The pack keeps the profile's size; the source only costs build time.
            eprintln!("  {name}: {src}x{src} skin cooked to {side}x{side}");
        }
        self.picture(&name, &px, side, side);
    }
}
