//! The hierarchy's view: filter chips and search, then each source,
//! dinosaur and skin as collapsible rows. Large groups stay closed until
//! opened or searched; closed rows draw nothing, so a big modpack costs
//! no more than its headings. Advanced controls (score, rarity, menu
//! identity, Field Guide secrecy, Move) sit under each dinosaur's
//! Advanced section.

use c2_mods::rules::Rules;
use c2_mods::species::category::Category;
use c2_mods::species::review::Review;
use eframe::egui::{self, RichText};

use super::picker::Choice;
use super::spawn;
use super::tree::{self, Dino, Filter, Pick, Source, Status};
use crate::recipe_edit::instance::variants::review::{self, Act, Ctx};
use crate::theme;

/// Skins listed before "Show all".
const FIRST: usize = 6;

/// The view's own state.
#[derive(Default)]
pub(super) struct View {
    pub filter: Filter,
    pub search: String,
    /// The Add variant window: the dinosaur's first species and its search.
    pub add: Option<(String, String)>,
}

/// What the Add variant window asks for.
pub(super) enum Add {
    Stay,
    Close,
    /// Put skin `id` in the dinosaur whose first species is `into`.
    Place {
        id: String,
        label: String,
        model_only: bool,
        into: String,
    },
}

/// Counts for the heading: sources, dinosaurs, skins.
pub(super) fn totals(sources: &[Source]) -> (usize, usize, usize) {
    let dinos = sources.iter().flat_map(|s| &s.dinos);
    (
        sources.iter().filter(|s| !s.dinos.is_empty()).count(),
        dinos.clone().count(),
        dinos.map(Dino::skin_count).sum(),
    )
}

/// The filter chips and the search box.
pub(super) fn bar(ui: &mut egui::Ui, v: &mut View, review_n: usize) {
    ui.horizontal_wrapped(|ui| {
        for (f, label) in [
            (Filter::All, "All dinosaurs".to_string()),
            (Filter::NeedsReview, format!("Needs review ({review_n})")),
            (Filter::Modified, "Modified".to_string()),
        ] {
            ui.selectable_value(&mut v.filter, f, label);
        }
        ui.add(
            egui::TextEdit::singleline(&mut v.search)
                .hint_text("Search dinosaurs and skins")
                .desired_width(220.0),
        );
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sources_ui(
    ui: &mut egui::Ui,
    v: &mut View,
    sources: &[Source],
    ctx: &Ctx<'_>,
    review: &Review,
    rules: &mut Rules,
    areas: &[String],
    acts: &mut Vec<Act>,
) {
    let needle = v.search.trim().to_lowercase();
    let mut any = false;
    for src in sources {
        let shown = src.shown(v.filter, &needle);
        if shown.is_empty() {
            continue;
        }
        any = true;
        let skins: usize = shown.iter().map(|d| d.skin_count()).sum();
        let waiting = shown.iter().filter(|d| d.review).count();
        let mut head = format!("{} — {} dinosaurs, {skins} skins", src.name, shown.len());
        if waiting > 0 {
            head.push_str(&format!(", {waiting} to review"));
        }
        if src.left_out > 0 {
            head.push_str(&format!(", {} left out", src.left_out));
        }
        let open = !needle.is_empty() || v.filter != Filter::All;
        egui::CollapsingHeader::new(RichText::new(head).strong().color(theme::text()))
            .id_salt(("variant-source", &src.id))
            .default_open(open)
            .show(ui, |ui| {
                for (cat, dinos) in src.grouped(v.filter, &needle) {
                    ui.label(
                        RichText::new(format!("{} ({})", cat.heading(), dinos.len()))
                            .strong()
                            .color(theme::dim()),
                    );
                    for d in dinos {
                        dino_ui(
                            ui,
                            v,
                            src,
                            d,
                            (ctx, review),
                            (&mut *rules, areas),
                            open && !needle.is_empty(),
                            acts,
                        );
                    }
                }
            });
    }
    if !any {
        ui.label(RichText::new("Nothing matches.").color(theme::dim()));
    }
}

/// A small group picker for a species the Field Guide class picker skips
/// (a huntable): the same `[[settings.species.class]]` answer.
fn group_ui(ui: &mut egui::Ui, d: &Dino, id: &str, acts: &mut Vec<Act>) {
    use c2_mods::species::guide_class::GuideClass;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Group").color(theme::text()));
        egui::ComboBox::from_id_salt(("group", id))
            .width(180.0)
            .selected_text(d.category.name())
            .show_ui(ui, |ui| {
                if ui.selectable_label(false, "From the game").clicked() {
                    acts.push(Act::GuideClass(id.to_string(), None));
                }
                for c in GuideClass::ALL {
                    let name = Category::Huntable.with_class(Some(c)).name();
                    if ui.selectable_label(false, name).clicked() {
                        acts.push(Act::GuideClass(id.to_string(), Some(c)));
                    }
                }
            });
    });
}

#[allow(clippy::too_many_arguments)]
fn dino_ui(
    ui: &mut egui::Ui,
    v: &mut View,
    src: &Source,
    d: &Dino,
    (ctx, review): (&Ctx<'_>, &Review),
    (rules, areas): (&mut Rules, &[String]),
    searching: bool,
    acts: &mut Vec<Act>,
) {
    let mut head = format!(
        "{} — {} skins · {}",
        d.name,
        d.skin_count(),
        d.category.name()
    );
    if let Some(k) = d.menu_slot {
        head.push_str(&format!(" · slot {k}"));
    }
    if let Some(sc) = d.score {
        head.push_str(&format!(" · score {sc}"));
    }
    if d.custom_rarity {
        head.push_str(" · custom rarity");
    }
    let colour = if d.review {
        theme::red()
    } else {
        theme::gold()
    };
    egui::CollapsingHeader::new(RichText::new(head).color(colour))
        .id_salt(("variant-dino", &d.species[0]))
        .default_open(false)
        .open(searching.then_some(true))
        .show(ui, |ui| {
            if d.review {
                ui.label(RichText::new("Needs review").color(theme::red()).small());
            }
            let key = ui.make_persistent_id(("all-skins", &d.species[0]));
            let all = ui.data(|x| x.get_temp::<bool>(key)).unwrap_or(false);
            let n = if all { d.skins.len() } else { FIRST };
            for k in d.skins.iter().take(n) {
                skin_row(ui, ctx.s, src, d, k, acts);
            }
            if d.skins.len() > n {
                let more = d.skins.len() - n;
                if ui.small_button(format!("Show {more} more")).clicked() {
                    ui.data_mut(|x| x.insert_temp(key, true));
                }
            }
            if ui
                .add_sized(
                    [ui.available_width(), 24.0],
                    egui::Button::new("+ Add variant skin"),
                )
                .on_hover_text("Choose a detected skin to spawn and be picked as this dinosaur.")
                .clicked()
            {
                v.add = Some((d.species[0].clone(), String::new()));
            }
            let species = |id: &String| {
                review
                    .sources
                    .iter()
                    .flat_map(|s| &s.species)
                    .find(|sp| &sp.id == id)
            };
            ui.horizontal_wrapped(|ui| {
                review::always_ui(ui, ctx.s, &d.species, acts);
                review::same_color_ui(ui, ctx.s, &d.species, acts);
            });
            let mut names: Vec<String> = Vec::new();
            for sp in d.species.iter().filter_map(species) {
                if !names.contains(&sp.name) {
                    names.push(sp.name.clone());
                }
            }
            let aquatic = matches!(d.category, Category::Aquatic | Category::AquaticAmbient);
            spawn::ui(ui, rules, &names, areas, aquatic);
            for sp in d.species.iter().filter_map(species) {
                review::guide_class_ui(ui, ctx, sp, d.species.len() > 1, acts);
                if sp.wild.is_none() && ctx.s.class_of(&sp.id).is_none() {
                    group_ui(ui, d, &sp.id, acts);
                }
            }
            egui::CollapsingHeader::new(
                RichText::new("Advanced: score, rarity, menu identity, secrets")
                    .color(theme::dim()),
            )
            .id_salt(("variant-advanced", &d.species[0]))
            .default_open(false)
            .show(ui, |ui| {
                for sp in d.species.iter().filter_map(species) {
                    review::species_advanced_ui(ui, ctx, sp, acts);
                }
            });
        });
}

fn skin_row(
    ui: &mut egui::Ui,
    s: &c2_mods::species::settings::SpeciesSettings,
    src: &Source,
    d: &Dino,
    k: &tree::Skin,
    acts: &mut Vec<Act>,
) {
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(RichText::new(&k.label).color(theme::text()));
        if k.origin != src.id {
            ui.label(
                RichText::new(format!("from {}", k.origin))
                    .color(theme::sand())
                    .small(),
            )
            .on_hover_text("Its mod. Placing a skin never changes where it comes from.");
        }
        if k.modified {
            ui.label(RichText::new("•").color(theme::gold()).small())
                .on_hover_text("You changed this skin's place or settings.");
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let alone = d.skin_count() < 2;
            let b = ui.add_enabled(!alone, egui::Button::new("-").small());
            let b = if alone {
                b.on_disabled_hover_text("A dinosaur keeps at least one skin.")
            } else {
                b.on_hover_text(format!(
                    "Remove from {}. The skin stays in its mod and waits under Needs review; \
                     nothing is deleted.",
                    d.name
                ))
            };
            if b.clicked() {
                acts.push(Act::Remove(k.id.clone()));
            }
            // Owner, 2026-12-17: secret was only under Advanced.
            let mut secret = k.secret;
            if ui
                .toggle_value(
                    &mut secret,
                    RichText::new("Secret").small().color(if k.secret {
                        theme::gold()
                    } else {
                        theme::dim()
                    }),
                )
                .on_hover_text(
                    "Hidden in the Field Guide until found. Where it spawns does not change.",
                )
                .changed()
            {
                acts.push(Act::Secret(k.id.clone(), secret));
            }
            let shared = !k.default && d.species.iter().any(|i| s.radar_same_color_of(i));
            review::skin_dot_ui(ui, s, &k.id, shared, acts);
        });
    });
}

/// The Add variant window for the dinosaur whose first species is
/// `add.0`; a dinosaur that no longer exists closes it.
pub(super) fn add_window(
    ctx: &egui::Context,
    add: &mut (String, String),
    sources: &[Source],
    issues: &[super::issues::Issue],
    names: &[(String, String)],
    review: Option<&Review>,
) -> Add {
    let Some(target) = sources
        .iter()
        .flat_map(|s| &s.dinos)
        .find(|d| d.species[0] == add.0)
    else {
        return Add::Close;
    };
    let picks: Vec<Pick> = tree::candidates(sources, issues, target);
    let mut out = Add::Stay;
    egui::Window::new(format!("Add a variant to {}", target.name))
        .id(egui::Id::unique(("variant-add", &add.0)))
        .collapsible(false)
        .default_width(520.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(
                    "Unassigned skins and ones needing review come first. A skin keeps its mod; \
                     only the dinosaur it spawns as changes.",
                )
                .color(theme::dim()),
            );
            ui.add(
                egui::TextEdit::singleline(&mut add.1)
                    .hint_text("Search skins")
                    .desired_width(260.0),
            );
            let needle = add.1.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for p in picks.iter().filter(|p| {
                        needle.is_empty()
                            || p.label.to_lowercase().contains(&needle)
                            || super::source_name(names, &p.origin)
                                .to_lowercase()
                                .contains(&needle)
                    }) {
                        ui.push_id(&p.id, |ui| pick_row(ui, p, names, target, review, &mut out));
                    }
                });
            if ui.button("Close").clicked() {
                out = Add::Close;
            }
        });
    out
}

fn pick_row(
    ui: &mut egui::Ui,
    p: &Pick,
    names: &[(String, String)],
    target: &Dino,
    review: Option<&Review>,
    out: &mut Add,
) {
    // Before the click: what the placement mixes, or repeats.
    let cautions = review.map_or_else(Vec::new, |r| {
        let ids: Vec<&str> = target.species.iter().map(String::as_str).collect();
        c2_mods::species::cautions::placement(r, &p.id, &ids, false)
    });
    let blocked = cautions
        .iter()
        .any(c2_mods::species::cautions::Caution::blocks);
    ui.vertical(|ui| {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&p.label).color(theme::text()));
        ui.label(
            RichText::new(format!("from {}", super::source_name(names, &p.origin)))
                .color(theme::sand())
                .small(),
        );
        let (note, verb) = match &p.status {
            Status::Unassigned => ("unassigned".to_string(), "Add"),
            Status::NeedsReview => ("needs review".to_string(), "Add"),
            Status::Elsewhere(n) => (format!("now in {n}"), "Move here"),
            Status::Here => (format!("already in {}", target.name), ""),
        };
        ui.label(RichText::new(note).color(theme::dim()).small());
        if p.empties {
            ui.label(
                RichText::new("empties its entry: its dinosaur has no other skin and leaves the hunt menu")
                    .color(theme::red())
                    .small(),
            );
        }
        if !verb.is_empty()
            && !blocked
            && ui
                .small_button(verb)
                .on_hover_text("Saved in the recipe; acts at the next build.")
                .clicked()
        {
            *out = Add::Place {
                id: p.id.clone(),
                label: p.label.clone(),
                model_only: p.model_only,
                into: target.species[0].clone(),
            };
        }
    });
    // In plain view, not on hover: what the placement mixes or repeats.
    for c in &cautions {
        let color = if c.blocks() { theme::red() } else { theme::sand() };
        ui.add(
            egui::Label::new(
                RichText::new(c.text(&|id| super::source_name(names, id)))
                    .color(color)
                    .small(),
            )
            .wrap(),
        );
    }
    });
}

/// Saves a placement from the Add window (through the Fix logic, so a
/// gendered group is merged first).
pub(super) fn place(
    s: &mut c2_mods::species::settings::SpeciesSettings,
    ask: Add,
    sources: &[Source],
    all: &[Choice],
) -> bool {
    let Add::Place {
        id,
        label,
        model_only,
        into,
    } = ask
    else {
        return false;
    };
    let Some(d) = sources
        .iter()
        .flat_map(|s| &s.dinos)
        .find(|d| d.species[0] == into)
    else {
        return false;
    };
    let mut f = super::fix::Fix::new(&id, &label, model_only, None, all);
    f.target = tree::choice_for(all, s, d).cloned();
    f.apply(s)
}
