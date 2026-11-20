//! `HUNTDAT/_PREDATION.TXT`: the "carnivores hunt herbivores" settings (not
//! in the original game). The launcher writes it from a recipe's
//! `[settings.predation]`; the engine reads it at the start of a hunt. When
//! the file is missing, predation is off.
//!
//! One setting per line, `key value`; `;` starts a comment. Animal names are
//! the rest of the line, as `_RES.TXT` names them (case ignored):
//!
//! ```text
//! priority prey          ; or hunter (the default), or custom
//! fights 1               ; carnivores hunt cheaper carnivores
//! apex Tyrannosaurus     ; ignores prices: hunts every other animal
//! chain Tyrannosaurus    ; the food chain, top first (replaces prices)
//! chain Velociraptor
//! diet herbivore Ceratosaurus
//! scavenger Velociraptor
//! defensive Triceratops
//! prefers_hunter Velociraptor  ; with `priority custom`: goes for him first
//! ```

#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};

/// The path the settings are read from.
pub const PATH: &str = "HUNTDAT/_PREDATION.TXT";

/// Whom a carnivore that could chase either goes for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Priority {
    /// The hunter first: animals are hunted only while it is not after him.
    #[default]
    Hunter,
    /// Prey first: a sensed animal is chased even while hunting him.
    Prey,
    /// Per animal: those tagged `prefers_hunter` act as `Hunter`, the rest as
    /// `Prey`. A preference: a hunter out of reach does not hold them.
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diet {
    Herbivore,
    Carnivore,
}

/// One animal's tags. `diet: None` keeps the one its AI implies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Animal {
    pub name: String,
    pub diet: Option<Diet>,
    /// Seeks out dead herbivores it senses, eats once and runs off.
    pub scavenger: bool,
    /// A herbivore that charges carnivores below it on the food chain.
    pub defensive: bool,
    /// With [`Priority::Custom`]: prefers the hunter to other animals.
    pub prefers_hunter: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Predation {
    pub priority: Priority,
    /// Carnivores hunt carnivores priced at least 10% lower.
    pub carnivore_fights: bool,
    /// One animal above every other (the rest by price).
    pub apex: Option<String>,
    /// The whole food chain, top first; when given, it replaces prices.
    pub chain: Vec<String>,
    pub animals: Vec<Animal>,
}

impl Predation {
    /// The tags of the animal called `name`.
    pub fn animal(&self, name: &str) -> Option<&Animal> {
        let name = name.trim();
        self.animals
            .iter()
            .find(|a| a.name.trim().eq_ignore_ascii_case(name))
    }

    fn animal_mut(&mut self, name: &str) -> &mut Animal {
        let i = match self
            .animals
            .iter()
            .position(|a| a.name.eq_ignore_ascii_case(name))
        {
            Some(i) => i,
            None => {
                self.animals.push(Animal {
                    name: name.into(),
                    ..Animal::default()
                });
                self.animals.len() - 1
            }
        };
        &mut self.animals[i]
    }

    /// Reads the file. Unknown keys and bad values are skipped, so a newer
    /// file still loads.
    pub fn parse(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let mut p = Self::default();
        for line in text.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            let (key, rest) = match line.split_once(char::is_whitespace) {
                Some((k, r)) => (k, r.trim()),
                None => (line, ""),
            };
            if rest.is_empty() {
                continue;
            }
            match key.to_ascii_lowercase().as_str() {
                "priority" => {
                    p.priority = match rest.to_ascii_lowercase().as_str() {
                        "prey" => Priority::Prey,
                        "custom" => Priority::Custom,
                        _ => Priority::Hunter,
                    }
                }
                "fights" => {
                    p.carnivore_fights =
                        matches!(rest.to_ascii_lowercase().as_str(), "1" | "on" | "true")
                }
                "apex" => p.apex = Some(rest.into()),
                "chain" => p.chain.push(rest.into()),
                "diet" => {
                    let Some((d, name)) = rest.split_once(char::is_whitespace) else {
                        continue;
                    };
                    let diet = match d.to_ascii_lowercase().as_str() {
                        "herbivore" => Diet::Herbivore,
                        "carnivore" => Diet::Carnivore,
                        _ => continue,
                    };
                    p.animal_mut(name.trim()).diet = Some(diet);
                }
                "scavenger" => p.animal_mut(rest).scavenger = true,
                "defensive" => p.animal_mut(rest).defensive = true,
                "prefers_hunter" => p.animal_mut(rest).prefers_hunter = true,
                _ => {}
            }
        }
        p
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        let mut s =
            String::from("; Carnivores hunt herbivores (from the recipe's [settings.predation])\n");
        let prio = match self.priority {
            Priority::Hunter => "hunter",
            Priority::Prey => "prey",
            Priority::Custom => "custom",
        };
        s += &format!(
            "priority {prio}\nfights {}\n",
            u8::from(self.carnivore_fights)
        );
        if let Some(a) = &self.apex {
            s += &format!("apex {a}\n");
        }
        for c in &self.chain {
            s += &format!("chain {c}\n");
        }
        for a in &self.animals {
            match a.diet {
                Some(Diet::Herbivore) => s += &format!("diet herbivore {}\n", a.name),
                Some(Diet::Carnivore) => s += &format!("diet carnivore {}\n", a.name),
                None => {}
            }
            if a.scavenger {
                s += &format!("scavenger {}\n", a.name);
            }
            if a.defensive {
                s += &format!("defensive {}\n", a.name);
            }
            if a.prefers_hunter {
                s += &format!("prefers_hunter {}\n", a.name);
            }
        }
        s
    }

    /// The food chain position of the animal called `name` (smaller:
    /// higher): its place on the explicit chain (unlisted animals below
    /// it), else 0 for the apex and 1 for the rest. Prices decide within
    /// one position.
    pub fn chain_pos(&self, name: &str) -> usize {
        let is = |n: &String| n.trim().eq_ignore_ascii_case(name.trim());
        if !self.chain.is_empty() {
            self.chain.iter().position(is).unwrap_or(self.chain.len())
        } else if self.apex.as_ref().is_some_and(is) {
            0
        } else {
            1
        }
    }
}

/// A species as the food chain sees it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Link {
    /// `None`: it takes no part (ambients, flyers, fish, brachiosaurs).
    pub diet: Option<Diet>,
    /// A herbivore that charges carnivores below it.
    pub defensive: bool,
    /// [`Predation::chain_pos`].
    pub pos: usize,
    /// Its hunt price (0 when unpriced).
    pub price: i32,
}

/// How one species treats another on the food chain alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Relation {
    #[default]
    Ignore,
    /// It hunts the other.
    Hunts,
    /// A defensive herbivore charges the other.
    Charges,
    /// The cheaper of two close carnivores backs off from the other.
    Yields,
}

/// Whether `a` hunts `b` by the food chain ([`relation`]).
pub fn chain_hunts(a: Link, b: Link, fights: bool) -> bool {
    relation(a, b, fights) == Relation::Hunts
}

/// How `a` treats `b` (two different species) by the food chain:
///
/// - A carnivore hunts a herbivore at or below it.
/// - With carnivore `fights`, it hunts a carnivore priced at least 10%
///   lower (any lower one on an explicit chain or under an apex). Within
///   10%, the cheaper one backs off; at the same price they ignore each
///   other.
/// - A defensive herbivore charges a carnivore strictly below it.
pub fn relation(a: Link, b: Link, fights: bool) -> Relation {
    let (Some(da), Some(db)) = (a.diet, b.diet) else {
        return Relation::Ignore;
    };
    let ((pa, ca), (pb, cb)) = ((a.pos, a.price), (b.pos, b.price));
    // Higher on the chain, then by price.
    let above = pa < pb || (pa == pb && ca > cb);
    let at_or_above = pa < pb || (pa == pb && ca >= cb);
    match (da, db) {
        (Diet::Carnivore, Diet::Herbivore) if at_or_above => Relation::Hunts,
        (Diet::Herbivore, Diet::Carnivore) if a.defensive && above => Relation::Charges,
        (Diet::Carnivore, Diet::Carnivore) if fights => {
            if pa != pb {
                return if pa < pb {
                    Relation::Hunts
                } else {
                    Relation::Ignore
                };
            }
            // Strict: two unpriced carnivores (0 and 0) ignore each other.
            if cb < ca && cb as f32 <= ca as f32 * 0.9 {
                Relation::Hunts
            } else if ca < cb && (ca as f32) > cb as f32 * 0.9 {
                Relation::Yields
            } else {
                Relation::Ignore
            }
        }
        _ => Relation::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_text() {
        let p = Predation {
            priority: Priority::Custom,
            carnivore_fights: true,
            apex: Some("Tyrannosaurus".into()),
            chain: vec!["Tyrannosaurus".into(), "Velociraptor".into()],
            animals: vec![
                Animal {
                    name: "Big Cat".into(),
                    diet: Some(Diet::Carnivore),
                    scavenger: true,
                    defensive: false,
                    prefers_hunter: true,
                },
                Animal {
                    name: "Triceratops".into(),
                    diet: None,
                    scavenger: false,
                    defensive: true,
                    prefers_hunter: false,
                },
            ],
        };
        assert_eq!(Predation::parse(p.to_text().as_bytes()), p);
    }

    #[test]
    fn names_are_matched_without_case_and_junk_is_skipped() {
        let p = Predation::parse(b"bogus 1\ndiet omnivore X\nscavenger  Raptor  ; note\n");
        assert!(p.animal("raptor").is_some_and(|a| a.scavenger));
        assert!(p.animal("X").is_none());
        assert_eq!(p.priority, Priority::Hunter);
    }

    #[test]
    fn fights_flag_ignores_case() {
        for on in ["1", "on", "ON", "On", "true", "True", "TRUE", "tRuE"] {
            let p = Predation::parse(format!("fights {on}\n").as_bytes());
            assert!(p.carnivore_fights, "`fights {on}` should be on");
        }
        for off in ["0", "off", "false", "False", "yes", "2"] {
            let p = Predation::parse(format!("fights {off}\n").as_bytes());
            assert!(!p.carnivore_fights, "`fights {off}` should be off");
        }
    }
}
