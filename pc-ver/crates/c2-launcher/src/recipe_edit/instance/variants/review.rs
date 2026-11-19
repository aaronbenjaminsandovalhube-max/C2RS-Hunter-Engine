//! The species registry's decisions in the instance's last build
//! (docs/SPECIES-VARIANTS.md D42, D21): how each variant is picked from the
//! hunt menu, with a correction the user can store in the recipe, and the
//! variant IDs lost since an earlier build, to rebind or dismiss. Answers go
//! into `[settings.species]` and act at the next build; the panel only
//! reads the built game.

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

use crate::app::help;
use crate::theme;

/// One read: the folder, its `SPECIES.TOML`'s time, what it held.
type Read = (PathBuf, Option<SystemTime>, Result<Option<Review>, String>);

/// The last read of the built game, reread when its `SPECIES.TOML`
/// changes.
#[derive(Default)]
pub(in crate::recipe_edit::instance) struct Cache {
    read: Option<Read>,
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
fn huntdat(r: &Recipe) -> PathBuf {
    let id = c2_mods::manifest::slug(&r.recipe.id);
    let id = if id.is_empty() { "recipe".into() } else { id };
    crate::config::data_dir()
        .join("packs")
        .join(format!("recipe-{id}"))
        .join("HUNTDAT")
}

/// A change a row asks for. Applied after the rows are drawn.
enum Act {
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

/// The panel.
pub(super) fn section_ui(ui: &mut egui::Ui, r: &mut Recipe, cache: &mut Cache) {
    let path = huntdat(r);
    egui::CollapsingHeader::new(
        RichText::new("Last build: what the registry decided").color(theme::sand()),
    )
    .id_salt("species-review")
    .default_open(false)
    .show(ui, |ui| {
        help(
            ui,
            "How each animal of the last build is picked from the hunt menu, by source and \
                 species. Choose another identity where the registry got one wrong; your choice \
                 is saved in the recipe, so anyone using it gets the same fix, and acts at the \
                 next build. Lost IDs are skins whose model moved or went away since an earlier \
                 build: rebind each to its new ID so its trophies and found skins follow.",
        );
        let review = match cache.get(&path) {
            Ok(Some(rv)) => rv.clone(),
            Ok(None) => {
                help(
                    ui,
                    "No registry in the last build yet: play or rebuild the instance once.",
                );
                return;
            }
            Err(e) => {
                ui.label(
                    RichText::new(format!("Could not read the last build: {e}"))
                        .color(theme::dim()),
                );
                return;
            }
        };
        let legacy: Vec<(String, f32)> = r
            .settings
            .balance
            .iter()
            .flat_map(|b| &b.animals)
            .filter_map(|i| Some((i.name.clone(), i.score?)))
            .collect();
        let mut acts = Vec::new();
        links_ui(ui, &r.settings.species, &review, &mut acts);
        for src in &review.sources {
            let ctx = Ctx {
                s: &r.settings.species,
                menu: &review.menu_species,
                legacy: &legacy,
            };
            source_ui(ui, &ctx, src, &mut acts);
        }
        for a in acts {
            let s = &mut r.settings.species;
            match a {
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
    });
}

/// What every row reads.
struct Ctx<'a> {
    s: &'a SpeciesSettings,
    menu: &'a [(String, String, usize)],
    /// The recipe's legacy Balance scores, by animal name.
    legacy: &'a [(String, f32)],
}

fn source_ui(ui: &mut egui::Ui, ctx: &Ctx<'_>, src: &SourceReview, acts: &mut Vec<Act>) {
    let (s, menu) = (ctx.s, ctx.menu);
    let chosen = src
        .species
        .iter()
        .flat_map(|sp| &sp.variants)
        .filter(|v| s.identity_of(&v.id).is_some())
        .count();
    let mut title = format!("{} — {} species", src.id, src.species.len());
    if chosen > 0 {
        title.push_str(&format!(", {chosen} corrected"));
    }
    if !src.lost.is_empty() {
        title.push_str(&format!(", {} lost IDs", src.lost.len()));
    }
    egui::CollapsingHeader::new(title)
        .id_salt(("species-review-source", &src.id))
        .default_open(false)
        .show(ui, |ui| {
            for l in &src.lost {
                lost_ui(ui, s, l, acts);
            }
            for sp in &src.species {
                ui.label(RichText::new(&sp.name).color(theme::gold()));
                ui.push_id(("score", &sp.id), |ui| score_ui(ui, ctx, sp, acts));
                ui.push_id(("rarity", &sp.id), |ui| rarity_ui(ui, ctx.s, sp, acts));
                for v in &sp.variants {
                    ui.push_id(&v.id, |ui| variant_ui(ui, s, v, menu, acts));
                }
            }
        });
}

fn variant_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    v: &VariantReview,
    menu: &[(String, String, usize)],
    acts: &mut Vec<Act>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let mut name = v.name.clone();
        if v.confirmed {
            name.push_str(" (confirmed by you)");
        }
        ui.label(RichText::new(name).color(theme::text()));
        ui.label(RichText::new(identity_text(v.identity, menu)).color(theme::dim()));
        let current = s.identity_of(&v.id);
        let shown = current.map_or("As decided".to_string(), |c| {
            format!("{} (next build)", choice_text(c, menu))
        });
        egui::ComboBox::from_id_salt("menu-identity")
            .width(220.0)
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

/// Cross-mod links (P9): species of different mods joined, the members'
/// skins drawn from the owner's spawns. Weights are seeded (each species an
/// equal share) unless the recipe sets them.
fn links_ui(ui: &mut egui::Ui, s: &SpeciesSettings, review: &Review, acts: &mut Vec<Act>) {
    let all: Vec<(&str, &str, String)> = review
        .sources
        .iter()
        .flat_map(|src| {
            src.species.iter().map(move |sp| {
                (
                    src.id.as_str(),
                    sp.id.as_str(),
                    format!("{} ({})", sp.name, src.id),
                )
            })
        })
        .collect();
    let label = |id: &str| {
        all.iter()
            .find(|(_, s, _)| *s == id)
            .map_or(id.to_string(), |(_, _, l)| l.clone())
    };
    egui::CollapsingHeader::new(format!("Cross-mod links ({})", s.link.len()))
        .id_salt("species-links")
        .default_open(false)
        .show(ui, |ui| {
            help(
                ui,
                "Join an animal of one mod with animals of other mods: the others leave the hunt \
                 menu and stop spawning on their own; each spawn of the first can be any of their \
                 skins, each with its own stats and score. Takes effect at the next build.",
            );
            let mut links = s.link.clone();
            let mut changed = false;
            let mut remove = None;
            for (i, l) in links.iter_mut().enumerate() {
                ui.push_id(("link", i), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(label(&l.owner)).color(theme::gold()));
                        ui.label(RichText::new("with").color(theme::dim()));
                        for m in &l.members {
                            ui.label(RichText::new(label(m)).color(theme::text()));
                        }
                        let owner_src = all.iter().find(|(_, id, _)| *id == l.owner).map(|x| x.0);
                        egui::ComboBox::from_id_salt("add-member")
                            .selected_text("Add…")
                            .show_ui(ui, |ui| {
                                for (src, id, name) in &all {
                                    if Some(*src) == owner_src || l.members.iter().any(|m| m == id)
                                    {
                                        continue;
                                    }
                                    if ui.selectable_label(false, name).clicked() {
                                        l.members.push(id.to_string());
                                        changed = true;
                                    }
                                }
                            });
                        let w = if l.weights.is_empty() {
                            "seeded"
                        } else {
                            "weights in the recipe"
                        };
                        ui.label(RichText::new(w).color(theme::dim()));
                        if ui.small_button("Remove link").clicked() {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                links.remove(i);
                changed = true;
            }
            egui::ComboBox::from_id_salt("new-link")
                .selected_text("New link: choose the animal whose spawns are shared…")
                .width(360.0)
                .show_ui(ui, |ui| {
                    for (_, id, name) in &all {
                        let taken = links
                            .iter()
                            .any(|l| l.owner == *id || l.members.iter().any(|m| m == id));
                        if !taken && ui.selectable_label(false, name).clicked() {
                            let slug = c2_mods::manifest::slug(name);
                            let mut lid = format!("link:{slug}");
                            let mut n = 2;
                            while links.iter().any(|l| l.id == lid) {
                                lid = format!("link:{slug}-{n}");
                                n += 1;
                            }
                            links.push(LinkChoice {
                                id: lid,
                                owner: id.to_string(),
                                members: Vec::new(),
                                weights: Default::default(),
                            });
                            changed = true;
                        }
                    }
                });
            if links.iter().any(|l| l.members.is_empty()) {
                ui.label(
                    RichText::new(
                        "A link needs at least one member (Add…), or the build is refused.",
                    )
                    .color(theme::gold()),
                );
            }
            if changed {
                acts.push(Act::Links(links));
            }
        });
}

/// Custom rarity (P7): each skin's share of the species' spawns, totalling
/// 100. Off: the mod's own rarity. Per-map weights are kept as the recipe
/// has them.
fn rarity_ui(ui: &mut egui::Ui, s: &SpeciesSettings, sp: &SpeciesReview, acts: &mut Vec<Act>) {
    let skins = sp.skins();
    if skins.len() < 2 {
        return;
    }
    let current = s.rarity_of(&sp.id).cloned();
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let mut on = current.is_some();
        if ui.checkbox(&mut on, "Custom rarity").changed() {
            let choice = on.then(|| {
                let share = 100.0 / skins.len() as f64;
                RarityChoice {
                    species: sp.id.clone(),
                    weights: skins.iter().map(|(id, _)| (id.clone(), share)).collect(),
                    maps: Vec::new(),
                }
            });
            acts.push(Act::Rarity(sp.id.clone(), choice));
        }
        if current.is_some() {
            ui.label(
                RichText::new(
                    "A spawn the mod made as one skin can now be another. The species' total and \
                     where it spawns are unchanged, but a skin may now be met where or when the mod \
                     never put it. Untick to restore the mod's rarity.",
                )
                .color(theme::dim()),
            );
        }
    });
    let Some(mut c) = current.clone() else {
        return;
    };
    for (id, label) in &skins {
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(RichText::new(label).color(theme::text()));
            let w = c.weights.entry(id.clone()).or_insert(0.0);
            ui.add(
                egui::DragValue::new(w)
                    .range(0.0..=100.0)
                    .speed(1.0)
                    .suffix(" %"),
            );
        });
    }
    let total: f64 = c.weights.values().sum();
    let ok = (total - 100.0).abs() < 0.01;
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        let text = if ok {
            format!("Total {total:.0} %")
        } else {
            format!("Total {total:.1} %: must be 100 or the build is refused")
        };
        ui.label(RichText::new(text).color(if ok { theme::dim() } else { theme::gold() }));
        if !c.maps.is_empty() {
            ui.label(
                RichText::new(format!(
                    "{} maps have their own weights (in the recipe)",
                    c.maps.len()
                ))
                .color(theme::dim()),
            );
        }
    });
    if Some(&c) != current.as_ref() {
        acts.push(Act::Rarity(sp.id.clone(), Some(c)));
    }
}

fn lost_ui(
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
