use super::*;

fn result(outcome: Outcome, verdict: Verdict) -> TestResult {
    TestResult {
        test: "pc-workspace".into(),
        definition_sha256: "0".repeat(64),
        platform: Platform::PcLinux,
        target: Target::Host,
        outcome,
        verdict,
        reason: None,
        started_utc: "20261128T000000Z".into(),
        seconds: 1.5,
        retried: None,
        build: Build::default(),
        content_sha256: None,
        seed: None,
        resolution: None,
        renderer: None,
        tool_versions: BTreeMap::new(),
        settings: BTreeMap::new(),
        artifacts: Vec::new(),
    }
}

fn session(results: Vec<TestResult>) -> Session {
    Session {
        schema: SCHEMA,
        id: "s1".into(),
        started_utc: "20261128T000000Z".into(),
        finished_utc: None,
        running: None,
        label: None,
        source: None,
        environment: Environment::default(),
        results,
    }
}

#[test]
fn a_session_round_trips() {
    let mut r = result(Outcome::Completed, Verdict::Pass);
    r.artifacts.push(Artifact {
        kind: ArtifactKind::Screenshot,
        path: "shots/a.png".into(),
        sha256: "1".repeat(64),
    });
    let s = session(vec![r]);
    let text = serde_json::to_string(&s).unwrap();
    assert_eq!(Session::parse("session.json", &text).unwrap(), s);
}

#[test]
fn only_a_completed_run_can_pass() {
    use Outcome::*;
    for o in [Crashed, TimedOut, Cancelled, Blocked, InfrastructureError] {
        for v in [
            Verdict::Pass,
            Verdict::Warn,
            Verdict::NeedsReview,
            Verdict::NotCompared,
        ] {
            assert!(result(o, v).validate().is_err(), "{o:?} {v:?}");
        }
        // A run that did not complete can still be a failure.
        assert!(result(o, Verdict::Fail).validate().is_ok(), "{o:?}");
    }
}

#[test]
fn skips_and_manual_verdicts_say_why() {
    for v in [
        Verdict::Skipped,
        Verdict::Unsupported,
        Verdict::HardwareOnly,
        Verdict::ManualPass,
        Verdict::ManualFail,
    ] {
        let mut r = result(Outcome::Blocked, v);
        assert!(r.validate().is_err(), "{v:?}");
        r.reason = Some("  ".into());
        assert!(r.validate().is_err(), "{v:?}");
        r.reason = Some("no game files".into());
        assert!(r.validate().is_ok(), "{v:?}");
    }
}

#[test]
fn an_emulator_result_cannot_claim_hardware() {
    let mut r = result(Outcome::Completed, Verdict::Pass);
    r.platform = Platform::Azahar;
    r.target = Target::Hardware;
    assert!(r.validate().unwrap_err().contains("Emulator"));
    r.target = Target::Emulator;
    assert!(r.validate().is_ok());
}

#[test]
fn artifacts_stay_inside_the_session() {
    for path in [
        "",
        "/etc/passwd",
        "../x",
        "a/../../x",
        "C:/x",
        "a\\b",
        "a//b",
    ] {
        let mut r = result(Outcome::Completed, Verdict::Pass);
        r.artifacts.push(Artifact {
            kind: ArtifactKind::Log,
            path: path.into(),
            sha256: String::new(),
        });
        assert!(r.validate().is_err(), "{path:?}");
    }
}

#[test]
fn other_versions_unknown_keys_and_broken_rules_are_refused() {
    let good = serde_json::to_value(session(Vec::new())).unwrap();
    let refused = |v: &serde_json::Value| {
        Session::parse("s.json", &v.to_string())
            .unwrap_err()
            .to_string()
    };
    let mut v = good.clone();
    v["schema"] = 2.into();
    v.as_object_mut().unwrap().remove("environment");
    assert!(refused(&v).contains("schema 2"));
    let mut v = good.clone();
    v["surprise"] = true.into();
    assert!(refused(&v).contains("surprise"));
    let mut v = good.clone();
    v["results"] = serde_json::to_value(vec![result(Outcome::Crashed, Verdict::Pass)]).unwrap();
    assert!(refused(&v).contains("pc-workspace"));
}
