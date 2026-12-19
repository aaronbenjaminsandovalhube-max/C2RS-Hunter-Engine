//! The field manual's files on the PC and Android: each huntable's facts
//! (`c2_core::dhc::specimen`), read with the menu's lists, and its model's
//! height, measured when its file first opens; each weapon's
//! (`c2_core::dhc::armoury`); per area, the animals that may turn up
//! there without a permit (`c2_core::dhc::survey`); the species the menu
//! does not list that may turn up, and each species' skin variants
//! (`VARIANTS.TOML`), for the Field Guide's finds (`c2_core::dhc::guide`).
//! The models a file shows are read when it opens.

use c2_core::dhc::armoury::Arm;
use c2_core::dhc::guide::{Find, Skin, SkinSet};
use c2_core::dhc::specimen::{height_ratio, unpermitted, used_points, Specimen};
use c2_core::game::WeaponInfo;
use c2_formats::res_txt::ResData;

use super::*;

/// The facts behind each huntable's file, by the animal column's item;
/// after the column's items, those of the unlisted species the menu has
/// no item for (`unlisted`).
#[derive(Default)]
pub(super) struct Specimens {
    pub(super) facts: Vec<Specimen>,
    /// The species that may turn up on an area unpicked (a secret animal,
    /// an animal placed without a permit), by name, each once, with the
    /// areas (the area column's items) it may turn up on and its item here
    /// (a hidden menu animal's own, else one after the column's), and the
    /// kind of find it is (a secret dinosaur, an aquatic one, ambient
    /// wildlife: P12).
    pub(super) unlisted: Vec<(String, Vec<usize>, usize, Find)>,
    /// Each species' skin variants (`VARIANTS.TOML`).
    pub(super) skin_sets: Vec<SkinSet>,
    /// Each one's model (`_RES.TXT`'s `file`).
    pub(super) models: Vec<Option<String>>,
    /// Its description as the game's files give it (`DINOn.TXM`, `.TXU`).
    pub(super) texts: Vec<Vec<String>>,
    pub(super) texts_us: Vec<Vec<String>>,
    /// Each area's and weapon's description as its file gives it
    /// (`AREAn.TXT`, `WEAPONn.TXT`), by the column's item.
    pub(super) area_texts: Vec<Vec<String>>,
    pub(super) arm_texts: Vec<Vec<String>>,
    /// Whether its model's height was measured yet.
    measured: Vec<bool>,
    /// Each weapon's facts and model (`WEAPONS/`), by the arms column's
    /// item.
    pub(super) arms: Vec<Arm>,
    arm_models: Vec<Option<String>>,
    /// Which parts of a weapon model are the hunter's hands, beyond those
    /// recognised (`_HANDS.TXT`, `c2_core::hands`).
    hands: c2_formats::hands::Hands,
    /// Per weapon: its `_HANDS.TXT` rules (instance, player's, mods')
    /// ask for the menu picture instead of the model (`menu art`).
    menu_art: Vec<bool>,
    /// Per area (the area column's item), the animals that may turn up
    /// there unpicked: those the game places without a permit, and the
    /// instance's secret animals (`_RULES.TXT`).
    pub(super) appear: Vec<Vec<String>>,
}

/// What the facts are read from (the menu's lists as loaded).
pub(super) struct Sources<'a> {
    pub(super) huntdat: &'a Path,
    pub(super) data: &'a ResData,
    pub(super) menu: &'a MenuData,
    /// A Modder's Edition game's `_RES.TXT`.
    pub(super) dialect: Option<&'a ResTxt>,
    /// The menu's own animals (the roaming add-ons follow).
    pub(super) menu_animals: usize,
    pub(super) scores: &'a [Option<f32>],
    /// Per huntable, the areas it spawns on when picked (dialect games).
    pub(super) homes: Option<&'a [Vec<usize>]>,
    pub(super) areas: &'a [PathBuf],
    pub(super) texts: Vec<Vec<String>>,
    pub(super) texts_us: Vec<Vec<String>>,
    pub(super) area_texts: Vec<Vec<String>>,
    pub(super) arm_texts: Vec<Vec<String>>,
}

impl Specimens {
    pub(super) fn read(src: Sources) -> Self {
        let Sources {
            huntdat,
            data,
            menu,
            dialect,
            menu_animals,
            scores,
            homes,
            areas,
            texts,
            texts_us,
            area_texts,
            arm_texts,
        } = src;
        let predation = find_file(
            huntdat,
            c2_formats::predation::PATH.trim_start_matches("HUNTDAT/"),
        )
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| c2_formats::predation::Predation::parse(&b));
        // Creature behavior's herds, for each file's herding line.
        let behavior = find_file(
            huntdat,
            c2_formats::behavior::PATH.trim_start_matches("HUNTDAT/"),
        )
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| c2_formats::behavior::Behavior::parse(&b));
        // An active species registry names each species' default variant
        // (its model and facts); else the first character with the name.
        let registry = crate::species_play::active_registry(huntdat);
        let def_of = |name: &str| {
            registry
                .as_ref()
                .and_then(|p| crate::species_play::default_character(p, name))
                .and_then(|i| data.characters.get(i))
                .or_else(|| {
                    data.characters.iter().find(|d| {
                        d.name
                            .as_deref()
                            .is_some_and(|n| n.trim().eq_ignore_ascii_case(name.trim()))
                    })
                })
        };
        // Where each may turn up without a permit: a dialect game's spawn
        // tables, else the original's random first four (every map).
        let n = menu.huntables.len();
        let appears: Vec<Vec<usize>> = match dialect {
            Some(res) => {
                let roamers = c2_core::mee::roamers(res, menu_animals);
                roam_homes(res, n, areas, &roamers)
            }
            None => {
                let ais: Vec<i32> = data.characters.iter().map(|d| d.ai.unwrap_or(0)).collect();
                let free: Vec<&str> = unpermitted(&ais)
                    .into_iter()
                    .filter_map(|i| data.characters.get(i)?.name.as_deref())
                    .collect();
                let everywhere: Vec<usize> = (0..areas.len()).collect();
                menu.huntables
                    .iter()
                    .map(|h| {
                        if free
                            .iter()
                            .any(|f| f.trim().eq_ignore_ascii_case(h.name.trim()))
                        {
                            everywhere.clone()
                        } else {
                            Vec::new()
                        }
                    })
                    .collect()
            }
        };
        let mut facts = Vec::with_capacity(n);
        let mut models = Vec::with_capacity(n);
        for (k, h) in menu.huntables.iter().enumerate() {
            // An active registry's name for this slot's species (unique,
            // as the record keeps it); else the menu's.
            let name = registry
                .as_ref()
                .filter(|_| k < menu_animals)
                .and_then(|p| crate::species_play::menu_animal(p, k))
                .unwrap_or(&h.name)
                .to_string();
            let def = def_of(&name);
            let ai = def.and_then(|d| d.ai).unwrap_or(h.ai);
            let scale0 = def.and_then(|d| d.scale0).unwrap_or(800) as f32 / 1000.0;
            let scale_a = def.and_then(|d| d.scale_a).unwrap_or(600).max(0) as f32 / 1000.0;
            let diet = c2_core::dino::predation::diet(
                predation.as_ref(),
                &h.name,
                dialect.map(|_| ai),
                ai,
            );
            // A roaming add-on is at home where it roams.
            let homes = match homes {
                Some(hs) if k < menu_animals => hs.get(k).cloned(),
                Some(_) => appears.get(k).cloned(),
                None => None,
            };
            facts.push(Specimen {
                name,
                permit: h.price,
                score: scores.get(k).copied().flatten().map(|s| s as i32),
                length: if h.length > 0.0 {
                    h.length
                } else {
                    def.and_then(|d| d.length).unwrap_or(0.0)
                },
                mass: if h.mass > 0.0 {
                    h.mass
                } else {
                    def.and_then(|d| d.mass).unwrap_or(0.0)
                },
                scales: (scale0, scale0 + scale_a),
                height_ratio: None,
                diet,
                homes,
                appears: appears.get(k).cloned().unwrap_or_default(),
                senses: def.map(|d| c2_core::dhc::senses::Senses {
                    sight: d.look.unwrap_or(0.0),
                    scent: d.smell.unwrap_or(0.0),
                    hearing: d.hear.unwrap_or(0.0),
                }),
                ..Specimen::default()
            });
            models.push(def.and_then(|d| d.file.clone()));
        }
        let (arms, arm_models): (Vec<Arm>, Vec<Option<String>>) = menu
            .weapon_defs(data)
            .into_iter()
            .map(|def| {
                let Some(info) = def.map(WeaponInfo::from_def) else {
                    return (Arm::default(), None);
                };
                let arm = Arm {
                    rounds: info.shots,
                    magazine: info.reload,
                    pellets: info.trace_c + 1,
                    scope: info.optic,
                    harpoon: info.mee.as_ref().is_some_and(|m| m.harpoon),
                    tranq: info.allow_tranq,
                    trophy: info.allow_trophy,
                };
                let file = (!info.file.trim().is_empty()).then_some(info.file);
                (arm, file)
            })
            .unzip();
        let rules = crate::instance_rules::get();
        let appear: Vec<Vec<String>> = areas
            .iter()
            .enumerate()
            .map(|(a, path)| {
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let free = facts
                    .iter()
                    .filter(|f| f.appears.contains(&a))
                    .map(|f| f.name.clone());
                // `Raptor #2` is a Raptor.
                let secret = rules.secrets_on(&stem).map(|s| {
                    let n = s.name.trim();
                    match n.rsplit_once(" #") {
                        Some((name, k)) if k.parse::<usize>().is_ok() => name.trim().to_string(),
                        _ => n.to_string(),
                    }
                });
                free.chain(secret).collect()
            })
            .collect();
        // The species that may turn up (secret animals, animals placed
        // without a permit), each once with its areas: the Field Guide's
        // files once found, unless the hunt setup lists them. A hidden menu
        // animal keeps its own item; another gets facts after the column's.
        let listed = facts.len();
        let mut unlisted: Vec<(String, Vec<usize>, usize, Find)> = Vec::new();
        let mut extra: Vec<String> = Vec::new();
        for (a, names) in appear.iter().enumerate() {
            for n in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
                if let Some(u) = unlisted.iter_mut().find(|u| u.0.eq_ignore_ascii_case(n)) {
                    if !u.1.contains(&a) {
                        u.1.push(a);
                    }
                    continue;
                }
                let (k, kind) = match facts
                    .iter()
                    .position(|f| f.name.trim().eq_ignore_ascii_case(n))
                {
                    Some(k) => {
                        let aquatic = k >= menu_animals
                            && menu
                                .huntables
                                .get(k)
                                .is_some_and(|h| (30..=34).contains(&h.ai));
                        (k, if aquatic { Find::Aquatic } else { Find::Secret })
                    }
                    None => {
                        extra.push(n.to_string());
                        (listed + extra.len() - 1, Find::Secret)
                    }
                };
                unlisted.push((n.to_string(), vec![a], k, kind));
            }
        }
        // Ambient wildlife and aquatic animals (P12): aquatic dinosaurs get a
        // file once found, ambients from the start; never on a map's unknown
        // count.
        let numbers: Vec<Option<u32>> = areas
            .iter()
            .map(|p| {
                p.file_stem()
                    .and_then(|s| c2_formats::mee::area_of(&s.to_string_lossy()))
            })
            .collect();
        let classes = registry
            .as_ref()
            .map(|p| crate::species_play::guide_classes(huntdat, p))
            .unwrap_or_default();
        let wild = c2_core::dhc::wild_class::listing(dialect, data, &numbers, &classes);
        for w in wild {
            let name = w.name.trim();
            let known = facts
                .iter()
                .any(|f| f.name.trim().eq_ignore_ascii_case(name))
                || unlisted.iter().any(|u| u.0.eq_ignore_ascii_case(name));
            if known {
                continue;
            }
            extra.push(name.to_string());
            unlisted.push((name.to_string(), w.areas, listed + extra.len() - 1, w.kind));
        }
        // An active registry's species with no file of their own (Genesis's
        // secondary roster: no menu entry, not a roamer): files once found,
        // like the secret animals, with their skins.
        if let Some(p) = registry.as_ref() {
            for sp in p.sources.iter().flat_map(|s| &s.species) {
                let Some(name) = sp.animal.as_deref().map(str::trim) else {
                    continue;
                };
                let known = facts
                    .iter()
                    .any(|f| f.name.trim().eq_ignore_ascii_case(name))
                    || unlisted.iter().any(|u| u.0.eq_ignore_ascii_case(name));
                if known {
                    continue;
                }
                // An ambient or aquatic species the game's names didn't
                // cover (a later source's, renamed by the registry).
                let kind = match sp.wild {
                    Some(_) => def_of(name)
                        .and_then(|d| {
                            Find::of_wild(d.ai.unwrap_or(0), d.basescore.unwrap_or(0) as f32)
                        })
                        .unwrap_or(Find::Ambient),
                    None => Find::Secret,
                };
                extra.push(name.to_string());
                unlisted.push((name.to_string(), Vec::new(), listed + extra.len() - 1, kind));
            }
        }
        for name in &extra {
            let def = def_of(name);
            let ai = def.and_then(|d| d.ai).unwrap_or(0);
            let scale0 = def.and_then(|d| d.scale0).unwrap_or(800) as f32 / 1000.0;
            let scale_a = def.and_then(|d| d.scale_a).unwrap_or(600).max(0) as f32 / 1000.0;
            facts.push(Specimen {
                name: name.clone(),
                score: def.and_then(|d| d.basescore),
                length: def.and_then(|d| d.length).unwrap_or(0.0),
                mass: def.and_then(|d| d.mass).unwrap_or(0.0),
                scales: (scale0, scale0 + scale_a),
                diet: c2_core::dino::predation::diet(
                    predation.as_ref(),
                    name,
                    dialect.map(|_| ai),
                    ai,
                ),
                appears: unlisted
                    .iter()
                    .find(|u| u.0 == *name)
                    .map(|u| u.1.clone())
                    .unwrap_or_default(),
                ..Specimen::default()
            });
            models.push(def.and_then(|d| d.file.clone()));
        }
        if let Some(b) = behavior.as_ref().filter(|b| b.enabled) {
            let all: Vec<String> = facts.iter().map(|f| f.name.clone()).collect();
            for f in &mut facts {
                let hunter = b.hunter(&f.name);
                let carnivore = f.diet == Some(c2_formats::predation::Diet::Carnivore);
                f.herding = b
                    .herd_of(&f.name, &all)
                    .map(|h| c2_core::dhc::specimen::Herding {
                        mates: h.mates,
                        young: h.young,
                        accepts: hunter.accepts(carnivore),
                        coexists: hunter.eligible == Some(true),
                    });
            }
        }
        let hands = read_hands(huntdat);
        let menu_art = arm_models
            .iter()
            .map(|f| wants_menu_art(huntdat, f.as_deref(), &hands))
            .collect();
        Specimens {
            measured: vec![false; facts.len()],
            unlisted,
            skin_sets: read_skins(huntdat, registry.as_ref()),
            facts,
            models,
            texts,
            texts_us,
            area_texts,
            arm_texts,
            arms,
            arm_models,
            hands,
            menu_art,
            appear,
        }
    }

    /// Whether weapon `k` is shown by its menu picture, not its model:
    /// the engine does so for a scoped gun (a scope overlay over the
    /// screen), and the rules' `menu art` asks for it on any gun.
    pub(super) fn menu_art(&self, k: usize) -> bool {
        self.arms.get(k).is_some_and(|a| a.scope) || self.menu_art.get(k).copied().unwrap_or(false)
    }

    /// Weapon `k`'s model as its file shows it: the gun without the
    /// hunter's hands where they are recognised or an override names them,
    /// else the whole model (none: no model, or a broken one).
    pub(super) fn arm_model(&self, huntdat: &Path, k: usize) -> Option<c2_formats::car::Car> {
        // The rules ask for the picture: the armoury file opens no 3D
        // schematic, as the carousel builds no preview.
        if self.menu_art.get(k).copied().unwrap_or(false) {
            return None;
        }
        let (path, hands) = self.arm_file(huntdat, k)?;
        arm_car(&path, &hands)
    }

    /// Where weapon `k`'s model file is, and the hand overrides to read it
    /// with (a preview's worker thread reads it with [`arm_car`]).
    pub(super) fn arm_file(
        &self,
        huntdat: &Path,
        k: usize,
    ) -> Option<(PathBuf, c2_formats::hands::Hands)> {
        let file = self.arm_models.get(k)?.as_deref()?;
        let dir = find_file(huntdat, "WEAPONS")?;
        Some((find_file(&dir, file)?, self.hands.clone()))
    }

    /// Where huntable `k`'s model file is (none: it has no model).
    pub(super) fn model_path(&self, huntdat: &Path, k: usize) -> Option<PathBuf> {
        find_file(huntdat, self.models.get(k)?.as_deref()?)
    }

    /// Huntable `k`'s model, read from the game (none: no model, or a
    /// broken one).
    pub(super) fn model(&self, huntdat: &Path, k: usize) -> Option<c2_formats::car::Car> {
        let file = self.models.get(k)?.as_deref()?;
        read_car_file(&find_file(huntdat, file)?)
    }

    /// Measures huntable `k`'s height from `car` (its first animation's
    /// first frame, else its mesh), once.
    pub(super) fn measure(&mut self, k: usize, car: Option<&c2_formats::car::Car>) {
        if self.measured.get(k).copied().unwrap_or(true) {
            return;
        }
        self.measured[k] = true;
        let Some(c) = car else { return };
        let points = c
            .animations
            .first()
            .and_then(|a| c2_core::model::pose_car(a, c.mesh.vertices.len(), 0))
            .unwrap_or_else(|| c.mesh.vertices.iter().map(|v| [v.x, v.y, v.z]).collect());
        if let Some(f) = self.facts.get_mut(k) {
            f.height_ratio = height_ratio(&used_points(&points, &c.mesh.faces));
        }
    }

    /// The item behind the unlisted species called `name` (none: not
    /// one).
    pub(super) fn unlisted_item(&self, name: &str) -> Option<usize> {
        self.unlisted
            .iter()
            .find(|u| u.0.trim().eq_ignore_ascii_case(name.trim()))
            .map(|u| u.2)
    }

    /// Whether huntable `k`'s height is still to be measured.
    pub(super) fn unmeasured(&self, k: usize) -> bool {
        self.measured.get(k).is_some_and(|m| !m)
    }
}

/// The weapon model at `path` without the hunter's hands (see
/// [`Specimens::arm_model`]; also the weapon a remote hunter holds).
pub(crate) fn arm_car(
    path: &Path,
    hands: &c2_formats::hands::Hands,
) -> Option<c2_formats::car::Car> {
    let bytes = std::fs::read(path).ok()?;
    let mut car = parse_car(path, &bytes)?;
    let id = c2_mods::recipe::sha256(&bytes);
    let mask = c2_core::hands::HandMask::new(&car.mesh, &id, hands);
    tracing::info!(
        "{}: hands {:?}, {} faces hidden ({id})",
        path.display(),
        mask.source,
        mask.hidden_faces()
    );
    car.mesh = mask.apply(&car.mesh);
    Some(car)
}

/// A `.CAR` file, or none (unreadable: logged).
pub(super) fn read_car_file(path: &Path) -> Option<c2_formats::car::Car> {
    parse_car(path, &std::fs::read(path).ok()?)
}

/// `bytes`, the `.CAR` at `path`, parsed (a broken one: logged).
fn parse_car(path: &Path, bytes: &[u8]) -> Option<c2_formats::car::Car> {
    match c2_formats::car::parse(bytes) {
        Ok(c) => Some(c),
        Err(e) => {
            tracing::warn!("{}: {e}", path.display());
            None
        }
    }
}

/// Each species' skin variants as the build packed them
/// (`HUNTDAT/VARIANTS.TOML`, `c2_mods::variants::Packed`): per group, the
/// menu owner's name and every member's id, name and model (none: no
/// variants, or a file this build can't read; logged).
/// The skin sets: the recipe's variant groups (`VARIANTS.TOML`), then an
/// active species registry's for animals no group covers.
fn read_skins(huntdat: &Path, registry: Option<&c2_mods::species::packed::Packed>) -> Vec<SkinSet> {
    let mut sets = read_groups(huntdat);
    for set in registry
        .map(crate::species_play::guide_skins)
        .unwrap_or_default()
    {
        if !sets
            .iter()
            .any(|s| s.animal.trim().eq_ignore_ascii_case(set.animal.trim()))
        {
            sets.push(set);
        }
    }
    sets
}

fn read_groups(huntdat: &Path) -> Vec<SkinSet> {
    let Some(path) = find_file(huntdat, "VARIANTS.TOML") else {
        return Vec::new();
    };
    let packed: c2_mods::variants::Packed =
        match std::fs::read_to_string(&path).map(|t| toml::from_str(&t)) {
            Ok(Ok(p)) => p,
            Ok(Err(e)) => {
                tracing::warn!("{}: {e}", path.display());
                return Vec::new();
            }
            Err(e) => {
                tracing::warn!("{}: {e}", path.display());
                return Vec::new();
            }
        };
    packed
        .groups
        .iter()
        .filter_map(|g| {
            let owner = g.members.iter().find(|m| m.index == g.owner)?;
            Some(SkinSet {
                animal: owner.name.clone(),
                skins: g
                    .members
                    .iter()
                    .zip(&g.rule.members)
                    .map(|(m, r)| Skin {
                        id: r.id.clone(),
                        aliases: Vec::new(),
                        name: m.name.clone(),
                        file: m.file.clone(),
                        secret: false,
                        menu: None,
                    })
                    .collect(),
            })
        })
        .collect()
}

/// Whether the rules in `hands` give the weapon model file `file` (under
/// `huntdat`'s `WEAPONS`) the menu picture: its entry is looked up by the
/// file's hash, as everywhere.
fn wants_menu_art(huntdat: &Path, file: Option<&str>, hands: &c2_formats::hands::Hands) -> bool {
    let Some(file) = file else { return false };
    find_file(huntdat, "WEAPONS")
        .and_then(|d| find_file(&d, file))
        .and_then(|p| std::fs::read(p).ok())
        .is_some_and(|b| hands.menu_art(&c2_mods::recipe::sha256(&b)))
}

/// The game's weapon hand overrides (`_HANDS.TXT`; none: empty) under the
/// player's own (`c2-pc hands`).
pub(crate) fn read_hands(huntdat: &Path) -> c2_formats::hands::Hands {
    hands_under(huntdat, &crate::hands_edit::read_user())
}

/// The game's `_HANDS.TXT` under the player's rules `user`, except the
/// entries a build marked as the instance's (which `user` does not replace).
fn hands_under(huntdat: &Path, user: &c2_formats::hands::Hands) -> c2_formats::hands::Hands {
    let game = find_file(
        huntdat,
        c2_formats::hands::PATH.trim_start_matches("HUNTDAT/"),
    )
    .and_then(|p| std::fs::read(p).ok())
    .map(|b| c2_formats::hands::Hands::parse(&b))
    .unwrap_or_default();
    game.with_user(user)
}

/// Area `map`'s relief for its survey's 3D view (none: its `.MAP` or
/// `.RSC` can't be read; logged).
pub(super) fn relief(map: &Path) -> Option<c2_core::model::PreparedModel> {
    let read = || -> anyhow::Result<_> {
        let rsc = crate::area_view::sibling(map, "rsc")?;
        let m = c2_formats::map::parse_lean(&std::fs::read(map)?, Some(0))?;
        let r = c2_formats::rsc::parse(&std::fs::read(&rsc)?)?;
        Ok(super::terminal::relief::model(&m, &r))
    };
    read()
        .map_err(|e| tracing::warn!("{}: {e:#}", map.display()))
        .ok()
}

#[cfg(test)]
mod hands_tests {
    use super::*;
    use c2_formats::hands::{Hands, Rule};

    #[test]
    fn menu_art_follows_the_rules_by_the_files_hash() {
        let dir = std::env::temp_dir().join(format!("c2-pc-art-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("WEAPONS")).unwrap();
        std::fs::write(dir.join("WEAPONS/SNIPER.CAR"), b"synthetic").unwrap();
        let id = c2_mods::recipe::sha256(b"synthetic");
        let hands = Hands::parse(format!("model {id}\nmenu art\n").as_bytes());
        assert!(wants_menu_art(&dir, Some("sniper.car"), &hands));
        assert!(!wants_menu_art(&dir, Some("sniper.car"), &Hands::default()));
        assert!(!wants_menu_art(&dir, Some("missing.car"), &hands));
        assert!(!wants_menu_art(&dir, None, &hands));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// From a recipe's entry (as the launcher's editor writes it) through
    /// the build's `_HANDS.TXT` to what the armoury reads for the gun.
    #[test]
    fn a_menu_art_entry_in_the_recipe_turns_the_armoury_file_to_the_picture() {
        use c2_formats::model::{Face, Mesh, Vertex};
        let dir = std::env::temp_dir().join(format!("c2-pc-art-e2e-{}", std::process::id()));
        let huntdat = dir.join("HUNTDAT");
        std::fs::create_dir_all(huntdat.join("WEAPONS")).unwrap();
        let v = |x: f32| Vertex {
            x,
            y: 0.0,
            z: 0.0,
            owner: 0,
            hide: 0,
        };
        let car = c2_formats::car::Car {
            name_raw: [0; 32],
            mesh: Mesh {
                vertices: vec![v(0.0), v(1.0), v(2.0)],
                faces: vec![Face {
                    v: [0, 1, 2],
                    tu: [0; 3],
                    tv: [0; 3],
                    flags: 0,
                    dmask: 0,
                    distant: 0,
                    next: 0,
                    group: 0,
                    reserved: [0; 12],
                }],
                texture: vec![0; 16],
            },
            animations: Vec::new(),
            sounds: Vec::new(),
            anim_sounds: None,
            trailing: Vec::new(),
        };
        let bytes = c2_formats::car::write(&car);
        std::fs::write(huntdat.join("WEAPONS/RIFLE.CAR"), &bytes).unwrap();
        let entry = c2_mods::hands::ModelHands {
            model: c2_mods::recipe::sha256(&bytes),
            menu_art: true,
            ..Default::default()
        };
        // The build: the recipe's entry over the game's (here no) file.
        let mut vfs = c2_vfs::Vfs::new();
        assert!(c2_mods::hands::push(&mut vfs, &[entry]).unwrap());
        std::fs::write(
            huntdat.join("_HANDS.TXT"),
            vfs.read(c2_formats::hands::PATH).unwrap(),
        )
        .unwrap();
        let player = Hands::parse(
            format!("model {}\nkeep all\n", c2_mods::recipe::sha256(&bytes)).as_bytes(),
        );
        let hands = hands_under(&huntdat, &player);
        let mut s = Specimens {
            arm_models: vec![Some("rifle.car".into())],
            menu_art: vec![wants_menu_art(&huntdat, Some("rifle.car"), &hands)],
            arms: vec![Default::default()],
            hands,
            ..Default::default()
        };
        assert!(s.menu_art(0));
        assert!(
            s.arm_model(&huntdat, 0).is_none(),
            "the picture, not the model"
        );
        // Without the rule the model opens.
        s.menu_art = vec![false];
        assert!(s.arm_model(&huntdat, 0).is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_instances_entry_outranks_the_players_and_the_players_the_mods() {
        let dir = std::env::temp_dir().join(format!("c2-pc-hands-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("_HANDS.TXT"),
            "model sha256:aa\nscope instance\ndrop piece 1\nmodel sha256:bb\ndrop piece 2\n",
        )
        .unwrap();
        let user = Hands::parse(b"model sha256:aa\nkeep all\nmodel sha256:bb\nkeep all\n");
        let h = hands_under(&dir, &user);
        std::fs::remove_dir_all(&dir).ok();
        assert!(!h.rules_for("sha256:aa").any(|r| *r == Rule::KeepAll));
        assert!(h.rules_for("sha256:bb").any(|r| *r == Rule::KeepAll));
    }
}
