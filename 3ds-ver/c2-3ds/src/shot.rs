//! Screenshots (L+SELECT, for bug reports) and the test script
//! (`sdmc:/3ds/c2rs/autotest.txt`, used to check builds in an emulator;
//! its format is in `script.rs`).
//!
//! Only a build with the `autotest` feature reads the script. In any other
//! build a file left on the card does nothing but say so on the menu, so it
//! cannot take over a player's session.

use std::io::Write;

use ctru::prelude::KeyPad;

use crate::script::{Button, Script};

/// Writes the top screen (400x240) as a TGA, and the bottom one (320x240)
/// next to it as `<name>_b.tga`.
pub fn save_top(path: &str) -> std::io::Result<()> {
    if let Some(dir) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(dir)?;
    }
    unsafe { ctru_sys::gspWaitForEvent(ctru_sys::GSPGPU_EVENT_VBlank0, true) };
    save(ctru_sys::GFX_TOP, 400, path)?;
    save(ctru_sys::GFX_BOTTOM, 320, &path.replace(".tga", "_b.tga"))
}

/// One screen, `width` x 240. Framebuffers are the screen turned sideways:
/// 240 rows of `width` pixels become `width` columns of 240, bottom to top;
/// the top screen is RGB8 (B, G, R bytes), the bottom RGB565.
fn save(screen: ctru_sys::gfxScreen_t, width: usize, path: &str) -> std::io::Result<()> {
    let (mut w, mut h) = (0u16, 0u16);
    let fb = unsafe { ctru_sys::gfxGetFramebuffer(screen, ctru_sys::GFX_LEFT, &mut w, &mut h) };
    let (w, h) = (usize::from(w), usize::from(h));
    if fb.is_null() || w != 240 || h < width {
        return Err(std::io::Error::other("no framebuffer"));
    }
    let bpp = if screen == ctru_sys::GFX_TOP { 3 } else { 2 };
    // The GPU wrote it: drop any older copy in the CPU cache (frame ends
    // with `fast_frame_flush` on no longer flush the whole linear heap).
    let _ = unsafe { ctru_sys::GSPGPU_InvalidateDataCache(fb as *const _, (w * h * bpp) as u32) };
    let px = unsafe { std::slice::from_raw_parts(fb, w * h * bpp) };
    let mut out = Vec::with_capacity(18 + width * 240 * 3);
    out.extend_from_slice(&[0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(&(width as u16).to_le_bytes());
    out.extend_from_slice(&240u16.to_le_bytes());
    out.extend_from_slice(&[24, 0]);
    // TGA rows go bottom to top by default.
    for y in (0..240).rev() {
        for x in 0..width {
            let i = (x * 240 + (239 - y)) * bpp;
            if bpp == 3 {
                out.extend_from_slice(&px[i..i + 3]);
            } else {
                let v = u16::from_le_bytes([px[i], px[i + 1]]);
                let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
                out.extend_from_slice(&[(b << 3) as u8, (g << 2) as u8, (r << 3) as u8]);
            }
        }
    }
    std::fs::File::create(path)?.write_all(&out)
}

fn pad(buttons: &[Button]) -> KeyPad {
    buttons.iter().fold(KeyPad::empty(), |k, b| {
        k | match b {
            Button::A => KeyPad::A,
            Button::B => KeyPad::B,
            Button::X => KeyPad::X,
            Button::Y => KeyPad::Y,
            Button::L => KeyPad::L,
            Button::R => KeyPad::R,
            Button::Zl => KeyPad::ZL,
            Button::Zr => KeyPad::ZR,
            Button::Start => KeyPad::START,
            Button::Select => KeyPad::SELECT,
            Button::Up => KeyPad::DPAD_UP,
            Button::Down => KeyPad::DPAD_DOWN,
            Button::Left => KeyPad::DPAD_LEFT,
            Button::Right => KeyPad::DPAD_RIGHT,
        }
    })
}

/// The script's (held, pressed) keys on `frame`.
pub fn keys(script: &Script, frame: u32) -> (KeyPad, KeyPad) {
    let (held, down) = script.keys(frame);
    (pad(held), pad(down))
}

/// The script in `dir`, if this build reads one, and what the menu should
/// say about the file. A refused script runs none of its lines; the reason
/// is also written to `autotest-error.txt` for the tool that started it.
pub fn load_script(dir: &str) -> (Option<Script>, Option<String>) {
    let path = format!("{dir}/autotest.txt");
    if !cfg!(feature = "autotest") {
        let note = std::path::Path::new(&path)
            .exists()
            .then(|| "autotest.txt ignored: not a test build".to_string());
        return (None, note);
    }
    let errors = format!("{dir}/autotest-error.txt");
    // An earlier run's refusal is not this one's.
    let _ = std::fs::remove_file(&errors);
    let why = match std::fs::read_to_string(&path) {
        Ok(text) => match Script::parse(&text) {
            Ok(script) => return (Some(script), None),
            Err(e) => e.to_string(),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (None, None),
        Err(e) => e.to_string(),
    };
    let why = format!("autotest.txt refused: {why}");
    let _ = std::fs::write(errors, format!("{why}\n"));
    (None, Some(why))
}
