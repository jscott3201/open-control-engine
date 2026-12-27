use oce_api::OcError;
use oce_replay::{EngineRefusal, ReplayError, ReplayOptions, SourceError, TimeBase};

use super::*;
use crate::refused_replay::replay;

/// Every `EngineRefusal`, in declaration (tag) order. `oce-cli`'s `public_errors_and_reports` test
/// holds that `engine_refusal_class` and `ENGINE_REFUSAL_CLASSES` name every class, so a new one
/// fails there until it is in both, and here until it is in this list.
const EVERY_REFUSAL: [EngineRefusal; 11] = [
    EngineRefusal::InputType,
    EngineRefusal::InputNonFinite,
    EngineRefusal::InputDomain,
    EngineRefusal::NonFiniteTime,
    EngineRefusal::TimeOutOfRange,
    EngineRefusal::TimeRegression,
    EngineRefusal::NonFiniteTimeStep,
    EngineRefusal::ModelTimeUnrepresentable,
    EngineRefusal::Run,
    EngineRefusal::Numeric,
    EngineRefusal::WarningStorage,
];

#[test]
fn every_engine_refusal_has_its_class_in_tag_order() {
    assert_eq!(ENGINE_REFUSAL_CLASSES.len(), EVERY_REFUSAL.len());
    for (index, refusal) in EVERY_REFUSAL.into_iter().enumerate() {
        assert_eq!(usize::from(refusal.tag()), index);
        assert_eq!(engine_refusal_class(refusal), ENGINE_REFUSAL_CLASSES[index]);
    }
    assert_eq!(
        engine_refusal_class(EngineRefusal::InputDomain),
        "input-domain"
    );
    assert_eq!(engine_refusal_class(EngineRefusal::Run), "run");
}

#[test]
fn each_replay_error_has_the_cause_the_table_names() {
    let rows = [[1.0, 1.0]; 3];
    // At 1e17 s one unit in the last place is 16 s, so a grid of 1 s does not advance.
    let late = 1e17;
    let grid = |options: &mut ReplayOptions| {
        options.time = TimeBase::Grid {
            t0: late,
            step: 1.0,
        };
    };
    // `OutputSetChanged` is named too, but no input reaches it: the replay owns its engine, and the
    // load fixed the outputs of that. `oce-cli`'s `public_errors_and_reports` test holds its arm.
    let named = [
        (
            replay(0.0, &rows, |options| options.limits.max_trace_bytes = 1).unwrap_err(),
            "trace-too-large",
        ),
        (
            replay(late, &rows[..1], grid).unwrap_err(),
            "grid-not-increasing",
        ),
        (SourceError::TooManyRows { limit: 2 }.into(), "source"),
        (
            SourceError::BadStep {
                column: "u".to_owned(),
                step: 0,
            }
            .into(),
            "source",
        ),
    ];
    assert!(matches!(named[0].0, ReplayError::TraceTooLarge { .. }));
    assert!(matches!(named[1].0, ReplayError::GridNotIncreasing { .. }));
    for (error, cause) in &named {
        assert_eq!(replay_failure_cause(error), *cause, "{error:?}");
    }
    // Everything a replay refuses while being set up, and every error the table does not name,
    // is `engine-setup`.
    let setup = [
        replay(0.0, &rows, |options| options.limits.max_rows = u64::MAX).unwrap_err(),
        replay(0.0, &rows, |options| options.limits.max_frames = 2).unwrap_err(),
        replay(0.0, &rows, |_| {})
            .unwrap()
            .check_coverage(&[(1.0, 0.0)])
            .unwrap_err(),
        ReplayError::from(OcError::StalePreparedFrame),
        ReplayError::StaleMap,
        ReplayError::SourceNotBound,
        ReplayError::InvalidTimeBase,
        ReplayError::InvalidTraceOptions,
        ReplayError::OriginConflict,
        ReplayError::Failed,
    ];
    assert!(matches!(setup[0], ReplayError::Limit { .. }));
    assert!(matches!(setup[1], ReplayError::TooManyFrames { .. }));
    assert!(matches!(setup[2], ReplayError::InvalidWindow { .. }));
    for error in &setup {
        assert_eq!(replay_failure_cause(error), "engine-setup", "{error:?}");
    }
    for cause in named
        .iter()
        .map(|(_, cause)| *cause)
        .chain(["engine-setup", "output-set-changed"])
    {
        assert!(crate::REPLAY_FAILURE_CAUSES.contains(&cause), "{cause}");
    }
}

#[test]
fn a_parameter_refusal_has_a_class_only_when_it_is_about_the_value() {
    use oce_api::ParamRefusalCause as Cause;
    let classes = [Cause::Range, Cause::Type, Cause::Structural].map(param_refusal_class);
    assert_eq!(
        classes,
        [
            Some("param-range"),
            Some("param-type"),
            Some("param-structural")
        ]
    );
    let flattened: Vec<&str> = classes.into_iter().flatten().collect();
    assert_eq!(flattened, crate::PARAM_REFUSAL_CLASSES);
    // The subject's edits are resolved against its own parameters, each once, so a parameter it
    // lacks or that two keys name is the key's bind error, never an edit's.
    assert_eq!(param_refusal_class(Cause::UnknownPath), None);
    assert_eq!(param_refusal_class(Cause::Repeated), None);
}

#[test]
fn a_mutants_refusal_of_an_edit_has_a_cause_from_the_closed_table() {
    use oce_api::ParamRefusalCause as Cause;
    let causes = [
        Cause::Range,
        Cause::Type,
        Cause::Structural,
        Cause::UnknownPath,
    ]
    .map(mutant_param_refusal_cause);
    assert_eq!(
        causes,
        [
            Some("param-range"),
            Some("param-type"),
            Some("param-structural"),
            Some("param-path-unknown")
        ]
    );
    let flattened: Vec<&str> = causes.into_iter().flatten().collect();
    assert_eq!(flattened, crate::MUTANT_PARAM_REFUSAL_CAUSES);
    assert_eq!(mutant_param_refusal_cause(Cause::Repeated), None);
}
