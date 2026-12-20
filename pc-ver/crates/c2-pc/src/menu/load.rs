//! Building the menus: boards, lists, texts and the saved hunters.

use super::load_lists::Lists;
use super::*;

/// `--mobile-menu`: the phone's menus are asked for.
fn asks_phone_menus() -> bool {
    MOBILE_MENU.get().copied().unwrap_or(false)
}

/// Whether the menus are the phone's, given the menu frames' folder `dir`:
/// a game with no PC frames (built from the APK) always; one with frames
/// only when `asked`.
fn wants_phone_menus(dir: &Path, asked: bool) -> bool {
    asked || find_file(dir, "MENUM.TGA").is_none()
}

/// The Fallen Kings Dinopedia's folder (`-The_Dinopedia`), beside the game
/// folder or inside it.
fn has_dinopedia(game_dir: &Path) -> bool {
    const FOLDER: &str = "-The_Dinopedia";
    find_file(game_dir, FOLDER).is_some()
        || game_dir
            .parent()
            .is_some_and(|p| find_file(p, FOLDER).is_some())
}

/// Whether the phone's kit makes Survival an offered mode. A game built
/// from the APK offers it (the phone has its own Survive mode). The UI-only
/// overlay (`HUNTDAT/MOBILE/phone-ui.txt`) over another game does not:
/// there it follows that game's own offer (`--offer-survival`, the
/// instance's `survival` rule).
fn forces_survival(game_dir: &Path, huntdat: &Path) -> bool {
    let Some(mobile) = find_file(huntdat, "MOBILE") else {
        return false;
    };
    let overlay = find_file(&mobile, "phone-ui.txt").is_some();
    !overlay || find_file(game_dir, c2_mods::mobile_base::SOURCE_APK).is_some()
}

impl Menu {
    /// `game_dir`: the install (or its `HUNTDAT`). `player`: sign straight in
    /// as this hunter (back from a hunt).
    pub fn new(gpu: &Gpu, game_dir: &Path, player: Option<i32>) -> Result<Self> {
        Self::build(gpu, game_dir, player, None, asks_phone_menus())
    }

    /// The options screen alone, opened over a hunt (`hunt_view::settings`):
    /// the hunter's `room` is the only player and `pc` the settings in
    /// force. The hunt lists, the specimens and the phone's setup art are
    /// not read. It never writes the hunter's save (the hunt writes it),
    /// and ends with [`Menu::settings_done`].
    pub(crate) fn open_settings(
        gpu: &Gpu,
        game_dir: &Path,
        room: &Save,
        pc: PcSettings,
    ) -> Result<Self> {
        Self::build(
            gpu,
            game_dir,
            Some(room.reg_number),
            Some((room, pc)),
            asks_phone_menus(),
        )
    }

    pub(super) fn build(
        gpu: &Gpu,
        game_dir: &Path,
        player: Option<i32>,
        hunt: Option<(&Save, PcSettings)>,
        phone_menus: bool,
    ) -> Result<Self> {
        let settings_only = hunt.is_some();
        let (game_dir, huntdat) = match find_file(game_dir, "HUNTDAT") {
            Some(h) => (game_dir.to_path_buf(), h),
            None => (
                game_dir.parent().unwrap_or(Path::new(".")).to_path_buf(),
                game_dir.to_path_buf(),
            ),
        };
        // Before the settings load: the instance may fix some.
        let rules = crate::instance_rules::load(&huntdat);
        let survival_offered = OFFER_SURVIVAL.get().copied().unwrap_or(false)
            || rules.survival
            || forces_survival(&game_dir, &huntdat);
        let dir = find_file(&huntdat, "MENU").unwrap_or_else(|| huntdat.join("MENU"));
        let mut hud = Hud::new(gpu);
        // The style's frames where it has them (else the game's).
        let art = MENU_ART
            .get()
            .and_then(|d| find_file(d, "HUNTDAT").or_else(|| Some(d.clone())))
            .and_then(|h| find_file(&h, "MENU"))
            .filter(|m| find_file(m, "MENUM.TGA").is_some())
            .unwrap_or_else(|| dir.clone());
        // The classic board has MORE where OPTIONS is, in memory only: not
        // for `--classic` (the original menu), the phone's menus or the
        // options-only screen.
        // The Dinopedia's button cannot run on Android: it reads INCOMPATIBLE
        // there and does nothing (PC keeps the mod's wording for now).
        let incompatible = cfg!(target_os = "android") && has_dinopedia(&game_dir);
        let patched = (!settings_only
            && !crate::classic::on()
            && !(art == dir && wants_phone_menus(&dir, phone_menus)))
        .then(|| patch::prepare(&art, incompatible))
        .flatten();
        let mut board = |base: &str, on: &str, map: &str, over: Option<(&[u8], &[u8])>| {
            Board::load(&mut hud, gpu, &art, base, on, map, over)
        };
        // The vanilla board always; the patched one (MORE for OPTIONS) and
        // the MORE page beside it, chosen by what the pack offers.
        let mut main = board("MENUM.TGA", "MENUM_ON.TGA", "MAIN_MAP.RAW", None);
        let mut stats_board = board("MENUS.TGA", "MENUM_ON.TGA", "MAIN_MAP.RAW", None);
        let (mut main_more, mut stats_more) = (Board::default(), Board::default());
        let mut more_badge = None;
        let mut more_page = MorePage::default();
        if let Some(p) = &patched {
            if let Some(a) = &p.plain {
                main = board(
                    "MENUM.TGA",
                    "MENUM_ON.TGA",
                    "MAIN_MAP.RAW",
                    Some((&a.idle, &a.hover)),
                );
                stats_board = board(
                    "MENUS.TGA",
                    "MENUM_ON.TGA",
                    "MAIN_MAP.RAW",
                    Some((&a.stats, &a.hover)),
                );
            }
            match &p.main {
                patch::Prepared::Patched(a) => {
                    main_more = board(
                        "MENUM.TGA",
                        "MENUM_ON.TGA",
                        "MAIN_MAP.RAW",
                        Some((&a.idle, &a.hover)),
                    );
                    stats_more = board(
                        "MENUS.TGA",
                        "MENUM_ON.TGA",
                        "MAIN_MAP.RAW",
                        Some((&a.stats, &a.hover)),
                    );
                }
                patch::Prepared::Badge(r) => more_badge = Some(*r),
            }
            let pg = &p.page;
            more_page.board = board(
                "MENUM.TGA",
                "MENUM_ON.TGA",
                "MAIN_MAP.RAW",
                Some((&pg.idle, &pg.hover)),
            );
            more_page.badges = pg.badges.clone();
        }
        let quit_board = board("MENUQ.TGA", "MENUQ_ON.TGA", "MQ_MAP.RAW", None);
        let reg = board("MENUR.TGA", "MENUR_ON.TGA", "MR_MAP.RAW", None);
        let waiver = board("MENUL.TGA", "MENUL_ON.TGA", "ML_MAP.RAW", None);
        let delete = board("MENUD.TGA", "MENUD_ON.TGA", "MD_MAP.RAW", None);
        let setup = board("MENU2.TGA", "MENU2_ON.TGA", "M2_MAP.RAW", None);
        let options = board("OPT_OFF.TGA", "OPT_ON.TGA", "OPT_MAP.RAW", None);
        let credits = board("CREDITS.TGA", "", "", None);
        if let Some(p) = &patched {
            for l in &p.page.labels {
                let mut add = |rgba: &[u8]| {
                    hud.add_image_filtered(gpu, l.rect.2 as u32, l.rect.3 as u32, rgba, true)
                };
                let (idle, hover) = (add(&l.idle), add(&l.hover));
                more_page.labels.push((l.region, l.rect, idle, hover));
            }
        }
        // A game built from the player's APK keeps the phone's interface
        // art and has no PC frames: its menus are drawn as the phone's,
        // also when `--menu-art` names a folder without frames (the APK's
        // own, picked as "Original": the PC boards would be black).
        // A PC game with the phone's kit over it (the UI-only overlay,
        // `c2-pc mobile-ui`) has its own frames: it plays with the phone's
        // menus only when they are asked for (`--mobile-menu`, as the
        // Android app does), never by the kit's presence alone.
        let kit = (art == dir && wants_phone_menus(&dir, phone_menus))
            .then(|| kit::Kit::load(&huntdat, &mut hud, gpu))
            .flatten();
        let kit_none = kit.is_none();
        // The options offer rifle sway only to a game with the phone's kit.
        crate::instance_rules::set_phone_kit(kit.is_some());
        let mut kit_loading = None;
        let mut more_board = Board::default();
        // The phone's Survive button follows the game's own offer: a game built
        // from the APK has it, a PC game with the UI-only overlay only when
        // its instance does (`forces_survival`).
        let survive = survival_offered;
        let (main, stats_board, quit_board, reg, waiver, delete, options, credits) = match &kit {
            Some(k) => {
                let b = k.boards(&mut hud, gpu, &game_title(&huntdat), survive);
                kit_loading = Some(b.loading);
                more_board = b.more;
                (
                    b.main, b.stats, b.quit, b.reg, b.waiver, b.delete, b.options, b.credits,
                )
            }
            None => (
                main,
                stats_board,
                quit_board,
                reg,
                waiver,
                delete,
                options,
                credits,
            ),
        };
        let mut pic = |name: &str, linear: bool| {
            read_tga(&art, name)
                .or_else(|| read_tga(&dir, name))
                .map(|t| {
                    let rgba = c2_core::color::image_to_rgba8(&t.pixels, false);
                    hud.add_image_filtered(gpu, t.width as u32, t.height as u32, &rgba, linear)
                })
        };
        let slider = pic("SL_BAR.TGA", true);
        let knob = pic("SL_BUT.TGA", true);
        let loading = pic("LOADING.TGA", true);
        // The phone's slider where the game has no PC one.
        let (slider, knob) = match &kit {
            Some(k) if slider.is_none() => (
                k.image_sized("slider_body", 128, 14, &mut hud, gpu),
                k.image_sized("slider_controller", 8, 14, &mut hud, gpu),
            ),
            _ => (slider, knob),
        };

        let lists = if settings_only {
            Lists::empty()
        } else {
            Lists::read(gpu, &mut hud, (&game_dir, &huntdat, &dir), kit.is_some())?
        };

        let mut players = match &hunt {
            Some((room, _)) => vec![(*room).clone()],
            None => save::players(&game_dir),
        };
        // A hunter with fewer points than a new one starts with is lifted to
        // them: points are needed, not spent, and kills only add, so it is a
        // save made under a lower start (or one that could never hunt; under
        // the cheapest hunt alone missed games where some picks cost 0).
        let start = lists.start_points;
        for p in players.iter_mut().filter(|_| !settings_only) {
            p.score = p.score.max(start);
        }
        let signed_in = player.and_then(|r| players.iter().position(|p| p.reg_number == r));
        let mobile = (!settings_only && (phone_menus || kit.is_some())).then(|| {
            let mut art = mobile::Art::new(&mut hud, gpu);
            art.kit = kit.as_ref().map(|k| {
                let pics = |i: usize| {
                    lists
                        .columns
                        .get(i)
                        .map_or(&[][..], |c: &Column| &c.pics[..])
                };
                k.art(&mut hud, gpu, [pics(0), pics(1), pics(2)])
            });
            art
        });
        hud.drop_pixels();
        let mut m = Self {
            mobile,
            mobile_page: 0,
            comb_page: [0; 3],
            mobile_card_layout: find_file(&huntdat, "_MOBILE_CARDS.TXT")
                .and_then(|p| std::fs::read_to_string(p).ok())
                .is_some_and(|s| s.trim() == "1"),
            kit,
            missions_cache: Default::default(),
            missions_from_classic: false,
            record: Default::default(),
            clear_armed: false,
            tranq_ask: false,
            ui: Default::default(),
            term: None,
            specimens: lists.specimens,
            viewer: None,
            dhc: terminal::read_rules(&huntdat),
            beeper: None,
            crt: None,
            crt_frame: Default::default(),
            settings_only: false,
            open_from_pc: false,
            bench_armed: None,
            start_bench: None,
            #[cfg(feature = "multiplayer")]
            mp: super::multiplayer::MpState::default(),
            settings_done: false,
            hud,
            game_dir,
            huntdat,
            start_score: lists.start_points,
            main,
            stats_board,
            quit_board,
            reg,
            waiver,
            delete,
            setup,
            options,
            credits,
            slider,
            knob,
            loading,
            kit_loading,
            columns: lists.columns,
            day_texts: lists.day_texts,
            tranq_text: lists.tranq_text,
            fog_text: lists.fog_text,
            pc: hunt.as_ref().map_or_else(PcSettings::load, |(_, pc)| *pc),
            menu_animals: lists.menu_animals,
            observe_text: lists.observe_text,
            areas: lists.areas,
            players,
            player: signed_in,
            screen: if signed_in.is_some() {
                Screen::Main
            } else {
                Screen::Register
            },
            stats: false,
            more: false,
            more_board,
            more_patched: kit_none && patched.is_some(),
            dinopedia_incompatible: incompatible && kit_none && patched.is_some(),
            main_more,
            stats_more,
            more_badge,
            more_page,
            classic_survival: lists.classic_survival,
            survival_offered,
            survival_pick: false,
            name: String::new(),
            picked: None,
            choice: Choice {
                time: 1,
                ..Default::default()
            },
            binding: None,
            opt_tab: 0,
            term_opt_tab: 0,
            pad_used: false,
            game_scroll: option_scroll::Scroll::default(),
            video_scroll: option_scroll::Scroll::default(),
            controls_scroll: option_scroll::Scroll::default(),
            drag: None,
            launch: None,
            shown_loading: false,
            term_loading: None,
            quit: false,
            screen_size: (800, 600),
            cursor: None,
            script_audio: None,
        };
        if settings_only {
            m.screen = Screen::Options;
            m.settings_only = true;
            return Ok(m);
        }
        m.restore_choice();
        m.offer_animals();
        if m.screen == Screen::Main && m.terminal_on() {
            m.enter_terminal();
        } else if m.screen == Screen::Register {
            m.boot_before_login();
        }
        Ok(m)
    }

    /// The animal list by "All dinos huntable": off, the roaming add-ons
    /// aren't listed (or picked); they roam their own maps only.
    pub(super) fn offer_animals(&mut self) {
        // The settings over a hunt have no lists.
        if self.settings_only {
            return;
        }
        // The times of day the instance offers.
        self.choice.time = crate::instance_rules::get().allowed_time(self.choice.time);
        let scuba = scuba_offered();
        self.columns[3].order = gear_order(self.pc.dynamic_time != 0, scuba);
        if self.pc.dynamic_time == 0 {
            self.choice.equip &= NO_LIGHTS;
        }
        if !scuba {
            self.choice.equip &= !SCUBA;
        }
        let all = self.pc.all_huntable != 0;
        let first = self.menu_animals;
        let rules = crate::instance_rules::get();
        use c2_formats::species_reg::GuideClass;
        let classed = |classes: &[GuideClass]| match self.columns.get(1) {
            Some(c) => super::roster::class_names(&self.huntdat, &c.names, first, classes),
            None => Vec::new(),
        };
        let blocked = if all {
            Vec::new()
        } else {
            classed(&[GuideClass::WaterAmbient])
        };
        let never = classed(&[GuideClass::Ambient, GuideClass::Other]);
        if let Some(c) = self.columns.get_mut(1) {
            let names = c.names.clone();
            c.order = animal_order(
                &c.names,
                first,
                all,
                |i| rules.offers(&names, i),
                &blocked,
                &never,
            );
            // Animals the instance keeps off the menu (`hide`).
            c.order.retain(|&i| !rules.hides(&c.names, i));
            c.order
                .sort_by_key(|&i| c.prices.get(i).copied().unwrap_or(0));
            c.scroll = c.scroll.min(c.order.len().saturating_sub(c.visible()));
            let picked = self.choice.dinos;
            for i in picked.iter() {
                if !c.order.contains(&i) {
                    self.choice.dinos.clear(i);
                }
            }
        }
        if self.choice.focus.is_some_and(|(col, i)| {
            col == 1 && self.columns.get(1).is_none_or(|c| !c.order.contains(&i))
        }) {
            self.choice.focus = None;
        }
        if !all {
            let listed: Vec<usize> = self
                .columns
                .get(1)
                .map_or_else(Vec::new, |c| c.order.clone());
            for i in (first..Bits::LEN).filter(|i| !listed.contains(i)) {
                self.choice.dinos.clear(i);
            }
        }
        self.fit_scroll();
    }
}

#[cfg(test)]
mod gate_tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("c2-gate-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).expect("scratch");
            Self(d)
        }

        fn put(&self, rel: &str) {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(p, b"x").expect("write");
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_pc_game_has_the_phone_menus_only_when_asked() {
        let pc = Scratch::new("pc");
        pc.put("HUNTDAT/MENU/MENUM.TGA");
        let menu = pc.0.join("HUNTDAT/MENU");
        assert!(
            !wants_phone_menus(&menu, false),
            "unchanged without the flag"
        );
        assert!(wants_phone_menus(&menu, true));
    }

    #[test]
    fn a_game_without_pc_frames_always_has_the_phone_menus() {
        let apk = Scratch::new("apk");
        apk.put("HUNTDAT/MOBILE/SPRITES.CFG");
        std::fs::create_dir_all(apk.0.join("HUNTDAT/MENU")).expect("mkdir");
        let menu = apk.0.join("HUNTDAT/MENU");
        assert!(
            wants_phone_menus(&menu, false),
            "a full APK game, as before"
        );
        assert!(wants_phone_menus(&menu, true));
    }

    #[test]
    fn the_overlay_does_not_make_survival_an_offered_mode() {
        let huntdat = |s: &Scratch| s.0.join("HUNTDAT");
        // No kit: nothing forced.
        let pc = Scratch::new("surv-pc");
        pc.put("HUNTDAT/_RES.TXT");
        assert!(!forces_survival(&pc.0, &huntdat(&pc)));
        // A game built from the APK: the phone's Survive mode is offered.
        let apk = Scratch::new("surv-apk");
        apk.put("HUNTDAT/MOBILE/SPRITES.CFG");
        apk.put("from-apk.txt");
        assert!(forces_survival(&apk.0, &huntdat(&apk)));
        // A PC game with the UI-only overlay: it follows the game's own rule.
        let ui = Scratch::new("surv-ui");
        ui.put("HUNTDAT/_RES.TXT");
        ui.put("HUNTDAT/MOBILE/SPRITES.CFG");
        ui.put("HUNTDAT/MOBILE/phone-ui.txt");
        assert!(!forces_survival(&ui.0, &huntdat(&ui)));
        // The overlay over a game built from the APK changes nothing there.
        ui.put("from-apk.txt");
        assert!(forces_survival(&ui.0, &huntdat(&ui)));
    }
}
