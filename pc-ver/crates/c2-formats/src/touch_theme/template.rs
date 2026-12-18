//! The generated template theme: a sheet made of the drawn buttons, a
//! manifest, a guide picture with the regions boxed and named, and a README
//! with the spec. Made by the same code the game draws its default with, so
//! it holds no art from any game.

use super::drawn;
use super::load::{manifest_text, Pic, SHEET};
use super::spec;
use std::path::Path;

pub const GUIDE: &str = "guide.png";
pub const README: &str = "README.txt";

/// Encodes a picture as PNG.
pub fn encode_png(p: &Pic) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, p.w as u32, p.h as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&p.px).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The sheet with each region boxed and its name written beside it.
fn guide(size: u32) -> Pic {
    use font8x8::{UnicodeFonts, BASIC_FONTS};
    let mut g = drawn::sheet(size);
    let scale = (size / spec::BASE) as usize;
    let set = |g: &mut Pic, x: usize, y: usize, c: [u8; 4]| {
        if x < g.w && y < g.h {
            let i = (y * g.w + x) * 4;
            g.px[i..i + 4].copy_from_slice(&c);
        }
    };
    for r in &spec::REGIONS {
        for pressed in [false, true] {
            let Some((x, y, w, h)) = r.at(pressed, scale as u32) else {
                continue;
            };
            let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
            let c = if pressed {
                [255, 80, 80, 255]
            } else {
                [80, 200, 255, 255]
            };
            for i in 0..w {
                set(&mut g, x + i, y, c);
                set(&mut g, x + i, y + h - 1, c);
            }
            for j in 0..h {
                set(&mut g, x, y + j, c);
                set(&mut g, x + w - 1, y + j, c);
            }
            // The name just under the box.
            let name = if pressed {
                format!("p:{}", r.name)
            } else {
                r.name.to_string()
            };
            for (i, ch) in name.chars().enumerate() {
                let Some(gl) = BASIC_FONTS.get(ch) else {
                    continue;
                };
                for (row, bits) in gl.iter().enumerate() {
                    for col in 0..8 {
                        if bits & (1 << col) != 0 {
                            for dy in 0..scale {
                                for dx in 0..scale {
                                    set(
                                        &mut g,
                                        x + (i * 8 + col) * scale + dx,
                                        y + h + 2 * scale + row * scale + dy,
                                        c,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    g
}

/// The README's text: the spec for creators.
pub fn readme() -> String {
    let mut s = String::from(
        "Touch control theme sheet, format 1\n\
         ====================================\n\n\
         sheet.png is a 1024x1024 or 2048x2048 PNG (RGBA). Each control has a\n\
         fixed region (listed below for 1024; double every number for 2048).\n\
         Paint inside the regions; guide.png shows them boxed and named (blue:\n\
         normal, red: pressed). A region left fully transparent falls back to\n\
         the game's drawn button, so a theme can restyle only some controls.\n\n\
         The regions of the normal row match the phone game's own GUI atlas, so\n\
         a sheet repainted from your own copy of its art lines up. The pressed\n\
         row is below it. The weapon button is one picture for every weapon;\n\
         the game draws the weapon number over it.\n\n\
         A theme made from game art is for your own use; do not share it.\n\n\
         theme.toml: name (up to 24 characters), author (optional), format = 1,\n\
         sheet = \"sheet.png\". The folder name is the theme's id (a-z, 0-9, -).\n\n\
         Regions (x, y, width, height):\n",
    );
    for r in &spec::REGIONS {
        let n = r.rect;
        s.push_str(&format!(
            "  {:<12} {},{},{},{}\n",
            r.name, n.0, n.1, n.2, n.3
        ));
        if let Some(p) = r.pressed {
            s.push_str(&format!(
                "  {:<12} {},{},{},{}\n",
                format!("{}_pressed", r.name),
                p.0,
                p.1,
                p.2,
                p.3
            ));
        }
    }
    s
}

/// Writes the template theme into `dir` (created if needed): `theme.toml`,
/// `sheet.png` (1024), `guide.png` and `README.txt`.
pub fn write_template(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let enc = |p: &Pic| encode_png(p).map_err(std::io::Error::other);
    std::fs::write(dir.join(SHEET), enc(&drawn::sheet(spec::BASE))?)?;
    std::fs::write(dir.join(GUIDE), enc(&guide(spec::BASE))?)?;
    std::fs::write(dir.join(README), readme())?;
    std::fs::write(
        dir.join(super::load::MANIFEST),
        manifest_text("Template", ""),
    )
}
