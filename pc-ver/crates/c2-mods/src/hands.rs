//! `[[settings.hands]]`: a recipe's weapon hand rules, written into the
//! built game's `HUNTDAT/_HANDS.TXT` (`c2_formats::hands`) so everyone who
//! builds the recipe hides the same parts of each weapon model in gun-only
//! views (the DHC OS armoury, guns held in VR). Rules the recipe's author
//! wrote, keyed by the `.CAR`'s SHA-256 as `[[mods]] files` are, so a
//! recipe carries no mod content.
//!
//! The order, lowest first: the mods' own `_HANDS.TXT`, the player's
//! `hands.txt`, the recipe's. A model the recipe names takes its rules from
//! the recipe alone, and the build marks the entry as the instance's
//! (`scope instance`, `c2_formats::hands::Model::instance`) so the
//! player's file does not replace it. Kept by Play Vanilla: the rules
//! change no hunt.
//!
//! ```toml
//! [[settings.hands]]
//! model = "sha256:9f2c..."
//! note = "HUNTDAT/WEAPONS/LEVER.CAR"
//! keep_all = true
//! menu_art = false   # true: the DHC armoury shows the menu picture
//! drop_pieces = [3, 4]
//! keep_pieces = [1]
//! grip = { forward = 150, up = -35, scale = 55 }   # a gun held in a hand
//! ```
//!
//! `grip` is where a gun sits in a hunter's hand when it is shown held (a
//! remote hunter's gun in multiplayer; `c2_formats::hands::Grip`): the
//! point of the model put at the hand (`forward` along the barrel from the
//! camera end, `up` above the origin, both whole model units) and the
//! size in percent of the view model's. A missing key keeps its value of
//! the first fit (150, -35, 55); the whole key is left out to keep the
//! game's value for the weapon. Out-of-range numbers (`Grip::LIMIT`,
//! `Grip::SCALE`) are ignored when the rules are written.

use c2_formats::hands::{Grip, Hands, Model, Part, Rule, PATH};
use c2_vfs::{MemBackend, Vfs};
use serde::{Deserialize, Serialize};

use crate::ModError;

/// A recipe's grip for a weapon model; a missing key is [`Grip::DEFAULT`]'s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GripEntry {
    pub forward: i32,
    pub up: i32,
    pub scale: u32,
}

impl Default for GripEntry {
    fn default() -> Self {
        Grip::DEFAULT.into()
    }
}

impl From<Grip> for GripEntry {
    fn from(g: Grip) -> Self {
        GripEntry {
            forward: g.forward,
            up: g.up,
            scale: g.scale,
        }
    }
}

impl From<GripEntry> for Grip {
    fn from(g: GripEntry) -> Self {
        Grip {
            forward: g.forward,
            up: g.up,
            scale: g.scale,
        }
    }
}

/// One weapon model's rules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelHands {
    /// `sha256:<hex>` of the `.CAR`.
    pub model: String,
    /// Which file it is, for people reading the recipe.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Ignore the hand rig recognised by itself.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_all: bool,
    /// The DHC armoury shows the gun's menu picture, not its model.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub menu_art: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drop_owners: Vec<i16>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keep_owners: Vec<i16>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drop_pieces: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keep_pieces: Vec<u32>,
    /// Where the gun sits in a hand when shown held; none: the game's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grip: Option<GripEntry>,
}

impl ModelHands {
    /// The entry for a model of a rules file.
    pub fn from_model(m: &Model) -> Self {
        let mut h = ModelHands {
            model: m.id.trim().to_ascii_lowercase(),
            note: m.note.clone(),
            ..Default::default()
        };
        for r in &m.rules {
            match *r {
                Rule::KeepAll => h.keep_all = true,
                Rule::Grip(g) => h.grip = Some(g.into()),
                Rule::MenuArt => h.menu_art = true,
                Rule::Drop(Part::Owner(o)) => h.drop_owners.push(o),
                Rule::Keep(Part::Owner(o)) => h.keep_owners.push(o),
                Rule::Drop(Part::Piece(p)) => h.drop_pieces.push(p),
                Rule::Keep(Part::Piece(p)) => h.keep_pieces.push(p),
            }
        }
        for v in [&mut h.drop_owners, &mut h.keep_owners] {
            v.sort_unstable();
            v.dedup();
        }
        for v in [&mut h.drop_pieces, &mut h.keep_pieces] {
            v.sort_unstable();
            v.dedup();
        }
        h
    }

    /// As a rules file's model.
    pub fn to_model(&self) -> Model {
        let mut rules = Vec::new();
        if self.keep_all {
            rules.push(Rule::KeepAll);
        }
        if self.menu_art {
            rules.push(Rule::MenuArt);
        }
        rules.extend(
            self.grip
                .map(Grip::from)
                .filter(Grip::valid)
                .map(Rule::Grip),
        );
        rules.extend(self.drop_owners.iter().map(|&o| Rule::Drop(Part::Owner(o))));
        rules.extend(self.drop_pieces.iter().map(|&p| Rule::Drop(Part::Piece(p))));
        rules.extend(self.keep_owners.iter().map(|&o| Rule::Keep(Part::Owner(o))));
        rules.extend(self.keep_pieces.iter().map(|&p| Rule::Keep(Part::Piece(p))));
        Model {
            id: self.model.trim().to_ascii_lowercase(),
            note: self.note.clone(),
            instance: false,
            rules,
        }
    }

    /// A short account: what it hides and shows.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.keep_all {
            parts.push("ignores the recognised hands".to_string());
        }
        if self.menu_art {
            parts.push("shows the menu picture".to_string());
        }
        if let Some(g) = self.grip {
            parts.push(format!("grips at {}, {}, {}%", g.forward, g.up, g.scale));
        }
        let count = |n: usize, what: &str, verb: &str| {
            (n > 0).then(|| format!("{verb} {n} {what}{}", if n == 1 { "" } else { "s" }))
        };
        parts.extend(count(self.drop_pieces.len(), "piece", "hides"));
        parts.extend(count(self.drop_owners.len(), "bone", "hides"));
        parts.extend(count(self.keep_pieces.len(), "piece", "shows"));
        parts.extend(count(self.keep_owners.len(), "bone", "shows"));
        if parts.is_empty() {
            "the recognised hands only".into()
        } else {
            parts.join(", ")
        }
    }
}

/// The entries as a rules file.
pub fn to_hands(list: &[ModelHands]) -> Hands {
    Hands {
        models: list.iter().map(ModelHands::to_model).collect(),
    }
}

/// Puts the recipe's rules over the game's `_HANDS.TXT` in `vfs` (nothing
/// when it has none). True when it did.
pub fn push(vfs: &mut Vfs, list: &[ModelHands]) -> Result<bool, ModError> {
    if list.is_empty() {
        return Ok(false);
    }
    let game = if vfs.resolve(PATH).is_some() {
        Hands::parse(&vfs.read(PATH)?)
    } else {
        Hands::default()
    };
    let text = game
        .with_instance(&to_hands(list))
        .write("Weapon hands: the game's rules, with the recipe's ([[settings.hands]]) over them.");
    let mut layer = MemBackend::new();
    layer.insert(PATH, text.into_bytes());
    vfs.push("weapon hands", Box::new(layer));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipe_entry_round_trips_through_toml_and_the_rules_file() {
        let h: ModelHands = toml::from_str(
            r#"
            model = "SHA256:AA"
            note = "WEAPONS/LEVER.CAR"
            keep_all = true
            drop_pieces = [4, 3]
            keep_pieces = [1]
            "#,
        )
        .unwrap();
        let m = h.to_model();
        assert_eq!(m.id, "sha256:aa");
        assert_eq!(
            m.rules,
            [
                Rule::KeepAll,
                Rule::Drop(Part::Piece(4)),
                Rule::Drop(Part::Piece(3)),
                Rule::Keep(Part::Piece(1)),
            ]
        );
        let back = ModelHands::from_model(&m);
        assert_eq!(back.drop_pieces, [3, 4], "sorted");
        assert_eq!(back.model, "sha256:aa");
        let text = toml::to_string(&back).unwrap();
        assert!(!text.contains("owners"), "empty lists are left out: {text}");
        assert_eq!(toml::from_str::<ModelHands>(&text).unwrap(), back);
        assert_eq!(
            back.summary(),
            "ignores the recognised hands, hides 2 pieces, shows 1 piece"
        );
    }

    #[test]
    fn a_recipe_grip_round_trips_and_wins_over_the_games() {
        let h: ModelHands =
            toml::from_str("model = \"sha256:aa\"\ngrip = { forward = 120, up = -10 }\n").unwrap();
        let g = Grip {
            forward: 120,
            up: -10,
            scale: 55,
        };
        assert_eq!(
            h.grip.map(Grip::from),
            Some(g),
            "a missing key is the default's"
        );
        assert_eq!(ModelHands::from_model(&h.to_model()), h);
        assert!(h.summary().contains("grips at 120, -10, 55%"));
        // Over a game file with another grip for the model, the recipe's wins
        // and the model keeps its other rules out of the game's entry.
        let game = Hands::parse(b"model sha256:aa\ngrip 1 2 3\nkeep all\n");
        let both = game.with_instance(&to_hands(&[h]));
        assert_eq!(both.grip("sha256:aa"), Some(g));
        assert!(both.from_instance("sha256:aa"));
        // Out-of-range numbers are not written.
        let bad = ModelHands {
            grip: Some(GripEntry {
                forward: 9999,
                up: 0,
                scale: 55,
            }),
            ..h_default()
        };
        assert_eq!(bad.to_model().rules, []);
        // A recipe with no `grip` key leaves the game's value.
        let none = ModelHands {
            model: "sha256:aa".into(),
            ..Default::default()
        };
        assert!(!toml::to_string(&none).unwrap().contains("grip"));
    }

    fn h_default() -> ModelHands {
        ModelHands {
            model: "sha256:aa".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_recipe_keeps_its_hands_when_saved() {
        let text = "[recipe]\nid = \"r\"\nbase = \"c2-vanilla\"\n\n\
                    # the lever-action's sleeves\n\
                    [[settings.hands]]\nmodel = \"sha256:aa\"\ndrop_pieces = [3]\n";
        let r = crate::recipe::Recipe::parse(text).unwrap();
        assert_eq!(r.settings.hands.len(), 1);
        assert_eq!(
            r.needed_schema(),
            1,
            "older builds ignore it, so no new schema"
        );
        let saved = r.to_toml_over(text);
        assert!(saved.contains("# the lever-action's sleeves"), "{saved}");
        assert_eq!(crate::recipe::Recipe::parse(&saved).unwrap(), r);
        assert!(
            !crate::classic::classic_recipe(&r).settings.hands.is_empty(),
            "Play Vanilla keeps it"
        );
    }

    #[test]
    fn the_recipes_rules_go_over_the_games_file() {
        let mut vfs = Vfs::new();
        assert!(!push(&mut vfs, &[]).unwrap(), "nothing to write");
        let mut game = MemBackend::new();
        game.insert(
            PATH,
            b"model sha256:aa\ndrop piece 1\nmodel sha256:bb\ndrop owner 3\n".to_vec(),
        );
        vfs.push("game", Box::new(game));
        let entry = ModelHands {
            model: "sha256:aa".into(),
            keep_pieces: vec![2],
            ..Default::default()
        };
        assert!(push(&mut vfs, &[entry]).unwrap());
        let h = Hands::parse(&vfs.read(PATH).unwrap());
        let aa: Vec<Rule> = h.rules_for("sha256:aa").copied().collect();
        assert_eq!(
            aa,
            [Rule::Keep(Part::Piece(2))],
            "the recipe's replace the game's"
        );
        assert_eq!(h.rules_for("sha256:bb").count(), 1, "others kept");
        assert!(h.from_instance("sha256:aa"), "marked as the instance's");
        assert!(!h.from_instance("sha256:bb"));
        // The player's file does not replace the instance's entry, only
        // the mods'.
        let mut player = Hands::default();
        player.set("sha256:aa", None, vec![Rule::KeepAll]);
        player.set("sha256:bb", None, vec![Rule::KeepAll]);
        let both = h.with_user(&player);
        let aa: Vec<Rule> = both.rules_for("sha256:aa").copied().collect();
        assert_eq!(aa, [Rule::Keep(Part::Piece(2))]);
        let bb: Vec<Rule> = both.rules_for("sha256:bb").copied().collect();
        assert_eq!(bb, [Rule::KeepAll]);
        // No game file: the recipe's alone.
        let mut empty = Vfs::new();
        push(
            &mut empty,
            &[ModelHands {
                model: "sha256:cc".into(),
                ..Default::default()
            }],
        )
        .unwrap();
        assert!(Hands::parse(&empty.read(PATH).unwrap()).names("sha256:cc"));
    }
}
