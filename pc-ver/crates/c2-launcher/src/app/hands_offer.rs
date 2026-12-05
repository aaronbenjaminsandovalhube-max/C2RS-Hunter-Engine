//! A weapon hands file that comes with a shared recipe: an imported
//! `<recipe name>.toml` offers `<recipe name>.hands.txt` beside it (never a
//! plain `hands.txt`, which could be anyone's), after a preview of what it
//! adds. The entries are kept in the new instance whether or not its game
//! folder is known yet; the Advanced page marks those the game lacks.
use super::*;
use crate::recipe_edit::hands_import::{self, Answer, Plan};
use c2_mods::recipe::Recipe;

/// A file waiting for the player's answer.
pub(super) struct Offer {
    /// The imported instance's recipe.
    recipe: PathBuf,
    /// The file's name, as shown.
    label: String,
    plan: Plan,
    hands: c2_formats::hands::Hands,
}

/// `<name>.hands.txt` beside the recipe at `recipe` (`<name>.toml`).
pub(super) fn companion(recipe: &Path) -> Option<PathBuf> {
    let name = recipe.file_stem()?.to_string_lossy().into_owned();
    let file = recipe.with_file_name(format!("{name}.hands.txt"));
    file.is_file().then_some(file)
}

impl Launcher {
    /// Looks for the companion of the recipe `from` that was imported as
    /// `to`, and prepares its preview. Says so when it holds no rules.
    pub(super) fn offer_hands(&mut self, from: &Path, to: &Path) {
        let Some(file) = companion(from) else {
            return;
        };
        let label = file
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let shown = label.clone();
        let made = hands_import::read_file(&file).and_then(|(hands, capped)| {
            let list = Recipe::load(to)
                .map(|r| r.settings.hands)
                .unwrap_or_default();
            let plan = hands_import::plan(&hands, capped, &list, None)?;
            Ok(Offer {
                recipe: to.to_path_buf(),
                label,
                plan,
                hands,
            })
        });
        match made {
            Ok(offer) => self.ui.hands_offer = Some(offer),
            Err(e) => self.ui.note = Some((format!("{shown}: {e}"), theme::red())),
        }
    }

    /// The offer's preview, when no other question is open.
    pub(super) fn hands_offer_dialog(&mut self, ctx: &egui::Context) {
        if self.ui.dialog.is_some() {
            return;
        }
        let Some(o) = &self.ui.hands_offer else {
            return;
        };
        match hands_import::preview_ui(ctx, &format!("{} (came with the recipe)", o.label), &o.plan)
        {
            Answer::Waiting => {}
            Answer::Cancel => self.ui.hands_offer = None,
            Answer::Apply => {
                if let Some(o) = self.ui.hands_offer.take() {
                    self.ui.note = Some(match add_to_recipe(&o) {
                        Ok(n) => (
                            format!("Added {n} weapon hands to the instance."),
                            theme::text(),
                        ),
                        Err(e) => (format!("Weapon hands not added: {e}"), theme::red()),
                    });
                }
            }
        }
    }
}

/// The offer's entries written into its recipe file; how many.
fn add_to_recipe(o: &Offer) -> Result<usize, String> {
    let mut r = Recipe::load(&o.recipe).map_err(|e| e.to_string())?;
    // Planned again over the recipe as it is now.
    let plan = hands_import::plan(&o.hands, o.plan.capped, &r.settings.hands, None)?;
    hands_import::apply(&plan, &mut r.settings.hands);
    r.save(&o.recipe).map_err(|e| e.to_string())?;
    Ok(plan.changes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_recipes_own_hands_file_is_offered() {
        let t = crate::publish::tests::Temp::new();
        let recipe = t.0.join("pack.toml");
        std::fs::write(&recipe, "[recipe]\nid = 'pack'\n").unwrap();
        std::fs::write(t.0.join("hands.txt"), "model sha256:aa\nkeep all\n").unwrap();
        assert_eq!(
            companion(&recipe),
            None,
            "a plain hands.txt is never offered"
        );
        std::fs::write(t.0.join("other.hands.txt"), "model sha256:aa\n").unwrap();
        assert_eq!(companion(&recipe), None, "another recipe's file");
        let own = t.0.join("pack.hands.txt");
        std::fs::write(
            &own,
            "model sha256:aa\nkeep all\nmodel sha256:bb\ndrop piece 2\n",
        )
        .unwrap();
        assert_eq!(companion(&recipe), Some(own));
    }

    #[test]
    fn an_imported_recipe_keeps_the_offered_entries() {
        let t = crate::publish::tests::Temp::new();
        let from = t.0.join("pack.toml");
        let to = t.0.join("imported.toml");
        std::fs::write(&from, "[recipe]\nid = 'pack'\n").unwrap();
        std::fs::write(&to, "[recipe]\nid = 'pack'\n").unwrap();
        std::fs::write(
            t.0.join("pack.hands.txt"),
            "model sha256:aa ; HUNTDAT/WEAPONS/A.CAR\nkeep all\n",
        )
        .unwrap();
        let mut app = super::super::operation_tests::launcher();
        app.offer_hands(&from, &to);
        let offer = app.ui.hands_offer.take().expect("an offer");
        assert_eq!(offer.plan.added.len(), 1, "kept before the game is known");
        assert_eq!(add_to_recipe(&offer), Ok(1));
        let r = Recipe::load(&to).unwrap();
        assert_eq!(r.settings.hands.len(), 1);
        assert!(r.settings.hands[0].keep_all);
    }

    #[test]
    fn a_companion_with_no_rules_says_so() {
        let t = crate::publish::tests::Temp::new();
        let from = t.0.join("pack.toml");
        std::fs::write(&from, "[recipe]\nid = 'pack'\n").unwrap();
        std::fs::write(t.0.join("pack.hands.txt"), "; nothing\n").unwrap();
        let mut app = super::super::operation_tests::launcher();
        app.offer_hands(&from, &from);
        assert!(app.ui.hands_offer.is_none());
        let (msg, _) = app.ui.note.expect("said so");
        assert!(msg.contains("No weapon rules found"), "{msg}");
    }
}
