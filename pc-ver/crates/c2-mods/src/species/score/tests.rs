//! R23-R26 (docs/SPECIES-VARIANTS.md §6).

use super::*;

fn id(s: &str) -> VariantId {
    VariantId(format!("anach:{s}.car"))
}

/// Anachronous Aerosteon as the source has it: normal 14 (20 picked),
/// albino 50.
fn aerosteon() -> Vec<VariantScore> {
    vec![
        VariantScore {
            id: id("normal"),
            source: 20.0,
            contexts: vec![20.0],
        },
        VariantScore {
            id: id("albino"),
            source: 50.0,
            contexts: vec![],
        },
    ]
}

fn scores(o: &Outcome) -> Vec<f64> {
    o.variants.iter().map(|v| v.score).collect()
}

fn with(target: f64, policy: Policy) -> Settings {
    Settings {
        target: Some(target),
        policy,
        ..Default::default()
    }
}

#[test]
fn r23_multiplicative_keeps_the_author_ratio() {
    let o = scale(
        20.0,
        &aerosteon(),
        &with(100.0, Policy::Multiplicative),
        Rounding::Half,
    );
    assert_eq!(scores(&o), [100.0, 250.0]);
    assert_eq!(o.variants[0].contexts, [100.0]);
    assert_eq!(o.notice, None);
    assert_eq!(o.variants[1].author_multiplier, Some(2.5));
    assert_eq!(multiplier_text(2.5), "2.5×");
    assert_eq!(multiplier_text(1.0), "1×");
    assert!(o.variants.iter().all(|v| v.origin == Origin::Derived));
}

#[test]
fn context_scores_follow_their_own_variant() {
    // Normal 14 unpicked, 20 when picked; T = 28 doubles both.
    let v = [VariantScore {
        id: id("normal"),
        source: 14.0,
        contexts: vec![20.0],
    }];
    let o = scale(
        14.0,
        &v,
        &with(28.0, Policy::Multiplicative),
        Rounding::Half,
    );
    assert_eq!(
        (o.variants[0].score, o.variants[0].contexts.as_slice()),
        (28.0, &[40.0][..])
    );
}

#[test]
fn r24_fixed_difference() {
    let o = scale(
        20.0,
        &aerosteon(),
        &with(100.0, Policy::FixedDifference),
        Rounding::Half,
    );
    assert_eq!(scores(&o), [100.0, 130.0]);
}

#[test]
fn r25_a_pin_beats_the_policy_until_cleared() {
    let mut s = with(100.0, Policy::Multiplicative);
    s.pins.insert(id("albino"), 75.0);
    let o = scale(20.0, &aerosteon(), &s, Rounding::Half);
    assert_eq!(scores(&o), [100.0, 75.0]);
    assert_eq!(o.variants[1].origin, Origin::Pinned);
    // T changes: the pin stays.
    s.target = Some(40.0);
    let o = scale(20.0, &aerosteon(), &s, Rounding::Half);
    assert_eq!(scores(&o), [40.0, 75.0]);
    // Cleared: back to the policy.
    s.pins.clear();
    let o = scale(20.0, &aerosteon(), &s, Rounding::Half);
    assert_eq!(scores(&o), [40.0, 100.0]);
    // A pin also applies without a species score; the rest stay original.
    let mut only_pin = Settings::default();
    only_pin.pins.insert(id("albino"), 60.0);
    let o = scale(20.0, &aerosteon(), &only_pin, Rounding::Half);
    assert_eq!(scores(&o), [20.0, 60.0]);
    assert_eq!(
        o.variants.iter().map(|v| v.origin).collect::<Vec<_>>(),
        [Origin::Original, Origin::Pinned]
    );
}

#[test]
fn r26_zero_default_falls_back_to_fixed_difference() {
    let v = [
        VariantScore {
            id: id("a"),
            source: 0.0,
            contexts: vec![],
        },
        VariantScore {
            id: id("b"),
            source: 10.0,
            contexts: vec![],
        },
    ];
    let o = scale(
        0.0,
        &v,
        &with(30.0, Policy::Multiplicative),
        Rounding::Whole,
    );
    assert_eq!(
        (o.policy, o.notice),
        (Policy::FixedDifference, Some(Notice::DefaultScoreZero))
    );
    assert_eq!(scores(&o), [30.0, 40.0]);
    assert_eq!(o.variants[1].author_multiplier, None);
}

#[test]
fn r26_an_unscored_variant_stays_zero_under_multiplicative() {
    let v = [
        VariantScore {
            id: id("a"),
            source: 20.0,
            contexts: vec![],
        },
        VariantScore {
            id: id("b"),
            source: 0.0,
            contexts: vec![10.0],
        },
    ];
    let o = scale(
        20.0,
        &v,
        &with(40.0, Policy::Multiplicative),
        Rounding::Whole,
    );
    assert_eq!(scores(&o), [40.0, 0.0]);
    // Its context score takes the species' factor (×2).
    assert_eq!(o.variants[1].contexts, [20.0]);
    // Fixed difference: T − S_d, clamped at 0 (no penalties in the source).
    let o = scale(
        20.0,
        &v,
        &with(10.0, Policy::FixedDifference),
        Rounding::Whole,
    );
    assert_eq!(scores(&o), [10.0, 0.0]);
}

#[test]
fn r26_signs_are_kept_when_the_source_has_penalties() {
    let v = [
        VariantScore {
            id: id("a"),
            source: 10.0,
            contexts: vec![],
        },
        VariantScore {
            id: id("penalty"),
            source: -5.0,
            contexts: vec![],
        },
    ];
    // Fixed difference to T = 2 gives −13: kept, no clamp.
    let o = scale(
        10.0,
        &v,
        &with(2.0, Policy::FixedDifference),
        Rounding::Whole,
    );
    assert_eq!(scores(&o), [2.0, -13.0]);
    // Negative T: multiplicative falls back.
    let o = scale(
        10.0,
        &v,
        &with(-4.0, Policy::Multiplicative),
        Rounding::Whole,
    );
    assert_eq!(
        (o.policy, o.notice),
        (Policy::FixedDifference, Some(Notice::NegativeScore))
    );
    // Negative S_d too.
    let o = scale(
        -5.0,
        &v,
        &with(4.0, Policy::Multiplicative),
        Rounding::Whole,
    );
    assert_eq!(o.notice, Some(Notice::NegativeScore));
}

#[test]
fn r26_rounding_per_engine_and_no_drift() {
    let v = [
        VariantScore {
            id: id("a"),
            source: 3.0,
            contexts: vec![],
        },
        VariantScore {
            id: id("b"),
            source: 7.0,
            contexts: vec![],
        },
    ];
    // 7 × 10/3 = 23.33…: 23.5 in dialect games, 23 in original-engine ones.
    let half = scale(3.0, &v, &with(10.0, Policy::Multiplicative), Rounding::Half);
    let whole = scale(
        3.0,
        &v,
        &with(10.0, Policy::Multiplicative),
        Rounding::Whole,
    );
    assert_eq!(scores(&half), [10.0, 23.5]);
    assert_eq!(scores(&whole), [10.0, 23.0]);
    // N edits, ending back at T = 10: the same as one edit (computed from
    // source values each time).
    let mut last = Vec::new();
    for t in [11.0, 13.0, 17.0, 9.0, 10.0] {
        last = scores(&scale(
            3.0,
            &v,
            &with(t, Policy::Multiplicative),
            Rounding::Half,
        ));
    }
    assert_eq!(last, scores(&half));
    // No target: the source's scores, unrounded and untouched.
    let o = scale(3.0, &v, &Settings::default(), Rounding::Whole);
    assert_eq!(scores(&o), [3.0, 7.0]);
    assert!(o.variants.iter().all(|v| v.origin == Origin::Original));
}
