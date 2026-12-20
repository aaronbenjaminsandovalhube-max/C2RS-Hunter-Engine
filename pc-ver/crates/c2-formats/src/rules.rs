//! `HUNTDAT/_RULES.TXT`: an instance's own rules (not in the original
//! game). The launcher writes it from a recipe's `[settings.rules]` (its
//! Advanced tab); every platform's menu and hunt read it. When the file is
//! missing, nothing differs from the game.
//!
//! One rule per line, `key value...`; `;` starts a comment. Areas are named
//! by their map's file name without extension (`AREA3`, or a `.c2map`'s);
//! `*` is every area. Animal names are the rest of the line, as `_RES.TXT`
//! names them (case ignored; `Raptor #2` is the second one named Raptor):
//!
//! ```text
//! times day night            ; times of day offered: dawn, day, night
//! lock dynamic_time 0        ; setting fixed and hidden from the menus
//! lock secret_dinos 4
//! area AREA2 huntable 3      ; at most 3 of the picked animals on AREA2
//! secret 2 AREA1,AREA3 Tyrannosaurus   ; 2 more on AREA1 and AREA3
//! secret 1 * Velociraptor
//! hide Tyrannosaurus         ; in the game, but not in the hunt menu
//! offer Moschops             ; a scored aquatic listed in the hunt menu
//! hunt max_firearms 2        ; the hardcore hunt ruleset ([`crate::hardcore`])
//! survival                   ; survival offered (the launcher's switch)
//! survival_waves scripted    ; Modded and Hardcore waves: budget or scripted
//! survival_animals vanilla   ; their animals: both, vanilla or modded
//! survival_hardcore          ; Hardcore survival offered (the player may turn it off)
//! advanced_dhc_ui            ; the Advanced DHC OS UI always on (presentation only)
//! ```
//!
//! Survival is offered only with the `survival` line (or a game built from
//! the mobile APK, whose menus always offer it). The `survival_*` lines are
//! the launcher's survival setup ([`SurvivalSetup`]); the starting budget is
//! `lock survival_budget`.

#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};

/// The path the rules are read from.
pub const PATH: &str = "HUNTDAT/_RULES.TXT";

/// The times of day, in the menus' order (`0` dawn, `1` day, `2` night).
pub const TIMES: [&str; 3] = ["dawn", "day", "night"];

/// The settings an instance can fix (and hide from the in-game menus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lock {
    DynamicTime,
    AdvancedObserver,
    MultiAmmo,
    MobileRadar,
    Teleport,
    AllHuntable,
    /// A count (0..=255): unpicked huntable animals per map.
    SecretDinos,
    /// Points (0: from the menu's prices).
    SurvivalBudget,
    /// Whether huntable animals nothing marks, and picked animals marked
    /// `radar = FALSE`, still show on the radar (blue).
    SecretRadar,
    /// Blood sprays and wounded animals' trails.
    Blood,
    /// The death camera, with the kill animation it shows (off: a black
    /// screen and the prompt at once).
    DeathAnimation,
}

impl Lock {
    /// The locks on what a hunt shows rather than how it plays: kept in
    /// Play Vanilla and in force in every mode, on every platform.
    pub const CONTENT: [Lock; 2] = [Lock::Blood, Lock::DeathAnimation];

    pub const ALL: [Lock; 11] = [
        Lock::DynamicTime,
        Lock::AdvancedObserver,
        Lock::MultiAmmo,
        Lock::MobileRadar,
        Lock::Teleport,
        Lock::AllHuntable,
        Lock::SecretDinos,
        Lock::SurvivalBudget,
        Lock::SecretRadar,
        Lock::Blood,
        Lock::DeathAnimation,
    ];

    /// The file's (and the recipe's) name for it.
    pub fn key(self) -> &'static str {
        match self {
            Lock::DynamicTime => "dynamic_time",
            Lock::AdvancedObserver => "advanced_observer",
            Lock::MultiAmmo => "multi_ammo",
            Lock::MobileRadar => "mobile_radar",
            Lock::Teleport => "teleport",
            Lock::AllHuntable => "all_huntable",
            Lock::SecretDinos => "secret_dinos",
            Lock::SurvivalBudget => "survival_budget",
            Lock::SecretRadar => "secret_radar",
            Lock::Blood => "blood",
            Lock::DeathAnimation => "death_animation",
        }
    }

    pub fn from_key(k: &str) -> Option<Lock> {
        Lock::ALL
            .into_iter()
            .find(|l| l.key().eq_ignore_ascii_case(k))
    }

    /// An on/off setting (the rest are numbers).
    pub fn is_switch(self) -> bool {
        !matches!(self, Lock::SecretDinos | Lock::SurvivalBudget)
    }

    /// One of [`Lock::CONTENT`].
    pub fn is_content(self) -> bool {
        Lock::CONTENT.contains(&self)
    }
}

/// Who Modded and Hardcore survival's waves are (Classic always follows
/// its script).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SurvivalWaves {
    /// Bought at random from a starting budget growing each wave.
    #[default]
    Budget,
    /// The waves file's script (the built-in list without one).
    Scripted,
}

/// Which animals Modded and Hardcore survival send (water animals never).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SurvivalAnimals {
    /// Every eligible animal.
    #[default]
    Both,
    /// The stock animals only (exact stock identity).
    Vanilla,
    /// Installed animals that are not stock.
    Modded,
}

impl SurvivalWaves {
    pub const ALL: [Self; 2] = [Self::Budget, Self::Scripted];

    /// The file's (and the recipe's) name for it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Budget => "budget",
            Self::Scripted => "scripted",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|v| v.key().eq_ignore_ascii_case(k))
    }
}

impl SurvivalAnimals {
    pub const ALL: [Self; 3] = [Self::Both, Self::Vanilla, Self::Modded];

    /// The file's (and the recipe's) name for it.
    pub fn key(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::Vanilla => "vanilla",
            Self::Modded => "modded",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|v| v.key().eq_ignore_ascii_case(k))
    }
}

/// The launcher's survival setup for an instance (Game modes > Survival
/// mode). The default is the game as it was: Modded buys its waves from
/// every eligible animal, and Hardcore survival is not offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SurvivalSetup {
    pub waves: SurvivalWaves,
    pub animals: SurvivalAnimals,
    /// Hardcore survival offered beside Classic and Modded; the player can
    /// still turn it off in the game's options.
    pub hardcore: bool,
}

/// Extra unpicked animals of one kind, placed at random on some areas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Secret {
    pub name: String,
    pub count: u32,
    /// Map names; empty: every area.
    pub areas: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// Bit per time of day offered ([`TIMES`]); 0 (or a file without the
    /// line): all three.
    pub times: u8,
    /// Settings fixed by the instance, sorted, one per setting.
    pub locks: Vec<(Lock, i32)>,
    /// Per area (map name): at most this many of the picked animals.
    pub huntable: Vec<(String, u32)>,
    pub secrets: Vec<Secret>,
    /// Animals kept off the hunt menu (they still roam, as secrets).
    pub hidden: Vec<String>,
    /// Scored aquatic animals listed in the hunt menu without "All dinos
    /// huntable" (the `offer` lines). Unscored ones are never offered.
    pub offered: Vec<String>,
    /// The hardcore hunt ruleset (`hunt` lines); default: every rule off.
    pub hunt: crate::hardcore::Hunt,
    /// Survival is offered in the menus (the `survival` line, the
    /// launcher's switch; off without it).
    pub survival: bool,
    /// The launcher's survival setup (the `survival_*` lines).
    pub survival_setup: SurvivalSetup,
    /// The scuba gear is offered on the gear page (the `scuba` line, the
    /// recipe's `scuba_gear`; hidden without it).
    pub scuba: bool,
    /// The Advanced DHC OS UI is always on while DHC OS is (the
    /// `advanced_dhc_ui` line, the launcher's "Always On" lock): the
    /// in-game switch is fixed and hidden. Presentation only: no lock, no
    /// rule, nothing in the hunt follows from it.
    pub advanced_dhc_ui: bool,
}

/// Whether map `stem` is one of `areas` (empty: every area).
fn names_area(areas: &[String], stem: &str) -> bool {
    areas.is_empty()
        || areas
            .iter()
            .any(|a| a == "*" || a.eq_ignore_ascii_case(stem))
}

/// Whether `list` names the `i`-th animal of `names` (the second "Raptor"
/// is "Raptor #2").
fn names_entry(list: &[String], names: &[String], i: usize) -> bool {
    let Some(name) = names.get(i).map(|n| n.trim()) else {
        return false;
    };
    let n = 1 + names[..i]
        .iter()
        .filter(|m| m.trim().eq_ignore_ascii_case(name))
        .count();
    list.iter().any(|h| {
        let h = h.trim();
        match h
            .rsplit_once(" #")
            .map(|(a, k)| (a.trim(), k.parse::<usize>()))
        {
            Some((a, Ok(k))) if a.eq_ignore_ascii_case(name) => k == n,
            _ => n == 1 && h.eq_ignore_ascii_case(name),
        }
    })
}

impl Rules {
    pub fn is_empty(&self) -> bool {
        *self == Rules::default()
    }

    /// Whether time `t` (0 dawn, 1 day, 2 night) is offered.
    pub fn time_allowed(&self, t: usize) -> bool {
        t < 3 && (self.times & 7 == 0 || self.times & (1 << t) != 0)
    }

    /// `t` if it is offered, else the first time that is (day first).
    pub fn allowed_time(&self, t: usize) -> usize {
        if self.time_allowed(t) {
            return t;
        }
        [1, 0, 2]
            .into_iter()
            .find(|&t| self.time_allowed(t))
            .unwrap_or(1)
    }

    /// The value `l` is fixed at, if the instance fixes it.
    pub fn lock(&self, l: Lock) -> Option<i32> {
        self.locks.iter().find(|(k, _)| *k == l).map(|&(_, v)| v)
    }

    pub fn is_locked(&self, l: Lock) -> bool {
        self.lock(l).is_some()
    }

    /// `l`'s value: the locked one, else `own` (the player's).
    pub fn value(&self, l: Lock, own: i32) -> i32 {
        self.lock(l).unwrap_or(own)
    }

    /// At most how many picked animals map `stem` gets.
    pub fn max_huntable(&self, stem: &str) -> Option<u32> {
        self.huntable
            .iter()
            .find(|(a, _)| a.eq_ignore_ascii_case(stem))
            .map(|&(_, n)| n)
    }

    /// The extra animals for map `stem`.
    pub fn secrets_on<'a>(&'a self, stem: &'a str) -> impl Iterator<Item = &'a Secret> + 'a {
        self.secrets
            .iter()
            .filter(move |s| s.count > 0 && names_area(&s.areas, stem))
    }

    /// Whether the hunt menu's `i`-th animal of `names` is kept off it
    /// (the second "Raptor" is "Raptor #2").
    pub fn hides(&self, names: &[String], i: usize) -> bool {
        names_entry(&self.hidden, names, i)
    }

    /// Whether the `i`-th animal of `names` is one the instance lists in the
    /// hunt menu (`offer`), matched as [`Rules::hides`] does.
    pub fn offers(&self, names: &[String], i: usize) -> bool {
        names_entry(&self.offered, names, i)
    }

    /// Reads the file. Unknown keys and bad values are skipped, so a newer
    /// file still loads.
    pub fn parse(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let mut r = Self::default();
        for line in text.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            let mut words = line.split_whitespace();
            let Some(key) = words.next() else { continue };
            match key.to_ascii_lowercase().as_str() {
                "times" => {
                    for w in words {
                        if let Some(i) = TIMES.iter().position(|t| t.eq_ignore_ascii_case(w)) {
                            r.times |= 1 << i;
                        }
                    }
                }
                "lock" => {
                    let (Some(l), Some(v)) = (
                        words.next().and_then(Lock::from_key),
                        words.next().and_then(|v| v.parse::<i32>().ok()),
                    ) else {
                        continue;
                    };
                    r.locks.retain(|(k, _)| *k != l);
                    r.locks.push((l, v));
                }
                "area" => {
                    let (Some(a), Some(k), Some(n)) = (words.next(), words.next(), words.next())
                    else {
                        continue;
                    };
                    if let (true, Ok(n)) = (k.eq_ignore_ascii_case("huntable"), n.parse()) {
                        r.huntable.retain(|(b, _)| !b.eq_ignore_ascii_case(a));
                        r.huntable.push((a.into(), n));
                    }
                }
                "secret" => {
                    let (Some(Ok(count)), Some(areas)) =
                        (words.next().map(str::parse::<u32>), words.next())
                    else {
                        continue;
                    };
                    let name = words.collect::<Vec<_>>().join(" ");
                    if name.is_empty() {
                        continue;
                    }
                    let areas = areas
                        .split(',')
                        .map(str::trim)
                        .filter(|a| !a.is_empty() && *a != "*")
                        .map(String::from)
                        .collect();
                    r.secrets.push(Secret { name, count, areas });
                }
                "hide" => {
                    let name = words.collect::<Vec<_>>().join(" ");
                    if !name.is_empty() {
                        r.hidden.push(name);
                    }
                }
                "offer" => {
                    let name = words.collect::<Vec<_>>().join(" ");
                    if !name.is_empty() {
                        r.offered.push(name);
                    }
                }
                "hunt" => r.hunt.parse_line(words),
                "survival" => r.survival = true,
                "survival_waves" => {
                    if let Some(w) = words.next().and_then(SurvivalWaves::from_key) {
                        r.survival_setup.waves = w;
                    }
                }
                "survival_animals" => {
                    if let Some(a) = words.next().and_then(SurvivalAnimals::from_key) {
                        r.survival_setup.animals = a;
                    }
                }
                "survival_hardcore" => r.survival_setup.hardcore = true,
                "scuba" => r.scuba = true,
                "advanced_dhc_ui" => r.advanced_dhc_ui = true,
                _ => {}
            }
        }
        r.locks.sort();
        r
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        let mut s = String::from("; Instance rules (from the recipe's [settings.rules])\n");
        if self.times & 7 != 0 && self.times & 7 != 7 {
            let t: Vec<&str> = (0..3)
                .filter(|&i| self.times & (1 << i) != 0)
                .map(|i| TIMES[i])
                .collect();
            s += &format!("times {}\n", t.join(" "));
        }
        for (l, v) in &self.locks {
            s += &format!("lock {} {v}\n", l.key());
        }
        for (a, n) in &self.huntable {
            s += &format!("area {a} huntable {n}\n");
        }
        for x in &self.secrets {
            let areas = if x.areas.is_empty() {
                String::from("*")
            } else {
                x.areas.join(",")
            };
            s += &format!("secret {} {areas} {}\n", x.count, x.name);
        }
        for h in &self.hidden {
            s += &format!("hide {h}\n");
        }
        for o in &self.offered {
            s += &format!("offer {o}\n");
        }
        self.hunt.lines(&mut s);
        if self.survival {
            s += "survival\n";
        }
        let setup = self.survival_setup;
        if setup.waves != SurvivalWaves::default() {
            s += &format!("survival_waves {}\n", setup.waves.key());
        }
        if setup.animals != SurvivalAnimals::default() {
            s += &format!("survival_animals {}\n", setup.animals.key());
        }
        if setup.hardcore {
            s += "survival_hardcore\n";
        }
        if self.scuba {
            s += "scuba\n";
        }
        if self.advanced_dhc_ui {
            s += "advanced_dhc_ui\n";
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Rules {
        Rules {
            times: 0b110,
            locks: vec![(Lock::DynamicTime, 0), (Lock::SecretDinos, 4)],
            huntable: vec![("AREA2".into(), 3)],
            secrets: vec![
                Secret {
                    name: "Tyrannosaurus Rex".into(),
                    count: 2,
                    areas: vec!["AREA1".into(), "AREA3".into()],
                },
                Secret {
                    name: "Velociraptor".into(),
                    count: 1,
                    areas: vec![],
                },
            ],
            hidden: vec!["Raptor #2".into(), "Rex".into()],
            offered: vec!["Moschops".into(), "Raptor #2".into()],
            survival: true,
            scuba: true,
            advanced_dhc_ui: true,
            ..Rules::default()
        }
    }

    #[test]
    fn round_trips_through_text() {
        let r = sample();
        assert_eq!(Rules::parse(r.to_text().as_bytes()), r);
        assert!(Rules::parse(Rules::default().to_text().as_bytes()).is_empty());
    }

    #[test]
    fn times_fall_back_to_one_offered() {
        let r = sample();
        assert!(!r.time_allowed(0));
        assert_eq!(r.allowed_time(0), 1);
        let night = Rules {
            times: 0b100,
            ..Rules::default()
        };
        assert_eq!(night.allowed_time(1), 2);
        assert!(Rules::default().time_allowed(0), "no line: all offered");
    }

    #[test]
    fn locks_areas_and_secrets_are_looked_up_by_name() {
        let r = sample();
        assert_eq!(r.value(Lock::DynamicTime, 1), 0);
        assert_eq!(r.value(Lock::Teleport, 1), 1);
        assert_eq!(r.max_huntable("area2"), Some(3));
        assert_eq!(r.max_huntable("AREA1"), None);
        let on1: Vec<&str> = r.secrets_on("AREA1").map(|s| s.name.as_str()).collect();
        assert_eq!(on1, ["Tyrannosaurus Rex", "Velociraptor"]);
        assert_eq!(r.secrets_on("AREA2").count(), 1);
    }

    #[test]
    fn hidden_animals_are_matched_by_name_and_number() {
        let r = sample();
        let names: Vec<String> = ["Raptor", "rex", "Raptor", "Trike"]
            .map(String::from)
            .to_vec();
        let hidden: Vec<usize> = (0..5).filter(|&i| r.hides(&names, i)).collect();
        assert_eq!(hidden, [1, 2]);
    }

    #[test]
    fn offered_animals_are_matched_like_hidden_ones_including_numbers() {
        let r = sample();
        let names: Vec<String> = ["Raptor", "Moschops", "Raptor", "Trike"]
            .map(String::from)
            .to_vec();
        let offered: Vec<usize> = (0..5).filter(|&i| r.offers(&names, i)).collect();
        assert_eq!(offered, [1, 2]);
        assert!(!Rules::default().offers(&names, 1));
    }

    #[test]
    fn the_advanced_ui_lock_is_its_own_line_and_locks_nothing() {
        let r = Rules::parse(b"advanced_dhc_ui ; the launcher's Always On\n");
        assert!(r.advanced_dhc_ui && !r.is_empty());
        assert!(r.locks.is_empty() && !r.survival && !r.scuba && r.hunt.is_empty());
        assert!(!Rules::parse(b"times day\n").advanced_dhc_ui);
    }

    #[test]
    fn survival_is_off_without_its_line() {
        assert!(!Rules::parse(b"times day\n").survival);
        assert!(Rules::parse(b"survival ; the launcher's switch\n").survival);
        assert!(!Rules::parse(b"survival\n").is_empty());
    }

    #[test]
    fn the_survival_setup_round_trips_and_defaults_to_the_game_as_it_was() {
        let r = Rules::parse(
            b"survival_waves Scripted\nsurvival_animals vanilla\nsurvival_hardcore\n\
              lock survival_budget 300\n",
        );
        let setup = SurvivalSetup {
            waves: SurvivalWaves::Scripted,
            animals: SurvivalAnimals::Vanilla,
            hardcore: true,
        };
        assert_eq!(r.survival_setup, setup);
        assert_eq!(r.lock(Lock::SurvivalBudget), Some(300));
        assert!(!r.survival, "the setup does not offer survival by itself");
        assert_eq!(Rules::parse(r.to_text().as_bytes()), r);
        for a in SurvivalAnimals::ALL {
            let r = Rules {
                survival_setup: SurvivalSetup {
                    animals: a,
                    ..setup
                },
                ..Rules::default()
            };
            assert_eq!(Rules::parse(r.to_text().as_bytes()), r);
        }
        // A file from before the setup, and bad values: the defaults
        // (budget waves, every eligible animal, no Hardcore).
        let old = Rules::parse(b"survival\nsurvival_waves never\nsurvival_animals\n");
        assert_eq!(old.survival_setup, SurvivalSetup::default());
        assert_eq!(old.survival_setup.waves, SurvivalWaves::Budget);
        assert_eq!(old.survival_setup.animals, SurvivalAnimals::Both);
        assert!(!old.survival_setup.hardcore);
        // The defaults write no line.
        assert!(!Rules::default().to_text().contains("survival"));
    }

    #[test]
    fn unknown_and_bad_lines_are_skipped() {
        let r = Rules::parse(b"lock nonsense 1\nlock teleport x\nsecret two * Rex\nfoo\n");
        assert!(r.is_empty());
    }

    #[test]
    fn the_secret_radar_lock_round_trips_and_older_files_lack_it() {
        let r = Rules::parse(b"lock secret_radar 0\n");
        assert_eq!(r.locks, [(Lock::SecretRadar, 0)]);
        assert!(r.is_locked(Lock::SecretRadar));
        assert!(Lock::SecretRadar.is_switch());
        assert_eq!(Rules::parse(r.to_text().as_bytes()), r);
        // A file from before the lock existed: nothing locked.
        let old = Rules::parse(b"lock teleport 1\n");
        assert!(!old.is_locked(Lock::SecretRadar));
    }

    #[test]
    fn the_blood_and_death_animation_locks_round_trip() {
        let r = Rules::parse(b"lock death_animation 0\nlock blood 0\n");
        assert_eq!(r.locks, [(Lock::Blood, 0), (Lock::DeathAnimation, 0)]);
        assert_eq!(Rules::parse(r.to_text().as_bytes()), r);
        assert!(r
            .to_text()
            .contains("lock blood 0\nlock death_animation 0\n"));
        // Locked on, as the other switches may be.
        let on = Rules::parse(b"lock blood 1\n");
        assert_eq!(on.lock(Lock::Blood), Some(1));
        assert!(!on.is_locked(Lock::DeathAnimation));
        for l in Lock::ALL {
            assert_eq!(Lock::from_key(l.key()), Some(l));
            assert_eq!(
                l.is_content(),
                matches!(l, Lock::Blood | Lock::DeathAnimation)
            );
        }
        assert!(Lock::CONTENT.iter().all(|l| l.is_switch()));
    }
}
