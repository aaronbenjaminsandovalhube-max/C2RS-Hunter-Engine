//! The phone game's interface art as files in a game folder
//! (`HUNTDAT/MOBILE`), for menus and a hunt drawn as the phone's.
//!
//! Two writers share the art's code: [`Game::ui_kit`], part of the whole
//! conversion ([`super::build`]), and [`build_ui`], an overlay with the art
//! alone, to lay over a PC game (vanilla or a standalone) so the Android app
//! plays it with the phone's menus and touch screen. The overlay carries no
//! animal, weapon or area of the APK, no per-item picture (the base's own
//! menu pictures fill those places) and a marker ([`UI_MARKER`]) with the
//! APK it came from.

use super::{clear_surround, png, write, Game, Kit};
use crate::mobile::Apk;
use crate::{io, ModError};
use c2_formats::mobile::Assets;
use c2_formats::mobile_ui::Sprite;
use c2_vfs::Backend;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The overlay's marker, from the game folder: what the folder is and the
/// APK it came from. It records provenance; whether a game plays with the
/// phone's menus follows from `HUNTDAT/MOBILE` itself.
pub const UI_MARKER: &str = "HUNTDAT/MOBILE/phone-ui.txt";

/// First line of the marker.
const MARKER_HEAD: &str = "c2rs-phone-ui 1";

/// What [`build_ui`] wrote.
#[derive(Debug, Default)]
pub struct UiBuilt {
    /// Sprites kept in `SPRITES.CFG`, and the per-item ones left out.
    pub sprites: usize,
    pub dropped: usize,
    /// Files written (the marker included).
    pub files: usize,
    /// `sha256:` of the APK it was made from.
    pub source: String,
    /// [`overlay_digest`] of the folder written.
    pub digest: String,
    /// What was left out, and why.
    pub notes: Vec<String>,
}

/// A sprite of one item (an area, animal or weapon button): the base game's
/// own menu pictures stand in for these (`PICS`, cut to the phone's cell).
pub fn is_per_item(name: &str) -> bool {
    [
        "button_area_",
        "button_dino_",
        "button_weapon_",
        "game_weapon_button_",
    ]
    .iter()
    .any(|p| name.starts_with(p))
}

/// The marker's text for an overlay made from the APK `source`.
fn marker(source: &str) -> String {
    format!("{MARKER_HEAD}\nkind = ui-overlay\nsource-apk = {source}\n")
}

/// The hash a recipe pins [`UI_MARKER`] with when the overlay was made from
/// the APK `source` (`sha256:<hex>`): it tells which APK a pinned overlay
/// came from without the overlay.
pub fn marker_hash(source: &str) -> String {
    crate::recipe::sha256(marker(source).as_bytes())
}

/// The APK hash a marker records, if `text` is a marker.
pub fn marker_source(text: &str) -> Option<String> {
    let mut lines = text.lines();
    (lines.next()?.trim() == MARKER_HEAD).then_some(())?;
    lines.find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "source-apk").then(|| v.trim().to_string())
    })
}

/// Whether `dir` (a game folder) is a UI-only overlay made by [`build_ui`].
pub fn is_ui_overlay(dir: &Path) -> bool {
    crate::pack::find_path(dir, UI_MARKER)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|t| marker_source(&t).is_some())
}

/// A digest of every file under `root` (relative path and content, in path
/// order): the same folder gives the same digest on every machine, and any
/// added, removed, renamed or changed file changes it.
pub fn overlay_digest(root: &Path) -> Result<String, ModError> {
    fn walk(dir: &Path, rel: &str, out: &mut BTreeMap<String, PathBuf>) -> Result<(), ModError> {
        for e in std::fs::read_dir(dir).map_err(io(dir))?.flatten() {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            let path = e.path();
            let rel = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            if path.is_dir() {
                walk(&path, &rel, out)?;
            } else {
                out.insert(rel, path);
            }
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    walk(root, "", &mut files)?;
    let mut text = String::new();
    for (rel, path) in &files {
        let sum = crate::recipe::sha256_file(path).map_err(io(path))?;
        text += &format!("{rel}\t{sum}\n");
    }
    Ok(crate::recipe::sha256(text.as_bytes()))
}

/// The atlases `kit` has, written as `<NAME>.PNG` in `dir` (only `keep`'s,
/// when given).
fn write_atlases(kit: &Kit, dir: &Path, keep: Option<&BTreeSet<&str>>) -> Result<(), ModError> {
    for (name, img) in &kit.atlases {
        if keep.is_some_and(|k| !k.contains(name.as_str())) {
            continue;
        }
        write(
            &dir.join(format!("{}.PNG", name.to_ascii_uppercase())),
            &png(img),
        )?;
    }
    Ok(())
}

/// The interface's bitmap fonts (BMFont): each descriptor with its atlas as
/// a PNG beside it.
fn write_fonts(apk: &Apk, dir: &Path) -> Result<(), ModError> {
    let fonts: Vec<String> = apk
        .0
        .files()
        .into_iter()
        .filter(|f| f.starts_with("assets/fonts/") && f.contains(".fnt"))
        .collect();
    for f in fonts {
        let Some(d) = apk.get(&f) else { continue };
        let text = String::from_utf8_lossy(&d).into_owned();
        let font = c2_formats::bmfont::parse(&text);
        let page = format!("assets/fonts/{}", font.page);
        let Some(img) = apk
            .get(&page)
            .and_then(|p| c2_formats::mobile::decode_texture(&page, &p).ok())
        else {
            continue;
        };
        let atlas = font
            .page
            .rsplit_once('.')
            .map_or(font.page.as_str(), |(n, _)| n)
            .to_ascii_uppercase();
        write(&dir.join(format!("{atlas}.PNG")), &png(&img))?;
        let stem = f
            .rsplit('/')
            .next()
            .and_then(|n| n.split_once('.'))
            .map_or("FONT", |(n, _)| n)
            .to_ascii_uppercase();
        let text = text.replace(&format!("\"{}\"", font.page), &format!("\"{atlas}.PNG\""));
        write(&dir.join(format!("{stem}.FNT")), text.as_bytes())?;
    }
    Ok(())
}

/// The compass's face and, with `huntdat` (the game being converted), the
/// hunt's area maps (each area at each time of day, the grid painted in).
fn write_maps(apk: &Apk, dir: &Path, huntdat: Option<&Path>) -> Result<(), ModError> {
    let maps = dir.join("MAPS");
    if huntdat.is_some() {
        std::fs::create_dir_all(&maps).map_err(io(&maps))?;
    }
    for f in apk.0.files() {
        let l = f.to_ascii_lowercase();
        let Some(name) = l.strip_prefix("assets/textures/") else {
            continue;
        };
        let stem = name.rsplit('/').next().and_then(|n| n.split_once('.'));
        let out = match stem {
            Some((n, _))
                if huntdat.is_some() && name.starts_with("maps/") && n.ends_with("_map") =>
            {
                maps.join(format!(
                    "{}.PNG",
                    n.trim_end_matches("_map").to_ascii_uppercase()
                ))
            }
            Some(("compas", _)) => dir.join("COMPAS.PNG"),
            _ => continue,
        };
        let Some(mut img) = apk
            .get(&f)
            .and_then(|d| c2_formats::mobile::decode_texture(&f, &d).ok())
        else {
            continue;
        };
        // The compass's face is cut out by its model; the black around it
        // goes (filled in from the edges, so its marks stay).
        if out.ends_with("COMPAS.PNG") {
            clear_surround(&mut img);
        }
        write(&out, &png(&img))?;
        let area = out
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.split('_').next())
            .filter(|s| s.starts_with("AREA"));
        if let (Some(area), Some(huntdat)) = (area, huntdat) {
            let source = huntdat.join("AREAS").join(format!("{area}.MAP"));
            let data = std::fs::read(&source).map_err(io(&source))?;
            write(&maps.join(format!("{area}.MAP")), &data)?;
        }
    }
    Ok(())
}

impl Game<'_> {
    /// The mobile interface's art (`MOBILE/*.PNG`, `MOBILE/SPRITES.CFG`),
    /// for menus drawn as the phone game's.
    pub(super) fn ui_kit(&mut self) -> Result<(), ModError> {
        let Some(kit) = &self.kit else { return Ok(()) };
        let dir = self.huntdat.join("MOBILE");
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        write_atlases(kit, &dir, None)?;
        write_fonts(self.apk, &dir)?;
        write_maps(self.apk, &dir, Some(&self.huntdat))?;
        let title = if self.ice_age {
            "Carnivores: Ice Age"
        } else {
            "Carnivores: Dinosaur Hunter"
        };
        write(&dir.join("GAME.TXT"), title.as_bytes())?;
        // The app's own launcher icon (its largest), for the home menus'
        // icons (`c2-launcher`'s `cia::game_art`).
        let icon = self
            .apk
            .0
            .files()
            .into_iter()
            .filter(|f| f.starts_with("res/") && f.ends_with("/ic_launcher.png"))
            .filter_map(|f| self.apk.get(&f))
            .filter_map(|d| Some((crate::mobile::decode_png(&d)?, d)))
            .max_by_key(|((w, _, _), _)| *w);
        if let Some((_, d)) = icon {
            write(&dir.join("ICON.PNG"), &d)?;
        }
        // Runtime order differs from the phone's character IDs (notably
        // Ice Age's bonus animals). Keep sprite identity through sorting.
        let mut sprites = kit.sprites.clone();
        for (slot, animal) in self.menu.iter().enumerate() {
            let number = animal.index - if self.ice_age { 115 } else { 15 };
            for state in ["active", "inactive"] {
                let target = format!("button_dino_{state}_{}", slot + 1);
                if let Some(sprite) = kit.sprites.get(&format!("button_dino_{state}_{number}")) {
                    sprites.insert(target, sprite.clone());
                } else {
                    sprites.remove(&target);
                }
            }
        }
        write(
            &dir.join("SPRITES.CFG"),
            c2_formats::mobile_ui::write(&sprites).as_bytes(),
        )?;
        Ok(())
    }
}

/// The phone's interface from `apk` as an overlay folder at `out` (its
/// `HUNTDAT/MOBILE`): atlases, fonts, the compass, `SPRITES.CFG` without the
/// per-item sprites, and [`UI_MARKER`]. An earlier overlay at `out` is
/// replaced; any other `HUNTDAT/MOBILE` there is refused.
pub fn build_ui(apk: &Path, out: &Path) -> Result<UiBuilt, ModError> {
    let zip = Apk(c2_vfs::ZipBackend::new(apk, "")?);
    let ice_age = zip.0.files().iter().any(|f| f.ends_with("/libiceAge.so"));
    let Some(kit) = Kit::load(&zip, ice_age) else {
        return Err(ModError::Recipe(format!(
            "{}: no interface sprites in this APK (assets/ui/*.cfg)",
            apk.display()
        )));
    };
    let source = crate::recipe::sha256_file(apk).map_err(io(apk))?;
    let dir = out.join("HUNTDAT").join("MOBILE");
    if dir.exists() {
        if !is_ui_overlay(out) {
            return Err(ModError::NotAPack(dir));
        }
        std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
    }
    std::fs::create_dir_all(&dir).map_err(io(&dir))?;
    let mut built = UiBuilt::default();
    let (kept, dropped): (BTreeMap<String, Sprite>, BTreeMap<String, Sprite>) = kit
        .sprites
        .iter()
        .map(|(n, s)| (n.clone(), s.clone()))
        .partition(|(n, _)| !is_per_item(n));
    let used: BTreeSet<&str> = kept.values().map(|s| s.texture.as_str()).collect();
    write_atlases(&kit, &dir, Some(&used))?;
    write_fonts(&zip, &dir)?;
    write_maps(&zip, &dir, None)?;
    write(
        &dir.join("SPRITES.CFG"),
        c2_formats::mobile_ui::write(&kept).as_bytes(),
    )?;
    write(&dir.join("phone-ui.txt"), marker(&source).as_bytes())?;
    built.sprites = kept.len();
    built.dropped = dropped.len();
    built.source = source;
    built.digest = overlay_digest(out)?;
    built.files = count_files(&dir);
    if !dir.join("COMPAS.PNG").is_file() {
        built
            .notes
            .push("no compass in the APK: the hunt draws none".into());
    }
    Ok(built)
}

fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |rd| {
        rd.flatten()
            .map(|e| {
                if e.path().is_dir() {
                    count_files(&e.path())
                } else {
                    1
                }
            })
            .sum()
    })
}
