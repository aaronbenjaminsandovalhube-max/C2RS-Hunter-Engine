//! `HUNTDAT/_HANDS.TXT`: per weapon model, which of its parts are the
//! hunter's hands and arms (not in the original game). A weapon `.CAR` is
//! a first-person model, arms and gun in one mesh; views that show the gun
//! alone (the DHC OS armoury file, a gun held in VR) hide the parts this
//! file names, on top of what `c2_core::hands` recognises by itself. The
//! hunt's own first-person weapon never reads it.
//!
//! A model is named by its file's content (`sha256:` and the hex digest of
//! the `.CAR`, as recipes name files), so two mods' `RIFLE.CAR`s never
//! share rules. One setting per line; `;` starts a comment. The lines after
//! `model` are that model's rules; a model may appear more than once (its
//! rules add up).
//!
//! ```text
//! model sha256:0123...cdef   ; WEAPONS/RIFLE.CAR of some mod
//! keep all                   ; ignore what was recognised
//! drop owner 1-23 26         ; hide these bones' faces
//! drop piece 4 7             ; hide these mesh pieces
//! keep owner 5               ; show these, whatever else says
//! keep piece 2
//! menu art                   ; the DHC armoury shows the menu picture, not the model
//! grip 150 -35 55            ; a gun held in a hand (remote hunters): forward, up, scale %
//! ```
//!
//! `grip <forward> <up> <scale>` says where a gun sits in a hand when it is
//! shown held (a remote hunter's gun in multiplayer): the point of the
//! model, in the model's own units, that is put at the hand (`forward`
//! along the barrel from the end nearest the camera, `up` above the model's
//! origin; whole numbers) and the model's size as a percentage (55 is
//! 0.55 times its view-model size). The last `grip` line of a model wins;
//! values out of range ([`Grip::LIMIT`], [`Grip::SCALE`]) skip the line.
//!
//! An owner is a vertex's bone (`Vertex::owner`). A piece is a connected
//! part of the mesh, numbered from 0 by its first face
//! (`c2_core::hands::pieces`).
//!
//! The player's own file (`hands.txt` in the user data folder, written by
//! `c2-pc hands`) has the same form. A model it names takes its rules from
//! there only ([`Hands::with_user`]), so a player's choice is not added to
//! the game's.
//!
//! The order, lowest first: the mods' rules, the player's own file, the
//! instance's (a recipe's `[[settings.hands]]`). A build writes the
//! instance's entries into the game's file with a `scope instance` line
//! under their `model` line ([`Model::instance`]); the player's file never
//! replaces such an entry, so the instance plays as its author set it.

#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};

/// The path the rules are read from.
pub const PATH: &str = "HUNTDAT/_HANDS.TXT";

/// The most of a rules file that is read, bytes. Past it the rest is
/// ignored (`Hands::parse_capped` says so).
pub const MAX_BYTES: usize = 4 << 20;

/// The most rules read from one file, all models together. A hand-made
/// range is capped to 4096 parts as well.
pub const MAX_RULES: usize = 100_000;

/// The name of the player's own rules file, in the user data folder.
pub const USER_FILE: &str = "hands.txt";

/// A part of a model a rule names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// A bone: every face whose vertices all belong to it (or to other
    /// hidden bones).
    Owner(i16),
    /// A connected mesh piece.
    Piece(u32),
}

/// Where a gun sits in a hand: whole numbers, so rules compare and
/// round-trip exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grip {
    /// Along the barrel from the view model's camera end, model units.
    pub forward: i32,
    /// Above the model's origin, model units (negative: below it).
    pub up: i32,
    /// Size as a percentage of the view model's (55: 0.55 times).
    pub scale: u32,
}

impl Grip {
    /// The largest offset read, either way, model units.
    pub const LIMIT: i32 = 2000;
    /// The sizes read, percent.
    pub const SCALE: core::ops::RangeInclusive<u32> = 5..=400;
    /// A gun with no grip data of its own: the first held-gun fit.
    pub const DEFAULT: Grip = Grip {
        forward: 150,
        up: -35,
        scale: 55,
    };

    /// The size as a factor.
    pub fn factor(&self) -> f32 {
        self.scale as f32 / 100.0
    }

    /// `forward up scale` as three numbers, or none if malformed or out of
    /// range.
    fn parse(words: &[&str]) -> Option<Grip> {
        let [f, u, s] = words else { return None };
        let (forward, up, scale) = (f.parse().ok()?, u.parse().ok()?, s.parse().ok()?);
        let g = Grip { forward, up, scale };
        g.valid().then_some(g)
    }

    /// Whether every number is in range.
    pub fn valid(&self) -> bool {
        self.forward.abs() <= Self::LIMIT
            && self.up.abs() <= Self::LIMIT
            && Self::SCALE.contains(&self.scale)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Where a held gun sits in the hand (`grip`).
    Grip(Grip),
    /// Start from nothing hidden, ignoring what was recognised.
    KeepAll,
    /// The DHC armoury shows the gun's menu picture instead of its model,
    /// as it does for a sniper-rifle-like gun with a scope overlay by
    /// itself. Hides nothing.
    MenuArt,
    Drop(Part),
    Keep(Part),
}

/// One model's rules.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Model {
    /// `sha256:<hex>`, lower case.
    pub id: String,
    /// The comment on the `model` line (by convention the model's file),
    /// kept when the file is written again.
    pub note: String,
    /// The entry came from the instance (a recipe's `[[settings.hands]]`),
    /// written as a `scope instance` line: the player's file does not
    /// replace it.
    pub instance: bool,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hands {
    pub models: Vec<Model>,
}

/// `a`, or `a-b` (inclusive), as numbers; none if malformed or reversed.
fn range(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a <= b).then_some((a, b))
}

impl Hands {
    /// Reads the file. Unknown lines and bad values are skipped, as are
    /// rules before any `model` line.
    pub fn parse(bytes: &[u8]) -> Self {
        Self::parse_capped(bytes).0
    }

    /// [`Hands::parse`], and whether the file was cut short: it is longer
    /// than [`MAX_BYTES`] or has more than [`MAX_RULES`] rules.
    pub fn parse_capped(bytes: &[u8]) -> (Self, bool) {
        let mut capped = bytes.len() > MAX_BYTES;
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_BYTES)]);
        let mut total = 0usize;
        let mut h = Self::default();
        for line in text.lines() {
            let (body, note) = line.split_once(';').unwrap_or((line, ""));
            let words: Vec<&str> = body.split_whitespace().collect();
            let lower = |i: usize| words.get(i).map(|w| w.to_ascii_lowercase());
            match (lower(0).as_deref(), lower(1).as_deref()) {
                (Some("model"), Some(_)) if h.models.len() >= MAX_RULES => capped = true,
                (Some("model"), Some(id)) => h.models.push(Model {
                    id: id.into(),
                    note: note.trim().into(),
                    instance: false,
                    rules: Vec::new(),
                }),
                (Some("grip"), Some(_)) => {
                    if let (Some(m), Some(g)) = (h.models.last_mut(), Grip::parse(&words[1..])) {
                        m.rules.push(Rule::Grip(g));
                        total += 1;
                    }
                }
                (Some("scope"), Some("instance")) => {
                    if let Some(m) = h.models.last_mut() {
                        m.instance = true;
                    }
                }
                (Some("menu"), Some("art")) => {
                    if let Some(m) = h.models.last_mut() {
                        m.rules.push(Rule::MenuArt);
                        total += 1;
                    }
                }
                (Some("keep"), Some("all")) => {
                    if let Some(m) = h.models.last_mut() {
                        m.rules.push(Rule::KeepAll);
                        total += 1;
                    }
                }
                (Some(verb @ ("keep" | "drop")), Some(kind @ ("owner" | "piece"))) => {
                    let Some(m) = h.models.last_mut() else {
                        continue;
                    };
                    // At most this many parts from one range (a typo like
                    // `0-65535` stays cheap).
                    const MAX: u32 = 4096;
                    for (a, b) in words[2..].iter().filter_map(|w| range(w)) {
                        for n in a..=b.min(a.saturating_add(MAX)) {
                            if total >= MAX_RULES {
                                capped = true;
                                break;
                            }
                            let part = match kind {
                                "owner" => match i16::try_from(n) {
                                    Ok(o) => Part::Owner(o),
                                    Err(_) => continue,
                                },
                                _ => Part::Piece(n),
                            };
                            total += 1;
                            m.rules.push(if verb == "keep" {
                                Rule::Keep(part)
                            } else {
                                Rule::Drop(part)
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        (h, capped)
    }

    /// Every rule for the model `id` (`sha256:<hex>`, case ignored), in the
    /// file's order.
    pub fn rules_for<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Rule> + 'a {
        let id = id.trim();
        self.models
            .iter()
            .filter(move |m| m.id.eq_ignore_ascii_case(id))
            .flat_map(|m| m.rules.iter())
    }

    /// The grip of model `id`: the last `grip` line for it; none when it has
    /// none.
    pub fn grip(&self, id: &str) -> Option<Grip> {
        self.rules_for(id).fold(None, |g, r| match r {
            Rule::Grip(n) => Some(*n),
            _ => g,
        })
    }

    /// Whether the rules for `id` ask for the menu picture (`menu art`).
    pub fn menu_art(&self, id: &str) -> bool {
        self.rules_for(id).any(|r| *r == Rule::MenuArt)
    }

    /// Whether any `model` line names `id` (even one with no rules).
    pub fn names(&self, id: &str) -> bool {
        let id = id.trim();
        self.models.iter().any(|m| m.id.eq_ignore_ascii_case(id))
    }

    /// These rules under the player's: each model `user` names takes its
    /// rules from `user` alone (none, if its entry is empty), the others
    /// keep these. An entry from the instance ([`Model::instance`]) stays
    /// as it is.
    pub fn with_user(&self, user: &Hands) -> Hands {
        let mut models: Vec<Model> = self
            .models
            .iter()
            .filter(|m| m.instance || !user.names(&m.id))
            .cloned()
            .collect();
        models.extend(
            user.models
                .iter()
                .filter(|m| !self.from_instance(&m.id))
                .cloned(),
        );
        Hands { models }
    }

    /// These rules under the instance's: each model `instance` names takes
    /// its rules from `instance` alone, marked as the instance's.
    pub fn with_instance(&self, instance: &Hands) -> Hands {
        let mut models: Vec<Model> = self
            .models
            .iter()
            .filter(|m| !instance.names(&m.id))
            .cloned()
            .collect();
        models.extend(instance.models.iter().cloned().map(|mut m| {
            m.instance = true;
            m
        }));
        Hands { models }
    }

    /// Whether the entry for `id` came from the instance.
    pub fn from_instance(&self, id: &str) -> bool {
        let id = id.trim();
        self.models
            .iter()
            .any(|m| m.instance && m.id.eq_ignore_ascii_case(id))
    }

    /// Sets model `id`'s rules to `rules` (one entry, replacing any before),
    /// keeping its note unless `note` is given.
    pub fn set(&mut self, id: &str, note: Option<&str>, rules: Vec<Rule>) {
        let id = id.trim();
        let old = self
            .models
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(id))
            .map(|m| m.note.clone());
        self.remove(id);
        self.models.push(Model {
            id: id.to_ascii_lowercase(),
            note: note.map(String::from).or(old).unwrap_or_default(),
            instance: false,
            rules,
        });
    }

    /// Drops every entry for model `id`.
    pub fn remove(&mut self, id: &str) {
        let id = id.trim();
        self.models.retain(|m| !m.id.eq_ignore_ascii_case(id));
    }

    /// The file's text: `header` (each line made a comment), then each
    /// model's line and its rules, numbers joined into ranges. Reading it
    /// back gives the same rules (each model's in a fixed order: `keep
    /// all`, menu art, grip, drops, keeps).
    pub fn write(&self, header: &str) -> String {
        let mut out = String::new();
        for line in header.lines() {
            out.push_str(&if line.is_empty() {
                ";\n".into()
            } else {
                format!("; {line}\n")
            });
        }
        for m in &self.models {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("model {}", m.id));
            if !m.note.is_empty() {
                out.push_str(&format!("  ; {}", m.note));
            }
            out.push('\n');
            if m.instance {
                out.push_str("scope instance\n");
            }
            if m.rules.contains(&Rule::KeepAll) {
                out.push_str("keep all\n");
            }
            if m.rules.contains(&Rule::MenuArt) {
                out.push_str("menu art\n");
            }
            if let Some(g) = m.rules.iter().rev().find_map(|r| match r {
                Rule::Grip(g) => Some(g),
                _ => None,
            }) {
                out.push_str(&format!("grip {} {} {}\n", g.forward, g.up, g.scale));
            }
            for (verb, keep) in [("drop", false), ("keep", true)] {
                for (kind, owner) in [("owner", true), ("piece", false)] {
                    let mut ns: Vec<i64> = m
                        .rules
                        .iter()
                        .filter_map(|r| match (*r, keep, owner) {
                            (Rule::Drop(Part::Owner(o)), false, true)
                            | (Rule::Keep(Part::Owner(o)), true, true) => Some(i64::from(o)),
                            (Rule::Drop(Part::Piece(p)), false, false)
                            | (Rule::Keep(Part::Piece(p)), true, false) => Some(i64::from(p)),
                            _ => None,
                        })
                        .collect();
                    ns.sort_unstable();
                    ns.dedup();
                    if !ns.is_empty() {
                        out.push_str(&format!("{verb} {kind} {}\n", ranges(&ns)));
                    }
                }
            }
        }
        out
    }
}

/// Sorted, distinct numbers as `a-b` runs and single numbers.
fn ranges(ns: &[i64]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < ns.len() {
        let mut j = i;
        while j + 1 < ns.len() && ns[j + 1] == ns[j] + 1 {
            j += 1;
        }
        parts.push(if j == i {
            format!("{}", ns[i])
        } else {
            format!("{}-{}", ns[i], ns[j])
        });
        i = j + 1;
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn a_grip_parses_round_trips_and_the_last_one_wins() {
        let h = Hands::parse(
            b"model sha256:aa\ngrip 10 20 30\ngrip 150 -35 55\ngrip 1 2\ngrip x 1 1\n\
              grip 9999 0 50\ngrip 0 0 4\nmodel sha256:bb\ndrop piece 1\n",
        );
        let g = Grip {
            forward: 150,
            up: -35,
            scale: 55,
        };
        assert_eq!(g, Grip::DEFAULT, "the first fit");
        assert_eq!(
            h.grip("SHA256:AA"),
            Some(g),
            "last valid line wins; bad ones skipped"
        );
        assert_eq!(h.grip("sha256:bb"), None);
        let back = Hands::parse(h.write("").as_bytes());
        assert_eq!(back.grip("sha256:aa"), Some(g));
        assert_eq!(back.models[0].rules.len(), 1, "written once");
        assert!(h.write("").contains("grip 150 -35 55\n"));
    }

    #[test]
    fn rules_are_read_per_model_by_content() {
        let text = b"; header\n\
            drop owner 9          ; before any model: skipped\n\
            model SHA256:AbC\n\
            drop owner 1-3 26\n\
            keep piece 2 ; comment\n\
            model sha256:def\n\
            keep all\n\
            drop piece 0-1 x 5-4\n\
            frobnicate 7\n\
            model sha256:abc\n\
            keep owner 70000 2\n";
        let h = Hands::parse(text);
        assert_eq!(h.models.len(), 3);
        let abc: Vec<Rule> = h.rules_for("sha256:ABC").copied().collect();
        assert_eq!(
            abc,
            vec![
                Rule::Drop(Part::Owner(1)),
                Rule::Drop(Part::Owner(2)),
                Rule::Drop(Part::Owner(3)),
                Rule::Drop(Part::Owner(26)),
                Rule::Keep(Part::Piece(2)),
                Rule::Keep(Part::Owner(2)),
            ],
            "a second block adds up; an owner past i16 is skipped"
        );
        let def: Vec<Rule> = h.rules_for(" sha256:def ").copied().collect();
        assert_eq!(
            def,
            vec![
                Rule::KeepAll,
                Rule::Drop(Part::Piece(0)),
                Rule::Drop(Part::Piece(1)),
            ],
            "bad and reversed ranges skipped"
        );
        assert_eq!(h.rules_for("sha256:000").count(), 0);
        assert_eq!(Hands::parse(b""), Hands::default());
    }

    #[test]
    fn written_rules_read_back_the_same() {
        let text = b"model sha256:AB ; WEAPONS/RIFLE.CAR\n\
            drop piece 7 3 4 5\n\
            keep owner 2\n\
            drop owner 1-23 26\n\
            keep all\n\
            model sha256:cd\n";
        let h = Hands::parse(text);
        let out = h.write("The player's weapon hands.\n\nWritten by c2-pc hands.");
        assert!(out.starts_with("; The player's weapon hands.\n;\n; Written by c2-pc hands.\n"));
        assert!(out.contains("model sha256:ab  ; WEAPONS/RIFLE.CAR\nkeep all\n"));
        assert!(out.contains("drop owner 1-23 26\ndrop piece 3-5 7\nkeep owner 2\n"));
        let back = Hands::parse(out.as_bytes());
        assert_eq!(back.models.len(), 2);
        assert_eq!(back.models[0].note, "WEAPONS/RIFLE.CAR");
        assert!(back.names("sha256:cd"), "an empty entry is kept");
        assert_eq!(back.rules_for("sha256:cd").count(), 0);
        let sorted = |h: &Hands| {
            let mut r: Vec<Rule> = h.rules_for("sha256:ab").copied().collect();
            r.sort_by_key(|r| alloc::format!("{r:?}"));
            r
        };
        assert_eq!(sorted(&back), sorted(&h));
    }

    #[test]
    fn the_players_entry_replaces_the_games() {
        let game = Hands::parse(b"model sha256:aa\ndrop piece 1\nmodel sha256:bb\ndrop owner 3\n");
        let mut user = Hands::default();
        user.set(
            "SHA256:AA",
            Some("PISTOL.CAR"),
            vec![Rule::Keep(Part::Piece(2))],
        );
        user.set("sha256:cc", None, Vec::new());
        let both = game.with_user(&user);
        let aa: Vec<Rule> = both.rules_for("sha256:aa").copied().collect();
        assert_eq!(
            aa,
            vec![Rule::Keep(Part::Piece(2))],
            "not added to the game's"
        );
        assert_eq!(
            both.rules_for("sha256:bb").count(),
            1,
            "others keep the game's"
        );
        assert!(both.names("sha256:cc"));
        user.set("sha256:aa", None, vec![Rule::KeepAll]);
        assert_eq!(user.models.len(), 2, "set replaces");
        assert_eq!(user.models[1].note, "PISTOL.CAR", "and keeps the note");
        user.remove("sha256:AA");
        assert!(!user.names("sha256:aa"));
    }

    #[test]
    fn a_huge_range_is_capped() {
        let h = Hands::parse(b"model a\ndrop piece 0-4294967295\n");
        assert_eq!(h.rules_for("a").count(), 4097);
    }

    #[test]
    fn the_instances_entry_is_marked_and_outranks_the_players() {
        let mods = Hands::parse(
            b"model sha256:aa
drop piece 1
model sha256:bb
drop owner 3
",
        );
        let mut inst = Hands::default();
        inst.set(
            "sha256:aa",
            Some("RIFLE.CAR"),
            vec![Rule::Keep(Part::Piece(2))],
        );
        let built = mods.with_instance(&inst);
        assert!(built.from_instance("SHA256:AA") && !built.from_instance("sha256:bb"));
        // Written and read back, the mark stays; older readers skip the line.
        let text = built.write("");
        assert!(text.contains("model sha256:aa  ; RIFLE.CAR\nscope instance\nkeep piece 2\n"));
        let back = Hands::parse(text.as_bytes());
        assert!(back.from_instance("sha256:aa"));
        assert_eq!(back.rules_for("sha256:aa").count(), 1);
        // The player's file replaces the mods' entry, not the instance's.
        let mut user = Hands::default();
        user.set("sha256:aa", None, vec![Rule::KeepAll]);
        user.set("sha256:bb", None, vec![Rule::KeepAll]);
        user.set("sha256:cc", None, vec![Rule::KeepAll]);
        let all = back.with_user(&user);
        let aa: Vec<Rule> = all.rules_for("sha256:aa").copied().collect();
        assert_eq!(aa, [Rule::Keep(Part::Piece(2))]);
        let bb: Vec<Rule> = all.rules_for("sha256:bb").copied().collect();
        assert_eq!(bb, [Rule::KeepAll]);
        assert!(all.names("sha256:cc"));
        assert_eq!(all.models.len(), 3, "no entry twice");
    }

    #[test]
    fn a_file_is_cut_at_its_size_and_rule_limits() {
        let (h, capped) = Hands::parse_capped(b"model a\ndrop piece 1-3\n");
        assert!(!capped);
        assert_eq!(h.rules_for("a").count(), 3);
        // Many ranges of 4097 each reach the rule limit.
        let mut text = String::from("model a\n");
        for _ in 0..40 {
            text.push_str("drop piece 0-4095\n");
        }
        let (h, capped) = Hands::parse_capped(text.as_bytes());
        assert!(capped);
        assert_eq!(h.rules_for("a").count(), MAX_RULES);
        // Past the byte limit the rest is ignored.
        let mut big = b"model a\ndrop piece 1\n".to_vec();
        big.resize(MAX_BYTES, b' ');
        big.extend_from_slice(b"\nmodel late\n");
        let (h, capped) = Hands::parse_capped(&big);
        assert!(capped && !h.names("late") && h.names("a"));
    }

    #[test]
    fn menu_art_is_a_rule_that_hides_nothing() {
        let h =
            Hands::parse(b"model sha256:aa\nmenu art\ndrop piece 1\nmodel sha256:bb\nkeep all\n");
        assert!(h.menu_art("sha256:AA") && !h.menu_art("sha256:bb"));
        let text = h.write("");
        assert!(
            text.contains("keep all\nmenu art\n") || text.contains("menu art\ndrop piece 1\n"),
            "{text}"
        );
        assert!(Hands::parse(text.as_bytes()).menu_art("sha256:aa"));
        // The player's entry replaces the mods', menu art with it.
        let mut user = Hands::default();
        user.set("sha256:aa", None, vec![Rule::KeepAll]);
        assert!(!h.with_user(&user).menu_art("sha256:aa"));
        assert!(h.with_instance(&Hands::default()).menu_art("sha256:aa"));
    }
}
