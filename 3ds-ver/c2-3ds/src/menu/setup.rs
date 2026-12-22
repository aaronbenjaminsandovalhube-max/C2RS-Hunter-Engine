//! The setup: the save and the pack loaded into a new menu, what the
//! picks cost and fit in memory, and the hunt's `Setup` built from them
//! (the trophy room and the survival rolls included).

use super::{
    missions_view, terminal, title, unstick, Item, Menu, Pick, Step, EQUIPMENT, EXTRA_AMMO,
    TEST_POINTS, TIMES,
};
use crate::draw2d::Canvas;
use crate::hunt::{PackInfo, Setup};
use crate::rules::{Roam, Role, Rules};
use crate::settings::Settings;
use crate::ui::load;
use c2_core::area::TimeOfDay;
use c2_core::dino::DinoInfo;
use c2_core::game::SurvivalKind;
use c2_formats::bits::Bits;
use c2_vfs::Vfs;

impl Menu {
    /// The menu, with the hunter's save (a new hunter gets `prices.start`).
    pub fn new(vfs: &Vfs, info: PackInfo) -> anyhow::Result<Self> {
        let rules = Rules::load(vfs)?;
        let menu = &rules.menu;
        // Before the settings load: the pack's instance may fix some.
        let inst = crate::instance_rules::load(vfs);
        let settings = Settings::load();
        crate::save::use_hunter(settings.hunter);
        let save = unstick(crate::save::load(menu.start_points()), menu);
        let record = crate::save::load_record();
        Self::with(vfs, info, rules, inst, settings, save, record)
    }

    /// The menu over what was read: [`Menu::new`], and the benchmark,
    /// which reads neither settings nor a save (`bench_picks`).
    pub(super) fn with(
        vfs: &Vfs,
        info: PackInfo,
        rules: Rules,
        inst: c2_formats::rules::Rules,
        settings: Settings,
        save: c2_formats::sav::Save,
        record: c2_core::record::Record,
    ) -> anyhow::Result<Self> {
        let menu = &rules.menu;
        let price = |v: &Vec<i32>, i: usize| v.get(i).copied().unwrap_or(0);
        let mut areas = Vec::new();
        for (i, name) in info.areas.iter().enumerate() {
            // The trophy room has its own button on the title screen.
            if name.eq_ignore_ascii_case("TROPHY") {
                continue;
            }
            let n = i + 1;
            let item = Item::new(
                title(vfs, &format!("AREA{n}.TXT"), format!("Area {n}")),
                menu.areas.get(i).map_or(0, |a| a.price),
                format!("C2RS/MENU/AREA{n}.TX"),
            );
            areas.push((name.clone(), item));
        }
        // The menu's animals by slot (`DINOn.TGA`), then the ones that only
        // roam (add-ons without a slot), by name.
        let mut dinos: Vec<(Pick, Item)> = menu
            .huntables
            .iter()
            .enumerate()
            .map(|(k, d)| {
                let item = Item::new(
                    d.name.clone(),
                    d.price,
                    format!("C2RS/MENU/DINO{}.TX", k + 1),
                );
                (Pick::Slot(k), item.at(k))
            })
            .collect();
        let first = info.areas.first().cloned().unwrap_or_default();
        let neutral = rules.hunt(&first, TimeOfDay::Day, Bits::ALL);
        // Survival needs every cooked candidate even when normal hunting hides
        // roaming add-ons. Hidden entries stay at the end of the menu vector.
        let roams = Rules::roams(&neutral);
        let roam_name = |r: &Roam| {
            neutral
                .res
                .characters
                .get(r.char)
                .map(|d| DinoInfo::from_def(d).name)
                .unwrap_or_default()
        };
        // The game's animals in menu order, which numbers same-named ones
        // (`Raptor #2`): the menu's own, then every roaming add-on, listed
        // or not.
        let names: Vec<String> = menu
            .huntables
            .iter()
            .map(|d| d.name.clone())
            .chain(roams.iter().map(roam_name))
            .collect();
        for (n, &r) in roams.iter().enumerate() {
            let name = roam_name(&r);
            let key = &neutral.keys[r.char];
            let cooked = info.costs.contains_key(&format!("m:{key}"));
            if cooked && !dinos.iter().any(|d| d.1.name == name) {
                // Priced as the menu animal with its AI.
                let price = r
                    .donor
                    .and_then(|k| menu.huntables.get(k))
                    .map_or(0, |d| d.price);
                let item = Item::new(name, price, format!("C2RS/MENU/R/{key}.TX"));
                dinos.push((Pick::Roamer(r), item.at(menu.huntables.len() + n)));
            }
        }
        dinos.truncate(Bits::LEN);
        // Cheapest first, left to right and top to bottom (equal prices
        // keep their order: the game's, then add-ons).
        // Animals the instance keeps off the menu go last, hidden (`hide`).
        let hide = |d: &(Pick, Item)| inst.hides(&names, d.1.place);
        dinos.sort_by_key(|d| {
            (
                hide(d),
                !settings.all_huntable && matches!(d.0, Pick::Roamer(_)),
                d.1.price,
            )
        });
        let mut hidden_dinos = Bits::NONE;
        for (i, d) in dinos.iter().enumerate() {
            if hide(d) {
                hidden_dinos.set(i);
            }
        }
        // Classic needs the stock animals (exact name and root model).
        let classic_survival = neutral
            .res
            .characters
            .iter()
            .filter(|d| {
                c2_core::game::classic_identity(
                    d.name.as_deref().unwrap_or(""),
                    d.file.as_deref().unwrap_or(""),
                )
            })
            .count()
            >= 6;
        let dialect = rules.dialect();
        let kinds = dinos
            .iter()
            .map(|d| {
                let char = match d.0 {
                    Pick::Roamer(r) => Some(r.char),
                    Pick::Slot(k) => neutral.roles.iter().position(|&r| r == Role::Slot(k)),
                };
                let info = char
                    .and_then(|j| neutral.res.characters.get(j))
                    .map(DinoInfo::from_def);
                let aggress = char
                    .and_then(|j| neutral.tables.as_ref()?.characters.get(j))
                    .and_then(|c| c.block.get(&["aggress"]))
                    .map(c2_formats::res_txt::c_atoi);
                info.map_or((false, false, false), |i| {
                    (
                        c2_core::game::dangerous_ai(i.ai, dialect.then(|| aggress.unwrap_or(0))),
                        !c2_core::game::classic_identity(&i.name, &i.file),
                        c2_core::game::is_trex(&d.1.name, i.ai, dialect),
                    )
                })
            })
            .collect();
        // Where each roamer spawns (its tables, per area): the cooker's
        // list, else worked out here (older packs; a resolve per area).
        let mut roams = std::collections::HashMap::new();
        if let Some(by_char) = &info.roam_areas {
            for d in &dinos {
                if let Pick::Roamer(r) = d.0 {
                    let on: Vec<usize> = by_char.get(&r.char).map_or(Vec::new(), |names| {
                        (0..areas.len())
                            .filter(|&a| names.iter().any(|n| n.eq_ignore_ascii_case(&areas[a].0)))
                            .collect()
                    });
                    if !on.is_empty() {
                        roams.insert(r.char, on);
                    }
                }
            }
        } else if dinos.iter().any(|d| matches!(d.0, Pick::Roamer(_))) {
            for (a, (name, _)) in areas.iter().enumerate() {
                let hr = rules.hunt(name, TimeOfDay::Day, Bits::ALL);
                let Some(t) = &hr.tables else { continue };
                for d in &dinos {
                    if let Pick::Roamer(r) = d.0 {
                        let i = r.char;
                        let c = t.characters.get(i);
                        let spawns = c.is_some_and(|c| !c.spawn.is_empty() || !c.packs.is_empty());
                        if spawns {
                            roams.entry(i).or_insert_with(Vec::new).push(a);
                        }
                    }
                }
            }
        }
        let weapons = menu
            .weapons
            .iter()
            .enumerate()
            .map(|(i, w)| {
                Item::new(
                    w.name.clone(),
                    w.price,
                    format!("C2RS/MENU/WEAPON{}.TX", i + 1),
                )
            })
            .collect();
        let prices = menu.accessory_prices.clone();
        let equip = EQUIPMENT
            .iter()
            .enumerate()
            .map(|(i, n)| {
                Item::new(
                    n.to_string(),
                    price(&prices, i),
                    format!("C2RS/MENU/EQUIP{}.TX", i + 1),
                )
            })
            .collect();
        // Accessories are kept in the save (`CamoMode`, `RadarMode`,
        // `ScentMode`).
        let o = save.options;
        let picked_equip = [o.camo, o.radar, o.scent]
            .iter()
            .enumerate()
            .filter(|(_, &on)| on != 0)
            .map(|(i, _)| i)
            .collect();
        let on_disk = (settings, save.options);
        let trophy_room = info.areas.iter().any(|a| a.eq_ignore_ascii_case("TROPHY"));
        let mut m = Self {
            c: Canvas::new(load(vfs, "C2RS/FONT.TX")),
            title: load(vfs, "C2RS/MENU/TITLE.TX"),
            trophy_room,
            quit: false,
            extra_ammo: 0,
            ammo_pic: load(vfs, "C2RS/MENU/EQUIP4.TX"),
            info,
            save,
            step: Step::Title,
            page: (Step::Title, 0),
            areas,
            dinos,
            roams,
            rules,
            mem: std::cell::Cell::new(None),
            settings,
            on_disk,
            want_name: false,
            clear_armed: false,
            shadow_ask: false,
            tranq_ask: false,
            reload: false,
            record,
            survival: None,
            fixed_seed: None,
            kinds,
            extra_dinos: Bits::NONE,
            classic_survival,
            survival_offered: inst.survival,
            survival_pick: false,
            weapons,
            equip,
            area: 0,
            time: inst.allowed_time(1),
            picked_dinos: Bits::NONE,
            hidden_dinos,
            picked_weapons: Bits::NONE,
            picked_equip,
            observer: false,
            focus: None,
            message: None,
            term: terminal::Term::placeholder(),
            guide: None,
            missions: Default::default(),
            mission_screen: None,
            settings_tab: 0,
        };
        if m.remaining() < 0 {
            m.picked_equip = Bits::NONE;
        }
        m.term = terminal::Term::new(vfs, &m, &names, m.settings.dhc_terminal);
        let world = vfs.read(c2_formats::world::PATH).ok();
        m.missions = missions_view::load(world.as_deref(), &m.term.cat);
        Ok(m)
    }

    pub(super) fn trophy(&self) -> bool {
        self.areas
            .get(self.area)
            .is_some_and(|a| a.0.eq_ignore_ascii_case("TROPHY"))
    }

    fn sum(items: &[Item], mask: Bits) -> i32 {
        items
            .iter()
            .enumerate()
            .filter(|(i, _)| mask.has(*i))
            .map(|(_, it)| it.price)
            .sum()
    }

    /// "Random ambients" is offered for games with add-ons (a dialect
    /// game's in packs from before they said).
    pub(super) fn random_ambients_offered(&self) -> bool {
        self.info.addons.unwrap_or_else(|| self.rules.dialect())
    }

    /// The points the picks are paid from: the hunter's score, or plenty
    /// with Settings > "Test points" (the save keeps its own score).
    pub(super) fn points(&self) -> i32 {
        if self.settings.test_points {
            TEST_POINTS
        } else {
            self.save.score
        }
    }

    /// Points left after paying for the picks (none needed to observe).
    pub(super) fn remaining(&self) -> i32 {
        if self.observer || self.trophy() || self.survival.is_some() {
            return self.points();
        }
        let area = self.areas.get(self.area).map_or(0, |a| a.1.price);
        let dinos: i32 = self
            .dinos
            .iter()
            .enumerate()
            .filter(|(i, _)| self.picked_dinos.has(*i))
            .map(|(_, d)| d.1.price)
            .sum();
        self.points()
            - area
            - dinos
            - Self::sum(&self.weapons, self.picked_weapons)
            - Self::sum(&self.equip, self.picked_equip)
            - self.extra().map_or(0, |e| e.0)
    }

    /// The hunt targets (bit 10 + slot, roamers' slots too) and roaming
    /// add-ons picked.
    fn picks(&self) -> (Bits, Vec<Roam>) {
        let mut targets = Bits::NONE;
        let mut roamers = Vec::new();
        let mask = self.dino_mask();
        for (k, d) in self.dinos.iter().enumerate() {
            if !mask.has(k) {
                continue;
            }
            match d.0 {
                Pick::Slot(s) => targets.set(s + 10),
                Pick::Roamer(r) => {
                    targets.set(r.slot + 10);
                    roamers.push(r);
                }
            }
        }
        (targets, roamers)
    }

    pub(super) fn can_hunt(&self) -> Result<(), &'static str> {
        if self.trophy() {
            return Ok(());
        }
        if !self.observer && self.picked_weapons.is_empty() {
            return Err("Pick a weapon");
        }
        if !self.observer && self.picked_dinos.is_empty() && self.survival.is_none() {
            return Err("Pick an animal and a weapon");
        }
        if self.survival.is_some() && self.extra_dinos.is_empty() {
            return Err("No dangerous animal fits");
        }
        if self.remaining() < 0 {
            return Err("Not enough points");
        }
        if self.island_forbids() {
            return Err("Not allowed on this island");
        }
        if !self.memory().fits {
            return Err("Too much for this console");
        }
        Ok(())
    }

    pub(super) fn extra(&self) -> Option<(i32, u32, f32)> {
        self.extra_ammo
            .checked_sub(1)
            .and_then(|i| EXTRA_AMMO.get(i))
            .copied()
            .filter(|_| !self.observer)
    }

    /// The trophy room.
    pub(super) fn trophy_setup(&self) -> Setup {
        Setup {
            area: "TROPHY".into(),
            time: TimeOfDay::Day,
            targets: Bits::NONE,
            roamers: Vec::new(),
            silent_calls: Vec::new(),
            weapons: Bits::NONE,
            double_ammo: false,
            observer: false,
            resupplies: 0,
            score_factor: 1.0,
            max_ambient: 0,
            dino_run_k: 1.0,
            secret_max: 0,
            secret_radar: false,
            bounded_flee: false,
            blood: true,
            death_anim: true,
            friendly: false,
            stealth: false,
            map_mobile: self.settings.map_mobile,
            teleport: false,
            hints: self.settings.hints,
            random_ambients: false,
            tree_sprites: false,
            shadows: false,
            crouch_key: self.settings.crouch_key,
            gyro_k: 0.0,
            survival: None,
            half_tranq: false,
            free_observer: false,
            dhc_terminal: self.settings.dhc_terminal,
            mission: None,
        }
    }

    pub(super) fn setup(&self) -> Setup {
        let (targets, roamers) = self.picks();
        Setup {
            area: self
                .areas
                .get(self.area)
                .map_or("AREA1".into(), |a| a.0.clone()),
            time: TIMES[crate::instance_rules::get().allowed_time(self.time)].0,
            targets,
            roamers,
            silent_calls: Vec::new(),
            weapons: if self.observer {
                Bits::NONE
            } else {
                self.picked_weapons
            },
            double_ammo: false,
            observer: self.observer,
            resupplies: self.extra().map_or(0, |e| e.1),
            score_factor: self.extra().map_or(1.0, |e| e.2),
            max_ambient: self.settings.max_ambient(),
            dino_run_k: self.settings.run_pct as f32 / 100.0,
            secret_max: self.settings.secret_dinos.clamp(0, 255) as u32,
            secret_radar: self.settings.secret_radar,
            bounded_flee: self.settings.bounded_flee,
            blood: self.settings.blood,
            death_anim: self.settings.death_anim,
            friendly: self.settings.friendly,
            stealth: self.settings.stealth,
            map_mobile: self.settings.map_mobile,
            teleport: self.settings.teleport,
            hints: self.settings.hints,
            random_ambients: self.settings.random_ambients && self.random_ambients_offered(),
            tree_sprites: self.settings.tree_sprites,
            shadows: self.settings.shadows,
            crouch_key: self.settings.crouch_key,
            gyro_k: self.settings.gyro_pct as f32 / 100.0,
            survival: self.survival.filter(|_| !self.observer),
            half_tranq: self.half_tranq(),
            free_observer: self.settings.free_observer,
            dhc_terminal: self.settings.dhc_terminal,
            mission: None,
        }
    }

    /// The animals loaded: a survival's own, else the picks.
    pub(super) fn dino_mask(&self) -> Bits {
        if self.survival.is_some() {
            self.extra_dinos
        } else {
            self.picked_dinos
        }
    }

    /// Daylight and the cheapest-first candidate pool that fits memory.
    /// Equal-price candidates are shuffled; waves choose randomly from the pool.
    pub(super) fn roll_survival(&mut self) {
        let now = || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32)
        };
        let mut seed = self.fixed_seed.unwrap_or_else(now) | 1;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        self.time = 1;
        self.extra_dinos = Bits::NONE;
        let n = self.dinos.len();
        let mut order = crate::hunt::pick(&(0..n).collect::<Vec<_>>(), n, next());
        // Keep an affordable starting animal before spending memory on giants.
        // Equal-price candidates retain their randomized order.
        order.sort_by_key(|&i| self.dinos[i].1.price);
        let fits = |m: &Self| m.memory().fits;
        let classic = self.survival == Some(SurvivalKind::Classic);
        // Load as many eligible species as this console's memory permits.
        for &i in &order {
            let (dangerous, modded, _) = self.kinds[i];
            if !dangerous || (classic && modded) {
                continue;
            }
            self.extra_dinos.set(i);
            if !fits(self) {
                self.extra_dinos.clear(i);
            }
        }
    }
}
