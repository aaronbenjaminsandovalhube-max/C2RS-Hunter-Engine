//! The weapon hands editor's state, apart from the window: the instance's
//! guns, their models and the rules being tried, what was written to the
//! recipe draft, and the buttons' states. `hands_view` draws it.
//!
//! A gun's rules start from the instance's own entry (`[[settings.hands]]`),
//! else the player's global `hands.txt`, else the game's (the mods'). The
//! editor writes only to the recipe draft: `hands.txt` is never changed.
//! Guns sharing one model file share its rules.

use c2_core::hands::{pieces, toggle_piece, HandMask, Source};
use c2_formats::car::Car;
use c2_formats::hands::{Hands, Rule};
use c2_mods::hands::ModelHands;
use c2_mods::hands_list::HandsWeapon;

/// A model's rules in one comparable form (sorted, no repeats).
fn canon(rules: &[Rule]) -> ModelHands {
    ModelHands::from_model(&c2_formats::hands::Model {
        id: String::new(),
        note: String::new(),
        instance: false,
        rules: rules.to_vec(),
    })
}

fn same(a: &[Rule], b: &[Rule]) -> bool {
    canon(a) == canon(b)
}

/// One weapon model, shared by every gun with its file.
pub(super) struct Model {
    pub id: String,
    /// `HUNTDAT/WEAPONS/<file>`, the entry's note.
    pub note: String,
    pub car: Car,
    pub piece_of: Vec<u32>,
    /// The game's own rules for it (the mods').
    pub game_rules: Vec<Rule>,
    /// The rules being tried.
    pub rules: Vec<Rule>,
    undo: Vec<Vec<Rule>>,
    /// What was last written to the recipe draft (or was there at the
    /// start): `None` when nothing was.
    used: Option<Vec<Rule>>,
    /// Bumped on every change, for the view's picture.
    pub revision: u64,
    mask: HandMask,
}

impl Model {
    pub fn mask(&self) -> &HandMask {
        &self.mask
    }

    fn set(&mut self, rules: Vec<Rule>) {
        self.rules = rules;
        self.mask = HandMask::with_rules(&self.car.mesh, &self.rules);
        self.revision += 1;
    }

    /// Changed since it was last used (or since the start, if never).
    pub fn unused_change(&self, start: &[Rule]) -> bool {
        match &self.used {
            Some(u) => !same(u, &self.rules),
            None => !same(start, &self.rules),
        }
    }
}

/// A gun in the game's order.
pub(super) struct Gun {
    pub name: String,
    /// Its model (none: the game has no readable file for it).
    pub model: Option<usize>,
}

/// What a gun's row says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    /// The recipe has an entry for its model.
    InRecipe,
    /// Changed here and not saved.
    Changed,
    /// No hands recognised and no rules: nothing is hidden.
    NothingRecognised,
    Plain,
}

pub(super) struct Session {
    pub guns: Vec<Gun>,
    pub models: Vec<Model>,
    /// What each model's rules were at the start (for the "changed" test).
    start: Vec<Vec<Rule>>,
    pub current: usize,
    /// Hidden faces left out, as the gun-only views draw the model.
    pub gun_only: bool,
}

impl Session {
    /// The guns of `weapons`, their rules from the recipe's entries
    /// (`instance`), else the player's `global` file, else the game's.
    pub fn new(weapons: &[HandsWeapon], instance: &[ModelHands], global: &Hands) -> Self {
        let mut guns = Vec::new();
        let mut models: Vec<Model> = Vec::new();
        let mut start = Vec::new();
        for w in weapons {
            let model = w.id.as_ref().and_then(|id| {
                if let Some(i) = models.iter().position(|m| m.id == *id) {
                    return Some(i);
                }
                let car = c2_formats::car::parse(&w.bytes).ok()?;
                let from_instance = instance
                    .iter()
                    .find(|h| h.model.eq_ignore_ascii_case(id))
                    .map(|h| h.to_model().rules);
                let rules = from_instance
                    .clone()
                    .or_else(|| {
                        global
                            .names(id)
                            .then(|| global.rules_for(id).copied().collect())
                    })
                    .unwrap_or_else(|| w.rules.clone());
                let mask = HandMask::with_rules(&car.mesh, &rules);
                start.push(rules.clone());
                models.push(Model {
                    id: id.clone(),
                    note: format!("HUNTDAT/WEAPONS/{}", w.file),
                    piece_of: pieces(&car.mesh),
                    car,
                    game_rules: w.rules.clone(),
                    used: from_instance.map(|_| rules.clone()),
                    rules,
                    undo: Vec::new(),
                    revision: 0,
                    mask,
                });
                Some(models.len() - 1)
            });
            guns.push(Gun {
                name: w.name.clone(),
                model,
            });
        }
        Session {
            guns,
            models,
            start,
            current: 0,
            gun_only: false,
        }
    }

    pub fn model(&self) -> Option<&Model> {
        self.models.get(self.guns.get(self.current)?.model?)
    }

    fn model_mut(&mut self) -> Option<&mut Model> {
        let i = self.guns.get(self.current)?.model?;
        self.models.get_mut(i)
    }

    /// Selects gun `n` (0-based), if there is one.
    pub fn select(&mut self, n: usize) {
        if n < self.guns.len() {
            self.current = n;
        }
    }

    /// The gun `by` places on, wrapping.
    pub fn step(&mut self, by: isize) {
        let n = self.guns.len() as isize;
        if n > 0 {
            self.current = (self.current as isize + by).rem_euclid(n) as usize;
        }
    }

    /// Hides or shows piece `piece` of the current model.
    pub fn toggle(&mut self, piece: u32) {
        if let Some(m) = self.model_mut() {
            let next = toggle_piece(&m.car.mesh, &m.piece_of, &m.rules, piece);
            if !same(&next, &m.rules) {
                m.undo.push(std::mem::take(&mut m.rules));
                m.set(next);
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        self.model().is_some_and(|m| !m.undo.is_empty())
    }

    pub fn undo(&mut self) {
        if let Some(m) = self.model_mut() {
            if let Some(prev) = m.undo.pop() {
                m.set(prev);
            }
        }
    }

    /// Back to the game's own rules for the model (an edit that can be
    /// undone).
    pub fn reset(&mut self) {
        if let Some(m) = self.model_mut() {
            if !same(&m.game_rules, &m.rules) {
                m.undo.push(std::mem::take(&mut m.rules));
                m.set(m.game_rules.clone());
            }
        }
    }

    /// Whether the current model asks for the menu picture in DHC.
    pub fn menu_art(&self) -> bool {
        self.model()
            .is_some_and(|m| m.rules.contains(&Rule::MenuArt))
    }

    /// Sets the current model's menu picture choice (an edit that can be
    /// undone).
    pub fn set_menu_art(&mut self, on: bool) {
        if let Some(m) = self.model_mut() {
            if m.rules.contains(&Rule::MenuArt) == on {
                return;
            }
            let mut next: Vec<Rule> = m
                .rules
                .iter()
                .copied()
                .filter(|r| *r != Rule::MenuArt)
                .collect();
            if on {
                next.push(Rule::MenuArt);
            }
            m.undo.push(std::mem::take(&mut m.rules));
            m.set(next);
        }
    }

    /// The other guns that share the current gun's model file.
    pub fn sharing(&self) -> Vec<&str> {
        let Some(me) = self.guns.get(self.current).and_then(|g| g.model) else {
            return Vec::new();
        };
        self.guns
            .iter()
            .enumerate()
            .filter(|(i, g)| *i != self.current && g.model == Some(me))
            .map(|(_, g)| g.name.as_str())
            .collect()
    }

    /// Whether any model was changed and not saved.
    pub fn dirty(&self) -> bool {
        self.models
            .iter()
            .zip(&self.start)
            .any(|(m, start)| m.unused_change(start))
    }

    /// Saves every model changed since it was last saved into the recipe
    /// draft: its entry replaced, or taken out when its rules are the
    /// game's own. Returns how many models were written.
    pub fn save_all(&mut self, list: &mut Vec<ModelHands>) -> usize {
        let mut n = 0;
        for (m, start) in self.models.iter_mut().zip(&self.start) {
            if !m.unused_change(start) {
                continue;
            }
            list.retain(|h| !h.model.eq_ignore_ascii_case(&m.id));
            if !same(&m.rules, &m.game_rules) {
                list.push(ModelHands {
                    model: m.id.clone(),
                    note: m.note.clone(),
                    ..canon(&m.rules)
                });
            }
            m.used = Some(m.rules.clone());
            n += 1;
        }
        n
    }

    /// Whether gun `n` asks for its menu picture in DHC.
    pub fn gun_menu_art(&self, n: usize) -> bool {
        self.guns
            .get(n)
            .and_then(|g| g.model)
            .is_some_and(|i| self.models[i].rules.contains(&Rule::MenuArt))
    }

    /// How gun `n`'s row reads, given the recipe's entries.
    pub fn status(&self, n: usize, list: &[ModelHands]) -> Status {
        let Some(i) = self.guns.get(n).and_then(|g| g.model) else {
            return Status::Plain;
        };
        let m = &self.models[i];
        if m.unused_change(&self.start[i]) {
            Status::Changed
        } else if list.iter().any(|h| h.model.eq_ignore_ascii_case(&m.id)) {
            Status::InRecipe
        } else if m.mask.source == Source::Unrecognised {
            Status::NothingRecognised
        } else {
            Status::Plain
        }
    }

    /// The guns changed here and not saved, once per model.
    pub fn unused(&self) -> Vec<&str> {
        self.guns
            .iter()
            .enumerate()
            .filter(|(n, g)| {
                g.model.is_some_and(|i| {
                    self.models[i].unused_change(&self.start[i])
                        && self.guns.iter().position(|o| o.model == g.model) == Some(*n)
                })
            })
            .map(|(_, g)| g.name.as_str())
            .collect()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use c2_formats::hands::Part;
    use c2_formats::model::{Face, Mesh, Vertex};

    /// A model of two pieces (two triangles apart), numbered 0 and 1.
    fn weapon(name: &str, file: &str, shift: f32, rules: Vec<Rule>) -> HandsWeapon {
        let v = |x: f32, owner: i16| Vertex {
            x,
            y: 0.0,
            z: 0.0,
            owner,
            hide: 0,
        };
        let face = |a: i32| Face {
            v: [a, a + 1, a + 2],
            tu: [0; 3],
            tv: [0; 3],
            flags: 0,
            dmask: 0,
            distant: 0,
            next: 0,
            group: 0,
            reserved: [0; 12],
        };
        let mut vertices = Vec::new();
        for (k, x) in [0.0, 100.0].into_iter().enumerate() {
            vertices.extend([v(x + shift, k as i16), v(x + 1.0 + shift, k as i16)]);
            vertices.push(Vertex {
                y: 1.0,
                ..v(x + shift, k as i16)
            });
        }
        let car = c2_formats::car::Car {
            name_raw: [0; 32],
            mesh: Mesh {
                vertices,
                faces: vec![face(0), face(3)],
                texture: vec![0; 16],
            },
            animations: Vec::new(),
            sounds: Vec::new(),
            anim_sounds: None,
            trailing: Vec::new(),
        };
        let bytes = c2_formats::car::write(&car);
        HandsWeapon {
            name: name.into(),
            file: file.into(),
            id: Some(c2_mods::recipe::sha256(&bytes)),
            bytes,
            rules,
            named: false,
        }
    }

    pub(in super::super) fn guns() -> Vec<HandsWeapon> {
        vec![
            weapon("Rifle", "RIFLE.CAR", 0.0, Vec::new()),
            weapon(
                "Pistol",
                "PISTOL.CAR",
                5.0,
                vec![Rule::Drop(Part::Piece(1))],
            ),
            weapon("Rifle II", "RIFLE.CAR", 0.0, Vec::new()),
        ]
    }

    #[test]
    fn guns_sharing_a_file_share_their_rules() {
        let mut s = Session::new(&guns(), &[], &Hands::default());
        assert_eq!(s.models.len(), 2);
        assert_eq!(s.sharing(), ["Rifle II"]);
        s.toggle(0);
        s.select(2);
        assert!(
            s.model().is_some_and(|m| m.mask().hides(0)),
            "changed together"
        );
        assert_eq!(s.unused(), ["Rifle"], "named once, for the first gun");
    }

    #[test]
    fn the_starting_rules_come_from_the_instance_then_the_global_file_then_the_game() {
        let w = guns();
        let rifle = w[0].id.clone().unwrap();
        let pistol = w[1].id.clone().unwrap();
        let mut global = Hands::default();
        global.set(&rifle, None, vec![Rule::Drop(Part::Piece(0))]);
        let instance = [ModelHands {
            model: pistol.clone(),
            drop_pieces: vec![0],
            ..Default::default()
        }];
        let s = Session::new(&w, &instance, &global);
        assert_eq!(s.models[0].rules, [Rule::Drop(Part::Piece(0))], "global");
        assert_eq!(
            s.models[1].rules,
            [Rule::Drop(Part::Piece(0))],
            "instance wins"
        );
        let s = Session::new(&w, &[], &Hands::default());
        assert_eq!(
            s.models[1].rules,
            [Rule::Drop(Part::Piece(1))],
            "the game's"
        );
    }

    #[test]
    fn save_writes_every_changed_gun_to_the_draft() {
        let mut list = Vec::new();
        let mut s = Session::new(&guns(), &[], &Hands::default());
        assert!(!s.dirty());
        s.toggle(1);
        s.select(1);
        s.toggle(0);
        assert!(s.dirty());
        assert_eq!(s.status(0, &list), Status::Changed);
        assert_eq!(s.save_all(&mut list), 2);
        assert!(!s.dirty());
        assert_eq!(list.len(), 2);
        let rifle = list.iter().find(|h| h.note.ends_with("RIFLE.CAR")).unwrap();
        assert_eq!(rifle.drop_pieces, [1]);
        assert_eq!(s.status(0, &list), Status::InRecipe);
        // Another edit makes it dirty again; undoing back to the saved one clears it.
        s.toggle(1);
        assert!(s.dirty());
        s.undo();
        assert!(!s.dirty());
        assert_eq!(s.save_all(&mut list), 0, "nothing to write");
    }

    #[test]
    fn a_selection_equal_to_the_games_writes_no_entry() {
        let mut list = vec![ModelHands {
            model: guns()[1].id.clone().unwrap(),
            keep_all: true,
            ..Default::default()
        }];
        let mut s = Session::new(&guns(), &list, &Hands::default());
        s.select(1);
        assert!(!s.dirty(), "already in the recipe");
        s.reset();
        assert!(s.dirty());
        s.save_all(&mut list);
        assert!(list.is_empty(), "the entry is taken out: {list:?}");
        // Reset is an edit that can be undone.
        assert!(s.can_undo());
    }

    #[test]
    fn menu_art_is_a_rule_with_undo_reset_and_use() {
        let mut list = Vec::new();
        let mut s = Session::new(&guns(), &[], &Hands::default());
        s.set_menu_art(true);
        assert!(s.menu_art());
        assert_eq!(s.status(0, &list), Status::Changed);
        s.save_all(&mut list);
        assert!(list[0].menu_art, "written to the entry");
        assert_eq!(s.status(0, &list), Status::InRecipe);
        s.undo();
        assert!(!s.menu_art());
        s.undo();
        assert!(!s.menu_art(), "nothing more to undo");
        s.set_menu_art(true);
        s.reset();
        assert!(!s.menu_art(), "Reset goes back to the game's rules");
        s.save_all(&mut list);
        assert!(list.is_empty(), "equal to the game's: no entry");
        // The choice survives a piece being turned over.
        s.set_menu_art(true);
        s.toggle(0);
        assert!(s.menu_art());
    }

    #[test]
    fn menu_art_reaches_the_built_hands_file_and_what_c2_pc_reads() {
        use c2_formats::hands::PATH;
        use c2_vfs::{MemBackend, Vfs};
        let w = guns();
        let mut list = Vec::new();
        let mut s = Session::new(&w, &[], &Hands::default());
        s.set_menu_art(true);
        s.save_all(&mut list);
        // Saved in the recipe and read back.
        let mut r = c2_mods::recipe::Recipe::parse("[recipe]\nid = \"r\"\nbase = \"c2-vanilla\"\n")
            .unwrap();
        r.settings.hands = list;
        let text = r.to_toml_over("");
        let back = c2_mods::recipe::Recipe::parse(&text).unwrap();
        assert!(back.settings.hands[0].menu_art, "{text}");
        // The build writes it into the game's _HANDS.TXT, marked.
        let mut vfs = Vfs::new();
        let mut game = MemBackend::new();
        game.insert("HUNTDAT/WEAPONS/RIFLE.CAR", w[0].bytes.clone());
        vfs.push("game", Box::new(game));
        assert!(c2_mods::hands::push(&mut vfs, &back.settings.hands).unwrap());
        let built = Hands::parse(&vfs.read(PATH).unwrap());
        // What c2-pc asks of it for the file's hash (a player's own
        // file saying otherwise does not change it).
        let id = c2_mods::recipe::sha256(&vfs.read("HUNTDAT/WEAPONS/RIFLE.CAR").unwrap());
        let mut user = Hands::default();
        user.set(&id, None, vec![Rule::KeepAll]);
        assert!(built.with_user(&user).menu_art(&id));
        // The editor shows it again when the instance is opened anew.
        let again = Session::new(&w, &back.settings.hands, &Hands::default());
        assert!(again.menu_art());
    }

    #[test]
    fn gun_selection_wraps_and_marks_menu_art() {
        let mut s = Session::new(&guns(), &[], &Hands::default());
        s.step(-1);
        assert_eq!(s.current, 2, "wraps");
        s.select(0);
        s.set_menu_art(true);
        assert!(
            s.gun_menu_art(0) && s.gun_menu_art(2),
            "a shared model shows it on each gun"
        );
        assert!(!s.gun_menu_art(1));
    }

    #[test]
    fn nothing_recognised_is_told_apart() {
        let list = Vec::new();
        let s = Session::new(&guns(), &[], &Hands::default());
        assert_eq!(s.status(0, &list), Status::NothingRecognised);
        assert_eq!(
            s.status(1, &list),
            Status::Plain,
            "the game names its parts"
        );
    }
}
