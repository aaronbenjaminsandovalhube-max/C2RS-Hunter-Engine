//! The queue a selection stands for. A test's `needs` come before it, also
//! when the selection did not name them.

use std::collections::BTreeSet;

use crate::catalog::{Catalog, Category, Test};
use crate::platform::Platform;
use crate::Error;

/// What to run. Ids and groups add tests; category and platform narrow them.
#[derive(Debug, Default)]
pub struct Selection {
    pub ids: Vec<String>,
    /// The first part of an id, such as `data`.
    pub groups: Vec<String>,
    pub category: Option<Category>,
    pub platform: Option<Platform>,
    /// Every test: must be asked for, so nothing runs everything by omission.
    pub all: bool,
}

/// A test and the platform its result will be for.
#[derive(Debug)]
pub struct Planned<'c> {
    pub test: &'c Test,
    pub platform: Platform,
}

fn refused(why: impl Into<String>) -> Error {
    Error::invalid("selection", why)
}

/// The platform to record: the one asked for, else this computer's, else one
/// it can start, else the first the test names.
fn platform(t: &Test, asked: Option<Platform>, os: &str) -> Platform {
    if let Some(p) = asked.filter(|p| t.platforms.contains(p)) {
        return p;
    }
    let here: &[Platform] = match os {
        "linux" => &[
            Platform::PcLinux,
            Platform::OriginalWine,
            Platform::Azahar,
            Platform::Cemu,
        ],
        "windows" => &[Platform::PcWindows],
        _ => &[],
    };
    here.iter()
        .copied()
        .find(|p| t.platforms.contains(p))
        // The catalog refuses a test without platforms.
        .unwrap_or_else(|| t.platforms.first().copied().unwrap_or(Platform::PcLinux))
}

/// The tests of `selection` in running order, for a computer running `os`.
pub fn select<'c>(
    catalog: &'c Catalog,
    selection: &Selection,
    os: &str,
) -> Result<Vec<Planned<'c>>, Error> {
    let named = !selection.ids.is_empty() || !selection.groups.is_empty();
    if !named && !selection.all && selection.category.is_none() && selection.platform.is_none() {
        return Err(refused("nothing selected: name tests or give --all"));
    }
    if named && selection.all {
        return Err(refused(
            "--all already selects every test: drop it or the names",
        ));
    }
    if let Some(id) = selection.ids.iter().find(|id| catalog.get(id).is_none()) {
        return Err(refused(format!("no test {id:?} (see `c2test list`)")));
    }
    let in_group = |t: &Test, g: &str| t.id.strip_prefix(g).is_some_and(|r| r.starts_with('/'));
    if let Some(g) = selection
        .groups
        .iter()
        .find(|g| !catalog.tests.iter().any(|t| in_group(t, g)))
    {
        return Err(refused(format!("no test is in group {g:?}")));
    }
    let chosen: Vec<&Test> = catalog
        .tests
        .iter()
        .filter(|t| {
            !named
                || selection.ids.contains(&t.id)
                || selection.groups.iter().any(|g| in_group(t, g))
        })
        .filter(|t| selection.category.is_none_or(|c| t.category == c))
        .filter(|t| selection.platform.is_none_or(|p| t.platforms.contains(&p)))
        .collect();
    if chosen.is_empty() {
        return Err(refused("the selection matches no test"));
    }
    fn add<'c>(
        catalog: &'c Catalog,
        test: &'c Test,
        seen: &mut BTreeSet<&'c str>,
        out: &mut Vec<&'c Test>,
    ) {
        if !seen.insert(&test.id) {
            return;
        }
        // The catalog refuses needs that name nothing or go in a circle.
        for need in test.needs.iter().filter_map(|id| catalog.get(id)) {
            add(catalog, need, seen, out);
        }
        out.push(test);
    }
    let (mut seen, mut ordered) = (BTreeSet::new(), Vec::new());
    for test in chosen {
        add(catalog, test, &mut seen, &mut ordered);
    }
    Ok(ordered
        .into_iter()
        .map(|test| Planned {
            test,
            platform: platform(test, selection.platform, os),
        })
        .collect())
}
