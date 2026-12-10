//! The Modder's Edition Engine `_RES.TXT` dialect: conditional blocks.
//!
//! `overwrite <conds> { ... }` and `addition <conds> { ... }` may appear in
//! any block (characters, weapons, spawn and pack groups). Whether one
//! applies depends on the hunt: the area, the time of day and which menu
//! slots were picked (`Hunt/Loaders/ScriptParser.cpp: ReadCharacters` in the
//! modernized fork, the same in upstream `Resources.cpp`). Conditions are
//! matched the way the engine does, by substring:
//! - if the header contains `area`, it must contain `area<n>` for the hunt's
//!   area (area 10 is written `area0`). As in the engine, `area10` also
//!   contains `area1`, so it applies on area 1 too;
//! - if it contains `time`, it must contain `time<t>` (0 dawn, 1 day,
//!   2 night);
//! - if it contains `char`, some `char<i>` must name a picked slot.
//!
//! In the trophy room the engine skips these checks, so every block
//! applies.
//!
//! An `overwrite` replaces: the first sub-block of each kind it brings
//! (`spawninfo`, `idlegroup`, ...) wipes that kind's earlier ones, and so
//! does the first value of a list key (`lookAnim`, ...); plain values are
//! simply set again (the last one wins). An `addition` only adds.
//! [`resolve`] applies all of this and returns blocks without conditions.

use crate::res_txt::{c_atof, c_atoi, Block, Entry, ResTxt, Sub};
#[cfg(test)]
use alloc::vec;
use alloc::{format, string::String, vec::Vec};

/// What a hunt is: the conditions blocks are tested against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hunt {
    /// 1-based area number (10 = the tenth; 0 = a map whose name gives
    /// none, so no `area` condition matches); `None` = the trophy room.
    pub area: Option<u32>,
    /// 0 dawn, 1 day, 2 night.
    pub time: u8,
    /// Picked menu slots, bit `i` = slot `i` (`char<i>`).
    pub picked: crate::bits::Bits,
}

/// Keys whose repeated values form a list (wiped by an `overwrite`).
const LIST_KEYS: [&str; 5] = [
    "lookanim",
    "fishidleanim",
    "smellanim",
    "roaranim",
    "waterdanim",
];

/// Which list a sub-block or key belongs to, for wiping.
fn kind(name: &str) -> String {
    let n = name.trim().to_ascii_lowercase();
    match n.as_str() {
        // `spawngroup` inside a character also replaces its spawn infos, and
        // `packgroup` its pack memberships (`spawnGroupOverwrite`,
        // `memberOverwrite`).
        "spawninfo" | "spawngroup" => "spawn".into(),
        "packinfo" | "packgroup" => "pack".into(),
        "fishidleanim" => "lookanim".into(),
        _ => n,
    }
}

/// `Some(true)` for `overwrite`, `Some(false)` for `addition`, `None` for an
/// ordinary block.
fn conditional(name: &str) -> Option<bool> {
    if name.contains("overwrite") {
        Some(true)
    } else if name.contains("addition") {
        Some(false)
    } else {
        None
    }
}

/// Whether a conditional block's header matches the hunt.
pub fn applies(header: &str, h: &Hunt) -> bool {
    let Some(area) = h.area else {
        return true;
    };
    if header.contains("area") && (area == 0 || !mentions_area(header, area)) {
        return false;
    }
    if header.contains("time") && !header.contains(&format!("time{}", h.time)) {
        return false;
    }
    if header.contains("char") && !h.picked.iter().any(|i| mentions_char(header, i as u32)) {
        return false;
    }
    true
}

/// Does `header` name area `area`? The engine tests the last digit's
/// `areaN` as a substring, area 10 being `area0`. Combined games have more
/// areas, so `areaN` counts as a whole number (no digit after it); area 10
/// still answers to `area0`.
fn mentions_area(header: &str, area: u32) -> bool {
    let named = |n: u32| {
        let pat = format!("area{n}");
        header.match_indices(&pat).any(|(at, _)| {
            !header[at + pat.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        })
    };
    named(area) || (area == 10 && named(0))
}

/// Does `header` name menu slot `i` (`char6`)? The engine tests `char0` to
/// `char9` as substrings; with slots 10 and up (add-ons given slots of
/// their own) `char1` must not also match `char10`, so a number counts only
/// when no digit follows it.
fn mentions_char(header: &str, i: u32) -> bool {
    let pat = format!("char{i}");
    header.match_indices(&pat).any(|(at, _)| {
        !header[at + pat.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    })
}

/// The menu slots whose picking changes a raw `characters` entry: the N of
/// its `overwrite charN` / `addition charN` blocks, at any depth.
pub fn picked_by(b: &Block) -> Vec<usize> {
    let mut out = Vec::new();
    for s in &b.subs {
        if conditional(&s.name).is_some() {
            for n in s
                .name
                .split_whitespace()
                .filter_map(|t| t.strip_prefix("char")?.parse::<usize>().ok())
            {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        for n in picked_by(&s.block) {
            if !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// The `charN` slots of the conditional blocks under `b` that give it
/// `radar = TRUE` (the "this one is hunted" mark), at any depth.
fn radar_slots(b: &Block, out: &mut Vec<usize>) {
    for s in &b.subs {
        let marks = s
            .block
            .get(&["radar"])
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
        if conditional(&s.name).is_some() && marks {
            out.extend(
                s.name
                    .split_whitespace()
                    .filter_map(|t| t.strip_prefix("char")?.parse::<usize>().ok()),
            );
        }
        radar_slots(&s.block, out);
    }
}

/// A huntable character's menu slot: its `callNo` (`resolved`, the entry as
/// a hunt reads it) when 0 or more, else the slot of its `overwrite charN`
/// that marks it for the radar (one may also change when other animals are
/// hunted), else its lowest such slot
/// (`raw`; huntable AIs, 10-29, only: an ambient's is a change when that
/// animal is hunted): one game marks its menu animals so, with
/// `callNo = -5` (they answer no call). `None` for one no slot picks (it
/// roams).
pub fn menu_slot(raw: Option<&Block>, resolved: &Block) -> Option<usize> {
    // Combined packs record menu identity separately from source-engine
    // call numbers. -1 explicitly marks an unslotted roaming add-on.
    if let Some(n) = raw
        .and_then(|b| b.get(&["menuSlot"]))
        .or_else(|| resolved.get(&["menuSlot"]))
    {
        return usize::try_from(c_atoi(n)).ok();
    }
    let huntable = resolved
        .get(&["ai"])
        .map(c_atoi)
        .is_some_and(|a| (10..30).contains(&a));
    resolved
        .get(&["callNo"])
        .map(c_atoi)
        .filter(|&n| n >= 0)
        .map(|n| n as usize)
        .or_else(|| {
            let b = raw.filter(|_| huntable)?;
            let mut marked = Vec::new();
            radar_slots(b, &mut marked);
            marked
                .into_iter()
                .min()
                .or_else(|| picked_by(b).into_iter().min())
        })
}

/// `menuSlot = -1`: a huntable no menu slot picks, offered as a roaming
/// animal (an unslotted add-on).
pub const MENU_SLOT_ROAMING: i32 = -1;

/// `menuSlot = -2`: a huntable no menu slot picks and that is not offered
/// as a roaming animal either. It still spawns wherever its own tables put
/// it. Written only by a build with the species registry active
/// (docs/SPECIES-VARIANTS.md F5: Genesis Troodon, whose `callNo` is
/// another species' slot).
pub const MENU_SLOT_UNSELECTABLE: i32 = -2;

/// How a huntable character is picked from the hunt menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuIdentity {
    /// Its menu slot ([`menu_slot`]).
    Slot(usize),
    /// No slot: offered as a roaming animal (huntables only).
    Roaming,
    /// No slot, and never offered ([`MENU_SLOT_UNSELECTABLE`]).
    Unselectable,
}

/// [`menu_slot`], telling a roaming huntable from one marked
/// [`MENU_SLOT_UNSELECTABLE`].
pub fn menu_identity(raw: Option<&Block>, resolved: &Block) -> MenuIdentity {
    let explicit = raw
        .and_then(|b| b.get(&["menuSlot"]))
        .or_else(|| resolved.get(&["menuSlot"]))
        .map(c_atoi);
    if explicit == Some(MENU_SLOT_UNSELECTABLE) {
        return MenuIdentity::Unselectable;
    }
    match menu_slot(raw, resolved) {
        Some(k) => MenuIdentity::Slot(k),
        None => MenuIdentity::Roaming,
    }
}

/// Every `key` entry that can reach `b`'s resolved block in hunt `h`: its
/// own, and those of each conditional block whose header and enclosing
/// headers apply, in reading order. With every slot picked in `h` this
/// covers [`resolve`] for any picks, since picking more only makes more
/// blocks apply.
pub fn reachable<'a>(b: &'a Block, key: &str, h: &Hunt) -> Vec<&'a Entry> {
    let mut out: Vec<&Entry> = b
        .entries
        .iter()
        .filter(|e| e.key.eq_ignore_ascii_case(key))
        .collect();
    for s in &b.subs {
        if conditional(&s.name).is_some() && applies(&s.name, h) {
            out.extend(reachable(&s.block, key, h));
        }
    }
    out
}

/// `b` with every applicable conditional block merged in and the others
/// dropped, recursively.
pub fn resolve(b: &Block, h: &Hunt) -> Block {
    let mut out = Block::default();
    let mut subs = b.subs.iter().peekable();
    for i in 0..=b.entries.len() {
        while let Some(s) = subs.next_if(|s| s.at <= i) {
            match conditional(&s.name) {
                Some(over) if applies(&s.name, h) => merge(&mut out, &resolve(&s.block, h), over),
                Some(_) => {}
                None => out.subs.push(Sub {
                    name: s.name.clone(),
                    at: out.entries.len(),
                    block: resolve(&s.block, h),
                }),
            }
        }
        if let Some(e) = b.entries.get(i) {
            out.entries.push(e.clone());
        }
    }
    out
}

/// Adds `inner` (already resolved) to `out`; an `overwrite` first wipes
/// each kind of list it brings.
fn merge(out: &mut Block, inner: &Block, overwrite: bool) {
    let mut wiped: Vec<String> = Vec::new();
    let mut wipe = |out: &mut Block, k: String, is_sub: bool| {
        if !overwrite || wiped.contains(&k) {
            return;
        }
        if is_sub {
            out.subs.retain(|s| kind(&s.name) != k);
        } else {
            // Earlier sub-blocks move up by the entries removed before them.
            let gone: Vec<usize> = (0..out.entries.len())
                .filter(|&i| kind(&out.entries[i].key) == k)
                .collect();
            for s in &mut out.subs {
                s.at -= gone.iter().filter(|&&i| i < s.at).count();
            }
            out.entries.retain(|e| kind(&e.key) != k);
        }
        wiped.push(k);
    };
    let mut subs = inner.subs.iter().peekable();
    for i in 0..=inner.entries.len() {
        while let Some(s) = subs.next_if(|s| s.at <= i) {
            wipe(out, kind(&s.name), true);
            out.subs.push(Sub {
                name: s.name.clone(),
                at: out.entries.len(),
                block: s.block.clone(),
            });
        }
        if let Some(e) = inner.entries.get(i) {
            let k = kind(&e.key);
            if LIST_KEYS.contains(&k.as_str()) {
                wipe(out, k, false);
            }
            out.entries.push(Entry {
                key: e.key.clone(),
                value: e.value.clone(),
            });
        }
    }
}

// ------------------------------------------------------------ spawn tables

/// A rectangle of cells (`region{` / `avoid{`: `xmin xmax ymin ymax`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Region {
    pub xmin: i32,
    pub xmax: i32,
    pub ymin: i32,
    pub ymax: i32,
}

/// `spawngroup{`: how many of its linked packs spawn, and where.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpawnGroup {
    pub min: i32,
    pub max: i32,
    /// Chance (0..1) for each of the `max - min` extra spawns.
    pub rate: f32,
    /// Spawns more or fewer with the density option: `(dens - 128) / 128 *
    /// densityMulti`.
    pub density_multi: i32,
    /// Spawned around the hunter and moved along with him (the classic
    /// ambient animals).
    pub move_forward: bool,
    /// Pick packs at random by ratio, rather than in turn.
    pub randomise: bool,
    pub only_active_nearby: bool,
    pub stay_in_region: bool,
    /// Where to spawn; none = the whole map (cells 12..988).
    pub regions: Vec<Region>,
    pub avoid: Vec<Region>,
}

/// `spawninfo{ spawngroup ratio }`: a link to a spawn group.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SpawnLink {
    pub group: usize,
    pub ratio: f32,
}

/// `packgroup{`: a pack type and the spawn groups it spawns in.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PackGroup {
    pub min: i32,
    pub max: i32,
    pub density: f32,
    pub spawn: Vec<SpawnLink>,
}

/// `packinfo{ group ratio }`: a character's membership of a pack type.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PackLink {
    pub group: usize,
    pub ratio: f32,
}

/// One `characters` entry after the hunt's conditions are applied.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Character {
    /// Every `key = value` (and other sub-blocks) as resolved.
    pub block: Block,
    pub spawn: Vec<SpawnLink>,
    pub packs: Vec<PackLink>,
}

impl Character {
    /// Whether it spawns on this hunt's map (a spawn or pack link).
    pub fn spawns(&self) -> bool {
        self.spawn.iter().any(|l| l.ratio > 0.0) || self.packs.iter().any(|l| l.ratio > 0.0)
    }
}

/// Whether a raw `characters` entry spawns anywhere by its tables (a spawn
/// or pack link, maybe under an area or time condition). One that doesn't
/// is placed some other way (the original's ambient spawning), on any map.
pub fn has_spawns(b: &Block) -> bool {
    b.subs.iter().any(|s| {
        matches!(
            s.name.trim().to_ascii_lowercase().as_str(),
            "spawninfo" | "spawngroup" | "packinfo" | "packgroup"
        ) || has_spawns(&s.block)
    })
}

/// The dialect's tables for one hunt (`LoadResourcesScript` in file order).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tables {
    pub spawn_groups: Vec<SpawnGroup>,
    pub pack_groups: Vec<PackGroup>,
    /// In `characters` order (the character type index).
    pub characters: Vec<Character>,
    /// Trophy room spots, in the order the engine numbers them (the
    /// `trophytable`'s, then each character's).
    pub trophies: Vec<TrophySpot>,
    /// The hunt's area's snow (its `areatable` entry's `snow{}`).
    pub snow: Option<Snow>,
    /// The hunt's area's survival spot (its `areatable` entry).
    pub survival: Option<SurvivalSpot>,
    /// Where the trophy room starts the hunter, in cells: `common {}`'s
    /// `trophyPlayerX/Y` (ME 1.2; `None` = the original's door, 76, 70).
    pub trophy_start: Option<(u16, u16)>,
}

/// The dialect's survival mode (`-survival`) as the `common {}` section
/// sets it (the modernized fork's `ScriptParser`): its area (1-based), its
/// weapon (`survivalWeapon` is one-based; here an index) and time of day
/// (the dialect's: 0 dusk, 1 day, 2 night).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurvivalCommon {
    pub area: u32,
    pub weapon: usize,
    pub time: u8,
}

/// `common {}`'s survival defaults, if it names an area.
pub fn survival_common(res: &ResTxt) -> Option<SurvivalCommon> {
    let sec = res
        .sections
        .iter()
        .find(|s| s.name.to_ascii_lowercase().contains("common"))?;
    let get = |k: &str| {
        sec.entries
            .iter()
            .chain(sec.blocks.iter().flat_map(|b| b.entries.iter()))
            .find(|e| e.key.eq_ignore_ascii_case(k))
            .map(|e| c_atoi(&e.value))
    };
    let area = u32::try_from(get("survivalArea")?)
        .ok()
        .filter(|&a| a > 0)?;
    Some(SurvivalCommon {
        area,
        weapon: get("survivalWeapon").map_or(0, |w| usize::try_from(w - 1).unwrap_or(0)),
        time: get("survivalDTM").map_or(1, |t| t.clamp(0, 2) as u8),
    })
}

/// An area's survival spot (`areatable`: `survivalPlayerX/Y/A`,
/// `survivalDinoXMin/XMax/YMin/YMax`), in cells (`A` in degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurvivalSpot {
    pub hunter: (i32, i32),
    pub angle: f32,
    /// x min, x max, y min, y max.
    pub spawn: [i32; 4],
}

fn survival_spot(b: &Block) -> Option<SurvivalSpot> {
    Some(SurvivalSpot {
        hunter: (int(b, "survivalPlayerX")?, int(b, "survivalPlayerY")?),
        angle: float(b, "survivalPlayerA").unwrap_or(0.0),
        spawn: [
            int(b, "survivalDinoXMin")?,
            int(b, "survivalDinoXMax")?,
            int(b, "survivalDinoYMin")?,
            int(b, "survivalDinoYMax")?,
        ],
    })
}

impl Tables {
    /// The survival animals in their `survivalIndex` order (1 first): the
    /// waves' cheapest first. A later entry with an index takes it over, as
    /// the engine's `SurvivalIndex[n] = TotalC`.
    pub fn survival_roster(&self) -> Vec<usize> {
        let mut by: alloc::collections::BTreeMap<i32, usize> = Default::default();
        for (i, c) in self.characters.iter().enumerate() {
            if let Some(n) = int(&c.block, "survivalIndex").filter(|&n| n > 0) {
                by.insert(n, i);
            }
        }
        by.into_values().collect()
    }
}

/// `TSnowType` (`ScriptParser: ReadSnowType`): falling speed, sideways
/// speed (times the wind), how many flakes, colour, size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Snow {
    pub v_spd: i32,
    pub h_spd: i32,
    pub dens: i32,
    pub rgba: [u8; 4],
    pub rad: f32,
}

impl Snow {
    /// Ice Age's snow (the Modder's Edition's for its areas).
    pub const ICE_AGE: Snow = Snow {
        v_spd: 192,
        h_spd: 4,
        dens: 2000,
        rgba: [240, 240, 240, 255],
        rad: 1.0,
    };
}

fn snow(b: &Block) -> Snow {
    let byte = |k: &str| int(b, k).unwrap_or(255).clamp(0, 255) as u8;
    Snow {
        v_spd: int(b, "vSpd").unwrap_or(192),
        h_spd: int(b, "hSpd").unwrap_or(4),
        dens: int(b, "dens").unwrap_or(0).max(0),
        rgba: [byte("red"), byte("gre"), byte("blu"), byte("alp")],
        rad: b.get(&["rad"]).map_or(1.0, c_atof),
    }
}

/// A trophy room spot (`tropinfo`; `ScriptParser.cpp: ReadTrophyTypeInfo`,
/// placed by `CharacterSpawn.cpp`): the landing point `pos` of the trophy
/// room's map, offsets (world units, plus `scale` times how much bigger than
/// usual the animal is), its facing (degrees), its pose.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrophySpot {
    /// The characters (type index) it takes: the one it is written in,
    /// and those naming its `trophygroup` (`tropgroup = n`).
    pub chars: Vec<usize>,
    /// Its `trophytable` group, if it is in one.
    pub group: Option<i32>,
    pub pos: usize,
    pub alpha: f32,
    pub beta: f32,
    pub gamma: f32,
    pub offset: [i32; 3],
    pub scale: [i32; 3],
    /// `xdata`, `ydata`, `zdata`: where its plaque shows, from the landing
    /// cell's centre (`ydata` above the ground there). The animal's offsets
    /// don't move it.
    pub plaque: [i32; 3],
    /// `tropAnim`: an animation of the model.
    pub anim: Option<usize>,
    /// `playAnim`: the pose plays rather than standing still.
    pub play: bool,
}

fn trophy_spot(b: &Block, group: Option<i32>) -> TrophySpot {
    let i = |k: &str| int(b, k).unwrap_or(0);
    TrophySpot {
        chars: Vec::new(),
        group,
        pos: i("tropPos").max(0) as usize,
        alpha: i("alpha") as f32,
        beta: i("beta") as f32,
        gamma: i("gamma") as f32,
        offset: [i("xoffset"), i("yoffset"), i("zoffset")],
        scale: [i("xscale"), i("yscale"), i("zscale")],
        plaque: [i("xdata"), i("ydata"), i("zdata")],
        anim: int(b, "tropAnim").filter(|&a| a >= 0).map(|a| a as usize),
        play: b.get(&["playAnim"]).is_some_and(|v| v.contains("TRUE")),
    }
}

/// The area a map is, from its file name (`huntdat/areas/<name>`): `areaN`
/// is N, `trophy...` the trophy room (`None`); the sixth slot may be
/// `external`; anything else matches no area (0). The engine reads only the
/// digit after `area` (any `area1x` being the tenth); combined games have
/// more areas, so the whole number counts (`area10` is still 10).
pub fn area_of(map_stem: &str) -> Option<u32> {
    let s = map_stem.to_ascii_lowercase();
    if s.starts_with("trophy") {
        return None;
    }
    if s == "external" {
        return Some(6);
    }
    let rest = s.strip_prefix("area").unwrap_or("");
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    Some(digits.parse().unwrap_or(0))
}

/// Whether `_RES.TXT` uses the dialect (any of its tables, character
/// animation keys, or nested blocks in a character).
pub fn is_dialect(res: &ResTxt) -> bool {
    res.sections.iter().any(|s| {
        let n = s.name.to_ascii_lowercase();
        n.contains("spawntable") || n.contains("packtable") || n.contains("areatable")
    }) || res.section("characters").is_some_and(|s| {
        s.blocks.iter().any(|b| {
            !b.subs.is_empty()
                || b.entries
                    .iter()
                    .any(|e| e.key.to_ascii_lowercase().ends_with("anim"))
        })
    })
}

/// `readBool`: `TRUE` sets, `FALSE` clears, anything else leaves it.
pub fn flag(b: &Block, key: &str) -> Option<bool> {
    let v = b.get(&[key])?;
    if v.contains("TRUE") {
        Some(true)
    } else if v.contains("FALSE") {
        Some(false)
    } else {
        None
    }
}

fn int(b: &Block, key: &str) -> Option<i32> {
    b.get(&[key]).map(c_atoi)
}

fn float(b: &Block, key: &str) -> Option<f32> {
    b.get(&[key]).map(c_atof)
}

/// `RecoverOrderedScriptRange`: both within 0..=256, min <= max.
fn ordered(min: i32, max: i32) -> (i32, i32) {
    let (a, b) = (min.clamp(0, 256), max.clamp(0, 256));
    (a.min(b), a.max(b))
}

fn region(b: &Block) -> Region {
    Region {
        xmin: int(b, "xmin").unwrap_or(0),
        xmax: int(b, "xmax").unwrap_or(0),
        ymin: int(b, "ymin").unwrap_or(0),
        ymax: int(b, "ymax").unwrap_or(0),
    }
}

fn spawn_group(b: &Block) -> SpawnGroup {
    let (min, max) = ordered(
        int(b, "spawnmin").unwrap_or(0),
        int(b, "spawnmax").unwrap_or(0),
    );
    SpawnGroup {
        min,
        max,
        rate: float(b, "spawnrate").unwrap_or(0.0),
        density_multi: int(b, "densityMulti").unwrap_or(0),
        move_forward: flag(b, "moveForward").unwrap_or(false),
        randomise: flag(b, "randomise").unwrap_or(false),
        only_active_nearby: flag(b, "onlyActiveNearby").unwrap_or(false),
        stay_in_region: flag(b, "styInRgn").unwrap_or(false),
        regions: b.subs_named("region").map(region).collect(),
        avoid: b.subs_named("avoid").map(region).collect(),
    }
}

fn spawn_link(b: &Block) -> SpawnLink {
    SpawnLink {
        group: int(b, "spawngroup").unwrap_or(0).max(0) as usize,
        ratio: float(b, "spawnratio").unwrap_or(0.0),
    }
}

impl Tables {
    /// Inline `spawngroup{`: a new spawn group, linked with ratio 1.
    fn inline_group(&mut self, b: &Block) -> SpawnLink {
        self.spawn_groups.push(spawn_group(b));
        SpawnLink {
            group: self.spawn_groups.len() - 1,
            ratio: 1.0,
        }
    }

    fn pack_group(&mut self, b: &Block) -> usize {
        let (min, max) = ordered(
            int(b, "packMin").unwrap_or(0),
            int(b, "packMax").unwrap_or(0),
        );
        let mut spawn = Vec::new();
        for s in &b.subs {
            match s.name.to_ascii_lowercase().as_str() {
                "spawninfo" => spawn.push(spawn_link(&s.block)),
                "spawngroup" => {
                    let l = self.inline_group(&s.block);
                    spawn.push(l);
                }
                _ => {}
            }
        }
        self.pack_groups.push(PackGroup {
            min,
            max,
            density: float(b, "packDensity").unwrap_or(0.0),
            spawn,
        });
        self.pack_groups.len() - 1
    }

    /// The tables for hunt `h`.
    pub fn read(res: &ResTxt, h: &Hunt) -> Self {
        let mut t = Tables::default();
        // Global groups must exist before any inline groups are appended.
        // Merged files may put these sections after `characters`.
        let priority = |name: &str| {
            let name = name.to_ascii_lowercase();
            if name.contains("spawntable") {
                0
            } else if name.contains("packtable") {
                1
            } else {
                2
            }
        };
        for sec in (0..3).flat_map(|rank| {
            res.sections
                .iter()
                .filter(move |s| priority(&s.name) == rank)
        }) {
            let name = sec.name.to_ascii_lowercase();
            if name.contains("common") {
                let get = |k: &str| {
                    sec.entries
                        .iter()
                        .chain(sec.blocks.iter().flat_map(|b| b.entries.iter()))
                        .find(|e| e.key.eq_ignore_ascii_case(k))
                        .map(|e| c_atoi(&e.value))
                };
                if let (Some(x), Some(y)) = (get("trophyPlayerX"), get("trophyPlayerY")) {
                    let cell = |v: i32| v.clamp(0, 1023) as u16;
                    t.trophy_start = Some((cell(x), cell(y)));
                }
            } else if name.contains("spawntable") {
                t.spawn_groups.clear();
                for s in sec.subs.iter().filter(|s| s.name.contains("spawngroup")) {
                    let g = spawn_group(&resolve(&s.block, h));
                    t.spawn_groups.push(g);
                }
            } else if name.contains("areatable") {
                // Blocks in area order (area 1 first).
                let area = h.area.filter(|&a| a > 0).map(|a| a as usize - 1);
                t.snow = area
                    .and_then(|a| sec.blocks.get(a))
                    .and_then(|b| b.subs_named("snow").next().map(snow))
                    .filter(|s| s.dens > 0);
                t.survival = area.and_then(|a| sec.blocks.get(a)).and_then(survival_spot);
            } else if name.contains("packtable") {
                t.pack_groups.clear();
                for s in sec.subs.iter().filter(|s| s.name.contains("packgroup")) {
                    t.pack_group(&resolve(&s.block, h));
                }
            } else if name.contains("trophytable") {
                let groups = sec.subs.iter().filter(|s| s.name.contains("trophygroup"));
                for (g, s) in groups.enumerate() {
                    for ti in s.block.subs.iter().filter(|x| x.name.contains("tropinfo")) {
                        t.trophies.push(trophy_spot(&ti.block, Some(g as i32)));
                    }
                }
            } else if name.contains("characters") {
                for b in &sec.blocks {
                    // Its trophy spots, and the groups it joins.
                    let ci = t.characters.len();
                    for ti in b
                        .subs
                        .iter()
                        .filter(|x| x.name.trim().eq_ignore_ascii_case("tropinfo"))
                    {
                        let mut spot = trophy_spot(&ti.block, None);
                        spot.chars.push(ci);
                        t.trophies.push(spot);
                    }
                    for g in b.all("tropgroup").map(c_atoi) {
                        for spot in t.trophies.iter_mut().filter(|s| s.group == Some(g)) {
                            spot.chars.push(ci);
                        }
                    }
                    let block = resolve(b, h);
                    let mut c = Character::default();
                    for s in &block.subs {
                        match s.name.to_ascii_lowercase().as_str() {
                            "spawninfo" => c.spawn.push(spawn_link(&s.block)),
                            "spawngroup" => {
                                let l = t.inline_group(&s.block);
                                c.spawn.push(l);
                            }
                            "packinfo" => c.packs.push(PackLink {
                                group: int(&s.block, "group").unwrap_or(0).max(0) as usize,
                                ratio: float(&s.block, "ratio").unwrap_or(0.0),
                            }),
                            "packgroup" => {
                                let group = t.pack_group(&s.block);
                                c.packs.push(PackLink { group, ratio: 1.0 });
                            }
                            _ => {}
                        }
                    }
                    c.block = block;
                    t.characters.push(c);
                }
            }
        }
        // Some older dialect games keep the hunter outside `characters`.
        // Append it so existing character/trophy indices remain stable.
        if !t.characters.iter().any(|c| int(&c.block, "ai") == Some(0)) {
            if let Some(hunters) = res.section("hunterinfo") {
                for b in &hunters.blocks {
                    let block = resolve(b, h);
                    if int(&block, "ai") == Some(0) {
                        t.characters.push(Character {
                            block,
                            ..Default::default()
                        });
                    }
                }
            }
        }
        // Groups without a region spawn anywhere (`LoadResourcesScript`).
        for g in &mut t.spawn_groups {
            if g.regions.is_empty() {
                g.regions.push(Region {
                    xmin: 12,
                    xmax: 988,
                    ymin: 12,
                    ymax: 988,
                });
            }
        }
        t
    }
}

#[cfg(test)]
mod trophy_tests {
    use super::*;

    #[test]
    fn global_tables_after_characters_do_not_replace_inline_groups() {
        let characters = "characters {\n{\n ai = 18\n spawngroup {\n spawnmin = 2\n spawnmax = 2\n }\n packgroup {\n packmin = 1\n packmax = 1\n spawngroup {\n spawnmax = 3\n }\n }\n}\n}\n";
        let globals = "spawntable {\n spawngroup {\n spawnmax = 12\n }\n}\npacktable {\n packgroup {\n packmin = 1\n packmax = 1\n }\n}\n";
        let hunt = Hunt {
            area: Some(1),
            time: 1,
            picked: crate::bits::Bits::ALL,
        };
        let read = |text: &str| {
            Tables::read(
                &ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}")),
                &hunt,
            )
        };
        let before = read(&alloc::format!("{globals}{characters}"));
        let after = read(&alloc::format!("{characters}{globals}"));
        assert_eq!(before.spawn_groups, after.spawn_groups);
        assert_eq!(before.characters[0].spawn, after.characters[0].spawn);
        assert_eq!(before.characters[0].packs, after.characters[0].packs);
        assert_eq!(after.characters[0].spawn[0].group, 1);
        assert_eq!(after.spawn_groups[1].min, 2);
        assert_eq!(after.characters[0].packs[0].group, 1);
    }

    #[test]
    fn separate_hunter_is_appended_without_shifting_animals() {
        let raw = ResTxt::parse("hunterinfo {\n{\nname = 'Body'\nai = 0\nfile = 'body.car'\n}\n}\ncharacters {\n{\nname = 'Animal'\nai = 10\n}\n}\n")
            .unwrap_or_else(|e| panic!("{e}"));
        let hunt = Hunt {
            area: Some(1),
            time: 1,
            picked: crate::bits::Bits::NONE,
        };
        let t = Tables::read(&raw, &hunt);
        assert_eq!(t.characters.len(), 2);
        assert_eq!(int(&t.characters[0].block, "ai"), Some(10));
        assert_eq!(t.characters[1].block.get(&["file"]), Some("'body.car'"));
        assert!(t.characters[1].spawn.is_empty());
        let mut with_hunter = raw.clone();
        with_hunter.sections[1]
            .blocks
            .push(raw.sections[0].blocks[0].clone());
        assert_eq!(Tables::read(&with_hunter, &hunt).characters.len(), 2);
    }

    #[test]
    fn trophy_start_from_common() {
        let hunt = Hunt {
            area: None,
            time: 1,
            picked: crate::bits::Bits::NONE,
        };
        let res = ResTxt::parse("common {\n trophyPlayerX = 60\n trophyPlayerY = 81\n}\n.\n")
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Tables::read(&res, &hunt).trophy_start, Some((60, 81)));
        let res =
            ResTxt::parse("common {\n dropShip = TRUE\n}\n.\n").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Tables::read(&res, &hunt).trophy_start, None);
    }

    #[test]
    fn trophy_spots_in_engine_order() {
        let res = ResTxt::parse(
            "trophytable {\n trophygroup {\n  tropinfo {\n   tropPos = 3\n  }\n }\n}\n\
             characters {\n{\n name = 'A'\n tropgroup = 0\n}\n\
             {\n name = 'B'\n tropinfo {\n  tropPos = 9\n  alpha = 240\n  tropAnim = 12\n  \
             zoffset = -400\n  yscale = 30\n  xdata = 300\n  \
             ydata = 20\n  zdata = -150\n }\n tropinfo {\n  tropPos = 9\n }\n}\n}\n.\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let t = Tables::read(
            &res,
            &Hunt {
                area: None,
                time: 1,
                picked: crate::bits::Bits::NONE,
            },
        );
        assert_eq!(t.trophies.len(), 3);
        // The table's spot first, taken by A through its group.
        assert_eq!(
            (t.trophies[0].pos, t.trophies[0].chars.clone()),
            (3, vec![0])
        );
        let b = &t.trophies[1];
        assert_eq!(
            (b.pos, b.alpha, b.anim, b.offset, b.scale),
            (9, 240.0, Some(12), [0, 0, -400], [0, 30, 0])
        );
        assert_eq!((b.plaque, t.trophies[2].plaque), ([300, 20, -150], [0; 3]));
        assert_eq!(
            (b.chars.clone(), t.trophies[2].chars.clone()),
            (vec![1], vec![1])
        );
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    fn block(body: &str) -> Block {
        let text = alloc::format!("characters {{\n{{\n{body}\n}}\n}}\n");
        let res = ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        res.section("characters")
            .and_then(|s| s.blocks.first().cloned())
            .unwrap_or_else(|| panic!("no block"))
    }

    fn identity(body: &str) -> MenuIdentity {
        let b = block(body);
        menu_identity(Some(&b), &b)
    }

    #[test]
    fn call_number_and_explicit_slots_are_slots() {
        assert_eq!(identity("ai = 12\ncallNo = 3"), MenuIdentity::Slot(3));
        assert_eq!(
            identity("ai = 12\ncallNo = 3\nmenuSlot = 7"),
            MenuIdentity::Slot(7)
        );
    }

    #[test]
    fn minus_one_roams_and_minus_two_is_never_offered() {
        assert_eq!(identity("ai = 12\ncallNo = -1"), MenuIdentity::Roaming);
        assert_eq!(
            identity("ai = 12\ncallNo = 0\nmenuSlot = -1"),
            MenuIdentity::Roaming
        );
        // Troodon: its callNo names another species' slot.
        let b = block("ai = 12\ncallNo = 0\nmenuSlot = -2");
        assert_eq!(menu_identity(Some(&b), &b), MenuIdentity::Unselectable);
        // menu_slot itself is unchanged: neither has a slot.
        assert_eq!(menu_slot(Some(&b), &b), None);
    }
}

#[cfg(test)]
mod reachable_tests {
    use super::*;

    #[test]
    fn reachable_covers_what_any_picks_resolve_to() {
        let text = "weapons {\n{\n file = 'top.car'\n overwrite area2 {\n  file = 'two.car'\n \
                    overwrite time0 {\n   FILE = 'dawn2.car'\n  }\n }\n addition char3 {\n  \
                    file = 'pick.car'\n }\n overwrite area_unmapped1 {\n  file = 'never.car'\n \
                    }\n bullet {\n  file = 'sub.car'\n }\n}\n}\n.\n";
        let res = ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"));
        let b = &res
            .section("weapons")
            .unwrap_or_else(|| panic!("weapons"))
            .blocks[0];
        let at = |area, time| {
            let h = Hunt {
                area: Some(area),
                time,
                picked: crate::bits::Bits::ALL,
            };
            let all: Vec<&str> = reachable(b, "file", &h)
                .iter()
                .map(|e| e.value.trim().trim_matches('\''))
                .collect();
            for picked in [crate::bits::Bits::NONE, h.picked] {
                let r = resolve(b, &Hunt { picked, ..h });
                let got = r.get(&["file"]).map(|v| v.trim().trim_matches('\''));
                assert!(
                    got.is_some_and(|g| all.contains(&g)),
                    "{all:?} lacks {got:?}"
                );
            }
            all.join(" ")
        };
        assert_eq!(at(1, 1), "top.car pick.car");
        assert_eq!(at(2, 1), "top.car two.car pick.car");
        assert_eq!(at(2, 0), "top.car two.car dawn2.car pick.car");
    }
}
