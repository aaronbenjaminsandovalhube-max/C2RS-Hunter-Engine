//! A recipe's `[settings.rules]` (the launcher's Advanced tab): the times
//! of day offered, settings fixed by the instance and spawn rules per area.
//! Written into the built game as `HUNTDAT/_RULES.TXT`
//! ([`c2_formats::rules`]), which every platform's menu and hunt read.
//! Nothing set: no file, and the game is as it was.
//!
//! Areas and animals are named as the balance editor lists them (area
//! titles, `_RES.TXT` names), so the rules survive add-ons being reordered;
//! names the built game doesn't have are skipped.
//!
//! ```toml
//! [settings.rules]
//! times = ["day"]                 # empty: dawn, day and night
//! hidden = ["Tyrannosaurus Rex"]  # not in the hunt menu; still a secret
//! offered = ["Moschops"]          # a scored aquatic listed in the hunt menu
//! scuba_gear = true               # the gear page offers scuba gear
//! advanced_dhc_ui = true          # the launcher's "Advanced DHC OS UI: Always On"
//!
//! [settings.rules.locks]          # fixed, and hidden from the in-game menus
//! dynamic_time = false
//! secret_dinos = 4
//! survival_budget = 500           # survival's starting points (the launcher's)
//!
//! [settings.rules.survival]       # the launcher's survival setup
//! waves = "scripted"              # Modded and Hardcore: "budget" (default) or "scripted"
//! animals = "vanilla"             # their animals: "both" (default), "vanilla" or "modded"
//! hardcore = true                 # Hardcore survival offered
//!
//! [[settings.rules.areas]]
//! area = "Vengar Peninsula"
//! max_huntable = 3                # at most 3 of the picked animals
//!
//! [[settings.rules.secrets]]
//! animal = "Tyrannosaurus Rex"
//! count = 2
//! areas = ["Vengar Peninsula"]    # empty: every area
//! ```

use serde::{Deserialize, Serialize};

use c2_formats::rules::{self as fmt, Lock};
use c2_vfs::{MemBackend, Vfs};

use crate::ModError;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// `dawn`, `day`, `night`: the ones offered (empty: all three).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub times: Vec<String>,
    #[serde(skip_serializing_if = "Locks::is_empty")]
    pub locks: Locks,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<AreaRule>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<SecretRule>,
    /// Animals kept off the hunt menu (they can still spawn as secrets).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// Scored aquatic animals listed in the hunt menu (Variant manager:
    /// "allow selectable in hunt menu").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub offered: Vec<String>,
    /// The gear page offers scuba gear (not in the original; hidden
    /// unless set).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub scuba_gear: bool,
    /// The Advanced DHC OS UI forced on, its in-game switch fixed (the
    /// launcher's "Always On"; it applies only while DHC OS is on).
    /// Presentation only: it is not a lock and turns on no rule.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub advanced_dhc_ui: bool,
    /// Survival's setup (the launcher's Game modes > Survival mode); the
    /// starting budget is `locks.survival_budget`.
    #[serde(skip_serializing_if = "Survival::is_default")]
    pub survival: Survival,
}

/// `[settings.rules.survival]`: how Modded and Hardcore survival are set up
/// (Classic is always the same). Missing keys: the game as it was.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Survival {
    /// `budget` (random from a starting budget) or `scripted` (the
    /// instance's waves file).
    #[serde(with = "waves_key", skip_serializing_if = "is_default")]
    pub waves: fmt::SurvivalWaves,
    /// `both`, `vanilla` (stock animals) or `modded` (installed non-stock).
    #[serde(with = "animals_key", skip_serializing_if = "is_default")]
    pub animals: fmt::SurvivalAnimals,
    /// Hardcore survival offered (the player can turn it off in game).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hardcore: bool,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl Survival {
    pub fn is_default(&self) -> bool {
        *self == Survival::default()
    }

    /// The file's form.
    pub fn to_format(self) -> fmt::SurvivalSetup {
        fmt::SurvivalSetup {
            waves: self.waves,
            animals: self.animals,
            hardcore: self.hardcore,
        }
    }
}

/// A value kept by its key (`SurvivalWaves::key`, `SurvivalAnimals::key`).
macro_rules! key_serde {
    ($module:ident, $ty:ty, $what:literal) => {
        mod $module {
            use serde::{de::Error, Deserialize, Deserializer, Serializer};

            pub fn serialize<S: Serializer>(v: &$ty, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(v.key())
            }

            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<$ty, D::Error> {
                let k = String::deserialize(d)?;
                <$ty>::from_key(&k).ok_or_else(|| {
                    let all: Vec<&str> = <$ty>::ALL.iter().map(|v| v.key()).collect();
                    D::Error::custom(format!("{} {k:?}: one of {}", $what, all.join(", ")))
                })
            }
        }
    };
}
key_serde!(
    waves_key,
    c2_formats::rules::SurvivalWaves,
    "survival waves"
);
key_serde!(
    animals_key,
    c2_formats::rules::SurvivalAnimals,
    "survival animals"
);

/// Settings fixed by the instance; `None`: the player's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Locks {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic_time: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advanced_observer: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_ammo: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile_radar: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teleport: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_huntable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret_dinos: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub survival_budget: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret_radar: Option<bool>,
    /// Blood sprays and trails. Kept in Play Vanilla ([`Lock::CONTENT`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blood: Option<bool>,
    /// The death camera. Kept in Play Vanilla ([`Lock::CONTENT`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub death_animation: Option<bool>,
}

/// One locked setting's value, as the file keeps it.
pub enum LockValue<'a> {
    Switch(&'a mut Option<bool>),
    Number(&'a mut Option<u32>),
}

impl Locks {
    pub fn is_empty(&self) -> bool {
        *self == Locks::default()
    }

    /// The field kept for `l`.
    pub fn field(&mut self, l: Lock) -> LockValue<'_> {
        match l {
            Lock::DynamicTime => LockValue::Switch(&mut self.dynamic_time),
            Lock::AdvancedObserver => LockValue::Switch(&mut self.advanced_observer),
            Lock::MultiAmmo => LockValue::Switch(&mut self.multi_ammo),
            Lock::MobileRadar => LockValue::Switch(&mut self.mobile_radar),
            Lock::Teleport => LockValue::Switch(&mut self.teleport),
            Lock::AllHuntable => LockValue::Switch(&mut self.all_huntable),
            Lock::SecretDinos => LockValue::Number(&mut self.secret_dinos),
            Lock::SurvivalBudget => LockValue::Number(&mut self.survival_budget),
            Lock::SecretRadar => LockValue::Switch(&mut self.secret_radar),
            Lock::Blood => LockValue::Switch(&mut self.blood),
            Lock::DeathAnimation => LockValue::Switch(&mut self.death_animation),
        }
    }

    /// Only the locks Play Vanilla keeps ([`Lock::CONTENT`]).
    pub fn content(&self) -> Locks {
        Locks {
            blood: self.blood,
            death_animation: self.death_animation,
            ..Locks::default()
        }
    }

    /// Every locked setting and its value.
    pub fn list(&self) -> Vec<(Lock, i32)> {
        let mut me = self.clone();
        Lock::ALL
            .into_iter()
            .filter_map(|l| match me.field(l) {
                LockValue::Switch(v) => v.map(|b| (l, i32::from(b))),
                LockValue::Number(v) => v.map(|n| (l, n.min(i32::MAX as u32) as i32)),
            })
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AreaRule {
    pub area: String,
    /// At most this many of the picked animals spawn there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_huntable: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SecretRule {
    pub animal: String,
    pub count: u32,
    /// Area names; empty: every area.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<String>,
}

impl Rules {
    pub fn is_empty(&self) -> bool {
        self.to_format(&[]).is_empty() && self.areas.is_empty() && self.secrets.is_empty()
    }

    /// The file's form; `maps` gives each area name's map (names it lacks
    /// are skipped).
    pub fn to_format(&self, maps: &[(String, String)]) -> fmt::Rules {
        let map = |name: &str| {
            maps.iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
                .map(|(_, m)| m.clone())
        };
        let mut times = 0u8;
        for t in &self.times {
            if let Some(i) = fmt::TIMES.iter().position(|x| x.eq_ignore_ascii_case(t)) {
                times |= 1 << i;
            }
        }
        fmt::Rules {
            times: if times == 7 { 0 } else { times },
            locks: self.locks.list(),
            huntable: self
                .areas
                .iter()
                .filter_map(|a| Some((map(&a.area)?, a.max_huntable?)))
                .collect(),
            secrets: self
                .secrets
                .iter()
                .filter(|s| s.count > 0 && !s.animal.trim().is_empty())
                .filter_map(|s| {
                    let areas: Vec<String> = s.areas.iter().filter_map(|a| map(a)).collect();
                    // Every area it named is gone: it spawns nowhere.
                    (s.areas.is_empty() || !areas.is_empty()).then(|| fmt::Secret {
                        name: s.animal.trim().into(),
                        count: s.count,
                        areas,
                    })
                })
                .collect(),
            hidden: self
                .hidden
                .iter()
                .map(|h| h.trim().to_string())
                .filter(|h| !h.is_empty())
                .collect(),
            offered: self
                .offered
                .iter()
                .map(|h| h.trim().to_string())
                .filter(|h| !h.is_empty())
                .collect(),
            hunt: Default::default(),
            survival: false,
            survival_setup: self.survival.to_format(),
            scuba: self.scuba_gear,
            advanced_dhc_ui: self.advanced_dhc_ui,
        }
    }

    /// The layer to put over the built game in `vfs`; `None` when the
    /// rules change nothing there.
    pub fn layer(&self, vfs: &Vfs) -> Result<Option<MemBackend>, ModError> {
        self.layer_with(vfs, Default::default())
    }

    /// [`Rules::layer`], with the hardcore hunt ruleset's lines in the file.
    pub fn layer_with(
        &self,
        vfs: &Vfs,
        hunt: c2_formats::hardcore::Hunt,
    ) -> Result<Option<MemBackend>, ModError> {
        let maps = if self.areas.is_empty() && self.secrets.is_empty() {
            Vec::new()
        } else {
            crate::balance::area_maps(vfs)?
        };
        let mut f = self.to_format(&maps);
        f.hunt = hunt;
        if f.is_empty() {
            return Ok(None);
        }
        let mut m = MemBackend::new();
        m.insert(fmt::PATH, f.to_text().into_bytes());
        Ok(Some(m))
    }

    /// Puts the layer over `vfs` (nothing when it changes nothing). True
    /// when it did.
    pub fn push(&self, vfs: &mut Vfs) -> Result<bool, ModError> {
        self.push_with(vfs, Default::default())
    }

    /// [`Rules::push`], with the hardcore hunt ruleset's lines in the file.
    pub fn push_with(
        &self,
        vfs: &mut Vfs,
        hunt: c2_formats::hardcore::Hunt,
    ) -> Result<bool, ModError> {
        Ok(match self.layer_with(vfs, hunt)? {
            Some(l) => {
                vfs.push("rules", Box::new(l));
                true
            }
            None => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipe_section_becomes_the_rules_file() {
        let r: Rules = toml::from_str(
            r#"
            times = ["night", "dawn"]
            scuba_gear = true
            [locks]
            dynamic_time = false
            secret_dinos = 4
            [[areas]]
            area = "Ravan"
            max_huntable = 3
            [[areas]]
            area = "Gone"
            max_huntable = 1
            [[secrets]]
            animal = "Rex"
            count = 2
            areas = ["Ravan"]
            [[secrets]]
            animal = "Raptor"
            count = 1
            [[secrets]]
            animal = "Lost"
            count = 1
            areas = ["Gone"]
            "#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let maps = [("Ravan".to_string(), "area2".to_string())];
        let f = r.to_format(&maps);
        assert_eq!(f.times, 0b101);
        assert!(f.scuba, "scuba_gear offers the gear");
        assert_eq!(f.locks, [(Lock::DynamicTime, 0), (Lock::SecretDinos, 4)]);
        assert_eq!(f.huntable, [("area2".to_string(), 3)]);
        assert_eq!(f.secrets.len(), 2, "a secret only on gone areas is dropped");
        assert_eq!(f.secrets[0].areas, ["area2"]);
        assert!(f.secrets[1].areas.is_empty());
        assert_eq!(
            toml::from_str::<Rules>(&toml::to_string(&r).unwrap_or_default()).ok(),
            Some(r)
        );
    }

    /// The Always On lock writes its own line and nothing else: no lock,
    /// no rule.
    #[test]
    fn the_advanced_ui_lock_writes_only_its_line() {
        let r: Rules = toml::from_str("advanced_dhc_ui = true").unwrap_or_else(|e| panic!("{e}"));
        let f = r.to_format(&[]);
        assert_eq!(
            f,
            fmt::Rules {
                advanced_dhc_ui: true,
                ..fmt::Rules::default()
            }
        );
        assert!(!r.is_empty(), "the file is written");
    }

    /// The launcher's survival setup reaches the rules file; a recipe
    /// without it is the game as it was and writes nothing.
    #[test]
    fn the_survival_setup_round_trips_and_reaches_the_rules_file() {
        let r: Rules = toml::from_str(
            "[locks]\nsurvival_budget = 400\n\
             [survival]\nwaves = \"scripted\"\nanimals = \"modded\"\nhardcore = true\n",
        )
        .expect("recipe");
        let want = Survival {
            waves: fmt::SurvivalWaves::Scripted,
            animals: fmt::SurvivalAnimals::Modded,
            hardcore: true,
        };
        assert_eq!(r.survival, want);
        let f = r.to_format(&[]);
        assert_eq!(f.survival_setup, want.to_format());
        assert_eq!(f.locks, [(Lock::SurvivalBudget, 400)]);
        assert_eq!(fmt::Rules::parse(f.to_text().as_bytes()), f);
        let text = toml::to_string(&r).expect("toml");
        assert!(text.contains("[survival]") && text.contains("waves = \"scripted\""));
        assert_eq!(toml::from_str::<Rules>(&text).expect("again"), r);
        // Each value alone.
        for animals in fmt::SurvivalAnimals::ALL {
            let one = Rules {
                survival: Survival {
                    animals,
                    ..Survival::default()
                },
                ..Rules::default()
            };
            let text = toml::to_string(&one).expect("toml");
            assert_eq!(toml::from_str::<Rules>(&text).expect("again"), one);
        }
        // A recipe from before: defaults, no `[survival]` written, no file.
        let old: Rules = toml::from_str("[locks]\nteleport = true\n").expect("recipe");
        assert!(old.survival.is_default());
        assert!(!toml::to_string(&old).expect("toml").contains("survival"));
        assert!(Rules::default().is_empty());
        // A bad value is reported, naming the choices.
        let bad = toml::from_str::<Rules>("[survival]\nwaves = \"never\"\n");
        assert!(bad.is_err_and(|e| e.to_string().contains("budget, scripted")));
    }

    #[test]
    fn area_titles_become_map_names_in_the_built_game() {
        let mut m = MemBackend::new();
        m.insert(
            "HUNTDAT/_RES.TXT",
            b"prices {\n area = 10\n area = 20\n}\n.\n".to_vec(),
        );
        m.insert("HUNTDAT/MENU/TXT/AREA2.TXT", b"Fern Valley\r\n".to_vec());
        let mut vfs = Vfs::new();
        vfs.push("game", Box::new(m));
        let r = Rules {
            areas: vec![AreaRule {
                area: "fern valley".into(),
                max_huntable: Some(2),
            }],
            hidden: vec!["Rex".into()],
            offered: vec![" Moschops ".into()],
            ..Rules::default()
        };
        assert!(r.push(&mut vfs).unwrap_or(false));
        let f = fmt::Rules::parse(&vfs.read(fmt::PATH).unwrap_or_default());
        assert_eq!(f.max_huntable("AREA2"), Some(2));
        assert_eq!(f.hidden, ["Rex"]);
        assert_eq!(f.offered, ["Moschops"]);
    }

    #[test]
    fn nothing_set_writes_nothing() {
        let r = Rules {
            times: vec!["dawn".into(), "day".into(), "night".into()],
            ..Rules::default()
        };
        assert!(r.is_empty());
        let vfs = Vfs::new();
        assert!(r.layer(&vfs).ok().flatten().is_none());
    }

    #[test]
    fn the_secret_radar_lock_reaches_the_rules_file_and_absent_means_the_players() {
        let on: Rules = toml::from_str("[locks]\nsecret_radar = false\n").expect("recipe");
        assert_eq!(on.locks.secret_radar, Some(false));
        let f = on.to_format(&[]);
        assert_eq!(f.locks, [(Lock::SecretRadar, 0)]);
        // The recipe form round-trips.
        let text = toml::to_string(&on).expect("toml");
        assert_eq!(toml::from_str::<Rules>(&text).expect("again"), on);
        // A recipe written before the key: no lock, no file.
        let old: Rules = toml::from_str("[locks]\nteleport = true\n").expect("recipe");
        assert_eq!(old.locks.secret_radar, None);
        assert!(!old.to_format(&[]).is_locked(Lock::SecretRadar));
        assert!(Rules::default().is_empty());
    }

    #[test]
    fn the_blood_and_death_animation_locks_reach_the_rules_file() {
        let r: Rules =
            toml::from_str("[locks]\nblood = false\ndeath_animation = false\nteleport = true\n")
                .expect("recipe");
        let f = r.to_format(&[]);
        assert_eq!(
            f.locks,
            [
                (Lock::Teleport, 1),
                (Lock::Blood, 0),
                (Lock::DeathAnimation, 0)
            ]
        );
        assert_eq!(fmt::Rules::parse(f.to_text().as_bytes()).locks, f.locks);
        let text = toml::to_string(&r).expect("toml");
        assert_eq!(toml::from_str::<Rules>(&text).expect("again"), r);
        assert_eq!(
            r.locks.content().list(),
            [(Lock::Blood, 0), (Lock::DeathAnimation, 0)]
        );
        // Alone, they write the file; unlocked, nothing.
        let on: Rules = toml::from_str("[locks]\nblood = true\n").expect("recipe");
        assert!(!on.is_empty());
        assert_eq!(on.to_format(&[]).locks, [(Lock::Blood, 1)]);
    }
}
