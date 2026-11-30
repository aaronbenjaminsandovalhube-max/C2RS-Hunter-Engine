//! The Field Guide pictures modders supply for their models (D56).
//!
//! A mod ships a picture named like its model under `MENU/PICS/SKINS/`
//! (`DINOS/VELO_ALB.CAR` -> `MENU/PICS/SKINS/VELO_ALB.TGA`), a TGA like the
//! menu's `DINOn.TGA`. A built game keeps each one at
//! [`c2_formats::species_reg::picture_path`] of its model, where every
//! platform's Field Guide reads it: [`layer`] finds and copies them.
//!
//! A combined standalone's files sit under its own folder
//! (`MODS/<id>/...`), so a picture is matched to the models of the same
//! folder first; a merge may also rename an add-on's model with a prefix
//! (`<folder>_velo_alb.car`), which still matches.

use c2_vfs::{MemBackend, Vfs};

const DIR: &str = "menu/pics/skins/";

/// `path` in lower case with `/` separators.
fn lower(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

/// The file name of `path` without its extension.
fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

/// `(model, picture)` for each model (`.car`) in `files` that has a
/// supplied picture, both as `files` gives them. A picture applies to the
/// models in or under the folder that holds its `MENU/PICS/SKINS/` (the
/// deepest such folder wins), named like it or ending `_<name>`.
pub fn matches(files: &[String]) -> Vec<(String, String)> {
    let pictures: Vec<(String, String, &String)> = files
        .iter()
        .filter_map(|p| {
            let l = lower(p);
            if !l.ends_with(".tga") {
                return None;
            }
            let at = l.find(DIR)?;
            let rest = &l[at + DIR.len()..];
            (!rest.contains('/')).then(|| (l[..at].to_string(), stem(rest).to_string(), p))
        })
        .collect();
    let mut out = Vec::new();
    for m in files {
        let ml = lower(m);
        if !ml.ends_with(".car") {
            continue;
        }
        let ms = stem(&ml);
        let best = pictures
            .iter()
            .filter(|(pre, ps, _)| {
                ml.starts_with(pre.as_str()) && (ms == ps || ms.ends_with(&format!("_{ps}")))
            })
            .max_by_key(|(pre, ps, _)| (pre.len(), ms == ps));
        if let Some((_, _, pic)) = best {
            out.push((m.clone(), (*pic).clone()));
        }
    }
    out
}

/// The supplied pictures of a game, copied to their models' places.
pub struct Pictures {
    /// Each picture at its model's
    /// [`picture_path`](c2_formats::species_reg::picture_path).
    pub layer: MemBackend,
    pub copied: usize,
    /// Pictures that are not readable TGAs, with why: left out.
    pub skipped: Vec<String>,
}

/// The supplied pictures of `vfs` ([`Pictures`]).
pub fn layer(vfs: &Vfs) -> Pictures {
    layer_with(vfs, c2_formats::tga::parse)
}

/// [`layer`] for a 3DS or Wii U game: pictures past the consoles' ceiling
/// are skipped too (`c2_formats::tga::parse_console`).
pub fn layer_console(vfs: &Vfs) -> Pictures {
    layer_with(vfs, c2_formats::tga::parse_console)
}

type ReadTga = fn(&[u8]) -> Result<c2_formats::tga::Picture, c2_formats::FormatError>;

fn layer_with(vfs: &Vfs, read: ReadTga) -> Pictures {
    let files: Vec<String> = vfs.files().map(|(p, _)| p.to_string()).collect();
    let mut out = Pictures {
        layer: MemBackend::new(),
        copied: 0,
        skipped: Vec::new(),
    };
    for (model, pic) in matches(&files) {
        let file = model
            .split_once('/')
            .filter(|(root, _)| root.eq_ignore_ascii_case("huntdat"))
            .map_or(model.as_str(), |(_, f)| f);
        let dest = c2_formats::species_reg::picture_path(file);
        if dest.eq_ignore_ascii_case(&pic) {
            continue;
        }
        let Ok(data) = vfs.read(&pic) else { continue };
        if let Err(e) = read(&data) {
            out.skipped.push(format!("{pic}: {e}"));
            continue;
        }
        out.layer.insert(&dest, data);
        out.copied += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_picture_matches_its_model_by_name_in_its_own_folder() {
        let f = files(&[
            "HUNTDAT/DINOS/VELO_ALB.CAR",
            "HUNTDAT/MENU/PICS/SKINS/velo_alb.tga",
            "HUNTDAT/MODS/genesis/models/stego_f.car",
            "HUNTDAT/MODS/genesis/MENU/PICS/SKINS/STEGO_F.TGA",
            // Another folder's picture of the same name loses to its own.
            "HUNTDAT/MODS/other/stego_f.car",
            "HUNTDAT/MODS/other/MENU/PICS/SKINS/stego_f.tga",
            // A merged add-on's renamed model.
            "HUNTDAT/files_mymod_oushot.car",
            "HUNTDAT/MENU/PICS/SKINS/OUSHOT.TGA",
            // No picture; a texture beside a model is not one.
            "HUNTDAT/DINOS/RAPTOR.CAR",
            "HUNTDAT/DINOS/RAPTOR.TGA",
            "HUNTDAT/MENU/PICS/SKINS/sub/raptor.tga",
        ]);
        let m = matches(&f);
        let pic = |model: &str| m.iter().find(|(x, _)| x == model).map(|(_, p)| p.as_str());
        assert_eq!(
            pic("HUNTDAT/DINOS/VELO_ALB.CAR"),
            Some("HUNTDAT/MENU/PICS/SKINS/velo_alb.tga")
        );
        assert_eq!(
            pic("HUNTDAT/MODS/genesis/models/stego_f.car"),
            Some("HUNTDAT/MODS/genesis/MENU/PICS/SKINS/STEGO_F.TGA")
        );
        assert_eq!(
            pic("HUNTDAT/MODS/other/stego_f.car"),
            Some("HUNTDAT/MODS/other/MENU/PICS/SKINS/stego_f.tga")
        );
        assert_eq!(
            pic("HUNTDAT/files_mymod_oushot.car"),
            Some("HUNTDAT/MENU/PICS/SKINS/OUSHOT.TGA")
        );
        assert_eq!(pic("HUNTDAT/DINOS/RAPTOR.CAR"), None);
        assert_eq!(m.len(), 4);
    }

    #[test]
    fn the_layer_copies_readable_pictures_to_the_models_place() {
        // A 1x1 16-bit TGA.
        let mut tga = vec![0u8; 18];
        tga[2] = 2;
        tga[12] = 1;
        tga[14] = 1;
        tga[16] = 16;
        tga.extend([0x1f, 0x7c]);
        let mut base = MemBackend::new();
        base.insert("HUNTDAT/DINOS/VELO_ALB.CAR", vec![1]);
        base.insert("HUNTDAT/MENU/PICS/SKINS/VELO_ALB.TGA", tga.clone());
        base.insert("HUNTDAT/DINOS/STEGO.CAR", vec![1]);
        base.insert("HUNTDAT/MENU/PICS/SKINS/STEGO.TGA", b"not a tga".to_vec());
        let mut vfs = Vfs::new();
        vfs.push("base", Box::new(base));
        let p = layer(&vfs);
        assert_eq!(p.copied, 1);
        assert_eq!(p.skipped.len(), 1, "the unreadable one is left out");
        vfs.push("pictures", Box::new(p.layer));
        assert_eq!(
            vfs.read("HUNTDAT/MENU/PICS/SKINS/DINOS_VELO_ALB.TGA").ok(),
            Some(tga)
        );
    }

    #[test]
    fn the_consoles_layer_skips_a_picture_past_their_ceiling() {
        // A whole run-length TGA, one column past 4096 x 4096.
        let mut tga = vec![0u8; 18];
        tga[2] = 10;
        tga[12..14].copy_from_slice(&4097u16.to_le_bytes());
        tga[14..16].copy_from_slice(&4096u16.to_le_bytes());
        tga[16] = 16;
        for _ in 0..(4097 * 4096usize).div_ceil(128) {
            tga.extend_from_slice(&[0xff, 0x1f, 0x7c]);
        }
        let mut base = MemBackend::new();
        base.insert("HUNTDAT/DINOS/VELO.CAR", vec![1]);
        base.insert("HUNTDAT/MENU/PICS/SKINS/VELO.TGA", tga);
        let mut vfs = Vfs::new();
        vfs.push("base", Box::new(base));
        let console = layer_console(&vfs);
        assert_eq!((console.copied, console.skipped.len()), (0, 1));
        let other = layer(&vfs);
        assert_eq!((other.copied, other.skipped.len()), (1, 0));
    }
}
