//! Animals from the mobile games, imported from an APK the user supplies
//! (README M15): each animal the game being played doesn't have becomes a
//! loose add-on folder, the way community add-ons ship (a model, an entry
//! to paste, menu art, call sounds), so the usual add-on handling places
//! it. Nothing from the APK is kept anywhere but the user's own folder.
//!
//! - The model, texture, animations and sounds become one `.CAR`
//!   (`c2_formats::mobile`).
//! - The entry starts from a PC animal of the same kind (its AI, stats,
//!   spawns, kill setup; the mobile games give each new animal an AI of
//!   its own, approximated so), with the animal's own name, model and
//!   animations, picked by their names (`_walk`, `_die`...).
//! - Its menu picture (`Help/<name>.png`) and calls (the `callN` set whose
//!   first call is the animal's own call sound, else that sound) are named
//!   for the donor's menu slot, so the animal is added in a slot of its own
//!   next to it.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use c2_formats::limits::{CONSOLE_MAX_IMAGE_PIXELS, MAX_IMAGE_PIXELS};
use c2_formats::menu_txt::MenuData;
use c2_formats::mobile::{car_from, decode_wav, parse_cat, Assets, Cat};
use c2_formats::res_txt::{write_block, Block, Entry, ResTxt, Sub};
use c2_vfs::{Backend, Vfs};

use crate::mobile_anims::{donors, falls, is_animal, role, roles};
use crate::{io, ModError};

/// The PC games' own animals in the APKs (Carnivores 2's, Ice Age's), by
/// model: they come from the player's PC files (the base, or the Ice Age
/// import), not as mobile copies with working titles (`Rapt73`). The
/// Diatryma is the exception: Ice Age's, offered on Carnivores 2 to players
/// without the Ice Age import (a game that has one skips it by name).
const PC_OWN: &[&str] = &[
    "allo", "ankylo1", "brachi1", "cerato1", "chasmosa", "dimet", "dimor2", "gall", "mosh", "par2",
    "ptera", "spino", "stego", "tirex", "velo2", "archeo", "bear", "bigfoot", "bronto", "deer",
    "hog", "mamm", "pig1", "rhino", "smilo", "wolf",
];

/// Names for animals whose descriptor has a working title (`Pach1`).
pub(crate) const NAMES: &[(&str, &str)] = &[("pach", "Pachycephalosaurus"), ("diatr", "Diatryma")];

/// One imported animal.
#[derive(Debug, Clone)]
pub struct Imported {
    pub name: String,
    /// Its add-on folder.
    pub dir: PathBuf,
    pub donor: String,
    pub notes: Vec<String>,
}

/// The APK, read as a zip.
pub(crate) struct Apk(pub(crate) c2_vfs::ZipBackend);

impl Assets for Apk {
    fn get(&self, path: &str) -> Option<Vec<u8>> {
        self.0.read(path).ok()
    }
}

fn entry(key: &str, value: impl ToString) -> Entry {
    Entry {
        key: key.into(),
        value: value.to_string(),
    }
}

/// The donor's entry made the mobile animal's: name, model, its animations
/// by `roles` (one per animation); what
/// belongs to the donor alone (trophy poses, menu slot) dropped. Its slot
/// conditions (`overwrite char5`: radar, the picked spawn group) are kept
/// when the animal gets a slot of its own (`slot`): building moves them to
/// that slot.
pub(crate) fn make_entry(
    donor: &Block,
    name: &str,
    car: &str,
    roles: &[Option<&str>],
    slot: bool,
) -> Block {
    let char_cond = |n: &str| {
        !slot && (n.starts_with("overwrite") || n.starts_with("addition")) && n.contains("char")
    };
    let mut b = donor.clone();
    let drop_key = |k: &str| {
        let k = k.to_ascii_lowercase();
        k.ends_with("anim")
            || [
                "name",
                "file",
                "callno",
                "survivalindex",
                "menuslot",
                "nativeai",
            ]
            .contains(&k.as_str())
    };
    b.entries.retain(|e| !drop_key(&e.key));
    let killtype = b
        .subs
        .iter()
        .find(|s| s.name.trim().eq_ignore_ascii_case("killtype"))
        .cloned();
    b.subs.retain(|s| {
        let n = s.name.trim().to_ascii_lowercase();
        !([
            "idlegroup",
            "idle2group",
            "deathtype",
            "killtype",
            "tropinfo",
        ]
        .contains(&n.as_str())
            || char_cond(&n))
    });
    b.entries.insert(0, entry("name", format!("'{name}'")));
    b.entries.insert(1, entry("file", format!("'{car}'")));
    for s in &mut b.subs {
        s.at = (s.at + 2).min(b.entries.len());
    }
    let find = |r: &str| roles.iter().position(|x| *x == Some(r));
    for (r, key) in [
        ("run", "runAnim"),
        ("walk", "walkAnim"),
        ("swim", "swimAnim"),
        ("growl", "roarAnim"),
    ] {
        if let Some(i) = find(r) {
            b.entries.push(entry(key, i));
        }
    }
    // A jump: the animal's own, else its attack (a lunge). Without one the
    // dialect takes animation phase 0 (the run) as the jump, and the AIs
    // that jump (raptors, Allosaurus) run without stopping.
    if let Some(i) = find("jump").or(find("attack")) {
        b.entries.push(entry("jumpAnim", i));
    }
    let end = b.entries.len();
    let sub = |name: &str, entries: Vec<Entry>| Sub {
        name: name.into(),
        at: end,
        block: Block {
            entries,
            subs: Vec::new(),
        },
    };
    for (i, r) in roles.iter().enumerate() {
        if matches!(r, Some("idle" | "call")) {
            b.subs.push(sub(
                "idlegroup",
                vec![
                    entry("anim", i),
                    entry("startChance", 0.03),
                    entry("endChance", 1),
                    entry("instantRepeat", "TRUE"),
                ],
            ));
        }
    }
    let mut death = Vec::new();
    if let Some(i) = find("die") {
        death.push(entry("dieAnim", i));
    }
    if let Some(i) = find("sleep").or(find("die")) {
        death.push(entry("sleepAnim", i));
    }
    b.subs.push(sub("deathtype", death));
    // The donor's kill (the hunter's side), with this animal's eating.
    if let Some(mut k) = killtype {
        k.block
            .entries
            .retain(|e| !e.key.eq_ignore_ascii_case("eatAnim"));
        if let Some(i) = find("eat").or(find("attack")) {
            k.block.entries.push(entry("eatAnim", i));
        }
        k.at = end;
        b.subs.push(k);
    }
    b
}

/// The animal's picture in the APK's help (`Help/<name>.png`, or one named
/// longer: `pach` -> `pachycephalosaurus.png`), by any of `keys` (names
/// compared by their letters: `T-Rex` is `trex.png`).
pub(crate) fn help_picture(apk: &Apk, keys: &[String]) -> Option<(usize, usize, Vec<u8>)> {
    let letters = |s: &str| -> String {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let help: Vec<String> = apk
        .0
        .files()
        .into_iter()
        .filter(|f| {
            let l = f.to_ascii_lowercase();
            l.starts_with("assets/help/") && l.ends_with(".png")
        })
        .collect();
    let stem = |f: &str| letters(f.rsplit('/').next().unwrap_or(f).trim_end_matches(".png"));
    keys.iter()
        .map(|k| letters(k))
        .filter(|k| !k.is_empty())
        .find_map(|k| {
            help.iter()
                .find(|f| stem(f) == k)
                .or_else(|| help.iter().find(|f| stem(f).starts_with(&k)))
        })
        .and_then(|f| apk.get(f))
        .and_then(|d| decode_png(&d))
}

/// An RGBA PNG (8-bit, any colour type), up to [`MAX_IMAGE_PIXELS`], far
/// past phone art or an icon. A PNG's header can claim any size, and the
/// decoder's own limits don't cover the picture's buffer. For the 3DS and
/// Wii U use [`decode_png_console`].
pub fn decode_png(data: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    decode_png_within(data, MAX_IMAGE_PIXELS)
}

/// [`decode_png`] for a picture read for a 3DS or Wii U (their scope mask
/// and home-menu art): at most [`CONSOLE_MAX_IMAGE_PIXELS`].
pub fn decode_png_console(data: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    decode_png_within(data, CONSOLE_MAX_IMAGE_PIXELS)
}

fn decode_png_within(data: &[u8], max_pixels: usize) -> Option<(usize, usize, Vec<u8>)> {
    let mut d = png::Decoder::new(Cursor::new(data));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().ok()?;
    let (w, h) = r.info().size();
    if u64::from(w) * u64::from(h) > max_pixels as u64 {
        return None;
    }
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = info.color_type.samples();
    let mut out = Vec::with_capacity(w * h * 4);
    for p in buf[..w * h * ch].chunks(ch) {
        out.extend_from_slice(&match ch {
            4 => [p[0], p[1], p[2], p[3]],
            3 => [p[0], p[1], p[2], 255],
            2 => [p[0], p[0], p[0], p[1]],
            _ => [p[0], p[0], p[0], 255],
        });
    }
    Some((w, h, out))
}

/// The scope's mask for the consoles (`--phone-pictures scope`), from a
/// game built from the APK: the phone's `optic_sight` (the mask's left
/// half, the right drawn mirrored) at [`SCOPE_W`] x [`SCOPE_H`], the 3DS top
/// screen's height. The file: `C2SC`, width and height (u16 LE), RGBA8 rows.
pub const SCOPE: &str = "HUNTDAT/MOBILE/SCOPE.RGBA";
pub const SCOPE_W: usize = 180;
pub const SCOPE_H: usize = 240;

/// [`SCOPE`]'s bytes from the phone game's interface art, if it has it.
pub fn scope_mask(phone: &Vfs) -> Option<Vec<u8>> {
    let mut sprites = BTreeMap::new();
    let cfg = phone.read("HUNTDAT/MOBILE/SPRITES.CFG").ok()?;
    c2_formats::mobile_ui::parse(&String::from_utf8_lossy(&cfg), &mut sprites);
    let s = sprites.get("optic_sight")?;
    let atlas = phone
        .read(&format!(
            "HUNTDAT/MOBILE/{}.PNG",
            s.texture.to_ascii_uppercase()
        ))
        .ok()?;
    let (aw, ah, px) = decode_png_console(&atlas)?;
    let (x0, y0, w, h) = s.rect_in(aw, ah)?;
    if w == 0 || h == 0 || y0 + h > ah {
        return None;
    }
    let mut out = Vec::with_capacity(8 + SCOPE_W * SCOPE_H * 4);
    out.extend_from_slice(b"C2SC");
    out.extend_from_slice(&(SCOPE_W as u16).to_le_bytes());
    out.extend_from_slice(&(SCOPE_H as u16).to_le_bytes());
    // Area average down to the console size.
    for y in 0..SCOPE_H {
        let (sy0, sy1) = (
            y * h / SCOPE_H,
            ((y + 1) * h / SCOPE_H).max(y * h / SCOPE_H + 1),
        );
        for x in 0..SCOPE_W {
            let (sx0, sx1) = (
                x * w / SCOPE_W,
                ((x + 1) * w / SCOPE_W).max(x * w / SCOPE_W + 1),
            );
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = ((y0 + sy) * aw + x0 + sx) * 4;
                    if let Some(p) = px.get(i..i + 4) {
                        for k in 0..4 {
                            sum[k] += u32::from(p[k]);
                        }
                        n += 1;
                    }
                }
            }
            out.extend(sum.map(|v| (v / n.max(1)) as u8));
        }
    }
    Some(out)
}

/// [`SCOPE`]'s size and pixels.
pub fn parse_scope(d: &[u8]) -> Option<(usize, usize, &[u8])> {
    let head = d.get(..8)?;
    if &head[..4] != b"C2SC" {
        return None;
    }
    let w = usize::from(u16::from_le_bytes([head[4], head[5]]));
    let h = usize::from(u16::from_le_bytes([head[6], head[7]]));
    Some((w, h, d.get(8..8 + w * h * 4)?))
}

/// A menu picture (357x208, as the PC menus' `DINOn.TGA`) with the image
/// fitted to its height and centred on the menus' olive.
pub(crate) fn menu_picture(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let (cw, ch) = (357usize, 208usize);
    let k = (ch as f32 / h.max(1) as f32).min(cw as f32 / w.max(1) as f32);
    let (dw, dh) = ((w as f32 * k) as usize, (h as f32 * k) as usize);
    let (ox, oy) = ((cw - dw.min(cw)) / 2, (ch - dh.min(ch)) / 2);
    let bg = [32u32, 44, 30];
    let mut pixels = Vec::with_capacity(cw * ch);
    for y in 0..ch {
        for x in 0..cw {
            let mut c = bg;
            if (ox..ox + dw).contains(&x) && (oy..oy + dh).contains(&y) {
                let (sx, sy) = ((x - ox) * w / dw.max(1), (y - oy) * h / dh.max(1));
                let i = (sy.min(h - 1) * w + sx.min(w - 1)) * 4;
                if let Some(p) = rgba.get(i..i + 4) {
                    let a = u32::from(p[3]);
                    for k in 0..3 {
                        c[k] = (u32::from(p[k]) * a + bg[k] * (255 - a)) / 255;
                    }
                }
            }
            pixels
                .push(((c[0] as u16 >> 3) << 10) | ((c[1] as u16 >> 3) << 5) | (c[2] as u16 >> 3));
        }
    }
    c2_formats::tga::write(&c2_formats::tga::Picture {
        width: cw,
        height: ch,
        pixels,
    })
}

/// 16-bit PCM bytes as a mono WAV.
pub(crate) fn wav(pcm: &[u8], rate: u32) -> Vec<u8> {
    let mut w = b"RIFF".to_vec();
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    for v in [1u16, 1] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    for v in [2u16, 16] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(pcm);
    w
}

/// The PCM after a WAV's `data` header.
fn wav_data(d: &[u8]) -> &[u8] {
    d.windows(4)
        .position(|w| w == b"data")
        .and_then(|i| d.get(i + 8..))
        .unwrap_or_default()
}

/// The APK's `callN` set (`_a`, `_b`, `_c`) holding one of `sounds` (the
/// animal's call or growl).
pub(crate) fn call_set(apk: &Apk, sounds: &[Vec<u8>]) -> Option<Vec<Vec<u8>>> {
    for k in 1..=64 {
        let p = |l: char| format!("assets/sounds/calls/call{k}_{l}.wav");
        let set: Vec<Vec<u8>> = ['a', 'b', 'c']
            .iter()
            .filter_map(|&l| apk.get(&p(l)))
            .collect();
        if set.is_empty() {
            continue;
        }
        let same = |a: &[u8], b: &[u8]| {
            let (a, b) = (wav_data(a), wav_data(b));
            let n = a.len().min(b.len()).min(2000);
            n > 200 && a[..n] == b[..n]
        };
        if set.iter().any(|c| sounds.iter().any(|s| same(c, s))) {
            return Some(set);
        }
    }
    None
}

/// Whether `dir` is an add-on [`import`] made (its README says so).
pub fn is_import(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("README.txt"))
        .is_ok_and(|t| t.contains("from your own copy of the mobile game"))
}

/// The mobile game's tuning values (`DINO_T_REX_PRICE` ...), read from
/// its native library (`c2_formats::mobile_values`), largest first.
pub fn values(apk: &Path) -> Result<std::collections::BTreeMap<String, f64>, ModError> {
    let zip = c2_vfs::ZipBackend::new(apk, "")?;
    let mut libs: Vec<(String, Vec<u8>)> = zip
        .files()
        .into_iter()
        .filter(|f| f.starts_with("lib/arm64-v8a/") && f.ends_with(".so"))
        .filter_map(|f| zip.read(&f).ok().map(|d| (f, d)))
        .collect();
    libs.sort_by_key(|l| std::cmp::Reverse(l.1.len()));
    for (_, d) in &libs {
        if let Ok(v) = c2_formats::mobile_values::defaults(d) {
            if !v.is_empty() {
                return Ok(v);
            }
        }
    }
    Err(ModError::Recipe(
        "no tuning values found in the APK's arm64 libraries".into(),
    ))
}

/// The file `import` writes beside the add-ons for the Carnivores 2 APK:
/// its Survive mode (`c2_formats::mobile_arcade`), played on the PC's
/// Mount Ravan.
pub const MOBILE_SURVIVAL: &str = "mobile-survival.txt";

/// The Survive mode of a Carnivores 2 (Dinosaur Hunter) APK: its rules from
/// the native library, its animals' English names from its strings. `None`
/// for another game's APK (Ice Age's is on an Ice Age map).
pub fn survive(apk: &Path) -> Result<Option<c2_formats::mobile_arcade::Survive>, ModError> {
    let zip = c2_vfs::ZipBackend::new(apk, "")?;
    let Some(lib) = zip
        .files()
        .into_iter()
        .find(|f| f.starts_with("lib/arm64-v8a/") && f.contains("dinHunter"))
    else {
        return Ok(None);
    };
    let arcade = c2_formats::mobile_arcade::arcade(&zip.read(&lib)?)?;
    let csv = zip
        .read("assets/localizations/strings.csv")
        .map(|d| String::from_utf8_lossy(&d).into_owned())
        .unwrap_or_default();
    let english = |key: &str| {
        csv.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(",\""))
            .and_then(|r| r.split('"').next())
            .map(|n| {
                // "ALLOSAURUS" or "Allosaurus": as a name.
                let mut c = n.chars();
                c.next().map_or_else(String::new, |f| {
                    f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()
                })
            })
            .unwrap_or_else(|| key.trim_start_matches("STR_").to_string())
    };
    // The mobile Survive map: `area5`, Mount Ravan (`Menu::StartPlayingTheGame`).
    Ok(Some(arcade.survive(5, &english)))
}

/// The file `import` writes beside the add-ons: the mobile game's values
/// for the game's own areas, animals and weapons (a balance file; the
/// launcher offers each where it differs).
pub const MOBILE_VALUES: &str = "mobile-values.toml";

/// Letters and digits, lower case (`T_REX`, `T-Rex` -> `trex`).
fn norm(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Whether a mobile key's name and a game's name are the same animal or
/// weapon (`PACHYCEPHALLOSAURUS` / `Pachycephalosaurus`, `RHINOCEROS` /
/// `Rhino`): equal, or a long common start.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (norm(a), norm(b));
    let common = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    a == b || common >= 5 && common * 10 >= a.len().min(b.len()) * 6
}

/// `DINO_T_REX_PRICE` -> ("T_REX", "PRICE") for `prefix` `DINO_`.
fn split_key<'a>(key: &'a str, prefix: &str) -> Option<(&'a str, &'a str)> {
    let rest = key.strip_prefix(prefix)?;
    [
        "HEALTH",
        "PRICE",
        "SCORE",
        "POWER",
        "PRECISION",
        "RATE",
        "SHOTS",
    ]
    .iter()
    .find_map(|f| Some((rest.strip_suffix(&format!("_{f}"))?, *f)))
}

/// One mobile animal's or weapon's values, by field.
type Fields = std::collections::BTreeMap<&'static str, f64>;

fn grouped(
    values: &std::collections::BTreeMap<String, f64>,
    prefix: &str,
) -> Vec<(String, Fields)> {
    let mut out: Vec<(String, Fields)> = Vec::new();
    for (k, v) in values {
        let Some((name, field)) = split_key(k, prefix) else {
            continue;
        };
        let field: &'static str = match field {
            "HEALTH" => "health",
            "PRICE" => "price",
            "SCORE" => "score",
            "POWER" => "power",
            "PRECISION" => "prec",
            "RATE" => "rate",
            _ => "shots",
        };
        match out.iter_mut().find(|(n, _)| n == name) {
            Some((_, f)) => {
                f.insert(field, *v);
            }
            None => out.push((name.to_string(), Fields::from([(field, *v)]))),
        }
    }
    out
}

/// The mobile games' prices and scores are on their own scale (a T-Rex
/// costs 1500 there, 500 on PC): the median ratio over the animals both
/// have, for prices and for scores.
fn scales(game: &crate::balance::Balance, dinos: &[(String, Fields)]) -> (f64, f64) {
    let ratio = |field: &str, ours: &dyn Fn(&crate::balance::Item) -> Option<f64>| {
        let mut r: Vec<f64> = game
            .animals
            .iter()
            .filter_map(|it| {
                let (_, f) = dinos.iter().find(|(n, _)| same(n, &it.name))?;
                let (a, b) = (ours(it)?, *f.get(field)?);
                (a > 0.0 && b > 0.0).then_some(a / b)
            })
            .collect();
        r.sort_by(f64::total_cmp);
        r.get(r.len() / 2).copied().unwrap_or(1.0 / 3.0)
    };
    (
        ratio("price", &|i| i.price.map(f64::from)),
        ratio("score", &|i| i.score.map(f64::from)),
    )
}

fn round_price(v: f64) -> i32 {
    ((v / 5.0).round() * 5.0) as i32
}

fn round_score(v: f64) -> f32 {
    ((v * 2.0).round() / 2.0) as f32
}

/// The mobile values for the game's own entries, on the game's scale.
fn mobile_balance(
    values: &std::collections::BTreeMap<String, f64>,
    game: &crate::balance::Balance,
) -> crate::balance::Balance {
    use crate::balance::Item;
    let dinos = grouped(values, "DINO_");
    let weapons = grouped(values, "WEAPON_");
    let (pk, sk) = scales(game, &dinos);
    let get = |f: &Fields, k: &str| f.get(k).copied();
    let animals = game
        .animals
        .iter()
        .filter_map(|it| {
            let (_, f) = dinos.iter().find(|(n, _)| same(n, &it.name))?;
            Some(Item {
                name: it.name.clone(),
                price: it.price.and(get(f, "price").map(|p| round_price(p * pk))),
                score: get(f, "score").map(|s| round_score(s * sk)),
                health: get(f, "health").map(|h| h as f32),
                ..Default::default()
            })
        })
        .collect();
    let weapons = game
        .weapons
        .iter()
        .filter_map(|it| {
            let (_, f) = weapons.iter().find(|(n, _)| same(n, &it.name))?;
            let v = |k| get(f, k).map(|v| v as f32);
            Some(Item {
                name: it.name.clone(),
                price: get(f, "price").map(|p| round_price(p * pk)),
                power: v("power"),
                prec: v("prec"),
                rate: v("rate"),
                shots: v("shots"),
                ..Default::default()
            })
        })
        .collect();
    let areas = game
        .areas
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let p = values.get(&format!("AREA{}_PRICE", i + 1))?;
            Some(Item {
                name: it.name.clone(),
                price: Some(round_price(p * pk)),
                ..Default::default()
            })
        })
        .collect();
    crate::balance::Balance {
        start: None,
        areas,
        animals,
        weapons,
    }
}

/// A picture of the model (side view), for what the APK has none of.
pub(crate) fn model_picture(car: &c2_formats::car::Car) -> Option<(usize, usize, Vec<u8>)> {
    let (w, h) = (357, 208);
    c2_formats::portrait::render(&car.mesh, w, h, 0.8).map(|px| (w, h, px))
}

/// What a weapon import needs of the APK and the game.
struct Weapon<'a> {
    zip: &'a Apk,
    res: &'a ResTxt,
    menu: &'a MenuData,
    values: &'a std::collections::BTreeMap<String, f64>,
    price_k: f64,
    /// The APK's file name, as the entries credit it.
    apk_name: &'a str,
}

impl Weapon<'_> {
    /// A weapon the game doesn't have (the revolver) as an add-on: its
    /// model, the Pistol's entry with the mobile game's stats, a menu
    /// picture drawn from the model for the Pistol's slot (a slot of its
    /// own next to it).
    fn import(&self, cat: &Cat, stem: &str, out: &Path) -> Result<Option<Imported>, ModError> {
        let weapons = self
            .res
            .section("weapons")
            .map(|s| s.blocks.as_slice())
            .unwrap_or_default();
        let named = |n: &str| {
            weapons.iter().find(|b| {
                crate::res_merge::block_id(b).is_some_and(|id| id.eq_ignore_ascii_case(n))
            })
        };
        let Some(donor) = named("Pistol").or(weapons.first()) else {
            return Ok(None);
        };
        let donor_name = donor
            .get(&["name"])
            .map(|n| n.trim().trim_matches('\'').trim().to_string())
            .unwrap_or_default();
        let name = if cat.title.chars().any(|c| c.is_ascii_digit()) || cat.title.is_empty() {
            let mut c = stem.chars();
            c.next()
                .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                .unwrap_or_default()
        } else {
            cat.title.clone()
        };
        let car = c2_formats::mobile::car_from_in(cat, self.zip, "weapons")?;
        let car_file = format!("{}.CAR", stem.to_ascii_uppercase());
        let dir = crate::output_child(out, &name)?;
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
        }
        std::fs::create_dir_all(dir.join("WEAPONS")).map_err(io(&dir))?;
        let write = |file: &str, data: &[u8]| -> Result<(), ModError> {
            let p = crate::output_path(&dir, file)?;
            std::fs::write(&p, data).map_err(io(&p))
        };
        write(
            &format!("WEAPONS/{car_file}"),
            &c2_formats::car::write(&car),
        )?;
        let mut b = donor.clone();
        set_key(&mut b, "name", format!("'{name}'"));
        set_key(&mut b, "file", format!("'{car_file}'"));
        let mut notes = Vec::new();
        let stats = grouped(self.values, "WEAPON_");
        match stats.iter().find(|(n, _)| same(n, &name) || same(n, stem)) {
            Some((_, f)) => {
                let dialect = c2_formats::mee::is_dialect(self.res);
                for (field, keys) in [
                    ("power", &["land_power", "power"][..]),
                    ("prec", &["land_prec", "prec"][..]),
                    ("rate", &["rate"][..]),
                    ("shots", &["shots"][..]),
                ] {
                    let Some(v) = f.get(field) else { continue };
                    let have: Vec<&str> = keys
                        .iter()
                        .copied()
                        .filter(|k| b.get(&[k]).is_some())
                        .collect();
                    let fallback = if dialect {
                        keys[0]
                    } else {
                        keys[keys.len() - 1]
                    };
                    for k in if have.is_empty() {
                        vec![fallback]
                    } else {
                        have
                    } {
                        set_key(&mut b, k, format!("{v}"));
                    }
                }
                if let Some(p) = f.get("price") {
                    set_key(&mut b, "price", round_price(p * self.price_k).to_string());
                }
            }
            None => notes.push(format!("no mobile values: the {donor_name}'s stats")),
        }
        write(
            &format!("{name} _RES.txt"),
            format!(
                "// {name}, imported from your copy of the mobile game ({}).\r\n\
                 // Modder's Edition weapon entry, from the {donor_name}'s.\r\n\r\n{}",
                self.apk_name,
                write_block(&b)
            )
            .as_bytes(),
        )?;
        let slot = self
            .menu
            .weapons
            .iter()
            .position(|w| w.name.eq_ignore_ascii_case(&donor_name))
            .map(|i| i + 1);
        match (slot, model_picture(&car)) {
            (Some(n), Some((w, h, px))) => {
                write(&format!("WEAPON{n}.TGA"), &menu_picture(w, h, &px))?;
            }
            _ => notes.push("no menu slot: it isn't offered".into()),
        }
        write(
            "README.txt",
            format!(
                "{name}: imported by c2rs from your own copy of the mobile game.\r\n\
                 For your own use only: don't share these files.\r\n"
            )
            .as_bytes(),
        )?;
        Ok(Some(Imported {
            name,
            dir,
            donor: donor_name,
            notes,
        }))
    }
}

/// Sets `key` in an entry (replacing every value it had).
fn set_key(b: &mut Block, key: &str, value: String) {
    b.entries.retain(|e| !e.key.eq_ignore_ascii_case(key));
    b.entries.push(entry(key, value));
}

/// Imports the animals of the APK at `apk` that the game in `base` (a
/// Modder's Edition game: the entries are in its dialect) doesn't have,
/// one add-on folder each under `out`.
pub fn import(apk: &Path, base: &Vfs, out: &Path) -> Result<Import, ModError> {
    let name = apk.file_name().unwrap_or_default().to_string_lossy();
    import_named(apk, &name, base, out)
}

/// [`import`], with the APK's file name written as `apk_name`: the entries
/// name it, so making an earlier import again takes the name it had then.
pub fn import_named(
    apk: &Path,
    apk_name: &str,
    base: &Vfs,
    out: &Path,
) -> Result<Import, ModError> {
    let zip = Apk(c2_vfs::ZipBackend::new(apk, "")?);
    // The game's tuning in the mobile game (none: the donors' stand).
    let values = values(apk).unwrap_or_default();
    let game = crate::balance::read(base)?;
    let dinos = grouped(&values, "DINO_");
    let (pk, sk) = scales(&game, &dinos);
    std::fs::create_dir_all(out).map_err(io(out))?;
    if !values.is_empty() {
        let p = out.join(MOBILE_VALUES);
        std::fs::write(&p, mobile_balance(&values, &game).to_toml()).map_err(io(&p))?;
    }
    if let Ok(Some(sv)) = survive(apk) {
        let p = out.join(MOBILE_SURVIVAL);
        std::fs::write(&p, sv.write()).map_err(io(&p))?;
    }
    let res_text = String::from_utf8_lossy(&base.read("HUNTDAT/_RES.TXT")?).into_owned();
    let res = ResTxt::parse(&res_text)?;
    if !c2_formats::mee::is_dialect(&res) {
        return Err(ModError::Recipe(
            "importing mobile animals needs a Modder's Edition game: add its folder as an overlay"
                .into(),
        ));
    }
    let menu = match base.read("HUNTDAT/_MENU.TXT") {
        Ok(d) => MenuData::from_res(&ResTxt::parse(&String::from_utf8_lossy(&d))?),
        Err(_) => MenuData::from_res(&res),
    };
    let chars = res
        .section("characters")
        .map(|s| s.blocks.as_slice())
        .unwrap_or_default();
    let by_name = |n: &str| {
        chars
            .iter()
            .find(|b| crate::res_merge::block_id(b).is_some_and(|id| id.eq_ignore_ascii_case(n)))
    };
    let mut cats: Vec<String> = zip
        .0
        .files()
        .into_iter()
        .filter(|f| {
            let l = f.to_ascii_lowercase();
            l.starts_with("assets/characters/") && l.ends_with(".cat")
        })
        .collect();
    cats.sort();
    let mut done = Vec::new();
    let mut skipped = Vec::new();
    // What other imports beside this one made (both mobile games have the
    // revolver): not made twice.
    let elsewhere: Vec<String> = out
        .parent()
        .and_then(|p| std::fs::read_dir(p).ok())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && p != out)
                .filter_map(|p| std::fs::read_dir(p).ok())
                .flat_map(|rd| {
                    rd.flatten()
                        .map(|e| e.file_name().to_string_lossy().to_lowercase())
                })
                .collect()
        })
        .unwrap_or_default();
    let imported = |name: &str| elsewhere.iter().any(|n| *n == name.to_lowercase());
    for path in cats {
        let Some(text) = zip.get(&path) else { continue };
        let Ok(cat) = parse_cat(&String::from_utf8_lossy(&text)) else {
            continue;
        };
        let stem = cat
            .model
            .trim_end_matches(".3dn")
            .trim_end_matches("_model")
            .to_ascii_lowercase();
        crate::output_child(out, &stem)?;
        // A weapon (its model in `weapons`): new when the game has no
        // weapon model of that name (the revolver).
        if zip
            .get(&format!("assets/models/weapons/{}", cat.model))
            .is_some()
        {
            let title = if cat.title.chars().any(|c| c.is_ascii_digit()) {
                let mut c = stem.chars();
                c.next()
                    .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                    .unwrap_or_default()
            } else {
                cat.title.clone()
            };
            if imported(&title) {
                skipped.push(format!(
                    "{title}: already imported from the other mobile game"
                ));
            } else if base
                .resolve(&format!("HUNTDAT/WEAPONS/{stem}.car"))
                .is_none()
            {
                let w = Weapon {
                    zip: &zip,
                    res: &res,
                    menu: &menu,
                    values: &values,
                    price_k: pk,
                    apk_name,
                };
                done.extend(w.import(&cat, &stem, out)?);
            }
            continue;
        }
        // The game has it: a model of that name, or an animal of that name
        // (the Modder's Edition renames models: `diatr_s.car`). People
        // (the poacher) aren't animals to hunt.
        let named = chars.iter().any(|b| {
            b.get(&["name"]).is_some_and(|n| {
                let n = n.trim().trim_matches('\'');
                let shown = NAMES.iter().find(|(s, _)| *s == stem).map(|(_, n)| *n);
                same(n, &stem) || same(n, &cat.title) || shown.is_some_and(|s| same(n, s))
            })
        });
        let has = base.resolve(&format!("HUNTDAT/{stem}.car")).is_some() || named;
        if !is_animal(&cat)
            || has
            || PC_OWN.contains(&stem.as_str())
            || ["poacher", "hunter"].iter().any(|p| stem.starts_with(p))
        {
            continue;
        }
        let mut notes = Vec::new();
        let donor = donors(&stem).iter().find_map(|n| by_name(n)).or_else(|| {
            chars.iter().find(|b| {
                b.get(&["ai"])
                    .map(c2_formats::res_txt::c_atoi)
                    .is_some_and(|a| (10..30).contains(&a))
            })
        });
        let Some(donor) = donor else {
            notes.push("no animal in the game to take its kind from: skipped".into());
            continue;
        };
        let donor_name = donor
            .get(&["name"])
            .map(|n| n.trim().trim_matches('\'').trim().to_string())
            .unwrap_or_default();
        // Which animation is which. Numbered ones in an order we don't know
        // aren't guessed (a donor's order played the wrong moves: the
        // Pachycephalosaurus idled with its death), and a known order is
        // checked against the clips: its death must fall.
        let car = car_from(&cat, &zip)?;
        let roles = roles(&cat, &stem, &car).filter(|r| {
            r.iter()
                .position(|x| *x == Some("die"))
                .is_some_and(|i| falls(&car, i))
        });
        let Some(roles) = roles else {
            skipped.push(format!(
                "{}: its {} animations are numbered in an order we don't know: not imported",
                cat.title,
                cat.animations.len()
            ));
            continue;
        };
        let shown = NAMES
            .iter()
            .find(|(s, _)| *s == stem)
            .map_or_else(|| cat.title.clone(), |(_, n)| (*n).to_string());
        if imported(&shown) {
            skipped.push(format!(
                "{shown}: already imported from the other mobile game"
            ));
            continue;
        }
        let name = NAMES
            .iter()
            .find(|(s, _)| *s == stem)
            .map(|(_, n)| (*n).to_string())
            .or_else(|| Some(cat.title.clone()).filter(|t| !t.is_empty()))
            .unwrap_or_else(|| stem.clone());
        let car_file = format!("{}.car", stem.to_ascii_uppercase());
        let dir = crate::output_child(out, &name)?;
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
        }
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        let write = |file: &str, data: &[u8]| -> Result<(), ModError> {
            let p = crate::output_path(&dir, file)?;
            std::fs::write(&p, data).map_err(io(&p))
        };
        write(&car_file, &c2_formats::car::write(&car))?;
        // Menu picture and calls for the donor's slot: a slot of its own.
        let slot = menu
            .huntables
            .iter()
            .position(|h| h.name.eq_ignore_ascii_case(&donor_name))
            .map(|i| i + 1);
        let mut b = make_entry(donor, &name, &car_file, &roles, slot.is_some());
        // Its own health, score and price from the mobile game, on the
        // game's scale.
        match dinos.iter().find(|(n, _)| same(n, &name) || same(n, &stem)) {
            Some((_, f)) => {
                if let Some(h) = f.get("health") {
                    set_key(&mut b, "health", format!("{h}"));
                }
                if let Some(s) = f.get("score") {
                    crate::balance::set_score(&mut b, round_score(s * sk));
                }
                if let Some(p) = f.get("price") {
                    set_key(&mut b, "price", round_price(p * pk).to_string());
                }
            }
            None => notes.push(format!("no mobile values: the {donor_name}'s stats")),
        }
        write(
            &format!("{name} _RES.txt"),
            format!(
                "// {name}, imported from your copy of the mobile game ({}).\r\n\
                 // Modder's Edition entry, kind taken from the {donor_name}.\r\n\r\n{}",
                apk_name,
                write_block(&b)
            )
            .as_bytes(),
        )?;
        match slot {
            Some(n) => {
                let pic = help_picture(&zip, &[name.clone(), stem.clone()]);
                // None in the APK: one drawn from the model.
                let pic = pic.or_else(|| model_picture(&car));
                match pic {
                    Some((w, h, px)) => write(&format!("DINO{n}.TGA"), &menu_picture(w, h, &px))?,
                    None => notes.push("no menu picture".into()),
                }
                // Its calls: the `callN` set with its call (or growl) in
                // it, else its own `<name>_call.wav` (not always listed).
                let snd = |s: &str| zip.get(&format!("assets/sounds/characters/{s}.wav"));
                let own = snd(&format!("{stem}_call"));
                let mine: Vec<Vec<u8>> = cat
                    .sounds
                    .iter()
                    .filter(|s| matches!(role(s), Some("call" | "growl")))
                    .filter_map(|s| snd(s))
                    .chain(own.clone())
                    .collect();
                let set = call_set(&zip, &mine).or_else(|| own.map(|o| vec![o; 3]));
                match set {
                    Some(set) => {
                        for (l, d) in ['A', 'B', 'C'].iter().zip(set) {
                            let (pcm, rate) = decode_wav(&d)?;
                            write(&format!("CALL{n}_{l}.WAV"), &wav(&pcm, rate))?;
                        }
                    }
                    None => notes.push("no call sound: it can't be called".into()),
                }
            }
            None => notes.push(format!("the {donor_name} has no menu slot: it roams")),
        }
        write(
            "README.txt",
            format!(
                "{name}: imported by c2rs from your own copy of the mobile game.\r\n\
                 For your own use only: don't share these files.\r\n"
            )
            .as_bytes(),
        )?;
        done.push(Imported {
            name,
            dir,
            donor: donor_name,
            notes,
        });
    }
    Ok(Import {
        added: done,
        skipped,
    })
}

/// What an import made, and what it left out (and why).
#[derive(Debug, Clone, Default)]
pub struct Import {
    pub added: Vec<Imported>,
    pub skipped: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobile_anims::tests::model;

    /// A blank 8-bit grey PNG.
    fn grey_png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Grayscale);
        e.set_depth(png::BitDepth::Eight);
        let mut writer = e.write_header().unwrap_or_else(|e| panic!("{e}"));
        writer
            .write_image_data(&vec![0; w as usize * h as usize])
            .unwrap_or_else(|e| panic!("{e}"));
        writer.finish().unwrap_or_else(|e| panic!("{e}"));
        out
    }

    #[test]
    fn a_picture_past_the_size_ceiling_is_not_decoded() {
        let small = decode_png(&grey_png(3, 2)).map(|(w, h, px)| (w, h, px.len()));
        assert_eq!(small, Some((3, 2, 24)));
        // One row more than the ceiling, as a whole, valid picture.
        assert!(decode_png(&grey_png(8192, 8193)).is_none());
    }

    fn cat() -> Cat {
        let anims = [
            "x_walk",
            "x_run",
            "x_idle_active",
            "x_die",
            "x_sleep",
            "x_eat",
            "x_call",
        ];
        Cat {
            title: "X".into(),
            model: "x.3dn".into(),
            animations: anims.iter().map(|a| (a.to_string(), None)).collect(),
            sounds: vec!["x_call".into()],
        }
    }

    #[test]
    fn entry_takes_the_donors_kind_and_its_own_animations() {
        let res = ResTxt::parse(
            "characters {\n{\n name = 'Velociraptor'\n file = 'velo.car'\n ai = 15\n callNo = 5\n\
             runAnim = 0\n walkAnim = 1\n health = 6\n overwrite char5 {\n  radar = TRUE\n }\n\
             spawninfo{\n  spawngroup = 1\n }\n killtype{\n  hunterAnim = 0\n  eatAnim = 6\n }\n\
             tropinfo{\n  tropAnim = 12\n }\n}\n}\n.\n",
        )
        .unwrap_or_default();
        let donor = &res.sections[0].blocks[0];
        let roles = roles(&cat(), "x", &model(&[])).unwrap_or_default();
        let b = make_entry(donor, "X", "X.CAR", &roles, false);
        let get = |k: &str| b.get(&[k]).map(str::to_string);
        assert_eq!(get("name").as_deref(), Some("'X'"));
        assert_eq!(get("file").as_deref(), Some("'X.CAR'"));
        assert_eq!(get("ai").as_deref(), Some("15"));
        assert_eq!(get("health").as_deref(), Some("6"));
        assert_eq!(
            (get("walkAnim"), get("runAnim")),
            (Some("0".into()), Some("1".into()))
        );
        assert!(get("callNo").is_none());
        let subs: Vec<&str> = b.subs.iter().map(|s| s.name.trim()).collect();
        assert!(subs.contains(&"spawninfo"));
        assert!(!subs
            .iter()
            .any(|s| s.starts_with("overwrite") || *s == "tropinfo"));
        assert_eq!(subs.iter().filter(|s| **s == "idlegroup").count(), 2);
        let kill = b.subs_named("killtype").next().cloned().unwrap_or_default();
        assert_eq!(kill.get(&["hunterAnim"]), Some("0"));
        assert_eq!(kill.get(&["eatAnim"]), Some("5"));
        let death = b
            .subs_named("deathtype")
            .next()
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            (death.get(&["dieAnim"]), death.get(&["sleepAnim"])),
            (Some("3"), Some("4"))
        );
        // It reads back as an entry.
        let text = format!("characters {{\n{}}}\n.\n", write_block(&b));
        let again = ResTxt::parse(&text).unwrap_or_default();
        assert_eq!(again.sections[0].blocks.len(), 1);
    }

    #[test]
    fn menu_picture_is_menu_sized() {
        let px = vec![255u8; 4 * 4 * 4];
        let t = c2_formats::tga::parse(&menu_picture(4, 4, &px)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((t.width, t.height), (357, 208));
        // White in the middle, olive at the edge.
        assert_eq!(t.pixels[104 * 357 + 178] & 0x7FFF, 0x7FFF);
        assert_ne!(t.pixels[0] & 0x7FFF, 0x7FFF);
    }

    #[test]
    fn a_scope_sprite_outside_its_atlas_gives_no_mask() {
        for rect in [
            "tc_x = 1\n\ttc_y = 0\n\ttc_width = 1e30\n\ttc_height = 1",
            "tc_x = 0\n\ttc_y = 1\n\ttc_width = 1\n\ttc_height = 1e30",
        ] {
            let mut files = c2_vfs::MemBackend::new();
            let cfg = format!("sprite optic_sight {{\n\ttexture = \"a\"\n\t{rect}\n}}\n");
            files.insert("HUNTDAT/MOBILE/SPRITES.CFG", cfg.into_bytes());
            files.insert("HUNTDAT/MOBILE/A.PNG", grey_png(4, 4));
            let mut phone = Vfs::new();
            phone.push("phone", Box::new(files));
            assert!(scope_mask(&phone).is_none(), "{rect}");
        }
    }

    #[test]
    fn the_scope_mask_reads_an_atlas_only_up_to_the_consoles_ceiling() {
        let mask = |w: u32| {
            let mut files = c2_vfs::MemBackend::new();
            let cfg = "sprite optic_sight {\n\ttexture = \"a\"\n\ttc_x = 0\n\ttc_y = 0\n\t\
                       tc_width = 4\n\ttc_height = 4\n}\n";
            files.insert("HUNTDAT/MOBILE/SPRITES.CFG", cfg.as_bytes().to_vec());
            files.insert("HUNTDAT/MOBILE/A.PNG", grey_png(w, 4096));
            let mut phone = Vfs::new();
            phone.push("phone", Box::new(files));
            scope_mask(&phone)
        };
        assert!(mask(4096).is_some());
        assert!(mask(4097).is_none());
    }

    #[test]
    fn only_the_console_png_reader_has_the_consoles_ceiling() {
        let past = grey_png(4097, 4096);
        assert!(decode_png_console(&past).is_none());
        assert!(decode_png(&past).is_some());
    }
}
