//! Read the selected game through the shared launcher worker.
use std::path::PathBuf;

use c2_mods::map_group::BuiltGame;
use c2_mods::standalone::{Ambients, Skip};
use c2_mods::variants::Resident;

/// The game over `bases` with `mods`; `skip`: the base game's own parts
/// left out.
fn plain(bases: &[PathBuf], mods: &[PathBuf], skip: &Skip) -> Result<c2_vfs::Vfs, String> {
    let v = c2_mods::vanilla(bases).map_err(|e| e.to_string())?;
    let sources = mods
        .iter()
        .map(|m| c2_mods::load_mod(&v, m).map_err(|e| format!("{}: {e}", m.display())))
        .collect::<Result<Vec<_>, _>>()?;
    let mut pack = c2_mods::build(bases, sources).map_err(|e| e.to_string())?;
    c2_mods::standalone::leave_out::push(&mut pack.vfs, skip).map_err(|e| e.to_string())?;
    Ok(pack.vfs)
}

/// An instance's game as the recipe editor knows it (entries whose folder
/// isn't known are left out).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Instance {
    /// The game, then its overlays.
    pub bases: Vec<PathBuf>,
    /// The base game's own parts left out.
    pub base_skip: Skip,
    /// Standalone games and what of each is left out.
    pub standalones: Vec<(PathBuf, Skip)>,
    /// The recipe source ID of each of `standalones`.
    pub standalone_ids: Vec<String>,
    /// Per standalone: its huntables that variants take off the menu
    /// (`variants::unlisted`), as the build does.
    pub unlisted: Vec<Vec<c2_mods::standalone::Unlisted>>,
    /// Add-ons in load order.
    pub mods: Vec<PathBuf>,
    /// The recipe source ID of each add-on in `mods`.
    pub mod_ids: Vec<String>,
    pub random_ambients: bool,
    /// Where the standalones are combined to be read (a folder this
    /// launcher owns: replaced on each read).
    pub scratch: PathBuf,
}

/// An instance's game: its standalones combined (as Play does, with their
/// parts left out), the add-ons over that, the base's own parts left out.
struct Built {
    vfs: c2_vfs::Vfs,
    /// The base and each combined standalone's parts, for map groups naming
    /// a `game` (empty: no standalones).
    residents: Vec<Resident>,
}

/// The last game built and the instance it was built for. Opening the map
/// editor reads the values and the picture of one instance; a standalone
/// build rewrites gigabytes, so it is done once.
static LAST: std::sync::Mutex<Option<(Instance, std::sync::Arc<Built>)>> =
    std::sync::Mutex::new(None);

/// Drops the built game, so the next read builds it again (the add-ons'
/// files may have changed).
pub(crate) fn forget_game() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn game(i: Instance) -> Result<std::sync::Arc<Built>, String> {
    use std::sync::Arc;
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((of, built)) = &*last {
        if *of == i {
            return Ok(built.clone());
        }
    }
    *last = None;
    let built = Arc::new(build_game(i.clone())?);
    *last = Some((i, built.clone()));
    Ok(built)
}

fn build_game(i: Instance) -> Result<Built, String> {
    if i.standalones.is_empty() {
        return Ok(Built {
            vfs: plain(&i.bases, &i.mods, &i.base_skip)?,
            residents: Vec::new(),
        });
    }
    use c2_mods::standalone::{add_ons, build, Options};
    let (games, skip): (Vec<PathBuf>, Vec<Skip>) = i.standalones.into_iter().unzip();
    let o = Options {
        ambients: if i.random_ambients {
            Ambients::Random
        } else {
            Ambients::Tied
        },
        skip,
        unlisted: i.unlisted,
    };
    let built = build(&i.bases, &games, &i.scratch, &o).map_err(|e| e.to_string())?;
    let mut pack = add_ons(&i.scratch, &i.mods, &built, &o).map_err(|e| e.to_string())?;
    c2_mods::standalone::leave_out::push(&mut pack.vfs, &i.base_skip).map_err(|e| e.to_string())?;
    Ok(Built {
        vfs: pack.vfs,
        residents: c2_mods::standalone::leave_out::residents(
            &i.base_skip,
            &built.residents(&i.standalone_ids),
        ),
    })
}

/// The instance's values (areas, animals and weapons with their prices), and
/// what the map groups are resolved against.
pub(crate) fn read_instance(i: Instance) -> Result<super::Completion, String> {
    let built = game(i)?;
    let values = c2_mods::balance::read(&built.vfs).map_err(|e| e.to_string())?;
    let game = BuiltGame {
        maps: c2_mods::balance::area_maps(&built.vfs).map_err(|e| e.to_string())?,
        menu_animals: values.animals.iter().map(|a| a.name.clone()).collect(),
        residents: built.residents.clone(),
    };
    Ok(super::Completion::RecipeBalance(Box::new((values, game))))
}

/// The instance's weapons for the hands editor, in menu order, each with
/// its model file's hash and the game's own hand rules for it.
#[cfg(feature = "hands-editor")]
pub(crate) fn read_hands_weapons(i: Instance) -> Result<super::Completion, String> {
    let list = c2_mods::hands_list::read(&game(i)?.vfs).map_err(|e| e.to_string())?;
    Ok(super::Completion::HandsWeapons(list))
}

/// The overview picture of the instance's area called `area` (as the
/// balance editor names it), for the map editor: RGBA8,
/// [`c2_formats::overview::SIZE`] a side. It is the map screen's picture,
/// drawn from the area's own `.MAP` and `.RSC` in whichever folder has the
/// area (each standalone, then the base game with its add-ons), so the
/// combined game need not be built.
pub(crate) fn read_overview(i: Instance, area: String) -> Result<super::Completion, String> {
    let mut error = format!("the game has no area named {area:?}");
    let sources = i
        .standalones
        .iter()
        .map(|(dir, _)| c2_mods::vanilla(std::slice::from_ref(dir)).map_err(|e| e.to_string()))
        .chain(std::iter::once(plain(&i.bases, &i.mods, &Skip::default())));
    for vfs in sources {
        match vfs.and_then(|v| overview(&v, &area)) {
            Ok(rgba) => return Ok(super::Completion::AreaOverview(Box::new((area, rgba)))),
            Err(e) => error = e,
        }
    }
    Err(error)
}

fn overview(vfs: &c2_vfs::Vfs, area: &str) -> Result<Vec<u8>, String> {
    let maps = c2_mods::balance::area_maps(vfs).map_err(|e| e.to_string())?;
    let stem = maps
        .iter()
        .find(|(name, _)| name.trim().eq_ignore_ascii_case(area.trim()))
        .map(|(_, stem)| stem.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("the game has no area named {area:?}"))?;
    let read = |ext: &str| {
        let path = format!("HUNTDAT/AREAS/{stem}.{ext}");
        vfs.read(&path).map_err(|e| format!("{path}: {e}"))
    };
    let map = c2_formats::map::parse(&read("MAP")?).map_err(|e| format!("{stem}.MAP: {e}"))?;
    let rsc = c2_formats::rsc::parse(&read("RSC")?).map_err(|e| format!("{stem}.RSC: {e}"))?;
    Ok(c2_formats::overview::image_rgba8(&map, &rsc))
}

/// The instance's dinosaurs and maps for the Variant manager: the base
/// game's, each standalone's (as named in that game) and each add-on's.
pub(crate) fn read_catalog(i: Instance) -> Result<super::Completion, String> {
    let addons: Vec<(String, PathBuf)> = i.mod_ids.into_iter().zip(i.mods).collect();
    let standalones: Vec<(String, PathBuf, Skip)> = i
        .standalone_ids
        .into_iter()
        .zip(i.standalones)
        .map(|(id, (dir, skip))| (id, dir, skip))
        .collect();
    let catalog =
        c2_mods::variants::catalog(&i.bases, &standalones, &addons).map_err(|e| e.to_string())?;
    Ok(super::Completion::VariantCatalog(Box::new(catalog)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The overview comes from the area's own files, with no build.
    #[test]
    fn overview_reads_without_building_the_game() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source/c2-original");
        let Some(game) = c2_mods::pack::find_game_root(&root) else {
            return; // the local game is not available
        };
        let i = Instance {
            bases: vec![game],
            base_skip: Skip::default(),
            standalones: Vec::new(),
            standalone_ids: Vec::new(),
            unlisted: Vec::new(),
            mods: Vec::new(),
            mod_ids: Vec::new(),
            random_ambients: false,
            scratch: PathBuf::from("/nonexistent/never-written"),
        };
        let v = plain(&i.bases, &i.mods, &i.base_skip).unwrap();
        let (name, _) = c2_mods::balance::area_maps(&v).unwrap().remove(0);
        let Ok(super::super::Completion::AreaOverview(p)) = read_overview(i, name) else {
            panic!("no picture");
        };
        assert_eq!(p.1.len(), c2_formats::overview::SIZE.pow(2) * 4);
    }

    /// The hands editor's weapons come off a synthetic game folder in the
    /// menu's order, each with the hash the recipe pins its file by.
    #[cfg(feature = "hands-editor")]
    #[test]
    fn the_hands_weapons_are_read_from_the_game_folder() {
        let t = crate::publish::tests::Temp::new();
        let huntdat = t.0.join("game/HUNTDAT");
        std::fs::create_dir_all(huntdat.join("WEAPONS")).unwrap();
        std::fs::write(
            huntdat.join("_RES.TXT"),
            "weapons {\n{\n name = 'Rifle'\n file = 'RIFLE.CAR'\n}\n}\n.\n",
        )
        .unwrap();
        std::fs::write(huntdat.join("WEAPONS/RIFLE.CAR"), b"synthetic").unwrap();
        let i = Instance {
            bases: vec![t.0.join("game")],
            base_skip: Skip::default(),
            standalones: Vec::new(),
            standalone_ids: Vec::new(),
            unlisted: Vec::new(),
            mods: Vec::new(),
            mod_ids: Vec::new(),
            random_ambients: false,
            scratch: t.0.join("scratch"),
        };
        let Ok(super::super::Completion::HandsWeapons(list)) = read_hands_weapons(i) else {
            panic!("no list");
        };
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Rifle");
        assert_eq!(
            list[0].id.as_deref(),
            Some(c2_mods::recipe::sha256(b"synthetic").as_str())
        );
    }
}
