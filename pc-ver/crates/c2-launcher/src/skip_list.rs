//! The missions the 3DS plan leaves out, as `c2-cook --skip-list` writes
//! them (a line each: id, title, area, reason; tab-separated). The launcher
//! reads them before a 3DS build and asks whether to build without them.

/// A mission the 3DS pack will not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedMission {
    pub id: String,
    pub title: String,
    pub area: String,
    pub reason: String,
}

/// The skipped missions in `text`; malformed lines are ignored.
pub fn parse(text: &str) -> Vec<SkippedMission> {
    text.lines()
        .filter_map(|l| {
            let mut c = l.split('\t');
            let (id, title, area, reason) = (c.next()?, c.next()?, c.next()?, c.next()?);
            (!id.trim().is_empty()).then(|| SkippedMission {
                id: id.into(),
                title: title.into(),
                area: area.into(),
                reason: reason.into(),
            })
        })
        .collect()
}

/// Adds `more` to `all`, a mission skipped by several packs once.
pub fn merge(all: &mut Vec<SkippedMission>, more: Vec<SkippedMission>) {
    for m in more {
        if !all
            .iter()
            .any(|a| a.id.eq_ignore_ascii_case(&m.id) && a.area.eq_ignore_ascii_case(&m.area))
        {
            all.push(m);
        }
    }
}

/// What the build does once the skipped list is known.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Nothing is skipped: the build goes on as before.
    Build,
    /// Ask first.
    Ask,
}

pub fn next(skips: &[SkippedMission]) -> Next {
    if skips.is_empty() {
        Next::Build
    } else {
        Next::Ask
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cookers_lines_parse_and_repeats_merge() {
        let text = "big\tBig hunt\tarea1\tit asks for 9 Moa and the plan carries 5\n\nbad line\n";
        let list = parse(text);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Big hunt");
        assert_eq!(list[0].area, "area1");
        let mut all = list.clone();
        merge(&mut all, list);
        assert_eq!(all.len(), 1);
    }

    #[test]
    fn nothing_skipped_builds_without_asking() {
        assert_eq!(next(&[]), Next::Build);
        assert_eq!(next(&parse("m\tM\ta\tr\n")), Next::Ask);
    }
}
