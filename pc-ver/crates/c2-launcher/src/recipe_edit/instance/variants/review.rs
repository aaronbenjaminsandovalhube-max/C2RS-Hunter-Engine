//! The Variant manager's entries (docs/SPECIES-VARIANTS.md D42, D53): the
//! last build's species, each with its skins beneath it, their spawn
//! shares (custom rarity), score, menu identity and Field Guide secrecy,
//! and Move or Remove per skin. Answers go into `[settings.species]` and
//! act at the next build; the panel only reads the built game.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use c2_formats::mee::MenuIdentity;
use c2_mods::recipe::Recipe;
use c2_mods::species::review::{self, Review, SourceReview, SpeciesReview, VariantReview};
use c2_mods::species::score::{multiplier_text, Policy};
use c2_mods::species::settings::{
    LinkChoice, MenuChoice, RarityChoice, ScoreChoice, SpeciesSettings,
};
use eframe::egui::{self, RichText};

use crate::theme;

mod estimates;
mod links;
mod rarity;

/// One read: the folder, its `SPECIES.TOML`'s time, what it held.
type Read = (PathBuf, Option<SystemTime>, Result<Option<Review>, String>);

/// The last read of the built game, reread when its `SPECIES.TOML`
/// changes.
#[derive(Default)]
pub(in crate::recipe_edit::instance) struct Cache {
    read: Option<Read>,
    estimates: estimates::Cache,
}

impl Cache {
    fn get(&mut self, huntdat: &Path) -> &Result<Option<Review>, String> {
        let stamp = std::fs::metadata(huntdat.join("SPECIES.TOML"))
            .and_then(|m| m.modified())
            .ok();
        let stale = !matches!(&self.read, Some((p, s, _)) if p == huntdat && *s == stamp);
        if stale {
            self.read = Some((huntdat.to_path_buf(), stamp, review::read(huntdat)));
        }
        match &self.read {
            Some((_, _, r)) => r,
            None => &Ok(None),
        }
    }
}

/// Where `c2-pc play --recipe` builds the instance (`mods_cli::recipe_pack_dir`).
pub(super) fn huntdat(r: &Recipe) -> PathBuf {
    let id = c2_mods::manifest::slug(&r.recipe.id);
    let id = if id.is_empty() { "recipe".into() } else { id };
    crate::config::data_dir()
        .join("packs")
        .join(format!("recipe-{id}"))
        .join("HUNTDAT")
}

/// A change a row asks for. Applied after the rows are drawn.
pub(super) enum Act {
    /// Whether a skin stays hidden in the Field Guide until found.
    Secret(String, bool),
    /// Open the Fix window for a skin: `(ID, label, model only)`.
    Move(String, String, bool),
    /// Take a skin out of its species (it waits among the issues).
    Remove(String),
    Identity(String, Option<MenuChoice>),
    Score(ScoreChoice),
    Rarity(String, Option<RarityChoice>),
    /// The recipe's links, replaced.
    Links(Vec<LinkChoice>),
    /// A legacy Balance score for an animal name, moved to its species.
    ConvertLegacy(ScoreChoice, String),
    Rebind(String, String),
    Dismiss(String),
    ForgetLost(String),
}

fn identity_text(i: MenuIdentity, menu: &[(String, String, usize)]) -> String {
    match i {
        MenuIdentity::Slot(k) => match menu.iter().find(|(_, _, s)| *s == k) {
            Some((_, name, _)) => format!("picked with {name} (slot {k})"),
            None => format!("slot {k}"),
        },
        MenuIdentity::Roaming => "roaming".into(),
        MenuIdentity::Unselectable => "never picked (spawns by its own rules)".into(),
    }
}

fn choice_text(c: &MenuChoice, menu: &[(String, String, usize)]) -> String {
    match c {
        MenuChoice::Roaming => "Roaming".into(),
        MenuChoice::Unselectable => "Never picked".into(),
        MenuChoice::With(id) => match menu.iter().find(|(m, _, _)| m == id) {
            Some((_, name, _)) => format!("With {name}"),
            None => format!("With {id}"),
        },
    }
}

/// The last build's registry, reread when its `SPECIES.TOML` changes.
pub(super) fn read(r: &Recipe, cache: &mut Cache) -> Result<Option<Review>, String> {
    cache.get(&huntdat(r)).clone()
}

/// Applies the rows' answers to the recipe; a Move asks for the Fix
/// window (`fix`).
pub(super) fn apply(r: &mut Recipe, acts: Vec<Act>, fix: &mut Option<(String, String, bool)>) {
    for a in acts {
        let s = &mut r.settings.species;
        match a {
            Act::Secret(id, on) => s.set_secret(&id, on),
            Act::Move(id, label, model) => *fix = Some((id, label, model)),
            Act::Remove(id) => s.set_entry(&id, Some(c2_mods::species::settings::Entry::Pending)),
            Act::Score(c) => s.set_score(c),
            Act::Rarity(sp, c) => s.set_rarity(&sp, c),
            Act::Links(l) => s.link = l,
            Act::ConvertLegacy(c, name) => {
                s.set_score(c);
                if let Some(b) = r.settings.balance.as_mut() {
                    for i in b
                        .animals
                        .iter_mut()
                        .filter(|i| i.name.eq_ignore_ascii_case(&name))
                    {
                        i.score = None;
                    }
                }
            }
            Act::Identity(v, c) => s.set_identity(&v, c),
            Act::Rebind(old, new) => s.rebind(&old, &new),
            Act::Dismiss(old) => s.dismiss(&old),
            Act::ForgetLost(old) => s.forget_lost(&old),
        }
    }
}

/// The entries: encounter estimates, cross-mod links, then each source's
/// species with their skins. `filter` narrows the species by name; `names`
/// gives each source's name for people.
#[allow(clippy::too_many_arguments)]
pub(super) fn entries_ui(
    ui: &mut egui::Ui,
    r: &Recipe,
    review: &Review,
    cache: &mut Cache,
    handle: &mut crate::jobs::Handle,
    tools: Option<&Path>,
    filter: &str,
    names: &[(String, String)],
    acts: &mut Vec<Act>,
) {
    let path = huntdat(r);
    let legacy: Vec<(String, f32)> = r
        .settings
        .balance
        .iter()
        .flat_map(|b| &b.animals)
        .filter_map(|i| Some((i.name.clone(), i.score?)))
        .collect();
    let game = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let est = cache.estimates.get(&game);
    estimates::section_ui(ui, &game, est, handle, tools);
    let est = est.0;
    links::links_ui(ui, &r.settings.species, review, names, acts);
    let needle = filter.trim().to_lowercase();
    for src in &review.sources {
        let ctx = Ctx {
            s: &r.settings.species,
            menu: &review.menu_species,
            legacy: &legacy,
            maps: &review.maps,
            est,
        };
        let name = super::manager::source_name(names, &src.id);
        source_ui(ui, &ctx, src, &name, &needle, acts);
    }
}

/// What every row reads.
struct Ctx<'a> {
    s: &'a SpeciesSettings,
    menu: &'a [(String, String, usize)],
    /// The recipe's legacy Balance scores, by animal name.
    legacy: &'a [(String, f32)],
    /// The built game's maps.
    maps: &'a [(u32, String)],
    /// The last build's encounter estimates, if made.
    est: Option<&'a c2_mods::species::estimates::Estimates>,
}

fn source_ui(
    ui: &mut egui::Ui,
    ctx: &Ctx<'_>,
    src: &SourceReview,
    name: &str,
    needle: &str,
    acts: &mut Vec<Act>,
) {
    let (s, menu) = (ctx.s, ctx.menu);
    let shown: Vec<&SpeciesReview> = src
        .species
        .iter()
        .filter(|sp| !sp.unused)
        .filter(|sp| needle.is_empty() || sp.name.to_lowercase().contains(needle))
        .collect();
    if shown.is_empty() {
        return;
    }
    let chosen = src
        .species
        .iter()
        .flat_map(|sp| &sp.variants)
        .filter(|v| s.identity_of(&v.id).is_some())
        .count();
    let mut title = format!("{name} — {} entries", shown.len());
    if chosen > 0 {
        title.push_str(&format!(", {chosen} menu identities corrected"));
    }
    let left_out = src.species.iter().filter(|sp| sp.unused).count();
    if left_out > 0 {
        title.push_str(&format!(", {left_out} left out"));
    }
    egui::CollapsingHeader::new(title)
        .id_salt(("species-review-source", &src.id))
        .default_open(!needle.is_empty())
        .show(ui, |ui| {
            for sp in shown {
                let skins = sp.variants.len() + sp.models.len();
                let multi = skins >= 2;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&sp.name).color(theme::gold()));
                    let kind = match sp.menu_slot {
                        Some(k) => format!("hunt menu slot {k}"),
                        None => "roaming or never picked".into(),
                    };
                    ui.label(RichText::new(format!("{kind} · {skins} skins")).color(theme::dim()));
                });
                ui.push_id(("score", &sp.id), |ui| score_ui(ui, ctx, sp, acts));
                ui.push_id(("rarity", &sp.id), |ui| {
                    rarity::rarity_ui(ui, ctx.s, sp, ctx.maps, acts)
                });
                for v in &sp.variants {
                    ui.push_id(&v.id, |ui| variant_ui(ui, s, v, menu, multi, acts));
                    estimate_ui(ui, ctx, &v.id);
                }
                for (id, file, entry) in &sp.models {
                    let name = file.rsplit('/').next().unwrap_or(file);
                    ui.push_id(id, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(12.0);
                            let how = if sp.auto.contains(id) {
                                "model, given an entry by default"
                            } else if *entry {
                                "model, given an entry by you"
                            } else {
                                "model with no entry (listed only)"
                            };
                            ui.label(RichText::new(name).color(theme::text()));
                            ui.label(RichText::new(format!("({how})")).color(theme::dim()));
                            skin_buttons(ui, s, id, name, true, multi, acts);
                        });
                    });
                    estimate_ui(ui, ctx, id);
                }
                ui.add_space(4.0);
            }
        });
}

/// Secret, Move… and Remove for one skin.
fn skin_buttons(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    id: &str,
    label: &str,
    model: bool,
    multi: bool,
    acts: &mut Vec<Act>,
) {
    if multi {
        let mut secret = s.secret(id);
        if ui
            .checkbox(&mut secret, "Secret")
            .on_hover_text(
                "Must be discovered before it shows as a skin in the Field Guide (no ??? place \
                 until then).",
            )
            .changed()
        {
            acts.push(Act::Secret(id.into(), secret));
        }
    }
    if ui
        .small_button("Move…")
        .on_hover_text("Add it to another menu entry, give it its own, or leave it out.")
        .clicked()
    {
        acts.push(Act::Move(id.into(), label.into(), model));
    }
    if multi
        && ui
            .small_button("Remove")
            .on_hover_text(
                "Take it out of this entry. It waits among the skins with issues until you \
                 give it a place; its mod's files are not changed.",
            )
            .clicked()
    {
        acts.push(Act::Remove(id.into()));
    }
}

/// A skin's encounter estimate, when the build has them.
fn estimate_ui(ui: &mut egui::Ui, ctx: &Ctx<'_>, id: &str) {
    let Some((short, long)) = ctx.est.and_then(|e| estimates::text(e, id)) else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.add_space(24.0);
        ui.label(RichText::new(short).color(theme::dim()))
            .on_hover_text(long);
    });
}

fn variant_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    v: &VariantReview,
    menu: &[(String, String, usize)],
    multi: bool,
    acts: &mut Vec<Act>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        ui.label(RichText::new(&v.name).color(theme::text()));
        let origin = if v.confirmed {
            "placed by you"
        } else {
            "by the mod"
        };
        ui.label(
            RichText::new(format!("({origin}; {})", identity_text(v.identity, menu)))
                .color(theme::dim()),
        );
        let current = s.identity_of(&v.id);
        let shown = current.map_or("Menu: as decided".to_string(), |c| {
            format!("Menu: {} (next build)", choice_text(c, menu))
        });
        egui::ComboBox::from_id_salt("menu-identity")
            .width(200.0)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(current.is_none(), "As decided")
                    .clicked()
                {
                    acts.push(Act::Identity(v.id.clone(), None));
                }
                let mut options = vec![MenuChoice::Roaming, MenuChoice::Unselectable];
                options.extend(menu.iter().map(|(id, _, _)| MenuChoice::With(id.clone())));
                for c in options {
                    let on = current == Some(&c);
                    if ui.selectable_label(on, choice_text(&c, menu)).clicked() {
                        acts.push(Act::Identity(v.id.clone(), Some(c)));
                    }
                }
            });
        skin_buttons(ui, s, &v.id, &v.name, false, multi, acts);
    });
}

/// A species' score (§3.7): the default skin's new score, the policy its
/// other skins follow, and pins. Shown where the mod gives scores.
fn score_ui(ui: &mut egui::Ui, ctx: &Ctx<'_>, sp: &SpeciesReview, acts: &mut Vec<Act>) {
    let Some(sd) = sp
        .variants
        .iter()
        .find(|v| v.id == sp.default)
        .and_then(|v| v.source_score)
    else {
        return;
    };
    let current = ctx.s.score_of(&sp.id).cloned();
    let mut c = current.clone().unwrap_or_else(|| ScoreChoice {
        species: sp.id.clone(),
        ..Default::default()
    });
    let several = sp.variants.len() >= 2;
    // A legacy Balance score that reaches only the first same-name skin
    // (F10, R30).
    if several {
        let hit = ctx.legacy.iter().find(|(n, _)| {
            sp.variants
                .iter()
                .any(|v| v.name.trim().eq_ignore_ascii_case(n.trim()))
        });
        if let Some((name, score)) = hit {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!(
                        "The Balance page's score {score} for '{name}' reaches only its first                          skin, so the author's ratios between skins are lost."
                    ))
                    .color(theme::dim()),
                );
                if ui.small_button("Apply to every skin (keep the author's ratio)").clicked() {
                    let mut to = c.clone();
                    to.target = Some(f64::from(*score));
                    acts.push(Act::ConvertLegacy(to, name.clone()));
                }
            });
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let mut on = c.target.is_some();
        if ui
            .checkbox(
                &mut on,
                format!("Score (the mod's: {sd} for the default skin)"),
            )
            .changed()
        {
            c.target = on.then_some(sd);
        }
        if let Some(t) = c.target.as_mut() {
            ui.add(egui::DragValue::new(t).speed(1.0));
        }
        if several && c.target.is_some() {
            egui::ComboBox::from_id_salt("score-policy")
                .selected_text(match c.policy {
                    Policy::Multiplicative => "other skins keep their ratio",
                    Policy::FixedDifference => "other skins keep their difference",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut c.policy,
                        Policy::Multiplicative,
                        "other skins keep their ratio",
                    );
                    ui.selectable_value(
                        &mut c.policy,
                        Policy::FixedDifference,
                        "other skins keep their difference",
                    );
                });
        }
    });
    if several {
        for v in &sp.variants {
            let Some(sv) = v.source_score else { continue };
            ui.push_id(&v.id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(24.0);
                    let ratio = if sd > 0.0 {
                        multiplier_text(sv / sd)
                    } else {
                        "—".into()
                    };
                    ui.label(
                        RichText::new(format!(
                            "{}: the mod's {sv} ({ratio}), last build {}",
                            v.name, v.built_score
                        ))
                        .color(theme::dim()),
                    );
                    let mut pinned = c.pins.contains_key(&v.id);
                    if ui.checkbox(&mut pinned, "pin").changed() {
                        if pinned {
                            c.pins.insert(v.id.clone(), sv);
                        } else {
                            c.pins.remove(&v.id);
                        }
                    }
                    if let Some(p) = c.pins.get_mut(&v.id) {
                        ui.add(egui::DragValue::new(p).speed(1.0));
                    }
                });
            });
        }
    }
    if Some(&c) != current.as_ref() && !(current.is_none() && c.is_empty()) {
        acts.push(Act::Score(c));
    }
}

pub(super) fn lost_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    l: &c2_mods::species::rebind::Lost,
    acts: &mut Vec<Act>,
) {
    let old = &l.old.id.0;
    ui.push_id(("lost", old), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Lost: {} ({old})", l.old.name)).color(theme::text()));
            match s.rebound(old) {
                Some(new) => {
                    ui.label(
                        RichText::new(format!("rebound to {new} (next build)")).color(theme::dim()),
                    );
                }
                None if s.answered_lost(old) => {
                    ui.label(RichText::new("no replacement").color(theme::dim()));
                }
                None => {
                    for p in &l.proposals {
                        if ui.small_button(format!("Rebind to {p}")).clicked() {
                            acts.push(Act::Rebind(old.clone(), p.0.clone()));
                        }
                    }
                    if ui.small_button("No replacement").clicked() {
                        acts.push(Act::Dismiss(old.clone()));
                    }
                }
            }
            if s.answered_lost(old) && ui.small_button("Undo").clicked() {
                acts.push(Act::ForgetLost(old.clone()));
            }
        });
    });
}
