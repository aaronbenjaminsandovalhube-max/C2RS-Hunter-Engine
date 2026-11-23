//! The skins with issues, one group per root cause: candidates that match
//! the same species, a source's unused models, skins a build moved into the
//! same species. Display only: a group never answers for its members, and
//! nothing here is applied.

use super::{Issue, Why};

/// What the members of a group have in common.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Cause {
    /// Probable skins the registry suggests for the same species.
    Match(String),
    /// A source's models no entry uses (optional).
    Unused,
    /// 0.8.0 moved these into one species (`true`: as automatic skins).
    Moved { species: String, auto: bool },
    /// No other issue shares the cause.
    Alone,
}

/// Issues sharing a cause, as indices into the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Group {
    pub cause: Cause,
    pub source: String,
    pub members: Vec<usize>,
}

fn collect(
    list: &[Issue],
    pick: impl Fn(&Issue) -> bool,
    key: impl Fn(&Issue) -> Cause,
) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for (n, i) in list.iter().enumerate().filter(|(_, i)| pick(i)) {
        let cause = key(i);
        let found = (cause != Cause::Alone)
            .then(|| {
                out.iter()
                    .position(|g| g.cause == cause && g.source == i.source)
            })
            .flatten();
        match found {
            Some(g) => out[g].members.push(n),
            None => out.push(Group {
                cause,
                source: i.source.clone(),
                members: vec![n],
            }),
        }
    }
    // A cause shared by one issue is not a group.
    for g in &mut out {
        if g.members.len() == 1 && matches!(g.cause, Cause::Match(_) | Cause::Moved { .. }) {
            g.cause = Cause::Alone;
        }
    }
    out
}

/// The issues that need a decision, not 0.8.0 changes: candidates for the
/// same species together.
pub(crate) fn decisions(list: &[Issue]) -> Vec<Group> {
    collect(
        list,
        |i| i.needs_decision() && !i.why.is_review(),
        |i| match &i.why {
            Why::Unplaced {
                suggested: Some(sg),
            } => Cause::Match(sg.clone()),
            _ => Cause::Alone,
        },
    )
}

/// Models no entry uses, one group per source.
pub(crate) fn unused(list: &[Issue]) -> Vec<Group> {
    collect(list, Issue::optional, |_| Cause::Unused)
}

/// The 0.8.0 changes: skins moved into one species together.
pub(crate) fn changes(list: &[Issue]) -> Vec<Group> {
    collect(
        list,
        |i| i.why.is_review(),
        |i| match &i.why {
            Why::Grouped { species } => Cause::Moved {
                species: species.clone(),
                auto: false,
            },
            Why::AutoSkin { species } => Cause::Moved {
                species: species.clone(),
                auto: true,
            },
            _ => Cause::Alone,
        },
    )
}
