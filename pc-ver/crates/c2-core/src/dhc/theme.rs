//! The DHC OS colour themes, shared by every backend. The base is the
//! green phosphor; the other themes turn each base colour's hue and keep
//! its saturation and brightness, so the screens' contrasts are the same
//! in each. Warning colours (amber, red) are not themed.

/// The themes' names, in the order of the setting's values; 0 is the
/// default.
pub const NAMES: [&str; 5] = ["Green", "Orange", "Red", "Purple", "Blue"];

/// The base palette's hue, and each theme's hue, in degrees.
const BASE_HUE: f32 = 144.0;
const HUES: [f32; 5] = [BASE_HUE, 22.0, 356.0, 272.0, 212.0];

/// `index` as a valid theme (out of range: the default).
pub fn clamp(index: i32) -> usize {
    usize::try_from(index)
        .ok()
        .filter(|&i| i < NAMES.len())
        .unwrap_or(0)
}

/// The theme after `index`, back to the first after the last.
pub fn next(index: i32) -> i32 {
    ((clamp(index) + 1) % NAMES.len()) as i32
}

/// A base-green RGB colour (0..1) in theme `index`.
pub fn rotate(rgb: [f32; 3], index: i32) -> [f32; 3] {
    let hue = HUES[clamp(index)];
    if hue == BASE_HUE {
        return rgb;
    }
    let (_, s, v) = to_hsv(rgb);
    // Blue and purple read darker than green at the same value: lifted so
    // the text keeps its contrast.
    let lift = if (200.0..300.0).contains(&hue) {
        1.18
    } else {
        1.0
    };
    from_hsv(hue, s, (v * lift).min(1.0))
}

/// [`rotate`] for 8-bit channels.
pub fn rotate_u8(rgb: [u8; 3], index: i32) -> [u8; 3] {
    let f = rotate(rgb.map(|c| f32::from(c) / 255.0), index);
    f.map(|c| (c * 255.0 + 0.5) as u8)
}

fn abs(x: f32) -> f32 {
    if x < 0.0 {
        -x
    } else {
        x
    }
}

/// `x` mod `m` for positive `m`, without std's float functions (this
/// module builds for the no_std targets).
fn modulo(x: f32, m: f32) -> f32 {
    let r = x - m * ((x / m) as i32 as f32);
    if r < 0.0 {
        r + m
    } else {
        r
    }
}

fn to_hsv([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * modulo((g - b) / d, 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn from_hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = modulo(h, 360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - abs(modulo(h, 2.0) - 1.0));
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn green_is_unchanged_and_the_others_turn_to_their_hue() {
        let md = [0.33, 0.85, 0.54];
        assert_eq!(rotate(md, 0), md);
        for (i, &want) in HUES.iter().enumerate() {
            let (h, _, _) = to_hsv(rotate(md, i as i32));
            let off = (h - want).abs().min(360.0 - (h - want).abs());
            assert!(off < 6.0, "theme {i}: hue {h}");
        }
        assert_eq!(clamp(99), 0);
        assert_eq!(clamp(-1), 0);
        assert_eq!(next(4), 0);
        assert_eq!(rotate_u8([84, 217, 138], 0), [84, 217, 138]);
    }
}
