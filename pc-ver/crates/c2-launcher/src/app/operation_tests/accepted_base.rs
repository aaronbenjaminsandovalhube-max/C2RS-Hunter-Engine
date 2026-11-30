//! An accepted base game ("Use this game anyway") reaches every step that
//! checks it, for its game folder only.
use super::overlay::{command, instance};
use super::*;

type Action = fn(&mut Launcher);

/// Every launcher action given the recipe's base game to check (VR's tool
/// takes Play's arguments and checks nothing).
const STEPS: [(&str, Action); 6] = [
    ("Play", |app| app.launch_game(false)),
    ("VR", Launcher::play_vr),
    ("Weapon hands", Launcher::weapon_hands),
    ("Windows", Launcher::build_windows),
    ("Android", Launcher::build_android),
    ("3DS", Launcher::build_3ds),
];

/// An instance on a game accepted as `accepted` (its own game if `None`).
fn accepted(t: &crate::publish::tests::Temp, accepted: Option<PathBuf>) -> Launcher {
    // No overlay accepted: neither acceptance covers the other.
    let mut app = instance(t, &t.0.join("new"), &t.0.join("old"));
    let used = app.active_recipe().unwrap().clone();
    let game = accepted.or(used.game).unwrap();
    app.cfg.accepted_bases.insert(used.path, game);
    app
}

fn accepts(args: &[String]) -> bool {
    args.iter().any(|a| a == "--accept-base")
}

#[test]
fn play_and_every_build_take_the_accepted_base() {
    let t = crate::publish::tests::Temp::new();
    let mut app = accepted(&t, None);
    assert!(accepts(&app.game_args(true)), "Play Vanilla");
    let wiiu = app.wiiu_default_installs();
    assert!(wiiu.len() == 1 && accepts(&wiiu[0].2), "{wiiu:?}");
    for (name, step) in STEPS {
        let line = command(&mut app, step);
        assert!(line.contains(" --accept-base"), "{name}: {line}");
        assert!(!line.contains("--accept-overlay"), "{name}: {line}");
    }
}

#[test]
fn another_game_is_not_accepted() {
    let t = crate::publish::tests::Temp::new();
    let mut app = accepted(&t, Some(t.0.join("old-game")));
    assert!(!accepts(&app.game_args(true)), "Play Vanilla");
    assert!(!accepts(&app.wiiu_default_installs()[0].2));
    for (name, step) in STEPS {
        let line = command(&mut app, step);
        assert!(!line.contains("--accept-base"), "{name}: {line}");
    }
}
