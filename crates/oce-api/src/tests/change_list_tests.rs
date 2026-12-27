//! `Engine::set_params` (issue #1370): what a list of changes does to the engine, how a refusal
//! names every cause, and what a list costs.

use allocation_counter::measure;
use oce_diag::{DiagCode, MAX_DIAGNOSTIC_TEXT_BYTES};
use oce_model::{EnumClassId, ModelGraph, ParamTable, Value};

use super::change_list_load_agreement_tests::{
    assert_resumes_like_a_load, image, list, loaded, unconnected,
};
use super::common::{advance, rp};
use crate::params::SEARCHES;
use crate::{Engine, ExecutionMode, OcError, ParamRefusalCause, RefusedParams, RunMode};

const LIMITER: &str = "CDL.Reals.Limiter";
const PULSE: &str = "CDL.Logical.VariablePulse";
const PID: &str = "CDL.Reals.PIDWithReset";

fn params(values: &[(&str, Value)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| ((*name).into(), value.clone()))
            .collect(),
    }
}

fn reals(values: &[(&str, f64)]) -> ParamTable {
    ParamTable {
        values: values
            .iter()
            .map(|(name, value)| rp(name, *value))
            .collect(),
    }
}

fn controller(ordinal: u32) -> Value {
    Value::Enum {
        class: EnumClassId::SIMPLE_CONTROLLER,
        ordinal,
    }
}

/// A limiter from 0 to 2, a pulse of 4 s with a hold of 0.04 s, a P controller and another
/// limiter.
fn four_blocks() -> ModelGraph {
    let limiter = reals(&[("uMin", 0.0), ("uMax", 2.0)]);
    unconnected(&[
        (LIMITER, limiter.clone()),
        (PULSE, reals(&[("period", 4.0), ("minTruFalHol", 0.04)])),
        (
            PID,
            params(&[
                ("controllerType", controller(1)),
                ("k", Value::Real(2.0)),
                ("Ti", Value::Real(3.0)),
            ]),
        ),
        (LIMITER, limiter),
    ])
}

fn stopped(model: &ModelGraph) -> Engine {
    let mut engine = loaded(model, ExecutionMode::Checked).unwrap();
    engine.halt().unwrap();
    engine
}

fn refused(result: Result<crate::SetParamsReport, OcError>) -> RefusedParams {
    match result {
        Err(OcError::ParamsRefused { source: refused }) => refused,
        other => panic!("{other:?}"),
    }
}

/// Each cause with its paths.
fn causes(refused: &RefusedParams) -> Vec<(ParamRefusalCause, Vec<&str>)> {
    refused
        .refusals()
        .map(|refusal| {
            let paths = refusal.paths.iter().map(String::as_str).collect();
            (refusal.cause, paths)
        })
        .collect()
}

#[test]
fn an_empty_list_is_accepted_in_every_state_and_changes_nothing() {
    let mut empty = Engine::new();
    assert!(
        empty.set_params(&[]).unwrap().findings.is_empty(),
        "no model"
    );
    assert_eq!(empty.mode(), Engine::new().mode());

    let mut engine = loaded(&four_blocks(), ExecutionMode::Checked).unwrap();
    let before = engine.state_snapshot().unwrap().into_bytes();
    assert!(
        engine.set_params(&[]).unwrap().findings.is_empty(),
        "running"
    );
    assert_eq!(engine.mode(), RunMode::Running);
    assert_eq!(engine.state_snapshot().unwrap().into_bytes(), before);

    engine.halt().unwrap();
    assert!(
        engine.set_params(&[]).unwrap().findings.is_empty(),
        "halted"
    );
    assert!(!engine.params_dirty, "no change is pending");
    assert_eq!(engine.state_snapshot().unwrap().into_bytes(), before);

    // The report has the findings about the changes that are pending already.
    let hold = "urn:block:1.minTruFalHol";
    engine.set_param(hold, Value::Real(40.0)).unwrap();
    let pending = image(&engine);
    let report = engine.set_params(&[]).unwrap();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings, engine.param_findings());
    assert_eq!(image(&engine), pending);
}

#[test]
fn a_running_engine_refuses_a_list_by_its_first_path_whatever_else_is_wrong_with_it() {
    let mut engine = loaded(&four_blocks(), ExecutionMode::Checked).unwrap();
    let before = engine.state_snapshot().unwrap().into_bytes();
    for changes in [
        &[("nowhere", Value::Real(1.0))][..],
        &[
            ("nowhere", Value::Real(1.0)),
            ("urn:block:0.uMax", Value::Real(3.0)),
        ],
    ] {
        let error = engine.set_params(changes).unwrap_err();
        assert!(
            matches!(&error, OcError::ParamWhileRunning { path } if path == "nowhere"),
            "{error:?}"
        );
    }
    assert_eq!(engine.mode(), RunMode::Running);
    assert_eq!(engine.state_snapshot().unwrap().into_bytes(), before);
}

/// `0.001 <= h * n <= 0.5` holds for both pairs and for no mix of them.
#[test]
fn a_stage_goes_from_one_stage_to_a_thousand_in_one_call() {
    let stage = |n: i64, h: f64| {
        params(&[
            ("n", Value::Integer(n)),
            ("holdDuration", Value::Real(10.0)),
            ("h", Value::Real(h)),
        ])
    };
    let few = unconnected(&[("CDL.Integers.Stage", stage(1, 0.5))]);
    let many = unconnected(&[("CDL.Integers.Stage", stage(1000, 0.0005))]);
    for (start, target, n, h) in [(&few, &many, 1000, 0.0005), (&many, &few, 1, 0.5)] {
        let changes = [
            ("urn:block:0.n", Value::Integer(n)),
            ("urn:block:0.h", Value::Real(h)),
        ];
        let mut engine = stopped(start);
        for (path, value) in &changes {
            let alone = engine.set_param(path, value.clone());
            assert!(
                matches!(alone, Err(OcError::ParamRange { .. })),
                "{alone:?}"
            );
        }
        assert!(engine.set_params(&changes).unwrap().findings.is_empty());
        assert_resumes_like_a_load(engine, target, "a thousand stages");

        let mut engine = stopped(start);
        let [first, second] = changes;
        assert!(
            engine
                .set_params(&[second, first])
                .unwrap()
                .findings
                .is_empty()
        );
        assert_resumes_like_a_load(engine, target, "the other order");
    }
}

#[test]
fn the_report_warns_about_the_values_that_hold_and_not_about_those_on_the_way() {
    let mut engine = stopped(&four_blocks());
    let (period, hold) = ("urn:block:1.period", "urn:block:1.minTruFalHol");
    // A hold of 40 s is too long for a period of 4 s and right for one of 100 s.
    let settled = [(hold, Value::Real(40.0)), (period, Value::Real(100.0))];
    assert!(engine.set_params(&settled).unwrap().findings.is_empty());
    let report = engine.set_params(&[(period, Value::Real(50.0))]).unwrap();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings, engine.param_findings());
    // The warning is about the model, not about the list: another change repeats it.
    let other = engine.set_params(&[("urn:block:0.uMax", Value::Real(3.0))]);
    assert_eq!(other.unwrap().findings, report.findings);
    assert_eq!(engine.resume().unwrap().findings, report.findings);
}

#[test]
fn a_refused_list_names_every_cause_with_its_parameters_and_changes_nothing() {
    let mut engine = stopped(&four_blocks());
    engine
        .set_param("urn:block:3.uMax", Value::Real(7.0))
        .unwrap();
    let before = image(&engine);
    let changes = [
        ("urn:block:2.k", Value::Integer(2)),
        ("urn:block:0.uMax", Value::Real(-1.0)),
        ("urn:block:9.uMax", Value::Real(1.0)),
        ("urn:block:3.uMin", Value::Real(1.0)),
        ("urn:block:1.period", Value::Real(5.0)),
        ("urn:block:0.uMin", Value::Real(1.0)),
        ("urn:block:1.period", Value::Real(5.0)),
        ("", Value::Real(1.0)),
    ];
    let error = engine.set_params(&changes).unwrap_err();
    assert_eq!(image(&engine), before);
    let OcError::ParamsRefused { source: refused } = &error else {
        panic!("{error:?}");
    };
    // Unknown paths in the order of the list, then block by block; the change of block 3 is fine.
    assert_eq!(
        causes(refused),
        [
            (ParamRefusalCause::UnknownPath, vec!["urn:block:9.uMax"]),
            (ParamRefusalCause::UnknownPath, vec![""]),
            (
                ParamRefusalCause::Range,
                vec!["urn:block:0.uMax", "urn:block:0.uMin"]
            ),
            (ParamRefusalCause::Repeated, vec!["urn:block:1.period"]),
            (ParamRefusalCause::Type, vec!["urn:block:2.k"]),
        ]
    );
    assert_eq!(refused.omitted(), 0);
    let texts: Vec<_> = refused
        .refusals()
        .map(|refusal| refusal.to_string())
        .collect();
    let limiter = "parameters `uMin` and `uMax` on block `CDL.Reals.Limiter` must satisfy uMin <= uMax; got \
                   1 > -1";
    assert_eq!(
        texts,
        [
            "'urn:block:9.uMax' is not a parameter".to_owned(),
            "'' is not a parameter".to_owned(),
            format!("a load would refuse the values of 'urn:block:0.uMax' and 1 more: {limiter}"),
            "'urn:block:1.period' is given more than once".to_owned(),
            "the value of 'urn:block:2.k' has another type than the parameter".to_owned(),
        ]
    );
    assert_eq!(
        error.to_string(),
        "no parameter was changed: 'urn:block:9.uMax' is not a parameter; and 4 more causes"
    );
    // The findings of a load, reachable as for every other error.
    let texts: Vec<_> = error
        .diagnostics()
        .iter()
        .map(|f| f.message.as_str())
        .collect();
    assert_eq!(texts, [limiter]);
    assert_eq!(error.all_diagnostics().count(), 1);
}

#[test]
fn values_that_a_load_refuses_name_the_changes_the_broken_rule_reads() {
    let named = |changes: &[(&str, Value)]| -> Vec<String> {
        let mut engine = stopped(&four_blocks());
        let refused = refused(engine.set_params(changes));
        let [refusal] = refused.refusals().collect::<Vec<_>>()[..] else {
            panic!("{refused:?}");
        };
        assert_eq!(refusal.cause, ParamRefusalCause::Range);
        refusal.paths.to_vec()
    };
    let real = Value::Real;
    // `k` keeps its rule; `Ti` breaks its own.
    let (k, ti) = ("urn:block:2.k", "urn:block:2.Ti");
    assert_eq!(named(&[(k, real(5.0)), (ti, real(0.0))]), [ti]);
    assert_eq!(named(&[(ti, real(0.0)), (k, real(5.0))]), [ti]);
    assert_eq!(named(&[(k, real(f64::NAN)), (ti, real(1.0))]), [k]);
    // A rule about two parameters names the one that the list changes, or both.
    let (low, high) = ("urn:block:0.uMin", "urn:block:0.uMax");
    assert_eq!(named(&[(low, real(9.0)), (k, real(1.0))]), [low]);
    assert_eq!(named(&[(high, real(3.0)), (low, real(9.0))]), [high, low]);
}

/// The final values are not known for a block that the list gives a value twice, a value of another
/// type or a structural one, so no value of it is judged. The other blocks are.
#[test]
fn the_values_of_a_block_with_an_unusable_change_are_not_judged() {
    let mut engine = stopped(&four_blocks());
    let limit = ("urn:block:3.uMin", Value::Real(9.0));
    let bad = ("urn:block:0.uMin", Value::Real(9.0));
    for unusable in [
        ("urn:block:0.uMax", Value::Integer(1)),
        ("urn:block:0.uMin", Value::Real(1.0)),
    ] {
        let refused = refused(engine.set_params(&[bad.clone(), unusable, limit.clone()]));
        let causes = causes(&refused);
        assert_eq!(causes.len(), 2, "{causes:?}");
        assert_ne!(causes[0].0, ParamRefusalCause::Range);
        assert_eq!(causes[1], (ParamRefusalCause::Range, vec![limit.0]));
    }
}

/// `controllerType` changes the schedule shape between P and PI. The refusal names it and not the
/// sound changes of the same block.
#[test]
fn a_value_that_changes_the_schedule_shape_needs_a_reload_and_is_named_alone() {
    let mut engine = stopped(&four_blocks());
    let before = image(&engine);
    let kind = "urn:block:2.controllerType";
    let refused = refused(engine.set_params(&[
        ("urn:block:0.uMax", Value::Real(3.0)),
        ("urn:block:2.k", Value::Real(5.0)),
        (kind, controller(2)),
    ]));
    assert_eq!(
        causes(&refused),
        [(ParamRefusalCause::Structural, vec![kind])]
    );
    assert!(refused.to_string().contains("reload required"), "{refused}");
    assert_eq!(image(&engine), before);
    let alone = engine.set_param(kind, controller(2)).unwrap_err();
    assert!(matches!(alone, OcError::ParamStructural { path } if path == kind));
}

/// The input that hid the reload: on the G36 controller's cooling loop, a PI controller, a refused
/// gain beside the change to P. A host that corrects the gain is told nothing new.
#[test]
fn a_value_that_a_load_refuses_does_not_hide_that_another_change_needs_a_reload() {
    let document =
        include_bytes!("../../../oce-cxf/tests/fixtures/g36/cooling_only_controller.jsonld");
    let mut engine = Engine::with_execution_mode(ExecutionMode::Checked);
    let _ = engine.load_cxf(document).unwrap();
    engine.halt().unwrap();
    let of = |name: &str| {
        let ending = format!(".conLoo.conCoo.{name}");
        let mut paths = engine.params().iter().map(|(path, _, _)| path);
        paths.find(|path| path.ends_with(&ending)).unwrap()
    };
    let (gain, kind) = (of("k"), of("controllerType"));
    let before = image(&engine);
    let mut told = |value: f64| {
        let refused = refused(engine.set_params(&[
            (gain.as_str(), Value::Real(value)),
            (kind.as_str(), controller(1)),
        ]));
        assert_eq!(image(&engine), before);
        let owned = |(cause, paths): (_, Vec<&str>)| (cause, paths.join(" "));
        causes(&refused).into_iter().map(owned).collect::<Vec<_>>()
    };
    for bad in [-1.0, f64::NAN] {
        assert_eq!(
            told(bad),
            [
                (ParamRefusalCause::Range, gain.clone()),
                (ParamRefusalCause::Structural, kind.clone())
            ]
        );
    }
    assert_eq!(told(2.0), [(ParamRefusalCause::Structural, kind.clone())]);
}

/// A kind of controller that does not exist is built as the default, PI, which would change the
/// shape of a block that runs as P. The host can correct it to P, so no reload is told.
#[test]
fn no_reload_is_told_where_only_the_refused_value_decides_the_shape() {
    let mut engine = stopped(&four_blocks());
    let (kind, gain) = ("urn:block:2.controllerType", "urn:block:2.k");
    let list = |kind_of: u32| [(gain, Value::Real(5.0)), (kind, controller(kind_of))];
    for missing in [0, 5] {
        let refused = refused(engine.set_params(&list(missing)));
        assert_eq!(
            causes(&refused),
            [(ParamRefusalCause::Range, vec![kind])],
            "{missing}"
        );
    }
    drop(engine.set_params(&list(1)).unwrap());
}

/// What a load does not report at once is not told at once either ([`RefusedParams`]).
#[test]
fn a_value_that_is_not_finite_hides_the_class_rules_that_its_block_breaks() {
    let mut engine = stopped(&four_blocks());
    let (gain, time) = ("urn:block:2.k", "urn:block:2.Ti");
    let mut named = |gain_of: f64| {
        let list = [(gain, Value::Real(gain_of)), (time, Value::Real(0.0))];
        let refused = refused(engine.set_params(&list));
        let [refusal] = refused.refusals().collect::<Vec<_>>()[..] else {
            panic!("{refused:?}");
        };
        refusal.paths.to_vec()
    };
    assert_eq!(named(f64::NAN), [gain]);
    assert_eq!(named(5.0), [time]);
}

/// A refused list between two accepted ones: `resume` folds in the accepted ones and no more.
#[test]
fn a_refused_list_leaves_earlier_pending_changes_pending() {
    let mut engine = stopped(&four_blocks());
    let accepted = [
        ("urn:block:0.uMax", Value::Real(8.0)),
        ("urn:block:0.uMin", Value::Real(5.0)),
    ];
    assert!(engine.set_params(&accepted).unwrap().findings.is_empty());
    // Fine against the loaded values, and refused against the pending ones.
    let refused = [
        ("urn:block:3.uMin", Value::Real(1.0)),
        ("urn:block:0.uMax", Value::Real(4.0)),
    ];
    engine.set_params(&refused).unwrap_err();
    assert!(matches!(
        advance(&mut engine, 0.0, &[]),
        Err(OcError::State {
            source: crate::EngineStateError::PendingParameterEdits
        })
    ));
    let last = [("urn:block:2.k", Value::Real(6.0))];
    assert!(engine.set_params(&last).unwrap().findings.is_empty());
    let mut target = four_blocks();
    target.blocks[0].params = reals(&[("uMin", 5.0), ("uMax", 8.0)]);
    target.blocks[2].params.values[1].1 = Value::Real(6.0);
    assert_resumes_like_a_load(engine, &target, "the two accepted lists");
}

/// Past 8 MiB of text the causes are counted and not listed, whatever fills the text; the first is
/// listed always, and the message of the error stays short.
#[test]
fn an_error_with_many_or_long_causes_has_a_bounded_size() {
    let mut engine = stopped(&four_blocks());
    let held = |refused: &RefusedParams| -> usize {
        let refusals = refused.refusals();
        refusals
            .map(|refusal| {
                let paths: usize = refusal.paths.iter().map(String::len).sum();
                let findings: usize = refusal.findings.iter().map(|f| f.message.len()).sum();
                paths + findings
            })
            .sum()
    };
    let long = "p".repeat(1 << 20);
    let many_long = vec![(long.as_str(), Value::Real(1.0)); 100];
    let refusal = refused(engine.set_params(&many_long));
    assert_eq!((refusal.refusals().len(), refusal.omitted()), (8, 92));
    assert_eq!(held(&refusal), MAX_DIAGNOSTIC_TEXT_BYTES);
    assert!(
        refusal.to_string().len() < 700,
        "{}",
        refusal.to_string().len()
    );

    let huge = "p".repeat(20 << 20);
    let refusal = refused(engine.set_params(&[(&huge, Value::Real(1.0)), ("p", Value::Real(1.0))]));
    assert_eq!((refusal.refusals().len(), refusal.omitted()), (1, 1));

    let many_short = vec![("p", Value::Real(1.0)); 200_000];
    let refusal = refused(engine.set_params(&many_short));
    assert_eq!(
        refusal.refusals().len() + refusal.omitted(),
        many_short.len()
    );
    assert!(refusal.refusals().len() < 70_000);

    // Findings of 10,000 blocks: each prints two numbers of 308 digits.
    let limiter = reals(&[("uMin", -1e307), ("uMax", 1e307)]);
    let model = unconnected(&vec![("CDL.Reals.Limiter", limiter); 10_000]);
    let mut engine = stopped(&model);
    let limits: Vec<_> = (0..10_000)
        .map(|block| (format!("urn:block:{block}.uMax"), Value::Real(-8e307)))
        .collect();
    let error = engine.set_params(&list(&limits)).unwrap_err();
    let OcError::ParamsRefused { source: refusal } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(refusal.refusals().len() + refusal.omitted(), limits.len());
    assert!(refusal.omitted() > 0);
    assert!(held(refusal) <= MAX_DIAGNOSTIC_TEXT_BYTES + 1024);
    assert_eq!(error.diagnostics().len(), refusal.refusals().len());
    assert!(!engine.params_dirty);
}

/// The list has no limit of its own. Past the parameters of the model it can only repeat one or
/// name none, which costs a lookup and one small record for each entry, and judges nothing.
#[test]
fn a_hostile_list_costs_a_lookup_for_each_entry() {
    let mut engine = stopped(&four_blocks());
    let known = ("urn:block:0.uMax", Value::Real(3.0));
    let entries = 200_000;
    let repeated = vec![known.clone(); entries];
    let mut refusal = None;
    let cost = measure(|| refusal = Some(refused(engine.set_params(&repeated))));
    let refusal = refusal.unwrap();
    assert_eq!(
        causes(&refusal),
        [(ParamRefusalCause::Repeated, vec![known.0])]
    );
    assert!(cost.count_total < 100, "{cost:?}");
    // The vector of 16-byte records, grown by doubling.
    assert!(cost.bytes_total < 64 * entries as u64, "{cost:?}");

    let unknown = vec![("urn:block:0.other", Value::Real(3.0)); entries];
    let cost = measure(|| drop(engine.set_params(&unknown)));
    // Four allocations for each of the causes that are listed, and none for the rest.
    assert!(
        cost.bytes_total < 4 * MAX_DIAGNOSTIC_TEXT_BYTES as u64,
        "{cost:?}"
    );
}

/// One evaluation for each block, not one for each change: the table of the block is copied once
/// and judged once, however many of its rows change. Judged by what is allocated.
#[test]
fn a_whole_table_is_changed_at_the_cost_of_one_evaluation() {
    let table = |rows: usize, step: f64| {
        let mut values = Vec::new();
        for row in 0..rows {
            values.push(rp(&format!("table_{}_1", row + 1), row as f64 * step));
            values.push(rp(&format!("table_{}_2", row + 1), 1.0));
        }
        ParamTable { values }
    };
    let class = "CDL.Reals.Sources.TimeTable";
    let mut per_change = Vec::new();
    for rows in [512, 1_000, 5_000] {
        let start = unconnected(&[(class, table(rows, 1.0))]);
        let target = unconnected(&[(class, table(rows, 60.0))]);
        let load = measure(|| drop(loaded(&start, ExecutionMode::Checked).unwrap()));
        let changes: Vec<_> = target.blocks[0]
            .params
            .values
            .iter()
            .map(|(name, value)| (format!("urn:block:0.{name}"), value.clone()))
            .collect();
        let changes = list(&changes);

        let mut engine = stopped(&start);
        let last = &changes[2 * rows - 2..];
        let one_row = measure(|| assert!(engine.set_params(last).unwrap().findings.is_empty()));
        let mut engine = stopped(&start);
        let all = measure(|| assert!(engine.set_params(&changes).unwrap().findings.is_empty()));
        assert_resumes_like_a_load(engine, &target, "a whole table");

        // Beside the evaluation, one record of 16 bytes for each change.
        let records = 16 * changes.len() as u64;
        assert!(
            all.bytes_total <= one_row.bytes_total + records + 256,
            "{rows}: {all:?}, {one_row:?}"
        );
        assert!(
            all.count_total <= one_row.count_total + 4,
            "{rows}: {all:?}, {one_row:?}"
        );
        assert!(
            all.bytes_total < load.bytes_total,
            "{rows}: {all:?}, {load:?}"
        );
        per_change.push(all.bytes_total as f64 / changes.len() as f64);
    }
    let (low, high) = (per_change[0], per_change[2]);
    assert!(
        high < 1.5 * low,
        "in proportion to the table: {per_change:?}"
    );
}

/// `resume` finds each value at its place in the table of its block, so its work follows the size
/// of a table and not its square, wherever the block is in the model.
#[test]
fn a_resume_searches_no_table_for_a_value() {
    let limiter = reals(&[("uMin", 0.0), ("uMax", 2.0)]);
    let cells = (1..=500).flat_map(|row| {
        [
            rp(&format!("table_{row}_1"), f64::from(row)),
            rp(&format!("table_{row}_2"), 1.0),
        ]
    });
    let schedule = ParamTable {
        values: cells.collect(),
    };
    let mut engine = stopped(&unconnected(&[
        (LIMITER, limiter.clone()),
        ("CDL.Reals.Add", ParamTable::default()),
        ("CDL.Reals.Sources.TimeTable", schedule),
        (LIMITER, limiter),
    ]));
    let changes = [
        ("urn:block:0.uMax", 3.0),
        ("urn:block:2.table_250_2", 4.0),
        ("urn:block:3.uMin", -1.0),
    ];
    drop(
        engine
            .set_params(&changes.map(|(path, value)| (path, Value::Real(value))))
            .unwrap(),
    );
    let before = SEARCHES.get();
    drop(engine.resume().unwrap());
    assert_eq!(SEARCHES.get(), before);
    for (block, name, value) in [(0, "uMax", 3.0), (2, "table_250_2", 4.0), (3, "uMin", -1.0)] {
        let path = format!("urn:block:{block}.{name}");
        let resumed = &engine.model.blocks[block].params.values;
        let held = resumed.iter().find(|(held, _)| **held == *name).unwrap();
        assert!(held.1.bit_eq(&Value::Real(value)), "{path}: {held:?}");
    }
}

/// Past the 8 MiB of a load's warnings the list is accepted, as a single change is, and `resume`
/// refuses: the report says so.
#[test]
fn a_report_past_the_text_budget_says_what_resume_will_refuse() {
    let pulse = reals(&[("period", 7e307), ("minTruFalHol", 0.04)]);
    let model = unconnected(&vec![(PULSE, pulse); 12_000]);
    let mut engine = stopped(&model);
    let holds: Vec<_> = (0..12_000)
        .map(|block| {
            (
                format!("urn:block:{block}.minTruFalHol"),
                Value::Real(8e307),
            )
        })
        .collect();
    let report = engine.set_params(&list(&holds)).unwrap();
    let codes: Vec<_> = report.findings.iter().map(|found| found.code).collect();
    assert_eq!(codes, [DiagCode::ResourceLimitExceeded]);
    let refused = engine.resume().unwrap_err();
    assert_eq!(refused.diagnostics(), report.findings);
}
