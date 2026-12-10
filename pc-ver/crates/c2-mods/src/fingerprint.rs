//! The content fingerprint of a merged game (`c2_formats::net`): what lets
//! two devices tell whether they have the same modset.
//!
//! It is computed over the merged game as the recipe (or the add-ons) make
//! it, before anything a platform or a player adds: cooked textures and
//! sounds, the 3DS's scenery thinning, balance files, borrowed phone
//! pictures and the survival switch are all left out, so the PC, Android,
//! 3DS and Wii U builds of one recipe give one value.
//!
//! Covered: every `HUNTDAT` file of the merged game by lower-case path and
//! bytes, except menu art, the phone's UI files and presentation settings
//! ([`counts`]); and, from an active species registry, which animals each
//! spawn draws (its groups; the names and Field Guide data are left out).

use std::path::Path;

use c2_formats::net::{Fingerprint, PackIdentity, INFO_PATH};
use c2_formats::species_reg::Registry;
use c2_vfs::Vfs;
use sha2::{Digest, Sha256};

use crate::detect::is_data;
use crate::species::packed::{self, Packed};
use crate::ModError;

/// Folders under `HUNTDAT` that are not game content: menu art and text, and
/// the phone's menus and touch screen (`c2-pc mobile-ui`'s overlay).
const LEFT_OUT_FOLDERS: [&str; 2] = ["huntdat/menu/", "huntdat/mobile/"];

/// Files that differ between platforms without the game differing: how the
/// menus and the weapon in hand look, and the species registry's files, of
/// which the spawn groups are hashed instead.
const LEFT_OUT_FILES: [&str; 5] = [
    "huntdat/_mobile_cards.txt",
    "huntdat/_hands.txt",
    "huntdat/_guide.txt",
    "huntdat/species.toml",
    "huntdat/_species.txt",
];

/// Whether the file at `key` (`c2_vfs::key`: lower case, `/`) is part of the
/// fingerprint.
pub fn counts(key: &str) -> bool {
    let name = key.rsplit('/').next().unwrap_or(key);
    is_data(key)
        && !name.starts_with('.')
        && !LEFT_OUT_FOLDERS.iter().any(|f| key.starts_with(f))
        && !LEFT_OUT_FILES.contains(&key)
}

/// The files of a merged game, hashed; [`Files::finish`] adds the species
/// registry. In two steps for a build that writes the registry after the
/// point where the files must be read.
pub struct Files(Sha256);

impl Files {
    pub fn read(vfs: &Vfs) -> Result<Self, ModError> {
        let mut paths: Vec<(String, &str)> = vfs
            .files()
            .map(|(_, r)| (c2_vfs::key(&r.path), r.path.as_str()))
            .filter(|(k, _)| counts(k))
            .collect();
        paths.sort();
        let mut h = Sha256::new();
        h.update(b"c2rs content 1\0");
        for (key, path) in paths {
            let data = vfs.read(path)?;
            h.update(key.as_bytes());
            h.update([0]);
            h.update((data.len() as u64).to_le_bytes());
            h.update(Sha256::digest(&data));
        }
        Ok(Self(h))
    }

    /// The fingerprint, with `registry` (`SPECIES.TOML`'s bytes) if the game
    /// has one. A shadow registry, one with no spawn groups and one that
    /// cannot be read change nothing in a hunt, so they add nothing.
    pub fn finish(mut self, registry: Option<&[u8]>) -> Fingerprint {
        let groups = registry
            .and_then(|b| Packed::parse(&String::from_utf8_lossy(b)).ok())
            .filter(|p| p.active)
            .map(|p| spawn_groups(&crate::species::cooked::cook(&p)))
            .unwrap_or_default();
        if !groups.is_empty() {
            self.0.update(b"\0species\0");
            self.0.update(groups.as_bytes());
        }
        Fingerprint(self.0.finalize().into())
    }
}

/// What a hunt takes from the registry that decides which animals appear.
fn spawn_groups(r: &Registry) -> String {
    use std::fmt::Write;
    let weights =
        |w: &[(usize, f64)]| -> String { w.iter().map(|(i, v)| format!(" {i}:{v}")).collect() };
    let mut out = String::new();
    for g in &r.groups {
        let _ = writeln!(out, "group {:?} {}", g.kind, g.owner);
        for m in &g.members {
            let _ = writeln!(out, "member {} {} {}", m.index, m.own_spawns, m.take_slot);
        }
        let _ = writeln!(out, "weights{}", weights(&g.weights));
        for (area, w) in &g.maps {
            let _ = writeln!(out, "map {area}{}", weights(w));
        }
    }
    out
}

/// The fingerprint of the merged game in `vfs`, with the species registry it
/// holds.
pub fn compute(vfs: &Vfs) -> Result<Fingerprint, ModError> {
    let registry = vfs.read(packed::PATH).ok();
    Ok(Files::read(vfs)?.finish(registry.as_deref()))
}

/// Writes a built game folder's `C2RS/INFO.TXT`.
pub fn write_info(game: &Path, fingerprint: Fingerprint) -> Result<(), ModError> {
    let path = game.join(INFO_PATH);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(crate::io(dir))?;
    }
    std::fs::write(&path, PackIdentity::new(fingerprint).info_lines()).map_err(crate::io(&path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_vfs::MemBackend;

    fn vfs(layers: &[&[(&str, &str)]]) -> Vfs {
        let mut v = Vfs::new();
        for (i, files) in layers.iter().enumerate() {
            let mut m = MemBackend::new();
            for (path, data) in *files {
                m.insert(path, data.as_bytes().to_vec());
            }
            v.push(format!("layer {i}"), Box::new(m));
        }
        v
    }

    fn of(layers: &[&[(&str, &str)]]) -> Fingerprint {
        compute(&vfs(layers)).expect("fingerprint")
    }

    const GAME: &[(&str, &str)] = &[
        ("HUNTDAT/_RES.TXT", "rules"),
        ("HUNTDAT/AREAS/AREA1.MAP", "map"),
        ("HUNTDAT/AREAS/AREA1.OBX", "objects"),
        ("HUNTDAT/VELO.CAR", "model"),
    ];

    #[test]
    fn spelling_and_layering_do_not_matter_but_every_byte_does() {
        let one = of(&[GAME]);
        // Upper-case names (a Wii U install), and the same files from two
        // layers.
        let upper: Vec<(String, &str)> = GAME
            .iter()
            .map(|(p, d)| (p.to_ascii_uppercase(), *d))
            .collect();
        let upper: Vec<(&str, &str)> = upper.iter().map(|(p, d)| (p.as_str(), *d)).collect();
        assert_eq!(of(&[&upper]), one);
        assert_eq!(of(&[&GAME[..2], &GAME[2..]]), one);
        assert_eq!(of(&[&[("HUNTDAT/_RES.TXT", "old")], GAME]), one);
        // A changed file, a side file gone, a file renamed.
        assert_ne!(of(&[GAME, &[("HUNTDAT/VELO.CAR", "other")]]), one);
        assert_ne!(of(&[&[GAME[0], GAME[1], GAME[3]]]), one);
        assert_ne!(
            of(&[&[GAME[0], GAME[1], GAME[2], ("HUNTDAT/REX.CAR", "model")]]),
            one
        );
    }

    #[test]
    fn menu_art_phone_ui_and_presentation_files_are_left_out() {
        let extras: &[(&str, &str)] = &[
            ("HUNTDAT/MENU/MENUM.TGA", "art"),
            ("HUNTDAT/MENU/PICS/DINO1.TGA", "art"),
            ("HUNTDAT/MENU/TXT/DINO1.TXT", "words"),
            ("HUNTDAT/MOBILE/SPRITES.CFG", "touch"),
            ("HUNTDAT/MOBILE/phone-ui.txt", "marker"),
            ("HUNTDAT/_MOBILE_CARDS.TXT", "1"),
            ("HUNTDAT/_HANDS.TXT", "hands"),
            ("HUNTDAT/_GUIDE.TXT", "guide"),
            ("HUNTDAT/_SPECIES.TXT", "cooked"),
            ("HUNTDAT/Thumbs.db", "windows"),
            ("HUNTDAT/.DS_Store", "mac"),
            ("MERGE_REPORT.md", "report"),
            ("C2RS/INFO.TXT", "info"),
        ];
        assert_eq!(of(&[GAME, extras]), of(&[GAME]));
    }

    const REGISTRY: &str = include_str!("../../c2-pc/src/species_play/fixture_species.toml");

    #[test]
    fn only_an_active_registry_with_spawn_groups_counts() {
        let files = || Files::read(&vfs(&[GAME])).expect("files");
        let plain = files().finish(None);
        assert_eq!(files().finish(Some(b"not toml [")), plain);
        let shadow = REGISTRY.replace("active = true\n", "");
        assert_eq!(files().finish(Some(shadow.as_bytes())), plain);
        let p = Packed::parse(REGISTRY).expect("fixture");
        assert!(p.active);
        let grouped = !crate::species::cooked::cook(&p).groups.is_empty();
        assert_eq!(files().finish(Some(REGISTRY.as_bytes())) != plain, grouped);
    }

    #[test]
    fn spawn_groups_change_with_weights_and_not_with_names() {
        use c2_formats::species_reg::{Group, GroupKind, Member};
        let group = Group {
            kind: GroupKind::Rarity,
            owner: 1,
            label: "a".into(),
            animal: "Velociraptor".into(),
            members: vec![Member {
                index: 2,
                skin: "base:velo.car".into(),
                ..Member::default()
            }],
            weights: vec![(2, 25.0)],
            maps: Vec::new(),
        };
        let text = |g: &Group| {
            spawn_groups(&Registry {
                groups: vec![g.clone()],
                ..Registry::default()
            })
        };
        let mut renamed = group.clone();
        renamed.label = "b".into();
        renamed.animal = "Raptor".into();
        renamed.members[0].skin.clear();
        assert_eq!(text(&renamed), text(&group));
        let mut rarer = group.clone();
        rarer.weights[0].1 = 5.0;
        assert_ne!(text(&rarer), text(&group));
        let mut mapped = group.clone();
        mapped.maps = vec![(3, vec![(2, 25.0)])];
        assert_ne!(text(&mapped), text(&group));
    }
}
