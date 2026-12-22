//! The recipe page's checks, on synthetic games and recipes.
use super::*;

mod overlay;

fn settle(p: &mut Page) {
    let mut handle = crate::jobs::Handle::default();
    for _ in 0..500 {
        p.dispatch(&mut handle);
        if let Some(result) = handle.poll() {
            match result {
                Ok(crate::jobs::Completion::Recipe(messages)) => p.apply(messages),
                _ => panic!("unexpected recipe worker result"),
            }
        }
        if !p.working() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("checks never finished");
}

#[test]
fn apk_recipe_finds_its_own_base_and_rejects_a_wrong_selected_game() {
    let dir = std::env::temp_dir().join(format!("c2rs-apk-recipe-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("bases")).unwrap_or_else(|e| panic!("{e}"));
    let correct = dir.join("converted");
    std::fs::create_dir_all(correct.join("HUNTDAT")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        correct.join(c2_mods::mobile_base::SOURCE_APK),
        "sha256:synthetic",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        dir.join("bases/phone.toml"),
        "[base]\nid = 'phone'\napk = 'sha256:synthetic'\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let path = dir.join("phone.toml");
    std::fs::write(&path, "[recipe]\nid = 'phone'\nbase = 'phone'\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let wrong = dir.join("wrong");
    let mut p =
        Page::open(&path, None, vec![wrong.clone()], vec![]).unwrap_or_else(|e| panic!("{e}"));
    settle(&mut p);
    assert!(!p.ready());
    p.candidates.push(correct.clone());
    p.check_base(vec![wrong.clone()]);
    settle(&mut p);
    assert_eq!(p.game, Some(correct));
    assert!(p.ready());
    p.game = Some(wrong.clone());
    p.check_base(vec![wrong.clone()]);
    settle(&mut p);
    assert_eq!(p.game, Some(wrong.clone()));
    assert!(
        !p.ready(),
        "an explicit wrong selection must not silently switch"
    );
    assert_eq!(
        p.base_problems(),
        [BaseProblem::NoGame(Some(wrong.clone()))]
    );
    // A game built from something else is another game, never accepted.
    std::fs::create_dir_all(wrong.join("HUNTDAT")).unwrap_or_else(|e| panic!("{e}"));
    p.check_base(Vec::new());
    settle(&mut p);
    p.accept_base = true;
    assert_eq!(p.base_problems(), [BaseProblem::Differs]);
    assert!(!p.ready());
    std::fs::remove_dir_all(dir).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn standalone_base_found_past_the_game_tabs() {
    let dir = std::env::temp_dir().join(format!("c2rs-recipe-base-{}", std::process::id()));
    let game = |name: &str, data: &[u8]| {
        let h = dir.join(name).join("HUNTDAT");
        std::fs::create_dir_all(&h).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(h.join("X.CAR"), data).unwrap_or_else(|e| panic!("{e}"));
        dir.join(name)
    };
    let (vanilla, other, standalone) = (
        game("vanilla", b"c2"),
        game("other", b"zz"),
        game("standalone", b"sa"),
    );
    std::fs::create_dir_all(dir.join("recipes/bases")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        dir.join("recipes/bases/sa.toml"),
        format!(
            "[base]\nid = \"sa\"\n\n[files]\n\"HUNTDAT/X.CAR\" = \"{}\"\n",
            recipe::sha256(b"sa")
        ),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let path = dir.join("recipes/sa.toml");
    std::fs::write(
        &path,
        "[recipe]\nid = \"sa\"\nname = \"SA\"\nbase = \"sa\"\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut p = Page::open(
        &path,
        None,
        vec![vanilla],
        vec![other.clone(), standalone.clone()],
    )
    .unwrap_or_else(|e| panic!("{e}"));
    settle(&mut p);
    let (got, status) = (p.game.clone(), p.base_status.clone());
    // With no game lent at all, it is still found.
    let mut q = Page::open(&path, None, Vec::new(), vec![other, standalone.clone()])
        .unwrap_or_else(|e| panic!("{e}"));
    settle(&mut q);
    let (lone, lone_ready) = (q.game.clone(), q.ready());
    std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lone, Some(standalone.clone()));
    assert!(lone_ready);
    assert_eq!(got, Some(standalone));
    assert!(matches!(status, Status::Ok(_)), "{status:?}");
}

/// Owner's report 2026-11-05: an instance made for one game played
/// another (the launcher's game, switched since). The game it is
/// checked against is kept as its own, and a game that isn't its base
/// stops it until the player says to use it anyway.
#[test]
fn a_wrong_base_is_not_played_silently_and_the_game_is_kept() {
    let dir = std::env::temp_dir().join(format!("c2rs-recipe-guard-{}", std::process::id()));
    let h = dir.join("other/HUNTDAT");
    std::fs::create_dir_all(&h).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(h.join("X.CAR"), b"zz").unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(dir.join("bases")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        dir.join("bases/sa.toml"),
        format!(
            "[base]\nid = \"sa\"\n\n[files]\n\"HUNTDAT/X.CAR\" = \"{}\"\n",
            recipe::sha256(b"sa")
        ),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let path = dir.join("sa.toml");
    std::fs::write(&path, "[recipe]\nid = \"sa\"\nbase = \"sa\"\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let mut p = Page::open(&path, None, vec![dir.join("other")], Vec::new())
        .unwrap_or_else(|e| panic!("{e}"));
    settle(&mut p);
    let differs = p.base_differs();
    let blocked = !p.ready();
    p.accept_base = true;
    let accepted = p.ready();
    let kept = p.to_use().game;
    std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert!(differs && blocked, "a different game must not be ready");
    assert!(accepted, "the player can use another version on purpose");
    assert_eq!(kept, Some(dir.join("other")));
}

/// The player's "anyway" is kept for that game folder only, and a
/// missing hash list blocks the game until the player says "Use anyway".
#[test]
fn an_accepted_game_stays_accepted_and_a_missing_list_blocks() {
    let dir = std::env::temp_dir().join(format!("c2rs-recipe-kept-{}", std::process::id()));
    let h = dir.join("other/HUNTDAT");
    std::fs::create_dir_all(&h).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(h.join("X.CAR"), b"zz").unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(dir.join("bases")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        dir.join("bases/sa.toml"),
        format!(
            "[base]\nid = \"sa\"\n\n[files]\n\"HUNTDAT/X.CAR\" = \"{}\"\n",
            recipe::sha256(b"sa")
        ),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let path = dir.join("sa.toml");
    std::fs::write(&path, "[recipe]\nid = \"sa\"\nbase = \"sa\"\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let other = dir.join("other");
    let open = |accepted: Option<PathBuf>| {
        let mut p = Page::open(&path, None, vec![other.clone()], Vec::new())
            .unwrap_or_else(|e| panic!("{e}"));
        p.set_accepted(accepted);
        settle(&mut p);
        p
    };
    let kept = open(Some(other.clone()));
    let (kept_ready, kept_game) = (kept.ready(), kept.base_accepted_game());
    let elsewhere = open(Some(dir.join("elsewhere"))).ready();
    std::fs::remove_file(dir.join("bases/sa.toml")).unwrap_or_else(|e| panic!("{e}"));
    let mut gone = open(None);
    let (blocked, unusable, problems) = (gone.ready(), gone.list_unusable(), gone.base_problems());
    gone.accept_base = true;
    let (gone_ready, gone_differs) = (gone.ready(), gone.base_differs());
    let (accepted_problems, accepted_game) = (gone.base_problems(), gone.base_accepted_game());
    let gone_status = gone.base_status.clone();
    std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        kept_ready,
        "the folder accepted before plays without asking"
    );
    assert_eq!(kept_game, Some(other));
    assert!(!elsewhere, "another folder is checked afresh");
    assert!(!blocked && unusable, "no hash list: not played unasked");
    assert!(matches!(problems.last(), Some(BaseProblem::Unchecked(_))));
    assert!(gone_ready && !gone_differs, "Use anyway continues");
    assert!(accepted_problems.is_empty());
    assert_eq!(
        accepted_game,
        Some(dir.join("other")),
        "kept for that folder"
    );
    assert!(matches!(gone_status, Status::Bad(_)), "{gone_status:?}");
}

/// The hash list describes the base game: an overlay copied over it (the
/// first folder is the game) neither fails the check nor passes it.
#[test]
fn the_base_is_checked_without_its_overlays() {
    let dir = std::env::temp_dir().join(format!("c2rs-recipe-overlay-{}", std::process::id()));
    let game = |name: &str, data: &[u8]| {
        let h = dir.join(name).join("HUNTDAT");
        std::fs::create_dir_all(&h).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(h.join("X.CAR"), data).unwrap_or_else(|e| panic!("{e}"));
        dir.join(name)
    };
    let (base, other, changes) = (
        game("base", b"sa"),
        game("other", b"zz"),
        game("changes", b"changed"),
    );
    let repairs = game("repairs", b"sa");
    std::fs::create_dir_all(dir.join("bases")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        dir.join("bases/sa.toml"),
        format!(
            "[base]\nid = \"sa\"\n\n[files]\n\"HUNTDAT/X.CAR\" = \"{}\"\n",
            recipe::sha256(b"sa")
        ),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let path = dir.join("sa.toml");
    std::fs::write(&path, "[recipe]\nid = \"sa\"\nbase = \"sa\"\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let status = |dirs: Vec<PathBuf>| {
        let mut p = Page::open(&path, None, dirs, Vec::new()).unwrap_or_else(|e| panic!("{e}"));
        settle(&mut p);
        p.base_status.clone()
    };
    let right = status(vec![base, changes]);
    let wrong = status(vec![other, repairs]);
    std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(right, Status::Ok(_)), "{right:?}");
    assert!(matches!(wrong, Status::Differs(_)), "{wrong:?}");
}

#[test]
fn entries_found_in_a_downloads_folder() {
    let dir = std::env::temp_dir().join(format!("c2rs-recipe-page-{}", std::process::id()));
    let huntdat = dir.join("downloads").join("Some Mod").join("HUNTDAT");
    std::fs::create_dir_all(&huntdat).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(huntdat.join("X.CAR"), b"abc").unwrap_or_else(|e| panic!("{e}"));
    let r = format!(
        "[recipe]\nid = \"t\"\nname = \"T\"\n\n[[mods]]\nid = \"some-mod\"\n\n\
             [mods.files]\n\"HUNTDAT/X.CAR\" = \"{}\"\n",
        recipe::sha256(b"abc")
    );
    let path = dir.join("t.toml");
    std::fs::write(&path, r).unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(dir.join("game/HUNTDAT")).unwrap_or_else(|e| panic!("{e}"));
    let mut p = Page::open(&path, None, vec![dir.join("game")], Vec::new())
        .unwrap_or_else(|e| panic!("{e}"));
    settle(&mut p);
    assert!(!p.ready());
    p.scan(vec![dir.join("downloads")]);
    settle(&mut p);
    let used = p.to_use();
    std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    assert!(p.ready(), "{:?}", p.rows[0].status);
    assert_eq!(
        used.folders.get("some-mod").and_then(|f| f.file_name()),
        Some(std::ffi::OsStr::new("Some Mod"))
    );
}

#[test]
fn a_search_hit_replaces_a_remembered_folder_still_being_checked() {
    let dir = std::env::temp_dir().join(format!("c2rs-recipe-replace-{}", std::process::id()));
    let stale = dir.join("stale");
    let hit = dir.join("downloads").join("Some Mod");
    std::fs::create_dir_all(&stale).unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(&hit).unwrap_or_else(|e| panic!("{e}"));
    let r = "[recipe]\nid = \"t\"\nname = \"T\"\n\n[[mods]]\nid = \"some-mod\"\n[mods.files]\n\"HUNTDAT/X.CAR\" = \"sha256:00\"\n";
    let path = dir.join("t.toml");
    std::fs::write(&path, r).unwrap_or_else(|e| panic!("{e}"));
    let mut p = Page::open(&path, None, Vec::new(), Vec::new()).unwrap_or_else(|e| panic!("{e}"));
    // The remembered folder's check is in flight (its result not yet back).
    p.rows[0].folder = Some(stale.clone());
    p.check_row(0, stale.clone());
    p.rows[0].remembered = true;
    p.requests.clear();
    assert_eq!(p.rows[0].status, Status::Checking);
    let found = c2_mods::recipe::Located {
        id: "some-mod".into(),
        url: String::new(),
        root: Some(hit.clone()),
        ..Default::default()
    };
    p.apply(vec![Msg::Row(0, hit.clone(), found)]);
    assert_eq!(p.rows[0].folder.as_ref(), Some(&hit));
    assert!(matches!(p.rows[0].status, Status::Ok(_)));
    // The stale check's late result does not undo the hit.
    let missing = c2_mods::recipe::Located {
        id: "some-mod".into(),
        url: String::new(),
        ..Default::default()
    };
    p.apply(vec![Msg::Row(0, stale, missing)]);
    assert_eq!(p.rows[0].folder.as_ref(), Some(&hit));
    assert!(matches!(p.rows[0].status, Status::Ok(_)));
    std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
}

mod job_tests {
    use super::*;

    /// A check that never finished says nothing about the game, so it
    /// can't be accepted as another version of it.
    #[test]
    fn a_failed_check_is_not_another_game() {
        let temp = crate::publish::tests::Temp::new();
        let game = temp.0.join("game");
        std::fs::create_dir_all(game.join("HUNTDAT")).unwrap();
        std::fs::create_dir_all(temp.0.join("bases")).unwrap();
        std::fs::write(
            temp.0.join("bases/sa.toml"),
            "[base]\nid = 'sa'\n\n[files]\n'HUNTDAT/X.CAR' = 'sha256:0'\n",
        )
        .unwrap();
        let path = temp.0.join("recipe.toml");
        std::fs::write(&path, "[recipe]\nid = 'test'\nbase = 'sa'\n").unwrap();
        let mut p = Page::open(&path, None, vec![game], vec![]).unwrap();
        assert!(p.working());
        p.failed("worker stopped");
        p.accept_base = true;
        assert!(!p.base_differs() && !p.ready());
        assert_eq!(
            p.base_problems(),
            [BaseProblem::Unchecked("worker stopped".into())]
        );
    }

    #[test]
    fn recipe_checks_share_the_handle_and_failure_can_be_retried() {
        let temp = crate::publish::tests::Temp::new();
        let path = temp.0.join("recipe.toml");
        std::fs::write(&path, "[recipe]\nid = 'test'\n").unwrap();
        let mut p = Page::open(&path, None, vec![], vec![]).unwrap();
        p.scan(vec![temp.0.clone()]);
        // Use a real row check so an otherwise empty recipe has worker work.
        p.rows.push(Row {
            kind: "mod",
            entry: RecipeMod {
                id: "missing".into(),
                ..Default::default()
            },
            game: false,
            folder: None,
            status: Status::Unset,
            remembered: false,
            differs: None,
            difference: None,
            accept: false,
        });
        p.check_row(0, temp.0.join("missing"));
        let mut handle = crate::jobs::Handle::default();
        p.dispatch(&mut handle);
        assert!(handle.start("replace page", vec![]).is_err());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while handle.result().is_none() {
            assert!(std::time::Instant::now() < until);
            std::thread::yield_now();
        }
        assert!(handle.busy(), "undelivered recipe results protect the page");
        match handle.poll() {
            Some(Ok(crate::jobs::Completion::Recipe(messages))) => p.apply(messages),
            _ => panic!("expected recipe checks"),
        }
        assert!(!p.working());
        assert!(matches!(p.rows[0].status, Status::Bad(_)));
        p.check_row(0, temp.0.join("missing"));
        p.failed("worker stopped");
        assert!(!p.working());
        assert!(p.requests.is_empty());
        p.check_row(0, temp.0.join("retry"));
        assert!(p.working());
    }
}

/// The download pages open one at a time, in the recipe's order, skipping
/// entries with no web page.
#[test]
fn download_pages_open_one_at_a_time_in_order() {
    let row = |id: &str, url: &str| Row {
        kind: "mod",
        entry: RecipeMod {
            id: id.into(),
            url: url.into(),
            ..Default::default()
        },
        game: false,
        folder: None,
        status: Status::Unset,
        remembered: false,
        differs: None,
        difference: None,
        accept: false,
    };
    let rows = [
        row("own", "none: made from the player's APK"),
        row("b", "https://example.com/b"),
        row("c", "https://example.com/c"),
    ];
    let missing: Vec<&Row> = rows.iter().collect();
    let mut opened = BTreeSet::new();
    assert_eq!(next_link(&missing, &opened), Some("https://example.com/b"));
    opened.insert("https://example.com/b".to_string());
    assert_eq!(next_link(&missing, &opened), Some("https://example.com/c"));
    opened.insert("https://example.com/c".to_string());
    assert_eq!(next_link(&missing, &opened), None);
}
