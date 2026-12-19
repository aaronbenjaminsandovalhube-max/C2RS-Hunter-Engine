//! An accepted pinned overlay reaches every step that uses it, for its
//! folder only.
use super::*;

/// A launcher on an instance whose pinned overlay `me` is in `folder`,
/// accepted for `accepted`, with stand-in tools that cannot run.
pub(super) fn instance(
    t: &crate::publish::tests::Temp,
    folder: &Path,
    accepted: &Path,
) -> Launcher {
    let dir = |name: &str| {
        let d = t.0.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d
    };
    let game = dir("game");
    std::fs::create_dir_all(game.join("HUNTDAT")).unwrap();
    let path = t.0.join("r.toml");
    std::fs::write(
        &path,
        "[recipe]\nid = 'r'\n\n[[overlays]]\nid = 'me'\n\n[overlays.files]\n'HUNTDAT/X.CAR' = 'sha256:00'\n",
    )
    .unwrap();
    // Empty files, not executable: a step fails as it starts, its command
    // already in the job's log.
    let tools = dir("tools");
    for name in [
        "c2-pc",
        "c2-vr",
        "c2-vr.exe",
        "c2-cook",
        "c2-cook.exe",
        "c2-3ds.3dsx",
    ] {
        std::fs::write(tools.join(name), b"").unwrap();
    }
    // Enough of a Windows x64 program and of an APK to be taken.
    let mut exe = vec![0u8; 64];
    exe[..2].copy_from_slice(b"MZ");
    exe[60] = 64;
    exe.extend_from_slice(b"PE\0\0\x64\x86");
    std::fs::write(tools.join("c2-pc.exe"), exe).unwrap();
    std::fs::write(tools.join(crate::android::APK), b"PK\x03\x04").unwrap();
    let mut app = launcher();
    app.cfg.tools = Some(tools);
    app.cfg.windows_out = Some(dir("windows"));
    app.cfg.android_out = Some(dir("android"));
    app.cfg.three_ds.out = Some(dir("sd"));
    app.cfg.three_ds.vanilla_pack = false;
    app.cfg.three_ds.addons_pack = true;
    app.cfg.wiiu.addons = true;
    let used = RecipeUse {
        path: path.clone(),
        game: Some(game),
        folders: [("me".to_string(), folder.to_path_buf())].into(),
        on: true,
        ..Default::default()
    };
    app.cfg.recipe = Some(used);
    app.cfg
        .keep_accepted_overlays(&path, [("me".to_string(), accepted.to_path_buf())].into());
    app
}

fn accepts(args: &[String]) -> bool {
    args.windows(2).any(|a| a == ["--accept-overlay", "me"])
}

/// The first command a step ran.
pub(super) fn command(app: &mut Launcher, build: fn(&mut Launcher)) -> String {
    // The last step's job is dropped: Play's stays pending until polled, and
    // a line must come from this step.
    app.job = Default::default();
    build(app);
    app.settle_probe();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.job.result().is_none() {
        assert!(
            std::time::Instant::now() < until,
            "{:?}",
            app.ui.note.as_ref().map(|(n, _)| n)
        );
        std::thread::yield_now();
    }
    app.job
        .current()
        .and_then(|j| j.lines().into_iter().find(|l| l.starts_with("> ")))
        .unwrap_or_else(|| panic!("{:?}", app.ui.note.as_ref().map(|(n, _)| n)))
}

#[test]
fn play_and_every_build_take_the_accepted_overlay() {
    let t = crate::publish::tests::Temp::new();
    let me = t.0.join("me");
    let mut app = instance(&t, &me, &me);
    assert!(accepts(&app.play_args()));
    assert!(accepts(&app.game_args(true)), "Play Vanilla");
    // Only the overlay was accepted.
    assert!(!app.play_args().iter().any(|a| a == "--accept-base"));
    let wiiu = app.wiiu_default_installs();
    assert!(wiiu.len() == 1 && accepts(&wiiu[0].2), "{wiiu:?}");
    for (name, build) in [
        ("Windows", Launcher::build_windows as fn(&mut Launcher)),
        ("Android", Launcher::build_android),
        ("3DS", Launcher::build_3ds),
    ] {
        let line = command(&mut app, build);
        assert!(line.contains("--accept-overlay me"), "{name}: {line}");
    }
}

/// Play in VR runs `c2-vr` with what it needs to load the pinned overlays:
/// the game, the recipe, each entry's folder and the choices accepted. The
/// settings' overlay is no part of a pinned recipe.
#[test]
fn play_in_vr_passes_the_pinned_overlays_folder_and_choice() {
    let t = crate::publish::tests::Temp::new();
    let me = t.0.join("me");
    let mut app = instance(&t, &me, &me);
    app.cfg.overlays = vec![t.0.join("settings-overlay")];
    let used = app.active_recipe().unwrap().clone();
    let game = used.game.clone().unwrap();
    app.cfg
        .accepted_bases
        .insert(used.path.clone(), game.clone());
    let args = app.play_args();
    let want = [
        "play".to_string(),
        game.display().to_string(),
        "--recipe".into(),
        used.path.display().to_string(),
        "--mods".into(),
        format!("me={}", me.display()),
        "--accept-base".into(),
        "--accept-overlay".into(),
        "me".into(),
    ];
    assert_eq!(args[..want.len()], want, "{args:?}");
    assert!(!args.iter().any(|a| a == "--overlay"), "{args:?}");
    let line = command(&mut app, Launcher::play_vr);
    assert!(line.contains("c2-vr"), "{line}");
    assert!(line.ends_with(&args.join(" ")), "{line}");
}

#[test]
fn another_folder_is_not_accepted() {
    let t = crate::publish::tests::Temp::new();
    let mut app = instance(&t, &t.0.join("new"), &t.0.join("old"));
    assert!(!accepts(&app.play_args()));
    assert!(!accepts(&app.wiiu_default_installs()[0].2));
    let line = command(&mut app, Launcher::build_windows);
    assert!(!line.contains("--accept-overlay"), "{line}");
}

#[test]
fn the_acceptance_is_saved_per_instance_and_cleared() {
    let t = crate::publish::tests::Temp::new();
    let me = t.0.join("me");
    let mut app = instance(&t, &me, &me);
    let used = app.active_recipe().unwrap().clone();
    let saved = toml::to_string_pretty(&app.cfg).unwrap();
    let back: Config = toml::from_str(&saved).unwrap();
    assert_eq!(back, app.cfg);
    // Another instance on the same folder was never asked.
    let other = RecipeUse {
        path: t.0.join("other.toml"),
        ..used.clone()
    };
    assert!(app.cfg.accept_overlay_args(&other).is_empty());
    // The page used with nothing accepted (the folder matches now).
    app.cfg
        .keep_accepted_overlays(&used.path, Default::default());
    assert!(app.cfg.accepted_overlays.is_empty());
    assert!(!accepts(&app.play_args()));
}
