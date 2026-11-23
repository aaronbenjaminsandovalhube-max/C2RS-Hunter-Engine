//! The Fix window (docs/SPECIES-VARIANTS.md D53): where one skin goes.
//! Add it to an existing menu entry, give it an entry of its own, or leave
//! it out of this modpack. Before anything is saved it previews what
//! changes for spawning, score, the hunt menu and the record.

use c2_formats::mee::MenuIdentity;
use c2_mods::species::cautions::{self, Caution};
use c2_mods::species::review::{Review, SpeciesReview, VariantReview};
use c2_mods::species::settings::{Entry, SpeciesSettings};
use eframe::egui::{self, RichText};

use super::picker::{self, Choice};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Entry,
    Own,
    Unused,
}

/// The window's state for one skin.
#[derive(Debug, Clone)]
pub(crate) struct Fix {
    pub id: String,
    pub label: String,
    pub model_only: bool,
    pub mode: Mode,
    pub target: Option<Choice>,
    /// A model's own entry: the species whose entry it copies.
    pub like: Option<Choice>,
    pub name: String,
    search: String,
    like_search: String,
}

impl Fix {
    /// For skin `id`, starting on `suggested` (a species ID) when given.
    pub(crate) fn new(
        id: &str,
        label: &str,
        model_only: bool,
        suggested: Option<&str>,
        all: &[Choice],
    ) -> Self {
        Fix {
            id: id.into(),
            label: label.into(),
            model_only,
            mode: Mode::Entry,
            target: suggested.and_then(|s| all.iter().find(|c| c.id == s).cloned()),
            like: None,
            name: label.trim_end_matches(".car").to_string(),
            search: String::new(),
            like_search: String::new(),
        }
    }

    /// Whether the answer is complete.
    pub(crate) fn ready(&self) -> bool {
        match self.mode {
            Mode::Entry => self.target.is_some(),
            Mode::Own => !self.model_only || self.like.is_some(),
            Mode::Unused => true,
        }
    }

    /// Saves the answer in `s` (a merge first, when the chosen entry is a
    /// group not merged yet). False when it is not complete.
    pub(crate) fn apply(&self, s: &mut SpeciesSettings) -> bool {
        if !self.ready() {
            return false;
        }
        match self.mode {
            Mode::Entry => {
                let Some(t) = &self.target else { return false };
                if let Some(m) = &t.merge {
                    s.set_merge(m.clone());
                }
                s.set_entry(&self.id, Some(Entry::Species(t.id.clone())));
            }
            Mode::Own if self.model_only => {
                let like = self.like.as_ref().map(|c| {
                    c.merge
                        .as_ref()
                        .and_then(|m| m.species.first().cloned())
                        .unwrap_or_else(|| c.id.clone())
                });
                s.set_own(&self.id, like, Some(self.name.clone()));
            }
            Mode::Own => s.set_own(&self.id, None, None),
            Mode::Unused => s.set_entry(&self.id, Some(Entry::Unused)),
        }
        true
    }
}

fn find_variant<'a>(r: &'a Review, id: &str) -> Option<&'a VariantReview> {
    r.sources
        .iter()
        .flat_map(|s| &s.species)
        .flat_map(|sp| &sp.variants)
        .find(|v| v.id == id)
}

/// The species a choice stands for in the last build (a merge not built
/// yet: its members).
fn targets<'a>(r: &'a Review, c: &Choice) -> Vec<&'a SpeciesReview> {
    let ids: Vec<&str> = match &c.merge {
        Some(m) => m.species.iter().map(String::as_str).collect(),
        None => vec![c.id.as_str()],
    };
    r.sources
        .iter()
        .flat_map(|s| &s.species)
        .filter(|sp| ids.contains(&sp.id.as_str()))
        .collect()
}

/// What to tell the user before the answer is saved: another source or
/// animal, a placement that repeats what the species already has, and
/// what "Do not use" writes. The first two explain; only the repeat
/// blocks.
pub(crate) fn cautions(f: &Fix, r: Option<&Review>) -> Vec<Caution> {
    let Some(r) = r else { return Vec::new() };
    let (choice, template) = match f.mode {
        Mode::Entry => (f.target.as_ref(), false),
        Mode::Own if f.model_only => (f.like.as_ref(), true),
        _ => return Vec::new(),
    };
    let Some(c) = choice else { return Vec::new() };
    let ids: Vec<&str> = match &c.merge {
        Some(m) => m.species.iter().map(String::as_str).collect(),
        None => vec![c.id.as_str()],
    };
    cautions::placement(r, &f.id, &ids, template)
}

/// How the hunt menu picks an animal, in words.
pub(crate) fn identity_words(i: MenuIdentity, r: Option<&Review>) -> String {
    match i {
        MenuIdentity::Slot(k) => {
            let name = r.and_then(|r| r.menu_species.iter().find(|m| m.2 == k));
            match name {
                Some((_, n, _)) => format!("picked with {n} (hunt menu slot {k})"),
                None => format!("picked with hunt menu slot {k}"),
            }
        }
        MenuIdentity::Roaming => "offered as a roaming animal".into(),
        MenuIdentity::Unselectable => "never picked from the menu (spawns by its own rules)".into(),
    }
}

/// What the answer changes: `(what, how)` for spawning, score, the hunt
/// menu and the record.
pub(crate) fn preview(
    f: &Fix,
    r: Option<&Review>,
    s: &SpeciesSettings,
) -> Vec<(&'static str, String)> {
    let v = r.and_then(|r| find_variant(r, &f.id));
    let now = v.map(|v| identity_words(v.identity, r));
    let score = v
        .and_then(|v| v.source_score)
        .map_or(String::new(), |sc| format!(" ({sc})"));
    match f.mode {
        Mode::Entry => {
            let Some(t) = &f.target else {
                return vec![("Choose", "the menu entry to add it to.".into())];
            };
            let name = &t.label;
            let them = r.map(|r| targets(r, t)).unwrap_or_default();
            let menu = match them.iter().find_map(|sp| sp.menu_slot) {
                Some(k) => identity_words(MenuIdentity::Slot(k), r),
                None => match them
                    .iter()
                    .flat_map(|sp| &sp.variants)
                    .map(|v| v.identity)
                    .next()
                {
                    Some(i) => format!("{} (as {name})", identity_words(i, r)),
                    None => format!("as {name} is"),
                },
            };
            let rarity = s.rarity_of(&t.id).is_some();
            if f.model_only {
                vec![
                    (
                        "Spawning",
                        format!(
                            "It gets a copy of {name}'s default entry with this model and shares \
                             {name}'s spawns (equal shares unless you set them), so {name}'s \
                             count and placement do not change."
                        ),
                    ),
                    (
                        "Score",
                        format!("{name}'s default score (its entry is a copy)."),
                    ),
                    ("Hunt menu", format!("{} with {name}.", capital(&menu))),
                    (
                        "Record",
                        format!("Kills and the Field Guide list it as a skin of {name}."),
                    ),
                ]
            } else {
                let mut spawning = "Unchanged: it keeps its own spawn rules, so where and how \
                                    often it appears stays the mod's."
                    .to_string();
                if rarity {
                    spawning.push_str(&format!(" {name}'s custom rarity also redraws its skin."));
                }
                vec![
                    ("Spawning", spawning),
                    (
                        "Score",
                        format!("Unchanged: it keeps its own score{score}."),
                    ),
                    (
                        "Hunt menu",
                        match &now {
                            Some(n) => format!("{} (now: {n}).", capital(&menu)),
                            None => format!("{}.", capital(&menu)),
                        },
                    ),
                    (
                        "Record",
                        format!("Kills and the Field Guide list it as a skin of {name}."),
                    ),
                ]
            }
        }
        Mode::Own if f.model_only => {
            let Some(l) = &f.like else {
                return vec![(
                    "Choose",
                    "the animal whose entry it copies (stats, score and spawn rules).".into(),
                )];
            };
            let like = &l.label;
            vec![
                (
                    "Spawning",
                    format!(
                        "A new animal: a copy of {like}'s default entry with this model. It \
                         spawns by {like}'s rules in addition to {like}, so the maps where \
                         {like} appears get more animals."
                    ),
                ),
                ("Score", format!("{like}'s default score.")),
                (
                    "Hunt menu",
                    "Offered as a roaming animal, the way the hunt menu offers roamers. This is \
                     not a new classic hunt menu slot."
                        .into(),
                ),
                (
                    "Record",
                    format!("Its own animal, named {}.", f.name.trim()),
                ),
            ]
        }
        Mode::Own => vec![
            ("Spawning", "Unchanged: its own spawn rules.".into()),
            ("Score", format!("Unchanged{score}.")),
            (
                "Hunt menu",
                match &now {
                    Some(n) => {
                        format!("Unchanged: {n}. Its menu identity can be changed in its entry.")
                    }
                    None => "Unchanged.".into(),
                },
            ),
            (
                "Record",
                "Its own animal in the record and the Field Guide, under its own name.".into(),
            ),
        ],
        Mode::Unused => vec![
            (
                "Spawning",
                if f.model_only {
                    "None: no entry is made for it.".into()
                } else {
                    "Never spawns in this modpack.".into()
                },
            ),
            ("Score", "Not hunted, so none.".into()),
            ("Hunt menu", "Never picked or offered.".into()),
            (
                "Record",
                "Not in the record or the Field Guide. The mod's files are not changed; choose \
                 another answer to bring it back."
                    .into(),
            ),
        ],
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

/// What the window asks for.
pub(crate) enum Outcome {
    Apply,
    Cancel,
}

/// The window; `all` are the species to choose from.
pub(crate) fn window(
    ctx: &egui::Context,
    f: &mut Fix,
    all: &[Choice],
    r: Option<&Review>,
    s: &SpeciesSettings,
    names: &[(String, String)],
) -> Option<Outcome> {
    let mut out = None;
    egui::Window::new(format!("Fix: {}", f.label))
        .id(egui::Id::unique(("variant-fix", &f.id)))
        .collapsible(false)
        .resizable(true)
        .default_width(480.0)
        .show(ctx, |ui| {
            ui.label(RichText::new(&f.id).color(theme::dim()).small());
            ui.add_space(4.0);
            ui.radio_value(&mut f.mode, Mode::Entry, "Add it to an existing menu entry");
            ui.radio_value(
                &mut f.mode,
                Mode::Own,
                if f.model_only {
                    "Create a new menu entry for it (a roaming animal)"
                } else {
                    "Keep it as its own animal"
                },
            );
            ui.radio_value(&mut f.mode, Mode::Unused, "Do not use in this modpack");
            ui.separator();
            match f.mode {
                Mode::Entry => {
                    let selected = f.target.as_ref().map(|c| c.id.clone());
                    if let Some(c) =
                        picker::ui(ui, "fix-entry", &mut f.search, all, selected.as_deref())
                    {
                        f.target = Some(c.clone());
                    }
                }
                Mode::Own if f.model_only => {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(220.0));
                    });
                    ui.label(
                        RichText::new("Copies the entry (stats, score, spawn rules) of:")
                            .color(theme::sand()),
                    );
                    let selected = f.like.as_ref().map(|c| c.id.clone());
                    if let Some(c) =
                        picker::ui(ui, "fix-like", &mut f.like_search, all, selected.as_deref())
                    {
                        f.like = Some(c.clone());
                    }
                }
                _ => {}
            }
            ui.separator();
            let warn = cautions(f, r);
            for c in &warn {
                let color = if c.blocks() {
                    theme::red()
                } else {
                    theme::sand()
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(c.text(&|id| super::source_name(names, id))).color(color),
                    )
                    .wrap(),
                );
            }
            if f.mode == Mode::Unused {
                ui.add(
                    egui::Label::new(RichText::new(cautions::DONT_USE).color(theme::sand())).wrap(),
                );
            }
            ui.label(RichText::new("What changes").color(theme::section()));
            egui::Grid::new(("fix-preview", &f.id))
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    for (what, how) in preview(f, r, s) {
                        ui.label(RichText::new(what).color(theme::sand()));
                        ui.add(egui::Label::new(RichText::new(how).color(theme::text())).wrap());
                        ui.end_row();
                    }
                });
            ui.label(
                RichText::new("Saved in the recipe; it takes effect at the next build.")
                    .color(theme::dim()),
            );
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        f.ready() && !warn.iter().any(Caution::blocks),
                        egui::Button::new("Apply"),
                    )
                    .clicked()
                {
                    out = Some(Outcome::Apply);
                }
                if ui.button("Cancel").clicked() {
                    out = Some(Outcome::Cancel);
                }
            });
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_mods::species::settings::MergeChoice;

    fn choice(id: &str, label: &str, merge: Option<MergeChoice>) -> Choice {
        Choice {
            id: id.into(),
            label: label.into(),
            source: id.split(':').next().unwrap_or_default().into(),
            merge,
        }
    }

    #[test]
    fn each_answer_is_saved_and_a_group_is_merged_first() {
        let group = choice(
            "genesis:merge:troodon",
            "Troodon (Genesis)",
            Some(MergeChoice {
                id: "genesis:merge:troodon".into(),
                name: "Troodon".into(),
                species: vec!["genesis:roam:tf.car".into(), "genesis:roam:tm.car".into()],
            }),
        );
        let mut f = Fix::new("genesis:troo_jadem.car", "Troodon (M)", false, None, &[]);
        let mut s = SpeciesSettings::default();
        assert!(!f.apply(&mut s), "no entry chosen");
        f.target = Some(group.clone());
        assert!(f.apply(&mut s));
        assert_eq!(s.merge.len(), 1);
        assert_eq!(
            s.confirmed("genesis:troo_jadem.car").as_deref(),
            Some("genesis:merge:troodon")
        );
        // A model's own entry needs the animal it copies.
        let mut f = Fix::new("indo:indo_alt.car", "indo_alt.car", true, None, &[]);
        f.mode = Mode::Own;
        assert!(!f.ready());
        f.like = Some(group);
        f.name = "Indoraptor Alt".into();
        assert!(f.apply(&mut s));
        let c = s.skin_of("indo:indo_alt.car").expect("saved");
        assert_eq!(
            c.like.as_deref(),
            Some("genesis:roam:tf.car"),
            "a merge's first member"
        );
        assert_eq!(c.name.as_deref(), Some("Indoraptor Alt"));
        f.mode = Mode::Unused;
        assert!(f.apply(&mut s));
        assert_eq!(s.entry_of("indo:indo_alt.car"), Some(Entry::Unused));
    }

    #[test]
    fn the_preview_names_what_changes() {
        let mut f = Fix::new("g:t.car", "Troodon", false, None, &[]);
        f.target = Some(choice("b:menu:stego", "Stegosaurus", None));
        let s = SpeciesSettings::default();
        let p = preview(&f, None, &s);
        let what: Vec<&str> = p.iter().map(|(w, _)| *w).collect();
        assert_eq!(what, ["Spawning", "Score", "Hunt menu", "Record"]);
        assert!(p[0].1.starts_with("Unchanged"));
        assert!(p[3].1.contains("skin of Stegosaurus"));
        f.model_only = true;
        f.mode = Mode::Own;
        f.like = Some(choice("b:menu:raptor", "Raptor", None));
        let p = preview(&f, None, &s);
        assert!(p[0].1.contains("more animals"), "{p:?}");
        assert!(p[2].1.contains("not a new classic hunt menu slot"));
    }

    #[test]
    fn the_window_warns_before_apply_and_blocks_only_a_repeat() {
        use c2_formats::mee::MenuIdentity;
        use c2_mods::species::review::{SourceReview, VariantReview};
        let var = |id: &str, file: &str| VariantReview {
            id: id.into(),
            name: id.into(),
            file: file.into(),
            identity: MenuIdentity::Roaming,
            confirmed: false,
            secret: false,
            before: None,
            declared: None,
            declared_name: None,
            source_score: None,
            built_score: 0.0,
        };
        let species = |id: &str, name: &str, v: VariantReview| SpeciesReview {
            id: id.into(),
            name: name.into(),
            own_name: name.into(),
            default: v.id.clone(),
            variants: vec![v],
            ..Default::default()
        };
        let r = Review {
            sources: vec![
                SourceReview {
                    id: "base".into(),
                    species: vec![species(
                        "base:menu:rex",
                        "T-Rex",
                        var("base:rex.car", "rex.car"),
                    )],
                    lost: Vec::new(),
                },
                SourceReview {
                    id: "fk".into(),
                    species: vec![species("fk:roam:a", "Proc", var("fk:x//p.car", "X//p.car"))],
                    lost: Vec::new(),
                },
            ],
            ..Default::default()
        };
        let all = [
            choice("base:menu:rex", "T-Rex", None),
            choice("fk:roam:a", "Proc (Fallen Kings)", None),
        ];
        // Another source: explained, not blocked.
        let mut f = Fix::new(
            "fk:models/new.car",
            "new.car",
            true,
            Some("base:menu:rex"),
            &all,
        );
        let w = cautions(&f, Some(&r));
        assert!(matches!(w[..], [Caution::CrossSource { .. }]), "{w:?}");
        assert!(f.ready() && !w.iter().any(Caution::blocks));
        // Its own species, spelled with one slash: a repeat, blocked.
        f.id = "fk:x/p.car".into();
        f.target = Some(all[1].clone());
        assert!(cautions(&f, Some(&r)).iter().any(Caution::blocks));
        // Nothing to say without a review, or for "Do not use".
        assert!(cautions(&f, None).is_empty());
        f.mode = Mode::Unused;
        assert!(cautions(&f, Some(&r)).is_empty());
    }
}
