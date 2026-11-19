//! The Field Guide's area surveys (DHC OS on PC and Android): what the
//! terminal says about one area of the catalog, from the island rules, the
//! game's secret animals and the hunter's record. Its animals and weapons
//! are links to their own files, in [`links`]'s order, and after them the
//! unlisted species the hunter found there (`dhc::guide`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use super::guide::Unlisted;
use super::specimen::{issued_on, Line};
use super::{Catalog, Rules, Tab};
use crate::record::Record;

const TIMES: [&str; 3] = ["DAWN", "DAY", "NIGHT"];

/// The files area `area`'s survey links to: the animals, then the weapons
/// its island issues, each only when the island restricts them.
pub fn links(cat: &Catalog, rules: &Rules, area: usize) -> Vec<(Tab, usize)> {
    [Tab::Targets, Tab::Arms]
        .into_iter()
        .flat_map(|tab| {
            issued_on(cat, rules, area, tab)
                .unwrap_or_default()
                .into_iter()
                .map(move |i| (tab, i))
        })
        .collect()
}

/// How many species may turn up without a TARGETS entry, of those named
/// in `appear` (the animals that may turn up on an area: its secret
/// animals and roaming add-ons the menu doesn't list). Each name counts
/// once; one the catalog lists is known.
pub fn unknown(cat: &Catalog, appear: &[String]) -> usize {
    unknown_beside(cat, &[], appear)
}

/// [`unknown`], where the unlisted species the hunter `found` are known
/// too.
pub fn unknown_beside(cat: &Catalog, found: &[Unlisted], appear: &[String]) -> usize {
    let mut seen: Vec<&str> = Vec::new();
    for n in appear.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        let known = |a: &str| a.trim().eq_ignore_ascii_case(n);
        let listed =
            cat.animals.iter().any(|a| known(&a.name)) || found.iter().any(|f| known(&f.name));
        if !listed && !seen.iter().any(|s| s.eq_ignore_ascii_case(n)) {
            seen.push(n);
        }
    }
    seen.len()
}

/// Area `area`'s survey: its permit and times, the animals and weapons
/// issued there (each a link, or ALL), the unknown species (`unknown`),
/// its aquatic dinosaurs (`aquatic`: found, in all), the unlisted species
/// the hunter found there (`identified`: their names, links after
/// [`links`]'), and the hunter's records there (`rec`; none: no hunter
/// signed in).
pub fn lines(
    cat: &Catalog,
    rules: &Rules,
    area: usize,
    unknown: usize,
    aquatic: (usize, usize),
    identified: &[String],
    rec: Option<&Record>,
) -> Vec<Line> {
    let Some(it) = cat.areas.get(area) else {
        return Vec::new();
    };
    let mut v = vec![
        Line::Head("SURVEY"),
        Line::Fact("PERMIT", format!("{} PTS", it.price)),
    ];
    let times: Vec<&str> = (0..3)
        .filter(|&t| rules.allows_time(cat, area, t))
        .map(|t| TIMES[t])
        .collect();
    if times.len() != TIMES.len() {
        let s = if times.is_empty() {
            "NONE".to_string()
        } else {
            times.join(", ")
        };
        v.push(Line::Fact("TIMES", s));
    }
    let links = links(cat, rules, area);
    // Links are numbered as the lines list them: the animals, those
    // identified, then the weapons.
    let mut k = 0;
    for (tab, head) in [
        (Tab::Targets, "LICENSED SPECIMENS"),
        (Tab::Arms, "AUTHORISED ARMS"),
    ] {
        v.push(Line::Blank);
        v.push(Line::Head(head));
        match issued_on(cat, rules, area, tab) {
            None => v.push(Line::Item("ALL".into())),
            Some(l) if l.is_empty() => v.push(Line::Item("NONE AUTHORISED".into())),
            Some(_) => {
                for &(t, i) in links.iter().filter(|l| l.0 == tab) {
                    let name = cat.list(t).get(i).map_or("", |x| x.name.as_str());
                    v.push(Line::Link(k, name.trim().to_uppercase()));
                    k += 1;
                }
            }
        }
        if tab == Tab::Targets {
            v.push(Line::Item(format!("TOTAL DINOSAURS UNKNOWN: {unknown}")));
            if let Some(l) = aquatic_line(aquatic) {
                v.push(Line::Item(l));
            }
            if !identified.is_empty() {
                v.push(Line::Head("IDENTIFIED, NOT LICENSED"));
                for n in identified {
                    v.push(Line::Link(k, n.trim().to_uppercase()));
                    k += 1;
                }
            }
        }
    }
    v.push(Line::Blank);
    v.push(Line::Head("HUNTER RECORDS"));
    match rec {
        None => v.push(Line::Item("NO HUNTER SIGNED IN".into())),
        Some(r) => v.extend(records(r, &it.stem, &it.name)),
    }
    v
}

/// A map's aquatic line, `(found, in all)`: none when no aquatic
/// dinosaur lives there.
pub fn aquatic_line((found, all): (usize, usize)) -> Option<String> {
    (all > 0).then(|| format!("AQUATIC DINOS DISCOVERED: {found} OF {all}"))
}

/// The hunter's records on the map with file stem `map` and name `title`:
/// hunts deployed and completed, deaths, kills and kills per hunt.
fn records(r: &Record, map: &str, title: &str) -> Vec<Line> {
    let (deployed, kills) = (r.deploys_on(map), r.kills_on(map, title));
    let mut v = vec![
        Line::Fact("DEPLOYED", format!("{deployed} HUNTS")),
        Line::Fact("HUNTS", format!("{} COMPLETED", r.hunts_on(map))),
        Line::Fact("DEATHS", r.deaths_on(map).to_string()),
        Line::Fact("KILLS", kills.to_string()),
    ];
    if deployed > 0 {
        let avg = kills as f32 / deployed as f32;
        v.push(Line::Fact("PER HUNT", format!("{avg:.1} KILLS")));
    }
    v
}
