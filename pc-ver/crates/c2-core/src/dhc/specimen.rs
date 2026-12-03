//! The Field Guide's specimen database (DHC OS on PC and Android): what
//! the terminal shows about one huntable animal, worked out from the
//! pack's data and the hunter's record, and laid out as the lines of its
//! file. The platform supplies the facts it read ([`Specimen`]) and the
//! area names; this module decides what is said and how. A species' skins
//! the hunter found (`dhc::guide`) are listed with their own figures, each
//! a link that shows it in the model.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

pub use c2_formats::predation::Diet;

use super::guide::Skin;
use super::{Catalog, Rules, Tab};
use crate::record::{Kill, Mode, Record, SkinFigures};
use c2_formats::behavior::Level;

/// Seconds a file's retrieval sequence runs before the file shows.
pub const RETRIEVE_S: f32 = 1.4;

/// One huntable animal's facts, as the platform read them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Specimen {
    pub name: String,
    /// The permit's price: the points needed to hunt it.
    pub permit: i32,
    /// Its `basescore` as the hunt adds it (none: not known).
    pub score: Option<i32>,
    /// `_RES.TXT`'s `length` (metres) and `mass` (tonnes) at scale 1;
    /// 0 when not given.
    pub length: f32,
    pub mass: f32,
    /// The smallest and largest size the hunt gives it:
    /// `(scale0, scale0 + scaleA) / 1000` (`Character::reset`).
    pub scales: (f32, f32),
    /// Its model's height over its length at rest, once the model is read
    /// (none: not read, or no model).
    pub height_ratio: Option<f32>,
    pub diet: Option<Diet>,
    /// The areas (catalog indices) the game spawns it on when picked
    /// (a Modder's Edition game's spawn tables); none: every area.
    pub homes: Option<Vec<usize>>,
    /// The areas (catalog indices) where it may turn up without a permit.
    pub appears: Vec<usize>,
    /// Not in the hunt setup (an unlisted species the hunter found): no
    /// permit is issued for it.
    pub unlisted: bool,
    /// What kind of find an unlisted species is (P12): an aquatic animal
    /// or ambient wildlife says so on its file.
    pub find: super::guide::Find,
    /// Its skins the hunter found (`guide::Guide::skins_of`), and the one
    /// its model shows (none: its own).
    pub skins: Vec<Skin>,
    pub skin_shown: Option<usize>,
    /// The herd it keeps, when creature behavior has it herd (PC and
    /// Android; `Behavior::herd_of`). Names the hunter has not identified
    /// are masked before the file is shown ([`Herding::masked`]).
    pub herding: Option<Herding>,
    /// Its sight, scent and hearing (`_RES.TXT`), for the sense bars.
    pub senses: Option<super::senses::Senses>,
}

/// The herd a species keeps, as its file shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Herding {
    /// The species it herds with (its own name for its kind).
    pub mates: Vec<String>,
    /// The species that are its young.
    pub young: Vec<String>,
    /// Whether it accepts the hunter (the hunter relationship, phase 5):
    /// its starting level, `None` when it never does
    /// (`behavior::Hunter::accepts`).
    pub accepts: Option<Level>,
    /// Quiet company moves it up (coexistence trust).
    pub coexists: bool,
}

impl Herding {
    /// The same herd with every name `known` refuses shown as
    /// [`super::guide::UNKNOWN_NAME`], so no file names a species the
    /// hunter has not identified.
    pub fn masked(&self, known: impl Fn(&str) -> bool) -> Herding {
        let mask = |v: &[String]| {
            v.iter()
                .map(|n| {
                    if known(n) {
                        n.clone()
                    } else {
                        super::guide::UNKNOWN_NAME.to_string()
                    }
                })
                .collect()
        };
        Herding {
            mates: mask(&self.mates),
            young: mask(&self.young),
            ..*self
        }
    }
}

/// One line of a specimen's file.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// A section's heading.
    Head(&'static str),
    /// A labelled value.
    Fact(&'static str, String),
    /// A list entry or a remark.
    Item(String),
    /// A list entry that opens another file: link `i` of the open file's
    /// links (`Terminal::links`), and what it says.
    Link(usize, String),
    Blank,
}

/// An unidentified species' file (`guide::UNKNOWN_NAME`): no figures, how
/// to identify it, and the areas it is reported on, each a link (link `k`
/// is the `k`th of `areas`). `names`: the area names by catalog index.
pub fn unknown_lines(names: &[String], areas: &[usize]) -> Vec<Line> {
    let mut v = vec![
        Line::Head("CLASSIFICATION"),
        Line::Fact("STATUS", "UNIDENTIFIED".into()),
        Line::Item("NO POSITIVE IDENTIFICATION ON FILE.".into()),
        Line::Item("KILL ONE OR IDENTIFY ONE THROUGH THE BINOCULARS TO OPEN ITS FILE.".into()),
        Line::Blank,
        Line::Head("REPORTED ON"),
    ];
    for (k, &a) in areas.iter().enumerate() {
        let name = names
            .get(a)
            .cloned()
            .unwrap_or_else(|| format!("AREA {}", a + 1));
        v.push(Line::Link(k, name));
    }
    v
}

/// The species the original places on every map without a permit
/// (`Characters.cpp: PlaceCharacters`, `dino::place`): the first four of
/// the main population are random among the seven species from the first
/// with AI 10. `ais`: each species' AI, in species order.
pub fn unpermitted(ais: &[i32]) -> Vec<usize> {
    match ais.iter().position(|&a| a == 10) {
        Some(f) => (f..(f + 7).min(ais.len())).collect(),
        None => Vec::new(),
    }
}

/// The areas animal `animal` (catalog index) can be hunted on: where the
/// island rules allow it and, when the game gives it homes, one of them.
/// None when that is every area (unrestricted).
pub fn native_areas(
    cat: &Catalog,
    rules: &Rules,
    animal: usize,
    homes: Option<&[usize]>,
) -> Option<Vec<usize>> {
    areas_allowing(cat, rules, Tab::Targets, animal, homes)
}

/// The areas whose island rules issue item `i` of `tab` (and, given
/// `homes`, among them). None when that is every area.
pub fn areas_allowing(
    cat: &Catalog,
    rules: &Rules,
    tab: Tab,
    i: usize,
    homes: Option<&[usize]>,
) -> Option<Vec<usize>> {
    let v: Vec<usize> = (0..cat.areas.len())
        .filter(|&a| rules.issues(cat, a, tab, i))
        .filter(|a| homes.is_none_or(|h| h.contains(a)))
        .collect();
    (v.len() != cat.areas.len()).then_some(v)
}

/// The items of `tab` area `area`'s island issues. None when that is all
/// of them.
pub fn issued_on(cat: &Catalog, rules: &Rules, area: usize, tab: Tab) -> Option<Vec<usize>> {
    let n = cat.list(tab).len();
    let v: Vec<usize> = (0..n)
        .filter(|&i| rules.allows(cat, area, tab, i))
        .collect();
    (v.len() != n).then_some(v)
}

/// The points some face of the model uses: a model's stray vertices
/// (none drawn) would stretch its measure and its framing.
pub fn used_points(points: &[[f32; 3]], faces: &[c2_formats::model::Face]) -> Vec<[f32; 3]> {
    let mut used = vec![false; points.len()];
    for f in faces {
        for &v in &f.v {
            if let Some(u) = usize::try_from(v).ok().and_then(|v| used.get_mut(v)) {
                *u = true;
            }
        }
    }
    let kept: Vec<[f32; 3]> = points
        .iter()
        .zip(&used)
        .filter(|(_, u)| **u)
        .map(|(p, _)| *p)
        .collect();
    if kept.is_empty() {
        points.to_vec()
    } else {
        kept
    }
}

/// A model's height over its length, from its points (one pose): the
/// vertical extent over the longer horizontal one. None for a flat or
/// empty model.
pub fn height_ratio(points: &[[f32; 3]]) -> Option<f32> {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let (h, len) = (hi[1] - lo[1], (hi[0] - lo[0]).max(hi[2] - lo[2]));
    (h.is_finite() && len.is_finite() && h > 0.0 && len > 0.0).then(|| h / len)
}

/// The field manual's archive for files of `kind` (an area's survey, an
/// animal's specimen file, a weapon's armoury file).
pub fn archive(kind: Tab) -> &'static str {
    match kind {
        Tab::Area => "DHC SURVEY ARCHIVE",
        Tab::Arms => "DHC ARMOURY",
        _ => "DHC SPECIMEN DATABASE",
    }
}

/// The retrieval sequence's log for the file of `name`, of `kind`;
/// `model`: a 3D model is made (else the photograph is retrieved).
pub fn retrieve_log(kind: Tab, name: &str, model: bool) -> Vec<String> {
    let (notes, model) = match (kind, model) {
        (Tab::Area, true) => ("SURVEY NOTES", "RENDERING TERRAIN MODEL"),
        (Tab::Area, false) => ("SURVEY NOTES", "RETRIEVING AERIAL PHOTOGRAPH"),
        (Tab::Arms, true) => ("ARMOURY LICENCES", "RENDERING 3D SCHEMATIC"),
        (Tab::Arms, false) => ("ARMOURY LICENCES", "RETRIEVING PHOTOGRAPH"),
        (_, true) => ("FIELD NOTES", "RECONSTRUCTING 3D SPECIMEN"),
        (_, false) => ("FIELD NOTES", "RETRIEVING PHOTOGRAPH"),
    };
    vec![
        format!("> QUERYING {}...", archive(kind)),
        format!("> FILE LOCATED: {}", name.trim().to_uppercase()),
        format!("> DECRYPTING {notes}..."),
        format!("> {model}..."),
        "> CROSS-CHECKING HUNTER RECORDS...".into(),
        "> ACCESS GRANTED".into(),
    ]
}

/// Lines of `log` shown `t` seconds into the retrieval.
pub fn retrieve_shown(log_len: usize, t: f32) -> usize {
    let step = RETRIEVE_S / log_len.max(1) as f32;
    ((t / step) as usize + 1).min(log_len)
}

/// A length in metres, or feet for `us` (the trophy plaque's units).
pub(super) fn length(m: f32, us: bool) -> String {
    if us {
        format!("{:.1} ft", m * 3.281)
    } else {
        format!("{m:.1} m")
    }
}

/// A weight in tonnes, or short tons for `us` (the plaque's).
fn weight(t: f32, us: bool) -> String {
    if us {
        format!("{:.2} t", t / 0.907)
    } else {
        format!("{t:.2} T")
    }
}

/// `lo - hi` in `unit`, or one value when they round alike.
fn range(lo: f32, hi: f32, unit: impl Fn(f32) -> String) -> String {
    let (a, b) = (unit(lo), unit(hi));
    if a == b {
        a
    } else {
        format!("{a} - {b}")
    }
}

/// A date as the trophies keep it, in the plaque's order.
fn date(d: i32, us: bool) -> String {
    let (day, month, year) = (d & 255, (d >> 10) & 255, d >> 20);
    if us {
        format!("{month}.{day}.{year}")
    } else {
        format!("{day}.{month}.{year}")
    }
}

impl Specimen {
    /// Its weight at size `s` (the trophy plaque's `mass * s * s`).
    pub fn weight_at(&self, s: f32) -> f32 {
        self.mass * s * s
    }

    /// The file's lines. `areas`: the area names by catalog index;
    /// `native`: [`native_areas`]; `rec`: the hunter's record (none: no
    /// hunter signed in); `us`: US units.
    pub fn lines(
        &self,
        areas: &[String],
        native: Option<&[usize]>,
        rec: Option<&Record>,
        us: bool,
    ) -> Vec<Line> {
        let mut v = vec![Line::Head("CLASSIFICATION")];
        let diet = match self.diet {
            Some(Diet::Carnivore) => "CARNIVORE",
            Some(Diet::Herbivore) => "HERBIVORE",
            None => "UNCLASSIFIED",
        };
        v.push(Line::Fact("DIET", diet.into()));
        let (lo, hi) = self.scales;
        if self.length > 0.0 {
            let l = self.length;
            v.push(Line::Fact(
                "LENGTH",
                range(l * lo, l * hi, |x| length(x, us)),
            ));
            if let Some(r) = self.height_ratio.filter(|r| *r > 0.0) {
                let h = range(l * r * lo, l * r * hi, |x| length(x, us));
                v.push(Line::Fact("HEIGHT", format!("{h} (EST.)")));
            }
        }
        if self.mass > 0.0 {
            v.push(Line::Fact(
                "WEIGHT",
                range(self.weight_at(lo), self.weight_at(hi), |x| weight(x, us)),
            ));
        }
        v.push(Line::Blank);
        v.push(Line::Head("LICENSING"));
        if let Some(class) = self.find.label() {
            v.push(Line::Fact("CLASS", class.into()));
        }
        if self.unlisted {
            v.push(Line::Fact("PERMIT", "NOT ISSUED".into()));
        } else {
            v.push(Line::Fact("PERMIT", format!("{} PTS", self.permit)));
        }
        if let Some(s) = self.score {
            // Whole points, as the hunt adds them (tranquilized x1.25).
            let tranq = (s as f32 * 1.25) as i32;
            v.push(Line::Fact("BOUNTY", format!("{s} PTS (TRANQ {tranq})")));
        }
        let name = |a: &usize| {
            areas
                .get(*a)
                .cloned()
                .unwrap_or_else(|| format!("AREA {}", a + 1))
        };
        if let Some(n) = native {
            v.push(Line::Blank);
            v.push(Line::Head("NATIVE TO"));
            if n.is_empty() {
                v.push(Line::Item("NO AUTHORISED AREA".into()));
            }
            v.extend(n.iter().map(|a| Line::Item(name(a))));
        }
        v.push(Line::Blank);
        v.push(Line::Head("MAY APPEAR ON"));
        if self.appears.is_empty() {
            v.push(Line::Item("PERMIT HUNTS ONLY".into()));
        } else if self.appears.len() == areas.len() && !areas.is_empty() {
            v.push(Line::Item("EVERY AREA".into()));
        } else {
            v.extend(self.appears.iter().map(|a| Line::Item(name(a))));
        }
        if let Some(h) = &self.herding {
            v.push(Line::Blank);
            v.push(Line::Head("HERDING"));
            let own = self.name.trim();
            let names = |list: &[String]| {
                list.iter()
                    .map(|n| {
                        if n.trim().eq_ignore_ascii_case(own) {
                            "OWN KIND".to_string()
                        } else {
                            n.trim().to_uppercase()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if !h.mates.is_empty() {
                v.push(Line::Fact("HERDS WITH", names(&h.mates)));
            }
            if !h.young.is_empty() {
                v.push(Line::Fact("YOUNG", names(&h.young)));
            }
            let accepts = match (h.accepts, h.coexists) {
                (Some(Level::Friendly), _) => Some("FRIENDLY FROM THE START"),
                (Some(Level::Trusted), _) => Some("TRUSTED FROM THE START"),
                (Some(Level::Wary), true) => Some("WHEN QUIET"),
                _ => None,
            };
            if let Some(a) = accepts {
                v.push(Line::Fact("ACCEPTS HUNTER", a.into()));
            }
        }
        v.push(Line::Blank);
        v.push(Line::Head("HUNTER RECORDS"));
        let Some(rec) = rec else {
            v.push(Line::Item("NO HUNTER SIGNED IN".into()));
            return v;
        };
        let selected = rec.selected(&self.name);
        if selected > 0 {
            v.push(Line::Fact("SELECTED", format!("{selected} HUNTS")));
        }
        let all = rec.figures(&self.name, None);
        v.extend(self.figure_lines(&all, us));
        if !self.skins.is_empty() {
            v.push(Line::Blank);
            v.push(Line::Head("SKINS FOUND"));
            for (k, skin) in self.skins.iter().enumerate() {
                let mut name = skin.name.trim().to_uppercase();
                if self.skin_shown == Some(k) {
                    name.push_str("  (SHOWN)");
                }
                v.push(Line::Link(k, name));
                let f = rec.figures(&self.name, Some(&skin.id));
                v.extend(self.figure_lines(&f, us).into_iter().map(|l| match l {
                    Line::Item(s) => Line::Item(format!("  {s}")),
                    l => l,
                }));
            }
        }
        if all.kills > 0 {
            v.push(Line::Item(
                "ARCHIVED: KEPT AFTER A TROPHY LEAVES THE ROOM".into(),
            ));
        }
        v
    }

    /// A species' or a skin's figures: fatalities, sightings, kills and
    /// tranquilized animals, the largest and the top score with where they
    /// were made.
    fn figure_lines(&self, f: &SkinFigures, us: bool) -> Vec<Line> {
        let mut v = Vec::new();
        if f.killed_by > 0 {
            v.push(Line::Fact("FATALITIES", format!("{} HUNTERS", f.killed_by)));
        }
        if f.scans > 0 {
            v.push(Line::Fact("SIGHTED", format!("{} HUNTS", f.scans)));
        }
        if f.kills == 0 {
            v.push(Line::Item("NO KILLS ON FILE".into()));
            return v;
        }
        v.push(Line::Fact("KILLS", (f.kills - f.tranq).to_string()));
        if f.tranq > 0 {
            v.push(Line::Fact("TRANQ", format!("{} SEDATED", f.tranq)));
        }
        match f.biggest {
            Some(k) => {
                let mut s = weight(self.weight_at(k.scale), us);
                if self.length > 0.0 {
                    s = format!("{s} / {}", length(self.length * k.scale, us));
                }
                v.push(Line::Fact("LARGEST", s));
                v.push(Line::Item(self.kill_note(k, us)));
            }
            // Kills recorded before sizes were kept.
            None => v.push(Line::Fact("LARGEST", "SIZE NOT RECORDED".into())),
        }
        if let Some(k) = f.best {
            v.push(Line::Fact("TOP SCORE", format!("{} PTS", k.score)));
            v.push(Line::Item(self.kill_note(k, us)));
        }
        v
    }

    /// Where and how a kill was made, under its record.
    fn kill_note(&self, k: &Kill, us: bool) -> String {
        let mut parts = Vec::new();
        for s in [&k.weapon, &k.area] {
            if !s.trim().is_empty() {
                parts.push(s.trim().to_uppercase());
            }
        }
        if k.mode == Mode::Survival {
            parts.push("SURVIVAL".into());
        }
        if k.date != 0 {
            parts.push(date(k.date, us));
        }
        format!("  {}", parts.join(", "))
    }
}
