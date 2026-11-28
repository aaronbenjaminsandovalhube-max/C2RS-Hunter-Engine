use super::*;

fn parsed(text: &str) -> Script {
    Script::parse(text).unwrap_or_else(|e| panic!("{text:?}: {e}"))
}

#[test]
fn each_command_runs_after_the_previous_ones_frames() {
    let s = parsed(
        "# a comment\n\
         wait 10   # frames 0-9\n\
         hold up+R 3\n\
         \n\
         press a\n\
         shot hunt_ready\n\
         cam 100 200.5 -1 0.25\n\
         tap 0 239\n\
         quit\n",
    );
    let none: (&[Button], &[Button]) = (&[], &[]);
    assert_eq!(s.keys(9), none);
    let held = [Button::Up, Button::R];
    // Pressed on the first frame only, held for the three.
    assert_eq!(s.keys(10), (&held[..], &held[..]));
    assert_eq!(s.keys(12), (&held[..], none.1));
    assert_eq!(s.keys(13), (&[Button::A][..], &[Button::A][..]));
    assert_eq!(s.keys(14), none);
    assert_eq!((s.shot(15), s.shot(16)), (Some("hunt_ready"), None));
    assert_eq!(s.cam(16), Some([100.0, 200.5, -1.0, 0.25]));
    assert_eq!((s.tap(17), s.tap(18)), (Some((0.0, 239.0)), None));
    assert!(!s.done(18));
    assert!(s.done(19) && s.done(500));
}

#[test]
fn bench_commands_keep_their_defaults() {
    let s = parsed("animals 60\nanimals 60 12\nprof 60-near\nbench\nbench 20,40 30\n");
    assert_eq!(s.bench(0), Some(&Cmd::Animals(60, None)));
    assert_eq!(s.bench(1), Some(&Cmd::Animals(60, Some(12.0))));
    assert_eq!(s.bench(2), Some(&Cmd::Prof("60-near".to_string())));
    assert_eq!(s.bench(3), Some(&Cmd::Herd(vec![20, 40, 60], 60)));
    assert_eq!(s.bench(4), Some(&Cmd::Herd(vec![20, 40], 30)));
}

/// Each of these once ran as something else: skipped, one frame long, at the
/// screen's corner, or with no key held.
#[test]
fn a_bad_line_refuses_the_whole_script() {
    for (bad, says) in [
        ("pres a", "unknown command 'pres'"),
        ("WAIT 5", "unknown command 'WAIT'"),
        ("wait", "wrong number of arguments"),
        ("wait ten", "'ten' is not a number of frames"),
        ("wait 0", "number of frames"),
        ("wait -1", "number of frames"),
        ("wait 5 5", "wrong number of arguments"),
        ("hold up", "wrong number of arguments"),
        ("hold up+q 10", "unknown key 'q'"),
        ("hold up+ 10", "unknown key ''"),
        ("press", "wrong number of arguments"),
        ("press a b", "wrong number of arguments"),
        ("shot", "wrong number of arguments"),
        ("shot ../../boot", "letters, digits"),
        ("cam 1 2 3", "wrong number of arguments"),
        ("cam 1 2 x 4", "'x' is not a number"),
        ("cam 1 2 inf 4", "not a number"),
        ("cam 1 2 3 4 5", "wrong number of arguments"),
        ("tap 10", "wrong number of arguments"),
        ("tap ten 10", "not a number"),
        ("tap 320 10", "off the bottom screen"),
        ("tap 10 -1", "off the bottom screen"),
        ("animals", "wrong number of arguments"),
        ("animals many", "not a number of animals"),
        ("animals 60 0", "distance in cells"),
        ("prof a b", "wrong number of arguments"),
        ("bench 20,x", "not a number of animals"),
        ("bench 20,", "not a number of animals"),
        ("bench 20 0", "number of seconds"),
        ("bench 20 30 5", "wrong number of arguments"),
        ("quit now", "wrong number of arguments"),
    ] {
        let text = format!("wait 1\n{bad}\nquit\n");
        let Err(e) = Script::parse(&text) else {
            panic!("{bad:?} was accepted");
        };
        assert_eq!(e.line, 2, "{bad}");
        assert!(e.message.contains(says), "{bad}: {e}");
    }
}

#[test]
fn empty_and_endless_scripts_are_refused() {
    for text in ["", "# nothing\n\n"] {
        assert!(matches!(Script::parse(text), Err(Error { line: 0, .. })));
    }
    let long = format!("wait {}\nwait 2\n", u32::MAX);
    assert!(matches!(Script::parse(&long), Err(Error { line: 2, .. })));
}
