//! Importing weapon hands into a recipe: a `hands.txt`-style file (a mod's
//! `_HANDS.TXT`, a recipe's `<name>.hands.txt`, the player's own file)
//! becomes `[[settings.hands]]` entries, after a preview of what it adds,
//! what it replaces and what it leaves out.

use std::collections::BTreeSet;
use std::path::Path;

use c2_formats::hands::{Hands, Model, MAX_BYTES, MAX_RULES};
use c2_mods::hands::ModelHands;
use eframe::egui::{self, RichText};

use crate::theme;

/// What importing would do to the recipe's entries.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Plan {
    /// Models the recipe has no entry for.
    pub added: Vec<ModelHands>,
    /// Models whose entry differs and is replaced.
    pub replaced: Vec<ModelHands>,
    /// Entries the recipe has already, the same.
    pub same: usize,
    /// Models the instance's game does not have: left out.
    pub absent: Vec<ModelHands>,
    /// The file was cut short (too long, or too many rules).
    pub capped: bool,
}

impl Plan {
    pub fn changes(&self) -> usize {
        self.added.len() + self.replaced.len()
    }
}

/// The file's rules (cut at the limits, see `Hands::parse_capped`) and
/// whether it was cut. A file past ten times the limit is refused unread.
pub(crate) fn read_file(path: &Path) -> Result<(Hands, bool), String> {
    let len = std::fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    if len > MAX_BYTES as u64 * 10 {
        return Err(format!(
            "{} is too big for a weapon hands file ({} MiB)",
            path.display(),
            len >> 20
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Hands::parse_capped(&bytes))
}

/// One entry per model of `hands` (the rules of a model named twice add
/// up), in the file's order.
fn entries(hands: &Hands) -> Vec<ModelHands> {
    let mut seen = BTreeSet::new();
    hands
        .models
        .iter()
        .filter(|m| seen.insert(m.id.trim().to_ascii_lowercase()))
        .map(|m| {
            ModelHands::from_model(&Model {
                id: m.id.clone(),
                note: m.note.clone(),
                instance: false,
                rules: hands.rules_for(&m.id).copied().collect(),
            })
        })
        .collect()
}

/// What importing `hands` into `list` would do; `present` holds the
/// instance's model ids (`sha256:<hex>`), or is `None` while they are not
/// known: then every entry is kept, and marked once they are. An error
/// when the file names no model.
pub(crate) fn plan(
    hands: &Hands,
    capped: bool,
    list: &[ModelHands],
    present: Option<&BTreeSet<String>>,
) -> Result<Plan, String> {
    if hands.models.is_empty() {
        return Err("No weapon rules found".into());
    }
    let mut plan = Plan {
        capped,
        ..Plan::default()
    };
    for e in entries(hands) {
        if present.is_some_and(|p| !p.contains(&e.model)) {
            plan.absent.push(e);
            continue;
        }
        match list.iter().find(|h| h.model.eq_ignore_ascii_case(&e.model)) {
            Some(old) if same(old, &e) => plan.same += 1,
            Some(_) => plan.replaced.push(e),
            None => plan.added.push(e),
        }
    }
    Ok(plan)
}

/// Entries are the same when their rules are (the note is a label).
fn same(a: &ModelHands, b: &ModelHands) -> bool {
    ModelHands {
        note: String::new(),
        ..a.clone()
    } == ModelHands {
        note: String::new(),
        ..b.clone()
    }
}

/// Puts the plan's entries into `list`.
pub(crate) fn apply(plan: &Plan, list: &mut Vec<ModelHands>) {
    for e in plan.added.iter().chain(&plan.replaced) {
        match list
            .iter_mut()
            .find(|h| h.model.eq_ignore_ascii_case(&e.model))
        {
            Some(h) => *h = e.clone(),
            None => list.push(e.clone()),
        }
    }
}

/// The preview's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Waiting,
    Apply,
    Cancel,
}

fn names(list: &[ModelHands]) -> String {
    let shown: Vec<String> = list
        .iter()
        .take(8)
        .map(|h| {
            if h.note.is_empty() {
                h.model.chars().take(19).collect::<String>() + "..."
            } else {
                h.note.rsplit('/').next().unwrap_or(&h.note).to_string()
            }
        })
        .collect();
    let more = list.len().saturating_sub(shown.len());
    if more > 0 {
        format!("{} and {more} more", shown.join(", "))
    } else {
        shown.join(", ")
    }
}

/// The preview: counts, the models, Apply and Cancel.
pub(crate) fn preview_ui(ctx: &egui::Context, source: &str, plan: &Plan) -> Answer {
    let mut answer = Answer::Waiting;
    egui::Modal::new(egui::Id::unique("hands-import")).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.label(
            RichText::new("Import weapon hands")
                .color(theme::sand())
                .strong(),
        );
        ui.label(RichText::new(source).color(theme::dim()));
        let row = |ui: &mut egui::Ui, what: &str, list: &[ModelHands], note: &str| {
            if !list.is_empty() {
                ui.label(format!("{what} {}: {}{note}", list.len(), names(list)));
            }
        };
        row(ui, "Added", &plan.added, "");
        row(ui, "Replaced", &plan.replaced, "");
        if plan.same > 0 {
            ui.label(format!("Already the same: {}", plan.same));
        }
        row(
            ui,
            "Not in this instance",
            &plan.absent,
            " (left out: the game has no such weapon)",
        );
        if plan.capped {
            ui.label(
                RichText::new(format!(
                    "The file was cut short: only its first {MAX_RULES} rules in {} MiB are read.",
                    MAX_BYTES >> 20
                ))
                .color(theme::gold()),
            );
        }
        if plan.changes() == 0 {
            ui.label(RichText::new("Nothing to change.").color(theme::dim()));
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    plan.changes() > 0,
                    egui::Button::new(RichText::new("Apply").color(theme::gold()).strong())
                        .fill(theme::green()),
                )
                .clicked()
            {
                answer = Answer::Apply;
            }
            if ui.button("Cancel").clicked() {
                answer = Answer::Cancel;
            }
        });
    });
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn present(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_preview_sorts_added_replaced_and_absent() {
        let hands = Hands::parse(
            b"model sha256:aa ; HUNTDAT/WEAPONS/A.CAR\ndrop piece 1\n\
              model sha256:bb\ndrop piece 2\nmodel sha256:cc\nkeep all\n\
              model sha256:dd\nkeep all\nmodel sha256:aa\ndrop piece 3\n",
        );
        let list = vec![
            ModelHands {
                model: "sha256:bb".into(),
                drop_pieces: vec![2],
                ..Default::default()
            },
            ModelHands {
                model: "sha256:cc".into(),
                drop_pieces: vec![9],
                ..Default::default()
            },
        ];
        let p = plan(
            &hands,
            false,
            &list,
            Some(&present(&["sha256:aa", "sha256:bb", "sha256:cc"])),
        )
        .unwrap();
        assert_eq!(p.added.len(), 1);
        assert_eq!(
            p.added[0].drop_pieces,
            [1, 3],
            "a model named twice adds up"
        );
        assert_eq!(p.same, 1, "bb is the same");
        assert_eq!(p.replaced.len(), 1);
        assert!(p.replaced[0].keep_all);
        assert_eq!(p.absent.len(), 1, "dd is not in this instance");
        let mut after = list;
        apply(&p, &mut after);
        assert_eq!(after.len(), 3);
        assert!(after.iter().any(|h| h.model == "sha256:cc" && h.keep_all));
        assert!(after.iter().all(|h| h.model != "sha256:dd"));
    }

    #[test]
    fn an_unknown_game_keeps_every_entry() {
        let hands = Hands::parse(b"model sha256:aa\nkeep all\n");
        let p = plan(&hands, false, &[], None).unwrap();
        assert_eq!((p.added.len(), p.absent.len()), (1, 0));
    }

    #[test]
    fn a_file_with_no_rules_says_so() {
        let hands = Hands::parse(b"; nothing here\nfrobnicate 3\n");
        assert_eq!(
            plan(&hands, false, &[], None).unwrap_err(),
            "No weapon rules found"
        );
    }

    #[test]
    fn a_file_is_read_with_its_limits() {
        let t = crate::publish::tests::Temp::new();
        let path = t.0.join("x.hands.txt");
        std::fs::write(&path, "model sha256:aa\ndrop piece 1\n").unwrap();
        let (h, capped) = read_file(&path).unwrap();
        assert!(!capped && h.names("sha256:aa"));
        assert!(read_file(&t.0.join("missing.txt")).is_err());
    }
}
