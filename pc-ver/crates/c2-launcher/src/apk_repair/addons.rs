//! Fix missing for animals and weapons imported from an APK: which of the
//! assigned APKs each can be made again from.

use std::collections::BTreeMap;
use std::path::PathBuf;

use c2_mods::recipe::RecipeMod;

use super::{decide, inspect, Assigned, Decision, Files, Item};
use crate::config::AddonOrigin;

/// An imported add-on that is gone or not as the recipe pins it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Need {
    pub entry: RecipeMod,
    /// Where the instance has it.
    pub folder: PathBuf,
    pub origin: AddonOrigin,
}

/// Add-ons to make again from one APK.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Build {
    pub apk: PathBuf,
    pub needs: Vec<Need>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Question {
    /// The instance.
    pub recipe: PathBuf,
    /// The game they are imported against: the instance's, as Play builds
    /// on it.
    pub bases: Vec<PathBuf>,
    pub builds: Vec<Build>,
    /// Why others can't be made, each reason once.
    pub refused: Vec<Decision>,
    /// The base game (its id and APK) is from an older converter: asked
    /// about when there is nothing to build here.
    pub older: Option<(String, String)>,
}

/// The add-ons imported from one APK, and the APKs assigned for its game.
pub(crate) type Group = (Vec<Need>, Vec<PathBuf>);

/// `needs` by the APK each was imported from; `paths`: the APKs assigned
/// for the game an add-on came from.
pub(crate) fn groups(needs: Vec<Need>, paths: impl Fn(&AddonOrigin) -> Vec<PathBuf>) -> Vec<Group> {
    let mut by_apk = BTreeMap::<(String, String), Vec<Need>>::new();
    for need in needs {
        let key = (need.origin.apk.clone(), need.origin.file.clone());
        by_apk.entry(key).or_default().push(need);
    }
    by_apk
        .into_values()
        .map(|needs| {
            let paths = needs.first().map(|n| paths(&n.origin));
            (needs, paths.unwrap_or_default())
        })
        .collect()
}

/// Hashes the assigned APKs (not for the UI thread), and sorts the groups
/// into those that can be built and the reasons for the rest.
pub(crate) fn plan(groups: Vec<Group>) -> Result<(Vec<Build>, Vec<Decision>), String> {
    let mut seen = BTreeMap::<PathBuf, Assigned>::new();
    let (mut builds, mut refused) = (Vec::new(), Vec::new());
    for (needs, paths) in groups {
        let mut assigned = Vec::new();
        for path in paths {
            if !seen.contains_key(&path) {
                for a in inspect(vec![path.clone()])? {
                    seen.insert(path.clone(), a);
                }
            }
            assigned.extend(seen.get(&path).cloned());
        }
        let Some(apk) = needs.first().map(|n| n.origin.apk.clone()) else {
            continue;
        };
        match decide(Files::Gone, &Item::Game { apk }, &assigned) {
            Decision::Rebuild { apk } => builds.push(Build { apk, needs }),
            why => {
                if !refused.contains(&why) {
                    refused.push(why);
                }
            }
        }
    }
    Ok((builds, refused))
}
