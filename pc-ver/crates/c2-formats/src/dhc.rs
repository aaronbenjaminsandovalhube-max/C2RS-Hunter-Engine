//! `HUNTDAT/_DHC.TXT`: the DinoHunt Corp terminal's rules (not in the
//! original game). The launcher writes it from a recipe's `[settings.dhc]`;
//! the menus read it when they load the game. When the file is missing,
//! the terminal offers what the original menu offers.
//!
//! One setting per line, `key value`; `;` starts a comment. Animal,
//! weapon and equipment names are the rest of the line, as the menus name
//! them (case ignored). Areas are map names (`AREA1`, a `.c2map`'s stem).
//! `island` starts an island; the `animal`, `weapon`, `equipment` and
//! `time` lines after it are its allow-lists (none of a kind: every one).
//! `hide animal` and `hide weapon` lines on an island take an item off that
//! map entirely: the menus leave it out rather than mark it restricted.
//! The launcher writes them for map groups' exclusive animals and weapons,
//! on every map outside the group. `group` names a map group (a "World" to
//! players) and the `map` lines after it are its maps, with an optional
//! `color` (the World's hologram, `#rrggbb`); a map is in at most one group.
//! `other_color` colours the automatic World of the maps no group holds.
//! A World without a colour is [`WORLD_GREEN`]. `theme <slot> #rrggbb` lines
//! override the menu's own colours ([`crate::dhc_theme`]).
//!
//! ```text
//! discovery sighting       ; default: off, sighting, scan or kill
//! cost 200                 ; licence cost in score points, default
//! discover kill Velociraptor
//! price 500 Velociraptor
//! island AREA1
//! animal Parasaurolophus
//! weapon Pistol
//! equipment Radar
//! time day
//! hide animal Velociraptor
//! theme hi #ffd070        ; a menu colour slot
//! other_color #5cff9d
//! group Anachronous
//! color #46d9ff
//! map AREA7
//! map AREA8
//! ```

#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};

/// The path the rules are read from.
pub const PATH: &str = "HUNTDAT/_DHC.TXT";

/// The licence cost when the recipe sets none.
pub const DEFAULT_LICENCE_COST: u32 = 200;

/// The licence costs the launcher accepts (outside: clamped).
pub const LICENCE_RANGE: (u32, u32) = (0, 100_000);

/// The times of day an island can allow, in the menus' order.
pub const TIMES: [&str; 3] = ["dawn", "day", "night"];

/// How a secret animal becomes known to the terminal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Discovery {
    /// Never hidden: listed from the start.
    #[default]
    Off,
    /// Watched within binocular range for a while.
    Sighting,
    /// Picked up by the radar or binoculars.
    Scan,
    /// Killed (or tranquilized).
    Kill,
}

impl Discovery {
    pub const ALL: [Discovery; 4] = [
        Discovery::Off,
        Discovery::Sighting,
        Discovery::Scan,
        Discovery::Kill,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Discovery::Off => "off",
            Discovery::Sighting => "sighting",
            Discovery::Scan => "scan",
            Discovery::Kill => "kill",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|d| d.key().eq_ignore_ascii_case(k.trim()))
    }
}

/// One animal's own settings (unset: the defaults).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Animal {
    pub name: String,
    pub discovery: Option<Discovery>,
    pub licence_cost: Option<u32>,
}

/// What one area offers. An empty list allows every item of its kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Island {
    /// Map name (`AREA1`).
    pub area: String,
    pub animals: Vec<String>,
    pub weapons: Vec<String>,
    pub equipment: Vec<String>,
    /// Bit per [`TIMES`] entry; 0: every time.
    pub times: u8,
    /// Animals left out on this map (another map group's exclusives).
    pub hidden_animals: Vec<String>,
    /// Weapons left out on this map (another map group's exclusives).
    pub hidden_weapons: Vec<String>,
}

/// A World's hologram colour when none is set: the terminal's green.
pub const WORLD_GREEN: [u8; 3] = [0x5c, 0xff, 0x9d];

/// `#rrggbb` (or `rrggbb`) as its three bytes.
pub fn parse_color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim();
    let h = h.strip_prefix('#').unwrap_or(h);
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// The three bytes as `#rrggbb`.
pub fn color_text(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// A named set of maps (a "World" to players).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapGroup {
    pub name: String,
    /// Map names (`AREA7`), in the recipe's order.
    pub maps: Vec<String>,
    /// The hologram's colour (none: [`WORLD_GREEN`]).
    pub color: Option<[u8; 3]>,
}

impl MapGroup {
    pub fn has(&self, stem: &str) -> bool {
        self.maps
            .iter()
            .any(|m| m.trim().eq_ignore_ascii_case(stem.trim()))
    }
}

fn named(list: &[String], name: &str) -> bool {
    list.iter()
        .any(|n| n.trim().eq_ignore_ascii_case(name.trim()))
}

fn listed(list: &[String], name: &str) -> bool {
    list.is_empty() || named(list, name)
}

/// Whether `list` names entry `i` of `names`, by its unique key (the
/// second "Rifle" is `Rifle #2`, see [`crate::item_keys`]).
fn named_at<S: AsRef<str>>(list: &[String], names: &[S], i: usize) -> bool {
    !list.is_empty() && named(list, &crate::item_keys::key_at(names, i))
}

/// [`listed`] for entry `i` of `names`.
fn listed_at<S: AsRef<str>>(list: &[String], names: &[S], i: usize) -> bool {
    list.is_empty() || named_at(list, names, i)
}

impl Island {
    /// [`Self::allows_animal`] for entry `i` of the menu's `names`, which
    /// tells same-named entries apart.
    pub fn allows_animal_at<S: AsRef<str>>(&self, names: &[S], i: usize) -> bool {
        listed_at(&self.animals, names, i) && !self.hides_animal_at(names, i)
    }

    pub fn allows_weapon_at<S: AsRef<str>>(&self, names: &[S], i: usize) -> bool {
        listed_at(&self.weapons, names, i) && !self.hides_weapon_at(names, i)
    }

    pub fn allows_equipment_at<S: AsRef<str>>(&self, names: &[S], i: usize) -> bool {
        listed_at(&self.equipment, names, i)
    }

    pub fn hides_animal_at<S: AsRef<str>>(&self, names: &[S], i: usize) -> bool {
        named_at(&self.hidden_animals, names, i)
    }

    pub fn hides_weapon_at<S: AsRef<str>>(&self, names: &[S], i: usize) -> bool {
        named_at(&self.hidden_weapons, names, i)
    }

    /// Listed (or no list) and not hidden.
    pub fn allows_animal(&self, name: &str) -> bool {
        listed(&self.animals, name) && !self.hides_animal(name)
    }

    pub fn allows_weapon(&self, name: &str) -> bool {
        listed(&self.weapons, name) && !self.hides_weapon(name)
    }

    /// Whether the animal is left out of this map's lists altogether.
    pub fn hides_animal(&self, name: &str) -> bool {
        named(&self.hidden_animals, name)
    }

    pub fn hides_weapon(&self, name: &str) -> bool {
        named(&self.hidden_weapons, name)
    }

    pub fn allows_equipment(&self, name: &str) -> bool {
        listed(&self.equipment, name)
    }

    /// Time `t` (0 dawn, 1 day, 2 night).
    pub fn allows_time(&self, t: usize) -> bool {
        self.times == 0 || (t < 8 && self.times & (1 << t) != 0)
    }

    /// Whether it restricts nothing.
    pub fn is_open(&self) -> bool {
        self.animals.is_empty()
            && self.weapons.is_empty()
            && self.equipment.is_empty()
            && self.times == 0
            && self.hidden_animals.is_empty()
            && self.hidden_weapons.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dhc {
    /// The default for animals without their own.
    pub discovery: Discovery,
    /// The default licence cost, in score points.
    pub licence_cost: u32,
    pub animals: Vec<Animal>,
    pub islands: Vec<Island>,
    pub groups: Vec<MapGroup>,
    /// The hologram colour of the maps no group holds (none:
    /// [`WORLD_GREEN`]).
    pub other_color: Option<[u8; 3]>,
    /// The menu's colour overrides ([`crate::dhc_theme`]).
    pub theme: crate::dhc_theme::Theme,
}

impl Default for Dhc {
    fn default() -> Self {
        Self {
            discovery: Discovery::Off,
            licence_cost: DEFAULT_LICENCE_COST,
            animals: Vec::new(),
            islands: Vec::new(),
            groups: Vec::new(),
            other_color: None,
            theme: crate::dhc_theme::Theme::default(),
        }
    }
}

impl Dhc {
    /// The settings of the animal called `name`.
    pub fn animal(&self, name: &str) -> Option<&Animal> {
        let name = name.trim();
        self.animals
            .iter()
            .find(|a| a.name.trim().eq_ignore_ascii_case(name))
    }

    /// How animal `name` is discovered.
    pub fn discovery_of(&self, name: &str) -> Discovery {
        self.animal(name)
            .and_then(|a| a.discovery)
            .unwrap_or(self.discovery)
    }

    /// What animal `name`'s licence costs.
    pub fn licence_cost_of(&self, name: &str) -> u32 {
        self.animal(name)
            .and_then(|a| a.licence_cost)
            .unwrap_or(self.licence_cost)
    }

    /// The island of map `stem` (none: everything is allowed there).
    pub fn island(&self, stem: &str) -> Option<&Island> {
        let stem = stem.trim();
        self.islands
            .iter()
            .find(|i| i.area.trim().eq_ignore_ascii_case(stem))
    }

    /// The map group map `stem` belongs to (none: ungrouped).
    pub fn group_of(&self, stem: &str) -> Option<&MapGroup> {
        self.groups.iter().find(|g| g.has(stem))
    }

    fn animal_mut(&mut self, name: &str) -> &mut Animal {
        let i = match self
            .animals
            .iter()
            .position(|a| a.name.eq_ignore_ascii_case(name))
        {
            Some(i) => i,
            None => {
                self.animals.push(Animal {
                    name: name.into(),
                    ..Animal::default()
                });
                self.animals.len() - 1
            }
        };
        &mut self.animals[i]
    }

    /// Reads the file. Unknown keys and bad values are skipped, so a newer
    /// file still loads; island lines outside an island and `map` lines
    /// outside a group are skipped too.
    pub fn parse(bytes: &[u8]) -> Self {
        #[derive(PartialEq)]
        enum In {
            Top,
            Island,
            Group,
        }
        let text = String::from_utf8_lossy(bytes);
        let mut d = Self::default();
        let mut at = In::Top;
        for line in text.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            let Some((key, rest)) = line.split_once(char::is_whitespace) else {
                continue;
            };
            let rest = rest.trim();
            let cost = |v: &str| {
                v.trim()
                    .parse::<u32>()
                    .ok()
                    .map(|c| c.clamp(LICENCE_RANGE.0, LICENCE_RANGE.1))
            };
            match key.to_ascii_lowercase().as_str() {
                "discovery" => {
                    if let Some(m) = Discovery::from_key(rest) {
                        d.discovery = m;
                    }
                }
                "cost" => {
                    if let Some(c) = cost(rest) {
                        d.licence_cost = c;
                    }
                }
                "discover" => {
                    let Some((m, name)) = rest.split_once(char::is_whitespace) else {
                        continue;
                    };
                    if let Some(m) = Discovery::from_key(m) {
                        d.animal_mut(name.trim()).discovery = Some(m);
                    }
                }
                "price" => {
                    let Some((c, name)) = rest.split_once(char::is_whitespace) else {
                        continue;
                    };
                    if let Some(c) = cost(c) {
                        d.animal_mut(name.trim()).licence_cost = Some(c);
                    }
                }
                "island" => {
                    at = In::Island;
                    d.islands.push(Island {
                        area: rest.into(),
                        ..Island::default()
                    })
                }
                "group" => {
                    at = In::Group;
                    d.groups.push(MapGroup {
                        name: rest.into(),
                        ..MapGroup::default()
                    })
                }
                "color" if at == In::Group => {
                    if let Some(g) = d.groups.last_mut() {
                        g.color = parse_color(rest);
                    }
                }
                "other_color" => d.other_color = parse_color(rest),
                "theme" => d.theme.read_line(rest),
                "map" if at == In::Group => {
                    if let Some(g) = d.groups.last_mut() {
                        g.maps.push(rest.into());
                    }
                }
                "hide" if at == In::Island => {
                    let (Some(island), Some((kind, name))) =
                        (d.islands.last_mut(), rest.split_once(char::is_whitespace))
                    else {
                        continue;
                    };
                    let name = name.trim().into();
                    match kind.to_ascii_lowercase().as_str() {
                        "animal" => island.hidden_animals.push(name),
                        "weapon" => island.hidden_weapons.push(name),
                        _ => {}
                    }
                }
                k @ ("animal" | "weapon" | "equipment" | "time") if at == In::Island => {
                    let Some(island) = d.islands.last_mut() else {
                        continue;
                    };
                    match k {
                        "animal" => island.animals.push(rest.into()),
                        "weapon" => island.weapons.push(rest.into()),
                        "equipment" => island.equipment.push(rest.into()),
                        _ => {
                            if let Some(t) = TIMES.iter().position(|t| t.eq_ignore_ascii_case(rest))
                            {
                                island.times |= 1 << t;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        d
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        let mut s = String::from("; DinoHunt Corp terminal (from the recipe's [settings.dhc])\n");
        s += &format!(
            "discovery {}\ncost {}\n",
            self.discovery.key(),
            self.licence_cost
        );
        if let Some(c) = self.other_color {
            s += &format!("other_color {}\n", color_text(c));
        }
        s += &self.theme.to_text();
        for a in &self.animals {
            if let Some(m) = a.discovery {
                s += &format!("discover {} {}\n", m.key(), a.name);
            }
            if let Some(c) = a.licence_cost {
                s += &format!("price {c} {}\n", a.name);
            }
        }
        for i in &self.islands {
            s += &format!("island {}\n", i.area);
            for (key, list) in [
                ("animal", &i.animals),
                ("weapon", &i.weapons),
                ("equipment", &i.equipment),
            ] {
                for n in list {
                    s += &format!("{key} {n}\n");
                }
            }
            for (t, name) in TIMES.iter().enumerate() {
                if i.times & (1 << t) != 0 {
                    s += &format!("time {name}\n");
                }
            }
            for (kind, list) in [("animal", &i.hidden_animals), ("weapon", &i.hidden_weapons)] {
                for n in list {
                    s += &format!("hide {kind} {n}\n");
                }
            }
        }
        for g in &self.groups {
            s += &format!("group {}\n", g.name);
            if let Some(c) = g.color {
                s += &format!("color {}\n", color_text(c));
            }
            for m in &g.maps {
                s += &format!("map {m}\n");
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Dhc {
        Dhc {
            discovery: Discovery::Sighting,
            licence_cost: 350,
            animals: vec![
                Animal {
                    name: "Velociraptor".into(),
                    discovery: Some(Discovery::Kill),
                    licence_cost: Some(500),
                },
                Animal {
                    name: "Big Cat".into(),
                    discovery: None,
                    licence_cost: Some(0),
                },
            ],
            islands: vec![
                Island {
                    area: "AREA1".into(),
                    animals: vec!["Parasaurolophus".into()],
                    weapons: vec!["Pistol".into(), "Shotgun".into()],
                    equipment: vec!["Radar".into()],
                    times: 0b011,
                    ..Island::default()
                },
                Island {
                    area: "AREA2".into(),
                    ..Island::default()
                },
                Island {
                    area: "AREA3".into(),
                    hidden_animals: vec!["Velociraptor".into()],
                    hidden_weapons: vec!["Crossbow".into()],
                    ..Island::default()
                },
            ],
            groups: vec![
                MapGroup {
                    name: "Lost World".into(),
                    maps: vec!["AREA1".into(), "AREA2".into()],
                    color: Some([0x46, 0xd9, 0xff]),
                },
                MapGroup {
                    name: "Empty".into(),
                    ..MapGroup::default()
                },
            ],
            other_color: Some([1, 2, 3]),
            theme: {
                let mut t = crate::dhc_theme::Theme::default();
                t.set(3, Some([0xff, 0xd0, 0x70]));
                t
            },
        }
    }

    #[test]
    fn round_trips_through_text() {
        let d = sample();
        assert_eq!(Dhc::parse(d.to_text().as_bytes()), d);
        assert_eq!(
            Dhc::parse(Dhc::default().to_text().as_bytes()),
            Dhc::default()
        );
    }

    #[test]
    fn unset_costs_are_200_and_an_animal_override_wins() {
        let d = Dhc::default();
        assert_eq!(d.licence_cost_of("Anything"), 200);
        let d = sample();
        assert_eq!(d.licence_cost_of("velociraptor"), 500);
        assert_eq!(d.licence_cost_of("Big Cat"), 0);
        assert_eq!(d.licence_cost_of("Dimorphodon"), 350);
        assert_eq!(d.discovery_of("VELOCIRAPTOR"), Discovery::Kill);
        assert_eq!(d.discovery_of("Big Cat"), Discovery::Sighting);
    }

    #[test]
    fn islands_allow_listed_items_and_empty_lists_allow_all() {
        let d = sample();
        let a1 = d.island("area1").unwrap_or_else(|| panic!("AREA1"));
        assert!(a1.allows_animal("parasaurolophus") && !a1.allows_animal("Velociraptor"));
        assert!(a1.allows_weapon("Shotgun") && !a1.allows_weapon("X-Bow"));
        assert!(a1.allows_time(0) && a1.allows_time(1) && !a1.allows_time(2));
        let a2 = d.island("AREA2").unwrap_or_else(|| panic!("AREA2"));
        assert!(a2.is_open() && a2.allows_animal("Anything") && a2.allows_time(2));
        assert!(d.island("AREA9").is_none());
    }

    #[test]
    fn hidden_items_are_not_allowed_and_groups_find_their_maps() {
        let d = sample();
        let a3 = d.island("AREA3").unwrap_or_else(|| panic!("AREA3"));
        assert!(!a3.is_open());
        assert!(a3.hides_animal(" velociraptor") && !a3.allows_animal("Velociraptor"));
        assert!(a3.hides_weapon("CROSSBOW") && !a3.allows_weapon("Crossbow"));
        assert!(a3.allows_animal("Trike") && !a3.hides_animal("Trike"));
        assert_eq!(
            d.group_of("area2").map(|g| g.name.as_str()),
            Some("Lost World")
        );
        assert!(d.group_of("AREA3").is_none());
    }

    #[test]
    fn colors_read_as_hex_and_bad_ones_are_unset() {
        assert_eq!(parse_color("#46D9ff"), Some([0x46, 0xd9, 0xff]));
        assert_eq!(parse_color(" 5cff9d "), Some(WORLD_GREEN));
        for bad in ["", "#fff", "#12345g", "#1234567", "green"] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
        assert_eq!(color_text([0, 0xab, 0xff]), "#00abff");
        let d = Dhc::parse(b"color #ffffff\ngroup G\ncolor nope\ngroup H\ncolor #010203\n");
        assert_eq!(d.groups[0].color, None, "a bad colour is unset");
        assert_eq!(d.groups[1].color, Some([1, 2, 3]));
        assert_eq!(d.other_color, None, "`color` outside a group is skipped");
    }

    #[test]
    fn group_and_island_lines_keep_to_their_own_section() {
        // `map` outside a group and island lines after a group are skipped;
        // `hide` before any island too.
        let d = Dhc::parse(
            b"hide animal Rex\nmap AREA9\nisland AREA1\nhide animal Raptor\nhide gadget X\n\
              group G\nmap AREA1\nanimal Trike\nhide weapon Pistol\nisland AREA2\nmap AREA3\n",
        );
        assert_eq!(d.islands.len(), 2);
        assert_eq!(d.islands[0].hidden_animals, ["Raptor"]);
        assert!(d.islands[0].animals.is_empty() && d.islands[0].hidden_weapons.is_empty());
        assert!(d.islands[1].is_open());
        assert_eq!(d.groups.len(), 1);
        assert_eq!(d.groups[0].maps, ["AREA1"]);
    }

    #[test]
    fn junk_is_skipped_and_costs_are_clamped() {
        let d = Dhc::parse(
            b"bogus 1\ndiscovery maybe\ncost lots\nanimal Orphan\n\
              price 9999999 Rex ; note\ndiscover never Rex\nisland AREA3\ntime noon\n",
        );
        assert_eq!(d.discovery, Discovery::Off);
        assert_eq!(d.licence_cost, DEFAULT_LICENCE_COST);
        assert_eq!(d.licence_cost_of("rex"), LICENCE_RANGE.1);
        assert_eq!(d.discovery_of("rex"), Discovery::Off);
        assert_eq!(d.islands.len(), 1);
        assert!(d.islands[0].is_open(), "{:?}", d.islands[0]);
    }
}
