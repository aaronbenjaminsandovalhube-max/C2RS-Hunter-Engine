//! Pictures behind the home screen's instance boxes (owner, 2026-12-17):
//! found in the instance's own folders (its add-ons, standalones, overlays
//! and base game), one picked automatically, any other chosen in the
//! Picture window. Only pictures already on the player's machine are used;
//! nothing is copied or kept, and the choice is kept in this machine's
//! `launcher.toml`, not in the recipe.
//!
//! What counts: `.TGA` and `.PNG` files under a `MENU` folder, at least
//! [`MIN_W`] x [`MIN_H`], leaving out weapon, call and other small icons.
//! The main menu picture (`MENUM`) is the automatic pick, from the first
//! folder that has one. Without one: area pictures (the map previews), then
//! other menu screens, then dinosaur pictures. An add-on's own pictures come
//! before the base game's, the last loaded add-on first (it wins where two
//! change the same thing).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui;

/// The smallest picture worth a box's background.
const MIN_W: usize = 200;
const MIN_H: usize = 112;
/// How far into a folder, and how many entries, the search goes.
const MAX_DEPTH: usize = 7;
const MAX_VISITS: usize = 6000;
/// Pictures kept from one folder.
const MAX_PER_FOLDER: usize = 48;
/// Widest a decoded picture is kept (points; a box is about 280 wide).
const KEEP_W: usize = 560;
/// The rank of the game's main menu picture.
const MAIN_MENU: u8 = 0;

/// One picture found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    /// Where it was found: "Base game" or an add-on's name.
    pub from: String,
    /// Its file name without the extension.
    pub name: String,
    rank: u8,
}

impl Found {
    /// "Base game · AREA1".
    pub fn label(&self) -> String {
        format!("{} · {}", self.from, self.name)
    }
}

/// How a box's picture was chosen on this machine (`launcher.toml`,
/// `card_art`). No entry: picked automatically.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    /// No picture.
    None,
    /// This one.
    Picture(PathBuf),
}

/// Which of a picture's names say it is a small icon, not a scene.
fn is_icon(stem: &str) -> bool {
    let s = stem.to_ascii_uppercase();
    [
        "WEAPON", "CALL", "AMMO", "BULLET", "COMPASS", "WIND", "ICON", "CURSOR", "BUTTON", "FONT",
        "LOGO", "MAPCAP", "OBJ",
    ]
    .iter()
    .any(|p| s.starts_with(p))
}

/// The main menu first, then area pictures, other menu screens, dinosaurs.
fn rank(stem: &str, rel: &Path) -> u8 {
    let s = stem.to_ascii_uppercase();
    let in_skins = rel
        .components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("SKINS"));
    if s == "MENUM" {
        MAIN_MENU
    } else if s.starts_with("AREA") {
        1
    } else if s.starts_with("MENU") {
        2
    } else if s.starts_with("DINO") && !in_skins {
        3
    } else if in_skins {
        5
    } else {
        4
    }
}

/// A picture file's size from its header: an uncompressed or run-length
/// true-colour TGA, or a PNG.
pub fn size(path: &Path) -> Option<(usize, usize)> {
    use std::io::Read;
    let mut head = [0u8; 24];
    let mut f = std::fs::File::open(path).ok()?;
    f.read_exact(&mut head).ok()?;
    if head[..8] == *b"\x89PNG\r\n\x1a\n" {
        if head[12..16] != *b"IHDR" {
            return None;
        }
        let be = |i: usize| u32::from_be_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
        return Some((be(16) as usize, be(20) as usize));
    }
    // TGA: colour-map type 0, image type 2 or 10, 15 to 32 bits.
    if head[1] != 0 || !matches!(head[2], 2 | 10) || !matches!(head[16], 15 | 16 | 24 | 32) {
        return None;
    }
    let le = |i: usize| usize::from(u16::from_le_bytes([head[i], head[i + 1]]));
    Some((le(12), le(14)))
}

/// The pictures in `dir` (any depth up to [`MAX_DEPTH`]) under a `MENU`
/// folder, best first.
fn in_folder(from: &str, dir: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize, false)];
    let mut visits = 0;
    while let Some((d, depth, menu)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            visits += 1;
            if visits > MAX_VISITS {
                break;
            }
            let p = e.path();
            let name = e.file_name();
            let name = name.to_string_lossy();
            let Ok(kind) = e.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < MAX_DEPTH && !name.eq_ignore_ascii_case("TXT") {
                    let into_menu = menu || name.eq_ignore_ascii_case("MENU");
                    stack.push((p, depth + 1, into_menu));
                }
                continue;
            }
            if !menu || !kind.is_file() {
                continue;
            }
            let Some((stem, ext)) = name.rsplit_once('.') else {
                continue;
            };
            if !(ext.eq_ignore_ascii_case("tga") || ext.eq_ignore_ascii_case("png"))
                || is_icon(stem)
            {
                continue;
            }
            if !size(&p).is_some_and(|(w, h)| w >= MIN_W && h >= MIN_H) {
                continue;
            }
            let rel = p.strip_prefix(dir).unwrap_or(&p).to_path_buf();
            out.push(Found {
                rank: rank(stem, &rel),
                path: p,
                from: from.to_string(),
                name: stem.to_string(),
            });
        }
    }
    out.sort_by(|a, b| {
        (a.rank, a.name.to_ascii_uppercase()).cmp(&(b.rank, b.name.to_ascii_uppercase()))
    });
    out.truncate(MAX_PER_FOLDER);
    out
}

/// Every picture in `folders` (`(where, folder)`, the preferred first),
/// each folder's best first; a picture found twice is listed once.
pub fn find(folders: &[(String, PathBuf)]) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for (from, dir) in folders {
        for f in in_folder(from, dir) {
            if !out.iter().any(|o| o.path == f.path) {
                out.push(f);
            }
        }
    }
    out
}

/// The picture chosen automatically for the box of `recipe`: the main menu
/// picture of the preferred folder that has one. Otherwise one of the
/// preferred folder's best kind (its area pictures, say), the same each
/// time, so instances of one base game do not all show the same picture.
pub fn automatic<'a>(found: &'a [Found], recipe: &Path) -> Option<&'a Found> {
    if let Some(menu) = found.iter().find(|f| f.rank == MAIN_MENU) {
        return Some(menu);
    }
    let first = found.first()?;
    let best: Vec<&Found> = found
        .iter()
        .take_while(|f| f.from == first.from && f.rank == first.rank)
        .collect();
    // FNV-1a: stable from one run and one Rust to the next.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in recipe.as_os_str().as_encoded_bytes() {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    best.get((h % best.len() as u64) as usize).copied()
}

/// RGBA8 pixels `w` wide scaled down to at most `max_w` wide (each pixel
/// the mean of the ones it covers).
fn shrink(px: Vec<u8>, w: usize, h: usize, max_w: usize) -> (Vec<u8>, usize, usize) {
    if w <= max_w || w == 0 {
        return (px, w, h);
    }
    let tw = max_w;
    let th = (h * tw / w).max(1);
    let mut out = Vec::with_capacity(tw * th * 4);
    for ty in 0..th {
        let (y0, y1) = (ty * h / th, ((ty + 1) * h / th).max(ty * h / th + 1));
        for tx in 0..tw {
            let (x0, x1) = (tx * w / tw, ((tx + 1) * w / tw).max(tx * w / tw + 1));
            let mut sum = [0u32; 4];
            let mut n = 0u32;
            for y in y0..y1.min(h) {
                for x in x0..x1.min(w) {
                    let i = (y * w + x) * 4;
                    for (s, &v) in sum.iter_mut().zip(&px[i..i + 4]) {
                        *s += u32::from(v);
                    }
                    n += 1;
                }
            }
            out.extend(sum.map(|v| (v / n.max(1)) as u8));
        }
    }
    (out, tw, th)
}

/// A TGA's or PNG's pixels as RGBA8, with its size.
fn rgba(path: &Path) -> Option<(Vec<u8>, usize, usize)> {
    let data = std::fs::read(path).ok()?;
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut d = png::Decoder::new(std::io::Cursor::new(&data));
        d.set_transformations(png::Transformations::normalize_to_color8());
        let mut r = d.read_info().ok()?;
        let mut buf = vec![0; r.output_buffer_size()?];
        let info = r.next_frame(&mut buf).ok()?;
        let (w, h) = (info.width as usize, info.height as usize);
        let src = &buf[..info.buffer_size()];
        let px: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => src.to_vec(),
            png::ColorType::Rgb => src
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[r, g, b]| [r, g, b, 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => src
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[g, a]| [g, g, g, a])
                .collect(),
            png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::Indexed => return None,
        };
        return (px.len() == w * h * 4).then_some((px, w, h));
    }
    let t = c2_formats::tga::parse(&data).ok()?;
    let px = t
        .pixels
        .iter()
        .flat_map(|&v| {
            let c = |s: u16| (u32::from((v >> s) & 31) * 255 / 31) as u8;
            [c(10), c(5), c(0), 255]
        })
        .collect();
    Some((px, t.width, t.height))
}

/// `path` decoded for a box: at most [`KEEP_W`] wide.
pub fn decode(path: &Path) -> Option<egui::ColorImage> {
    let (px, w, h) = rgba(path)?;
    let (px, w, h) = shrink(px, w, h, KEEP_W);
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &px))
}

/// The pictures of each instance and their textures, read as boxes are
/// first shown, a few each frame, so the home screen never waits on a
/// large add-on folder.
#[derive(Default)]
pub struct Pictures {
    found: HashMap<PathBuf, Vec<Found>>,
    textures: HashMap<PathBuf, Option<egui::TextureHandle>>,
    /// Reads left this frame (`begin_frame`).
    budget: u32,
    /// A read was put off this frame for want of budget.
    put_off: bool,
}

impl Pictures {
    /// Forgets what was found (the instances were looked through again).
    pub fn clear_found(&mut self) {
        self.found.clear();
    }

    /// Allows a few reads this frame (the home screen's boxes).
    pub fn begin_frame(&mut self) {
        self.allow(2);
    }

    /// Allows `n` reads from here on this frame (the Picture window, drawn
    /// before the boxes).
    pub fn allow(&mut self, n: u32) {
        self.budget = n;
        self.put_off = false;
    }

    /// Whether reads were left waiting (the caller repaints soon).
    pub fn waiting(&self) -> bool {
        self.put_off
    }

    /// The pictures found for `recipe` in `folders`, looked through once.
    pub fn found(&mut self, recipe: &Path, folders: &[(String, PathBuf)]) -> Option<&[Found]> {
        if !self.found.contains_key(recipe) {
            if self.budget == 0 {
                self.put_off = true;
                return None;
            }
            self.budget -= 1;
            self.found.insert(recipe.to_path_buf(), find(folders));
        }
        self.found.get(recipe).map(Vec::as_slice)
    }

    /// The texture of the picture at `path`, read once.
    pub fn texture(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        if !self.textures.contains_key(path) {
            if self.budget == 0 {
                self.put_off = true;
                return None;
            }
            self.budget -= 1;
            let t = decode(path).map(|img| {
                ctx.load_texture(
                    format!("card-art:{}", path.display()),
                    img,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.textures.insert(path.to_path_buf(), t);
        }
        self.textures.get(path).cloned().flatten()
    }

    /// The picture a box shows under `choice` (`None`: automatic).
    pub fn chosen<'a>(
        found: &'a [Found],
        recipe: &Path,
        choice: Option<&'a Choice>,
    ) -> Option<&'a Path> {
        match choice {
            None => automatic(found, recipe).map(|f| f.path.as_path()),
            Some(Choice::None) => None,
            Some(Choice::Picture(p)) => Some(p.as_path()),
        }
    }
}

/// The part of a picture of `size` that fills `rect` without stretching:
/// the middle across, a little above the middle down (menus and area
/// pictures keep their subject high).
pub fn cover_uv(size: egui::Vec2, rect: egui::Rect) -> egui::Rect {
    let (a, r) = (
        size.x / size.y.max(1.0),
        rect.width() / rect.height().max(1.0),
    );
    if a > r {
        let w = r / a;
        egui::Rect::from_min_max(
            egui::pos2((1.0 - w) / 2.0, 0.0),
            egui::pos2((1.0 + w) / 2.0, 1.0),
        )
    } else {
        let h = a / r;
        let top = (1.0 - h) * 0.35;
        egui::Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(1.0, top + h))
    }
}

/// Paints `tex` over `rect`, darkened so the box's words read over it:
/// evenly, and more toward the bottom where the buttons are.
pub fn paint(ui: &egui::Ui, rect: egui::Rect, corner: u8, tex: &egui::TextureHandle) {
    let uv = cover_uv(tex.resolution_vec2(), rect);
    egui::Image::from_texture(tex)
        .uv(uv)
        .corner_radius(corner)
        .paint_at(ui, rect);
    let p = ui.painter();
    p.rect_filled(rect, corner, egui::Color32::from_black_alpha(120));
    let mut mesh = egui::Mesh::default();
    let clear = egui::Color32::from_black_alpha(0);
    let dark = egui::Color32::from_black_alpha(150);
    let mid = rect.top() + rect.height() * 0.35;
    let i = mesh.vertices.len() as u32;
    for (pos, c) in [
        (egui::pos2(rect.left(), mid), clear),
        (egui::pos2(rect.right(), mid), clear),
        (egui::pos2(rect.right(), rect.bottom() - 2.0), dark),
        (egui::pos2(rect.left(), rect.bottom() - 2.0), dark),
    ] {
        mesh.colored_vertex(pos, c);
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
    p.add(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An uncompressed 24-bit TGA of `w` x `h`, one colour.
    fn tga(w: u16, h: u16) -> Vec<u8> {
        let mut d = vec![0u8; 18];
        d[2] = 2;
        d[12..14].copy_from_slice(&w.to_le_bytes());
        d[14..16].copy_from_slice(&h.to_le_bytes());
        d[16] = 24;
        d.extend(std::iter::repeat_n([40u8, 80, 120], usize::from(w) * usize::from(h)).flatten());
        d
    }

    fn put(root: &Path, rel: &str, data: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap_or(root)).unwrap_or_default();
        std::fs::write(p, data).unwrap_or_default();
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("c2-card-art-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn menu_scenes_are_found_best_first_and_icons_left_out() {
        let base = tmp("base");
        put(&base, "HUNTDAT/MENU/MENUM.TGA", &tga(320, 240));
        put(&base, "HUNTDAT/MENU/PICS/AREA2.TGA", &tga(256, 160));
        put(&base, "HUNTDAT/MENU/PICS/AREA1.TGA", &tga(256, 160));
        put(&base, "HUNTDAT/MENU/PICS/DINO3.TGA", &tga(256, 160));
        put(&base, "HUNTDAT/MENU/PICS/WEAPON1.TGA", &tga(256, 160));
        put(&base, "HUNTDAT/MENU/PICS/CALL1.TGA", &tga(256, 160));
        put(&base, "HUNTDAT/MENU/SMALL.TGA", &tga(64, 64));
        put(&base, "HUNTDAT/COMPASS.TGA", &tga(256, 256));
        let addon = tmp("addon");
        put(
            &addon,
            "Raptor pack/HUNTDAT/MENU/PICS/DINO9.TGA",
            &tga(400, 300),
        );
        let found = find(&[
            ("Raptor pack".into(), addon.clone()),
            ("Base game".into(), base.clone()),
        ]);
        let labels: Vec<String> = found.iter().map(Found::label).collect();
        assert_eq!(
            labels,
            [
                "Raptor pack · DINO9",
                "Base game · MENUM",
                "Base game · AREA1",
                "Base game · AREA2",
                "Base game · DINO3",
            ]
        );
        assert_eq!(
            automatic(&found, Path::new("a.toml")).map(|f| f.name.as_str()),
            Some("MENUM"),
            "the main menu picture wins over an add-on's other pictures"
        );
        // An add-on's own main menu picture wins over the base game's.
        put(&addon, "Raptor pack/HUNTDAT/MENU/MENUM.TGA", &tga(400, 300));
        let both = find(&[
            ("Raptor pack".into(), addon.clone()),
            ("Base game".into(), base.clone()),
        ]);
        assert_eq!(
            automatic(&both, Path::new("a.toml")).map(Found::label),
            Some("Raptor pack · MENUM".into())
        );
        // Without a main menu picture: an area picture, by instance.
        let base_only = &found[2..];
        let picks: std::collections::BTreeSet<&str> = (0..40)
            .map(|i| format!("r{i}.toml"))
            .map(|r| automatic(base_only, Path::new(&r)).unwrap().name.as_str())
            .collect();
        assert_eq!(picks.into_iter().collect::<Vec<_>>(), ["AREA1", "AREA2"]);
        assert_eq!(
            automatic(base_only, Path::new("x.toml")),
            automatic(base_only, Path::new("x.toml")),
            "the same instance gets the same picture"
        );
        let img = decode(&found[2].path).expect("a TGA decodes");
        assert_eq!(img.resolution(), [256, 160]);
        assert_eq!(img.pixels()[0], egui::Color32::from_rgb(123, 82, 41));
        let _ = std::fs::remove_dir_all(base);
        let _ = std::fs::remove_dir_all(addon);
    }

    #[test]
    fn a_choice_picks_or_hides_the_picture() {
        let found = vec![Found {
            path: "a.tga".into(),
            from: "Base game".into(),
            name: "AREA1".into(),
            rank: 1,
        }];
        assert_eq!(
            Pictures::chosen(&found, Path::new("a.toml"), None),
            Some(Path::new("a.tga"))
        );
        assert_eq!(
            Pictures::chosen(&found, Path::new("a.toml"), Some(&Choice::None)),
            None
        );
        let own = Choice::Picture("b.png".into());
        assert_eq!(
            Pictures::chosen(&found, Path::new("a.toml"), Some(&own)),
            Some(Path::new("b.png"))
        );
    }

    #[test]
    fn a_wide_picture_is_cropped_at_its_sides() {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 100.0));
        let uv = cover_uv(egui::vec2(400.0, 100.0), rect);
        assert!((uv.width() - 0.5).abs() < 1e-4 && (uv.min.x - 0.25).abs() < 1e-4);
        let uv = cover_uv(egui::vec2(100.0, 100.0), rect);
        assert!((uv.height() - 0.5).abs() < 1e-4 && uv.min.y > 0.0 && uv.min.y < 0.25);
    }
}
