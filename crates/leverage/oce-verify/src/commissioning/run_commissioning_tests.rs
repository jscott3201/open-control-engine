use super::*;

#[test]
fn freshness_expiries_count_toward_the_indicator_weighted_run_cap() {
    use super::super::bind_reference::{BoundIndicator, ComparedOutput};
    use super::super::trend_types::TrendInputs;
    // Count only: one log per output plus its expiry, seed allowance,
    // two endpoints and 251 frames = 256. For 128 gated outputs add
    // 65,279 indicator rows and charge twice: 256 * 65,535 + 256 = 2^24.
    // Moving one row from the gate to the frames adds only one ungated read.
    let series = |name: String, n: u32| TrendSeries {
        device: name.clone(),
        name,
        times: (0..n).map(f64::from).collect(),
        values: SeriesValues::Boolean(vec![true; n as usize]),
    };
    let bound = BoundReference {
        compared: (0..129)
            .map(|i| ComparedOutput {
                path: format!("y{i}"),
                value_type: ValueType::Boolean,
                expected: i,
                tolerances: Default::default(),
                indicators: if i < 128 { vec![0] } else { vec![] },
            })
            .collect(),
        indicators: vec![BoundIndicator {
            name: "gate".into(),
            signal: IndicatorSignal::File(0),
        }],
        edits: vec![],
        unverified: vec![],
    };
    let check = |extra: u32| {
        let trends = TrendSources {
            inputs: TrendInputs {
                times: (0..251 + extra).map(f64::from).collect(),
                columns: vec![],
                origin: None,
            },
            expected: (0..129).map(|i| series(format!("y{i}"), 1)).collect(),
            indicators: vec![series("gate".into(), 65_279 - extra)],
            sources: vec![],
            mapping: None,
            unit_columns: vec![],
        };
        let counts = change_of_value_counts(&bound, &trends, 0., 70_000., true);
        check_points(
            &bound,
            &Caps {
                outputs: &counts,
                change_of_value: true,
                envelope: Envelope::Funnel,
                limits: &Default::default(),
                aligned_grid_work: MAX_TOTAL_ALIGNED_GRID_WORK,
            },
            "references[0]",
        )
    };
    check(0).expect("exactly 2^24");
    let error = check(1).expect_err("one over");
    assert_eq!((error.code(), error.path()), ("too-many-points", None));
    assert!(error.detail().contains("16777217"));
}

#[test]
fn a_source_refusal_keeps_the_readers_word_as_its_cause_and_names_the_file() {
    let refused = source_refused(
        "references[0]",
        &SourceError::new(SourceErrorKind::BadCell, "no number").in_file("a.csv"),
    );
    assert_eq!(refused.code(), "source-refused");
    assert_eq!(refused.cause(), Some("bad-cell"));
    assert_eq!(refused.subject(), "a.csv");
    let refused = source_refused(
        "references[0]",
        &SourceError::new(SourceErrorKind::TooManySources, "257"),
    );
    assert_eq!(
        (refused.code(), refused.cause()),
        ("too-many-sources", None)
    );
    assert_eq!(refused.subject(), "references[0]");
    let refused = source_refused(
        "references[0]",
        &SourceError::new(SourceErrorKind::ReferenceOutOfRange, "none"),
    );
    assert_eq!(refused.code(), "reference-out-of-range");
}
