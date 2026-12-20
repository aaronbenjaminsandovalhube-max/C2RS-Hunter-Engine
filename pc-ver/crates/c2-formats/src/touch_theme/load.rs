//! Reading and checking a theme folder: `theme.toml` and the sheet.

use super::spec::{self, Ctl, Px};
use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

/// The manifest's file name and the sheet's default.
pub const MANIFEST: &str = "theme.toml";
pub const SHEET: &str = "sheet.png";
/// The longest theme name (characters) and folder id.
pub const NAME_MAX: usize = 24;
pub const ID_MAX: usize = 24;

/// What is wrong with a theme, naming the file and the field.
#[derive(Debug)]
pub struct ThemeError {
    pub file: String,
    pub field: Option<&'static str>,
    pub message: String,
}

impl ThemeError {
    pub(crate) fn new(file: &str, field: Option<&'static str>, message: impl Into<String>) -> Self {
        Self {
            file: file.to_string(),
            field,
            message: message.into(),
        }
    }
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.field {
            Some(field) => write!(f, "{}: {}: {}", self.file, field, self.message),
            None => write!(f, "{}: {}", self.file, self.message),
        }
    }
}

impl std::error::Error for ThemeError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    name: String,
    #[serde(default)]
    author: String,
    format: u32,
    #[serde(default = "default_sheet")]
    sheet: String,
}

fn default_sheet() -> String {
    SHEET.to_string()
}

/// An RGBA picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pic {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Pic {
    /// The part `(x, y, w, h)` of the picture; none if it is not inside.
    pub fn crop(&self, (x, y, w, h): Px) -> Option<Pic> {
        let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
        if x + w > self.w || y + h > self.h {
            return None;
        }
        let mut px = Vec::with_capacity(w * h * 4);
        for row in y..y + h {
            let i = (row * self.w + x) * 4;
            px.extend_from_slice(self.px.get(i..i + w * 4)?);
        }
        Some(Pic { w, h, px })
    }

    /// Whether every pixel is fully transparent.
    pub fn is_blank(&self) -> bool {
        self.px.iter().skip(3).step_by(4).all(|&a| a == 0)
    }
}

/// A theme that passed the checks.
#[derive(Clone, Debug)]
pub struct Theme {
    /// The folder's name.
    pub id: String,
    pub name: String,
    pub author: String,
    pub sheet: Pic,
    /// The sheet's size over 1024.
    pub scale: u32,
    /// Regions with no picture (they fall back to the drawn button).
    pub warnings: Vec<String>,
}

impl Theme {
    /// A control's picture, or none when the region is blank (or the control
    /// has no pressed picture): the caller draws its own button instead.
    pub fn picture(&self, ctl: Ctl, pressed: bool) -> Option<Pic> {
        let at = spec::region(ctl).at(pressed, self.scale)?;
        self.sheet.crop(at).filter(|p| !p.is_blank())
    }
}

/// Whether `id` is a legal folder name for a theme.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ID_MAX
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The id a file or folder name makes: lowercase letters and digits with
/// single hyphens between words. Empty when nothing is left.
pub fn id_from(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.truncate(ID_MAX);
    id.trim_end_matches('-').to_string()
}

/// Largest PNG file read (a 2048 x 2048 sheet is far below this).
const MAX_FILE: u64 = 32 << 20;

/// Decodes a sheet PNG, checking its size from the header before the pixels.
/// Returns the picture and its size over 1024.
pub fn decode_sheet(file: &str, data: &[u8]) -> Result<(Pic, u32), ThemeError> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec
        .read_info()
        .map_err(|e| ThemeError::new(file, None, format!("not a readable PNG ({e})")))?;
    let (w, h) = r.info().size();
    if w != h || !spec::SIZES.contains(&w) {
        return Err(ThemeError::new(
            file,
            None,
            format!("is {w}x{h}; use 1024x1024 or 2048x2048"),
        ));
    }
    let Some(len) = r.output_buffer_size() else {
        return Err(ThemeError::new(file, None, "too large"));
    };
    let mut buf = vec![0; len];
    let info = r
        .next_frame(&mut buf)
        .map_err(|e| ThemeError::new(file, None, format!("not a readable PNG ({e})")))?;
    let ch = info.color_type.samples();
    let n = (w * h) as usize;
    let mut px = Vec::with_capacity(n * 4);
    for p in buf.get(..n * ch).unwrap_or_default().chunks_exact(ch) {
        px.extend_from_slice(&match ch {
            4 => [p[0], p[1], p[2], p[3]],
            3 => [p[0], p[1], p[2], 255],
            2 => [p[0], p[0], p[0], p[1]],
            _ => [p[0], p[0], p[0], 255],
        });
    }
    if px.len() != n * 4 {
        return Err(ThemeError::new(file, None, "is a damaged PNG"));
    }
    let pic = Pic {
        w: w as usize,
        h: h as usize,
        px,
    };
    Ok((pic, w / spec::BASE))
}

fn read_limited(dir: &Path, name: &str) -> Result<Vec<u8>, ThemeError> {
    let path = dir.join(name);
    let meta = std::fs::metadata(&path)
        .map_err(|e| ThemeError::new(name, None, format!("cannot be read ({e})")))?;
    if meta.len() > MAX_FILE {
        return Err(ThemeError::new(name, None, "is larger than 32 MiB"));
    }
    std::fs::read(&path).map_err(|e| ThemeError::new(name, None, format!("cannot be read ({e})")))
}

/// Reads and checks the theme in `dir` (named by its folder).
pub fn validate(dir: &Path) -> Result<Theme, ThemeError> {
    let id = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !valid_id(&id) {
        return Err(ThemeError::new(
            &id,
            None,
            "folder name must be 1-24 characters of a-z, 0-9 and -",
        ));
    }
    let text = read_limited(dir, MANIFEST)?;
    let text = String::from_utf8(text)
        .map_err(|_| ThemeError::new(MANIFEST, None, "is not UTF-8 text"))?;
    let m: Manifest = toml::from_str(&text)
        .map_err(|e| ThemeError::new(MANIFEST, None, e.message().to_string()))?;
    if m.format != spec::FORMAT {
        return Err(ThemeError::new(
            MANIFEST,
            Some("format"),
            format!("is {}; this game reads format {}", m.format, spec::FORMAT),
        ));
    }
    let name = m.name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX || name.chars().any(char::is_control) {
        return Err(ThemeError::new(
            MANIFEST,
            Some("name"),
            "must be 1-24 printable characters",
        ));
    }
    if m.sheet.contains(['/', '\\']) || !m.sheet.to_ascii_lowercase().ends_with(".png") {
        return Err(ThemeError::new(
            MANIFEST,
            Some("sheet"),
            "must be a .png file in the theme's folder",
        ));
    }
    let data = read_limited(dir, &m.sheet)?;
    let (sheet, scale) = decode_sheet(&m.sheet, &data)?;
    let mut theme = Theme {
        id,
        name: name.to_string(),
        author: m.author.trim().chars().take(48).collect(),
        sheet,
        scale,
        warnings: Vec::new(),
    };
    let mut any = false;
    for r in &spec::REGIONS {
        if theme.picture(r.ctl, false).is_some() {
            any = true;
        } else {
            theme.warnings.push(format!(
                "{}: the {} region is empty; the drawn button is used",
                m.sheet, r.name
            ));
        }
    }
    if !any {
        return Err(ThemeError::new(
            &m.sheet,
            None,
            "has no picture in any region (all transparent)",
        ));
    }
    Ok(theme)
}

/// Every theme folder under `root`, sorted by id, each with its check.
pub fn installed(root: &Path) -> Vec<(String, Result<Theme, ThemeError>)> {
    let Ok(rd) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .map(|d| {
            let id = d
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let t = validate(&d);
            (id, t)
        })
        .collect()
}

/// The ids of the themes under `root` that pass their checks, sorted.
pub fn installed_ids(root: &Path) -> Vec<String> {
    installed(root)
        .into_iter()
        .filter_map(|(id, t)| t.is_ok().then_some(id))
        .collect()
}

/// Installs a bare `.png` sheet as a theme under `root`: a folder named from
/// the file, a manifest and the sheet. Nothing is written unless the picture
/// passes. Returns the new theme's id.
pub fn import_png(png: &Path, root: &Path) -> Result<String, ThemeError> {
    let file = png
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = png
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = id_from(&stem);
    if base.is_empty() {
        return Err(ThemeError::new(
            &file,
            None,
            "the file name has no letters or digits to name the theme",
        ));
    }
    let data = read_limited(png.parent().unwrap_or(Path::new(".")), &file)?;
    let (sheet, scale) = decode_sheet(&file, &data)?;
    let probe = Theme {
        id: base.clone(),
        name: String::new(),
        author: String::new(),
        sheet,
        scale,
        warnings: Vec::new(),
    };
    if !spec::REGIONS
        .iter()
        .any(|r| probe.picture(r.ctl, false).is_some())
    {
        return Err(ThemeError::new(
            &file,
            None,
            "has no picture in any region (all transparent)",
        ));
    }
    // A free folder name: base, base-2, base-3 ...
    let mut id = base.clone();
    let mut n = 2;
    while root.join(&id).exists() {
        let suffix = format!("-{n}");
        id = format!("{}{suffix}", &base[..base.len().min(ID_MAX - suffix.len())]);
        n += 1;
    }
    let dir = root.join(&id);
    let name: String = stem
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX)
        .collect();
    let write = |dir: &Path| -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(SHEET), &data)?;
        std::fs::write(dir.join(MANIFEST), manifest_text(name.trim(), ""))
    };
    if let Err(e) = write(&dir) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(ThemeError::new(
            &file,
            None,
            format!("could not be installed ({e})"),
        ));
    }
    Ok(id)
}

/// A `theme.toml` for a sheet named [`SHEET`].
pub fn manifest_text(name: &str, author: &str) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    format!(
        "name = {}\nauthor = {}\nformat = {}\nsheet = \"{SHEET}\"\n",
        q(name),
        q(author),
        spec::FORMAT
    )
}
