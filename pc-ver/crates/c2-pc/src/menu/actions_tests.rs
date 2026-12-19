use super::MainAction::*;
use super::*;

fn actions(o: Offer) -> Vec<MainAction> {
    o.entries().into_iter().map(|e| e.action).collect()
}

#[test]
fn classic_pc_menu_has_no_hardcore_entry_even_with_the_ruleset() {
    // `--classic` plays the original menu: no terminal, so no entry; the
    // instance's ruleset applies to every hunt instead.
    let o = Offer {
        hardcore_rules: true,
        hardcore_entry: false,
        ..Offer::default()
    };
    assert_eq!(actions(o), [Hunt, Trophy, Options, Stats, Credits, Quit]);
}

#[test]
fn pc_menu_offers_survival_hardcore_and_multiplayer_by_state() {
    let plain = Offer::default();
    assert!(!actions(plain).contains(&Survival));
    let full = Offer {
        survival: true,
        hardcore_rules: true,
        hardcore_entry: true,
        multiplayer: true,
        ..Offer::default()
    };
    assert_eq!(
        actions(full),
        [
            Hunt,
            HardcoreHunt,
            Survival,
            Trophy,
            Multiplayer,
            Options,
            Stats,
            Credits,
            Quit
        ]
    );
    // The entry needs the ruleset, not only the terminal.
    let no_rules = Offer {
        hardcore_rules: false,
        ..full
    };
    assert!(!actions(no_rules).contains(&HardcoreHunt));
    assert!(actions(full).iter().all(|a| full.offers(a)));
}

#[test]
fn mee_regions_7_and_8_are_survival_and_multiplayer_without_the_kit() {
    assert_eq!(region_action(false, 7), Some(Survival));
    assert_eq!(region_action(false, 8), Some(Multiplayer));
    assert_eq!(region_action(false, 9), None);
    let o = Offer::default();
    // Not offered: the click does nothing, and never opens MORE.
    assert!(!o.offers(&Survival) && !o.offers(&Multiplayer));
    assert!(!o.offers(&More));
}

#[test]
fn kit_regions_7_to_9_are_survive_more_back() {
    assert_eq!(region_action(true, 7), Some(Survival));
    assert_eq!(region_action(true, 8), Some(More));
    assert_eq!(region_action(true, 9), Some(Back));
    assert_eq!(region_action(true, 0), None);
    assert!(Offer {
        kit: true,
        ..Offer::default()
    }
    .offers(&More));
}

#[test]
fn apk_base_main_and_more_pages() {
    let main = Offer {
        kit: true,
        survival: true,
        ..Offer::default()
    };
    assert_eq!(actions(main), [Hunt, Survival, Trophy, More]);
    let no_survival = Offer {
        survival: false,
        ..main
    };
    assert_eq!(actions(no_survival), [Hunt, Trophy, More]);
    let more = Offer { more: true, ..main };
    assert_eq!(actions(more), [Stats, Options, Credits, Quit, Back]);
}

#[test]
fn missions_are_listed_under_more_on_the_classic_board() {
    let main = Offer {
        survival: true,
        missions: true,
        ..Offer::default()
    };
    assert_eq!(*actions(main).last().unwrap(), More);
    assert!(main.offers(&More));
    let page = Offer { more: true, ..main };
    assert_eq!(actions(page), [Missions, Back]);
    assert!(page.offers(&Missions) && page.offers(&Back));
    // The phone's kit menus have none.
    let kit = Offer {
        kit: true,
        missions: true,
        ..Offer::default()
    };
    assert!(!actions(kit).contains(&Missions) && !kit.offers(&Missions));
}

#[test]
fn missions_not_listed_next_to_survival() {
    let o = Offer {
        survival: true,
        missions: true,
        ..Offer::default()
    };
    assert!(!actions(o).contains(&Missions));
}

#[test]
fn more_page_back_returns_to_classic_board() {
    assert_eq!(region_action(false, 9), None);
    let page = Offer {
        more: true,
        missions: true,
        ..Offer::default()
    };
    assert!(page.offers(&Back));
    // Closing the page lists the board again, with MORE.
    let board = Offer {
        more: false,
        ..page
    };
    assert!(actions(board).contains(&More) && !actions(board).contains(&Back));
}

#[test]
fn more_hidden_without_missions_or_hides_empty_page() {
    // The classic page would hold only BACK, so MORE is not offered.
    let o = Offer {
        survival: true,
        ..Offer::default()
    };
    assert!(!actions(o).contains(&More) && !o.offers(&More));
    // The kit's MORE page always holds statistics and options.
    let kit = Offer {
        kit: true,
        ..Offer::default()
    };
    assert!(actions(kit).contains(&More));
}

#[test]
fn dhc_os_missions_entry_unchanged() {
    // The terminal's Missions entry is its own, not behind MORE.
    let src = include_str!("../../../c2-core/src/dhc/terminal.rs");
    assert!(src.contains("MainItem::Missions"));
}

#[test]
fn patched_board_has_more_where_options_was() {
    let o = Offer {
        survival: true,
        options_is_more: true,
        ..Offer::default()
    };
    // MORE takes OPTIONS's place in the list; Settings is on its page.
    assert_eq!(
        actions(o),
        [Hunt, Survival, Trophy, More, Stats, Credits, Quit]
    );
    assert!(o.offers(&More));
    // Offered even with no mission (the page still holds Settings).
    assert!(Offer {
        options_is_more: true,
        ..Offer::default()
    }
    .offers(&More));
}

#[test]
fn more_page_lists_missions_survival_settings_back() {
    let page = Offer {
        more: true,
        survival: true,
        missions: true,
        options_is_more: true,
        ..Offer::default()
    };
    let labels: Vec<_> = page.entries().iter().map(|e| e.label).collect();
    assert_eq!(labels, ["MISSIONS", "SURVIVAL", "SETTINGS", "BACK"]);
    assert_eq!(actions(page), [Missions, Survival, Options, Back]);
    // Unused slots are not listed, not drawn blank.
    let few = Offer {
        survival: false,
        missions: false,
        ..page
    };
    assert_eq!(actions(few), [Options, Back]);
    // Without the patch the page is the old one: Missions and Back only.
    let plain = Offer {
        options_is_more: false,
        ..page
    };
    assert_eq!(actions(plain), [Missions, Back]);
}

#[test]
fn kit_and_unpatched_boards_keep_options() {
    // The phone's MORE page and the unpatched (`--classic`) board are unchanged.
    let kit = Offer {
        kit: true,
        options_is_more: false,
        ..Offer::default()
    };
    assert_eq!(actions(kit), [Hunt, Trophy, More]);
    assert_eq!(region_action(false, 2), Some(Options));
    assert!(actions(Offer::default()).contains(&Options));
    assert!(!actions(Offer::default()).contains(&More));
}
