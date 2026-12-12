//! Sounds made in code for script mods' weather when a mod brings none
//! (`rain.wav`, `thunder.wav`): the rain's loop and thunder, 16-bit mono at
//! the game's rate. No game files are added.

pub use c2_core::sound::SAMPLE_RATE as RATE;

/// A small xorshift: the same sound for the same seed.
struct Noise(u32);

impl Noise {
    fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9) | 1)
    }

    /// White noise, -1 to 1.
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

/// A one-pole low-pass's coefficient for `hz` at [`RATE`].
fn pole(hz: f32) -> f32 {
    1.0 - (-2.0 * std::f32::consts::PI * hz / RATE as f32).exp()
}

/// Scales `x` so its loudest sample is `peak` (0 to 1) and makes it 16-bit.
fn to_pcm(x: &[f32], peak: f32) -> Vec<i16> {
    let max = x.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-9);
    let k = peak.clamp(0.0, 1.0) * 32767.0 / max;
    x.iter()
        .map(|v| (v * k).round().clamp(-32768.0, 32767.0) as i16)
        .collect()
}

/// Rain to loop: four seconds of filtered noise, a hiss with a softer
/// patter under it and now and then a nearer drop, its end crossfaded into
/// its start so the loop has no seam.
pub fn rain() -> Vec<i16> {
    let len = RATE as usize * 4;
    let fade = RATE as usize / 2;
    let mut n = Noise::new(0x5241_494e);
    let (hiss_k, patter_k) = (pole(4500.0), pole(900.0));
    let (mut hiss, mut low, mut patter, mut slow) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut drop = 0.0f32;
    let raw: Vec<f32> = (0..len + fade)
        .map(|_| {
            let w = n.next();
            // The hiss: white noise without its lowest part.
            hiss += (w - hiss) * hiss_k;
            low += (hiss - low) * pole(250.0);
            let hiss = hiss - low;
            // The patter: darker noise, swelling slowly.
            patter += (n.next() - patter) * patter_k;
            slow += (n.next().abs() - slow) * pole(3.0);
            // A nearer drop: a short decaying tick, a few a second.
            if n.next() > 0.9995 {
                drop = 0.6 + 0.4 * n.next().abs();
            }
            drop *= 0.996;
            hiss * 0.8 + patter * (0.5 + slow) + drop * w * 0.5
        })
        .collect();
    let looped: Vec<f32> = (0..len)
        .map(|i| {
            if i < fade {
                let t = i as f32 / fade as f32;
                raw[i] * t + raw[len + i] * (1.0 - t)
            } else {
                raw[i]
            }
        })
        .collect();
    to_pcm(&looped, 0.5)
}

/// How loud thunder `distance` units away is, 0 to 1: a close strike
/// full, falling to a third by 20000 units.
pub fn thunder_gain(distance: f32) -> f32 {
    (1.0 - distance.max(0.0) / 30000.0).clamp(0.33, 1.0)
}

/// Thunder `distance` units away: close, a sharp crack and a loud, bright
/// rumble; far, only a deep and quieter rolling one. `seed` varies it.
pub fn thunder(distance: f32, seed: u32) -> Vec<i16> {
    let near = (1.0 - distance.max(0.0) / 12000.0).clamp(0.0, 1.0);
    let secs = 3.0 + 2.5 * (1.0 - near);
    let len = (RATE as f32 * secs) as usize;
    let mut n = Noise::new(seed ^ 0x5448_554e);
    // The rumble: brown-ish noise, brighter the nearer.
    let cut = 90.0 + 500.0 * near;
    let (k1, k2) = (pole(cut), pole(cut * 0.7));
    let (mut a, mut b) = (0.0f32, 0.0f32);
    // Rolls: the rumble swells a few times as it dies away.
    let rolls: Vec<(f32, f32)> = (0..4)
        .map(|i| {
            let at = 0.15 + i as f32 * (0.35 + 0.25 * n.next().abs()) + 0.1 * n.next();
            (at.max(0.05), 0.5 + 0.5 * n.next().abs())
        })
        .collect();
    let crack_len = 0.25;
    let x: Vec<f32> = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let w = n.next();
            a += (w - a) * k1;
            b += (a - b) * k2;
            let swell: f32 = rolls
                .iter()
                .map(|&(at, k)| {
                    let d = (t - at) / 0.4;
                    k * (-d * d).exp()
                })
                .sum();
            let tail = (-t / (secs * 0.45)).exp();
            let attack = (t / (0.02 + 0.15 * (1.0 - near))).min(1.0);
            let rumble = b * (0.35 + swell) * tail * attack;
            // The crack: bright noise in a fast-decaying burst, near only.
            let crack = if t < crack_len {
                w * (-t / 0.04).exp() * near * near * 0.6
            } else {
                0.0
            };
            rumble * 6.0 + crack
        })
        .collect();
    to_pcm(&x, 0.95 * thunder_gain(distance))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(x: &[i16]) -> i32 {
        x.iter().map(|&v| i32::from(v).abs()).max().unwrap_or(0)
    }

    /// Sign changes per sample: a rough measure of how bright a sound is.
    fn crossings(x: &[i16]) -> f32 {
        let n = x.windows(2).filter(|w| (w[0] < 0) != (w[1] < 0)).count();
        n as f32 / x.len() as f32
    }

    #[test]
    fn the_rain_loops_without_a_seam() {
        let r = rain();
        assert_eq!(r.len(), RATE as usize * 4);
        assert!(peak(&r) > 10000 && peak(&r) <= 32767 / 2 + 1);
        // Its end runs into its start as any two neighbours do.
        let step = |a: i16, b: i16| (i32::from(a) - i32::from(b)).abs();
        let seam = step(r[r.len() - 1], r[0]);
        let typical = r.windows(2).map(|w| step(w[0], w[1])).max().unwrap();
        assert!(seam <= typical);
        assert_eq!(rain(), r, "the same every time");
    }

    #[test]
    fn near_thunder_is_louder_and_brighter_than_far() {
        let near = thunder(500.0, 1);
        let far = thunder(20000.0, 1);
        assert!(peak(&near) > peak(&far));
        assert!(far.len() > near.len(), "far thunder rolls longer");
        // The crack: the first tenth of a second of near thunder is bright.
        let head = RATE as usize / 10;
        assert!(crossings(&near[..head]) > crossings(&far[..head]));
        assert_ne!(thunder(500.0, 2), near, "the seed varies it");
    }

    #[test]
    fn thunder_quietens_with_distance() {
        assert_eq!(thunder_gain(0.0), 1.0);
        assert!(thunder_gain(10000.0) < 1.0);
        assert_eq!(thunder_gain(1.0e6), 0.33);
    }
}
