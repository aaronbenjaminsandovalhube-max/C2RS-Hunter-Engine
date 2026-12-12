//! Sound output (`Audio.cpp`) on top of kira.
//!
//! The original mixes up to 16 voices in software. A voice positioned in the
//! world keeps that position (it doesn't follow its source) and its left/right
//! gains are recomputed from the camera as it moves (`CalcLRVolumes`). We keep
//! those exact gain curves and drive kira's per-sound volume and panning with
//! them, rather than using kira's own spatial model.

use std::sync::Arc;

use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use kira::sound::PlaybackState;
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Panning, Tween};

pub use c2_core::sound::SAMPLE_RATE;
use c2_core::sound::{ambient_gain, lr_gains, MAX_VOICES};

/// A sound ready to play.
#[derive(Clone)]
pub struct Clip(StaticSoundData);

impl Clip {
    /// From raw 16-bit little-endian mono PCM (as stored in `.CAR`/`.RSC`).
    pub fn from_pcm(pcm: &[u8], sample_rate: u32, channels: u16) -> Option<Self> {
        let samples: Vec<f32> = pcm
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
            .collect();
        let frames: Arc<[Frame]> = if channels == 2 {
            samples
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| Frame::new(s[0], s[1]))
                .collect()
        } else {
            samples.iter().map(|&s| Frame::from_mono(s)).collect()
        };
        if frames.is_empty() {
            return None;
        }
        Some(Self(StaticSoundData {
            sample_rate: sample_rate.max(1),
            frames,
            settings: StaticSoundSettings::default(),
            slice: None,
        }))
    }

    /// From 16-bit samples (`channels` interleaved), as script mods give
    /// them.
    pub fn from_samples(samples: &[i16], sample_rate: u32, channels: u16) -> Option<Self> {
        let pcm: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        Self::from_pcm(&pcm, sample_rate, channels)
    }

    /// Loads a `.WAV` file (honouring its format header).
    pub fn from_wav(path: &std::path::Path) -> Option<Self> {
        let data = std::fs::read(path).ok()?;
        let w = c2_formats::wav::parse(&data).ok()?;
        let (rate, ch) = w
            .format
            .map_or((SAMPLE_RATE, 1), |f| (f.sample_rate, f.channels));
        Self::from_pcm(&w.pcm, rate, ch)
    }
}

/// kira volume + constant-power panning that reproduce `(gl, gr)` exactly.
fn volume_pan(gl: f32, gr: f32) -> (Decibels, Panning) {
    let p2 = gl * gl + gr * gr;
    if p2 <= 1e-12 {
        return (Decibels::SILENCE, Panning::CENTER);
    }
    let amp = (p2 / 2.0).sqrt();
    let m = gr * gr / p2;
    (Decibels(20.0 * amp.log10()), Panning(2.0 * m - 1.0))
}

struct Voice {
    handle: StaticSoundHandle,
    pos: Option<[f32; 3]>,
    volume: f32,
    /// A script mod's sound: silent this far out ([`script_gains`]).
    radius: Option<f32>,
}

/// A script mod's sound at `pos` (`None`: the hunter's own) with volume `v0`
/// (0..=256), heard from `cam` facing `alpha`: the game's curve
/// ([`lr_gains`]) with distances scaled so that it falls silent `radius`
/// out, where the game's own sounds do at 10000 past `MIN_RADIUS`.
pub fn script_gains(
    v0: f32,
    pos: Option<[f32; 3]>,
    radius: f32,
    cam: [f32; 3],
    alpha: f32,
) -> (f32, f32) {
    let Some(p) = pos else {
        return lr_gains(v0, None, cam, alpha);
    };
    let k = (10000.0 + c2_core::sound::MIN_RADIUS) / radius.max(1.0);
    let at = core::array::from_fn(|i| cam[i] + (p[i] - cam[i]) * k);
    lr_gains(v0, Some(at), cam, alpha)
}

pub struct Audio {
    manager: Option<AudioManager<DefaultBackend>>,
    voices: Vec<Voice>,
    ambient: Option<StaticSoundHandle>,
    ambient_volume: f32,
    /// The ship's engine loop (`SetAmbient3d`).
    engine: Option<(StaticSoundHandle, [f32; 3])>,
    cam: [f32; 3],
    alpha: f32,
    /// Script mods: a factor on the ambient loop's volume, and the rain's
    /// loop with its gain.
    ambient_k: f32,
    rain: Option<(StaticSoundHandle, f32)>,
}

impl Audio {
    /// Opens the default output device; without one, every call is a no-op.
    pub fn new() -> Self {
        let manager = match AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::warn!("no audio output: {e}");
                None
            }
        };
        Self {
            manager,
            voices: Vec::new(),
            ambient: None,
            ambient_volume: 0.0,
            engine: None,
            cam: [0.0; 3],
            alpha: 0.0,
            ambient_k: 1.0,
            rain: None,
        }
    }

    /// No output device: sounds are worked out but not played
    /// (regression runs).
    pub fn silent() -> Self {
        Self {
            manager: None,
            voices: Vec::new(),
            ambient: None,
            ambient_volume: 0.0,
            engine: None,
            cam: [0.0; 3],
            alpha: 0.0,
            ambient_k: 1.0,
            rain: None,
        }
    }

    fn start(&mut self, clip: &Clip, gains: (f32, f32), looped: bool) -> Option<StaticSoundHandle> {
        let m = self.manager.as_mut()?;
        let (vol, pan) = volume_pan(gains.0, gains.1);
        let mut data = clip.0.volume(vol).panning(pan);
        if looped {
            data = data.loop_region(..);
        }
        m.play(data).ok()
    }

    /// `AddVoice3dv` / `AddVoicev`: `pos = None` plays without position.
    /// Dropped if all 16 voices are busy, as in the original.
    pub fn play(&mut self, clip: Option<&Clip>, pos: Option<[f32; 3]>, volume: i32) {
        let Some(clip) = clip else { return };
        self.voices
            .retain(|v| v.handle.state() != PlaybackState::Stopped);
        if self.voices.len() >= MAX_VOICES {
            return;
        }
        let volume = volume as f32;
        let gains = lr_gains(volume, pos, self.cam, self.alpha);
        if let Some(handle) = self.start(clip, gains, false) {
            self.voices.push(Voice {
                handle,
                pos,
                volume,
                radius: None,
            });
        }
    }

    /// Whether every voice is busy, so a sound played now is dropped.
    pub fn voices_full(&mut self) -> bool {
        self.voices
            .retain(|v| v.handle.state() != PlaybackState::Stopped);
        self.voices.len() >= MAX_VOICES
    }

    /// A script mod's sound: volume 0..=256, at `pos` (`None`: the
    /// hunter's own), silent `radius` out ([`script_gains`]). Dropped as
    /// [`Audio::play`] drops sounds.
    pub fn play_script(&mut self, clip: &Clip, pos: Option<[f32; 3]>, volume: f32, radius: f32) {
        self.voices
            .retain(|v| v.handle.state() != PlaybackState::Stopped);
        if self.voices.len() >= MAX_VOICES {
            return;
        }
        let gains = script_gains(volume, pos, radius, self.cam, self.alpha);
        if let Some(handle) = self.start(clip, gains, false) {
            self.voices.push(Voice {
                handle,
                pos,
                volume,
                radius: Some(radius),
            });
        }
    }

    /// Script mods' ambience: a factor on the ambient loop's volume, now
    /// and for the loops to come (1: as the game plays them).
    pub fn set_ambient_factor(&mut self, k: f32) {
        if k == self.ambient_k {
            return;
        }
        self.ambient_k = k;
        if let Some(h) = &mut self.ambient {
            let (vol, _) = volume_pan(self.ambient_volume * k, self.ambient_volume * k);
            h.set_volume(vol, Tween::default());
        }
    }

    /// Script mods' rain: its loop at `gain` (a linear amplitude; 0 fades
    /// it out). `clip` starts it when it is not playing.
    pub fn set_rain(&mut self, clip: Option<&Clip>, gain: f32) {
        let fade = Tween {
            duration: std::time::Duration::from_millis(300),
            ..Default::default()
        };
        if gain <= 0.0 {
            if let Some((mut h, _)) = self.rain.take() {
                h.stop(fade);
            }
            return;
        }
        match &mut self.rain {
            Some((h, g)) => {
                if (*g - gain).abs() > 1e-4 {
                    let (vol, _) = volume_pan(gain, gain);
                    h.set_volume(vol, fade);
                    *g = gain;
                }
            }
            None => {
                let Some(clip) = clip else { return };
                if let Some(mut h) = self.start(clip, (0.0, 0.0), true) {
                    let (vol, _) = volume_pan(gain, gain);
                    h.set_volume(vol, fade);
                    self.rain = Some((h, gain));
                }
            }
        }
    }

    /// `SetAmbient`: crossfade to a new looping ambience (`None` = silence).
    pub fn set_ambient(&mut self, clip: Option<&Clip>, avolume: i32) {
        // ~16 mixing chunks of 1024 samples, as the original ramps.
        let fade = Tween {
            duration: std::time::Duration::from_millis(740),
            ..Default::default()
        };
        if let Some(mut old) = self.ambient.take() {
            old.stop(fade);
        }
        self.ambient_volume = ambient_gain(avolume);
        let Some(clip) = clip else { return };
        if let Some(mut h) = self.start(clip, (0.0, 0.0), true) {
            let k = self.ambient_k;
            let gain = if k == 1.0 {
                self.ambient_volume
            } else {
                self.ambient_volume * k
            };
            let (vol, _) = volume_pan(gain, gain);
            h.set_volume(vol, fade);
            self.ambient = Some(h);
        }
    }

    /// `SetAmbient3d`: the ship engine loop at `pos`, or off.
    pub fn set_engine(&mut self, clip: Option<&Clip>, pos: Option<[f32; 3]>) {
        match (pos, &mut self.engine) {
            (None, _) => {
                if let Some((mut h, _)) = self.engine.take() {
                    h.stop(Tween::default());
                }
            }
            (Some(p), Some((_, at))) => *at = p,
            (Some(p), None) => {
                if let Some(clip) = clip {
                    let gains = lr_gains(256.0, Some(p), self.cam, self.alpha);
                    if let Some(h) = self.start(clip, gains, true) {
                        self.engine = Some((h, p));
                    }
                }
            }
        }
    }

    /// `AudioSetCameraPos`: re-pan every positioned voice for the new view.
    pub fn set_camera(&mut self, pos: [f32; 3], alpha: f32) {
        self.cam = pos;
        self.alpha = alpha;
        let tween = Tween {
            duration: std::time::Duration::from_millis(30),
            ..Default::default()
        };
        let (cam, a) = (self.cam, self.alpha);
        for v in &mut self.voices {
            if v.pos.is_some() {
                let (gl, gr) = match v.radius {
                    Some(r) => script_gains(v.volume, v.pos, r, cam, a),
                    None => lr_gains(v.volume, v.pos, cam, a),
                };
                let (vol, pan) = volume_pan(gl, gr);
                v.handle.set_volume(vol, tween);
                v.handle.set_panning(pan, tween);
            }
        }
        if let Some((h, p)) = &mut self.engine {
            let (gl, gr) = lr_gains(256.0, Some(*p), cam, a);
            let (vol, pan) = volume_pan(gl, gr);
            h.set_volume(vol, tween);
            h.set_panning(pan, tween);
        }
    }

    /// Silence everything (new hunt).
    pub fn stop_all(&mut self) {
        for v in &mut self.voices {
            v.handle.stop(Tween::default());
        }
        self.voices.clear();
        self.set_ambient(None, 0);
        self.set_engine(None, None);
        self.set_rain(None, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_sound_falls_silent_at_its_radius() {
        let cam = [0.0; 3];
        let at = |d: f32| Some([0.0, 0.0, -d]);
        let near = script_gains(256.0, at(1000.0), 3000.0, cam, 0.0);
        assert!(near.0 > 0.0);
        assert_eq!(
            script_gains(256.0, at(3000.0), 3000.0, cam, 0.0),
            (0.0, 0.0)
        );
        // A larger radius carries farther.
        let far = script_gains(256.0, at(2500.0), 8000.0, cam, 0.0);
        assert!(far.0 > script_gains(256.0, at(2500.0), 3000.0, cam, 0.0).0);
        // The hunter's own: as the game's.
        assert_eq!(
            script_gains(256.0, None, 3000.0, cam, 0.0),
            lr_gains(256.0, None, cam, 0.0)
        );
    }

    #[test]
    fn volume_pan_reproduces_gains() {
        for (gl, gr) in [(0.5, 0.5), (0.2, 0.6), (0.7, 0.1)] {
            let (v, p) = volume_pan(gl, gr);
            let f = Frame::from_mono(1.0).panned(p) * v.as_amplitude();
            assert!(
                (f.left - gl).abs() < 1e-4 && (f.right - gr).abs() < 1e-4,
                "{gl} {gr} -> {f:?}"
            );
        }
    }
}
