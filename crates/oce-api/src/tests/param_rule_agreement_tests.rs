//! Every rule of every registered class through both paths (issue #1354): a value given to a load
//! and the same value given to `set_param` get the same verdict and the same findings, and so does
//! a list with that one change (issue #1370).
//!
//! Each class is swept from one or two tables that load (every scalar parameter at its default,
//! and the arrays and worked-out parameters of `variants` given), one changed value at a time,
//! over a grid that brackets every limit in the registry. `oce_validate::validate` on the edited
//! model is the load; its whole answer is compared, subject and text included. The sweep then shows
//! that it broke every rule, of the class and of `PARAM_LIMITS`, at least once. Two things are not
//! `set_param`'s to change, so no load answer is compared for them: a parameter that needs a reload,
//! and the kind of a value. It refuses every try, so the rules about them hold after any change.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use oce_blocks::{
    DefaultSource, PARAM_LIMITS, ParamLimits, ParamNameTemplate, ParamRule, catalog,
    class_parameters, lookup,
};
use oce_model::{EnumClassId, ParamTable, Value, ValueType, enum_descriptor};

use super::common::shown;
use super::params_schedule_shape_tests::{filler, literal};
use super::state_family_tests::model;
use crate::{Engine, OcError, SetParamsReport};

pub(super) type Rows = Vec<(Arc<str>, Value)>;

fn real(name: &str, value: f64) -> (Arc<str>, Value) {
    (Arc::from(name), Value::Real(value))
}

fn integer(name: &str, value: i64) -> (Arc<str>, Value) {
    (Arc::from(name), Value::Integer(value))
}

fn reals(values: &[(&str, f64)]) -> Rows {
    values.iter().map(|(name, v)| real(name, *v)).collect()
}

fn pid_mode() -> (Arc<str>, Value) {
    let member = Value::Enum {
        class: EnumClassId::SIMPLE_CONTROLLER,
        ordinal: 4,
    };
    (Arc::from("controllerType"), member)
}

/// What each swept table of `class` gives beside, or in place of, its scalar defaults.
pub(super) fn variants(class: &str) -> Vec<Rows> {
    let table = [
        ("table_1_1", 0.0),
        ("table_1_2", 1.0),
        ("table_2_1", 2.0),
        ("table_2_2", 0.0),
    ];
    match class {
        "CDL.Reals.Limiter" => vec![reals(&[("uMin", 0.0), ("uMax", 2.0)])],
        "CDL.Reals.Hysteresis" => vec![reals(&[("uLow", 0.0), ("uHigh", 2.0)])],
        "CDL.Logical.Proof" => vec![reals(&[("debounce", 1.0), ("feedbackDelay", 2.0)])],
        "CDL.Logical.VariablePulse" => vec![
            reals(&[("period", 4.0)]),
            reals(&[("period", 4.0), ("minTruFalHol", 0.04)]),
        ],
        "CDL.Reals.Ramp" | "CDL.Reals.LimitSlewRate" => vec![
            reals(&[("raisingSlewRate", 1.0)]),
            reals(&[
                ("raisingSlewRate", 1.0),
                ("fallingSlewRate", -1.0),
                ("Td", 0.5),
            ]),
        ],
        "CDL.Logical.TrueFalseHold" => vec![
            reals(&[("trueHoldDuration", 1.0)]),
            reals(&[("trueHoldDuration", 1.0), ("falseHoldDuration", 1.0)]),
        ],
        // A PI controller has no derivative part, and so no limit on its time.
        "CDL.Reals.PID" => vec![vec![], vec![pid_mode()]],
        "CDL.Reals.PIDWithReset" => {
            let mut given = reals(&[("y_reset", 0.0)]);
            given.push(pid_mode());
            vec![vec![], given]
        }
        "CDL.Integers.Stage" => {
            let given = vec![integer("n", 4), real("holdDuration", 10.0)];
            let with_h = given.iter().cloned().chain([real("h", 0.02)]).collect();
            vec![given, with_h]
        }
        "CDL.Reals.Sources.TimeTable" => {
            vec![
                reals(&table)
                    .into_iter()
                    .chain([real("offset_1", 0.0)])
                    .collect(),
            ]
        }
        "CDL.Logical.Sources.TimeTable" | "CDL.Integers.Sources.TimeTable" => {
            vec![
                reals(&table)
                    .into_iter()
                    .chain([real("period", 4.0)])
                    .collect(),
            ]
        }
        "CDL.Reals.MatrixGain" => {
            vec![reals(&[
                ("K_1_1", 1.0),
                ("K_1_2", 1.0),
                ("K_2_1", 1.0),
                ("K_2_2", 1.0),
            ])]
        }
        "CDL.Reals.MultiSum" => {
            vec![vec![integer("nin", 2), real("k_1", 1.0), real("k_2", 1.0)]]
        }
        "CDL.Integers.MultiSum" => {
            vec![vec![
                integer("nin", 2),
                integer("k_1", 1),
                integer("k_2", 1),
            ]]
        }
        _ if class.ends_with("ExtractSignal") => vec![vec![
            integer("nin", 2),
            integer("nout", 2),
            integer("extract_1", 1),
            integer("extract_2", 2),
        ]],
        _ if class.ends_with("VectorFilter") => vec![vec![
            integer("nin", 2),
            integer("nout", 1),
            (Arc::from("msk_1"), Value::Boolean(true)),
            (Arc::from("msk_2"), Value::Boolean(false)),
        ]],
        _ => vec![vec![]],
    }
}

/// Values on both sides of every limit in the registry, of the kind `value` has.
pub(super) fn grid(value: &Value) -> Vec<Value> {
    match value {
        Value::Real(_) => [
            f64::NAN,
            f64::INFINITY,
            -1e300,
            -100.0,
            -4.0,
            -1.0,
            -1e-15,
            -1e-37,
            -1e-38,
            -0.0,
            0.0,
            1e-38,
            1e-37,
            1e-16,
            1e-15,
            1e-13,
            1e-7,
            1e-6,
            1e-5,
            1e-4,
            0.001,
            0.01,
            0.05,
            0.07,
            0.125,
            0.13,
            0.5,
            0.6,
            1.0,
            1.5,
            2.0,
            2.5,
            3.0,
            4.0,
            5.0,
            10.0,
            100.0,
            1e300,
        ]
        .into_iter()
        .map(Value::Real)
        .collect(),
        Value::Integer(_) => [
            -1,
            0,
            1,
            2,
            3,
            4,
            5,
            20,
            21,
            500,
            501,
            2009,
            2010,
            2031,
            2032,
            1 << 20,
            (1 << 20) + 1,
            i64::MAX,
        ]
        .into_iter()
        .map(Value::Integer)
        .collect(),
        Value::Boolean(_) => vec![Value::Boolean(false), Value::Boolean(true)],
        Value::Enum { class, .. } => {
            let members = enum_descriptor(*class).expect("a descriptor").members.len();
            (0..=u32::try_from(members).expect("small") + 1)
                .map(|ordinal| Value::Enum {
                    class: *class,
                    ordinal,
                })
                .collect()
        }
        Value::String(_) => vec![
            Value::String(Arc::from("")),
            Value::String(Arc::from("other")),
        ],
    }
}

/// The table of `class` with `given` over its scalar defaults.
pub(super) fn table(class: &str, given: Rows) -> ParamTable {
    let mut values: Rows = Vec::new();
    for parameter in class_parameters(class).expect("registered") {
        if ParamNameTemplate::parse(parameter.name).rank() != 0 {
            continue;
        }
        let value = match parameter.default {
            DefaultSource::Literal(default) => literal(parameter.value_type, default),
            DefaultSource::Required => {
                filler(parameter.value_type).or_else(|| Some(Value::String(Arc::from("message"))))
            }
            DefaultSource::Derived { .. } => None,
        };
        values.extend(value.map(|value| (Arc::from(parameter.name), value)));
    }
    for (name, value) in given {
        match values.iter_mut().find(|(held, _)| *held == name) {
            Some(slot) => slot.1 = value,
            None => values.push((name, value)),
        }
    }
    ParamTable { values }
}

pub(super) fn is_structural(rule: &ParamRule) -> bool {
    matches!(
        rule,
        ParamRule::Structural { .. } | ParamRule::StructuralArrayElements { .. }
    )
}

/// Whether a value of the right kind can break `rule`. The others ask that a parameter is given,
/// is of its kind or is finite.
fn limits_a_value(rule: &ParamRule) -> bool {
    !is_structural(rule)
        && !matches!(
            rule,
            ParamRule::Required { .. }
                | ParamRule::Boolean { .. }
                | ParamRule::Real { .. }
                | ParamRule::RealFinite { .. }
                | ParamRule::IntegerArrayElements { .. }
                | ParamRule::RealArrayElements { .. }
                | ParamRule::BooleanArrayElements { .. }
                | ParamRule::RealMatrixElements { .. }
                | ParamRule::TimeTableOffset { .. }
        )
}

/// How the finding about a broken `rule` of `class` goes on after the name of the parameter: one
/// text for each part of a rule about a table. A rule with an upper and a lower limit is one text,
/// so it counts as broken when one of the two is.
fn texts_of(class: &str, rule: &ParamRule) -> Vec<String> {
    let on = format!("on block `{class}`");
    match *rule {
        ParamRule::RealGreaterThan { name, min } => {
            vec![format!("`{name}` {on} must be > {}; got", shown(min))]
        }
        ParamRule::RealFiniteGreaterThan { name, min } => {
            vec![format!(
                "`{name}` {on} must be finite and > {}; got",
                shown(min)
            )]
        }
        ParamRule::RealGreaterOrEqual { name, min } => {
            vec![format!("`{name}` {on} must be >= {}; got", shown(min))]
        }
        ParamRule::IntegerGreaterOrEqual { name, min } => {
            vec![format!("`{name}` {on} must be >= {min}; got")]
        }
        ParamRule::RealLessOrEqualConstant { name, max } => {
            vec![format!("`{name}` {on} must be <= {}; got", shown(max))]
        }
        ParamRule::IntegerLessOrEqualConstant { name, max } => {
            vec![format!("`{name}` {on} must be <= {max}; got")]
        }
        ParamRule::IntegerArrayElementsInRange { base, min, .. } => {
            vec![format!("`{base}_1` {on} must be in range {min}..=")]
        }
        ParamRule::BooleanArrayTrueCountEquals { base, .. } => {
            vec![format!("mask `{base}` {on} has true count")]
        }
        ParamRule::EnumMembers { name, members } => {
            let count = members.len();
            vec![format!("`{name}` {on} must be one of {count} source enum")]
        }
        ParamRule::RealTimesIntegerInclusiveRange {
            real,
            integer,
            min,
            max,
        } => vec![format!(
            "`{real}` {on} must satisfy {}/{integer} <= {real} <= {}/{integer}, which is",
            shown(min),
            shown(max)
        )],
        ParamRule::RealQuotientGreaterOrEqual {
            dividend,
            divisor,
            min,
            mode,
            members,
        } => vec![format!(
            "`{divisor}` {on} must satisfy {dividend}/{divisor} >= {} where `{mode}` is {}; got",
            shown(min),
            members.join(" or ")
        )],
        ParamRule::IntegerProductLessOrEqualConstant { left, right, max } => vec![format!(
            "`{right}` {on} must satisfy {left}*{right} <= {max}; got"
        )],
        ParamRule::RealLessOrEqual { lower, upper } => {
            vec![format!(
                "`{upper}` {on} must satisfy {lower} <= {upper}; got"
            )]
        }
        ParamRule::RealLessOrEqualWarning { lower, upper } => {
            vec![format!(
                "`{upper}` {on} should satisfy {lower} <= {upper}; got"
            )]
        }
        ParamRule::RealGreaterOrEqualScaledWarning {
            left,
            right,
            factor,
        } => vec![format!(
            "`{right}` {on} should satisfy {left} >= {}*{right}; got",
            shown(factor)
        )],
        ParamRule::RealEqualWarning { left, right } => {
            vec![format!("`{left}` and `{right}` {on} are equal;")]
        }
        ParamRule::TimeTableMatrix {
            base,
            period,
            extrapolation,
            ..
        } => {
            let table = format!("table `{base}` {on} must");
            let mut texts = vec![format!("{table} have nondecreasing time values;")];
            if let Some(period) = period {
                texts.push(format!("{table} start at time 0"));
                texts.push(format!("{table} be smaller than `{period}`"));
            }
            if extrapolation.is_some() {
                texts.push(format!("periodic {table} span a positive time range"));
            }
            texts
        }
        _ => panic!("{class}: say how a finding about {rule:?} reads"),
    }
}

/// What the sweep of one class saw.
#[derive(Default)]
struct Swept {
    /// Every parameter that was changed, and whether a change of it was accepted without a finding.
    changed: BTreeMap<Arc<str>, bool>,
    /// The parameters of which every change needs a reload.
    reloaded: BTreeSet<Arc<str>>,
    /// The text of every finding of a load.
    findings: BTreeSet<String>,
}

impl Swept {
    /// Every part of `rules` that no value of the grid broke, or of which none was accepted, and
    /// every parameter of `left_out` that no finding judged on the value a block works out.
    fn untried(&self, class: &str, rules: &[ParamRule], left_out: &[&str]) -> Vec<String> {
        let found = |text: &str| self.findings.iter().any(|finding| finding.contains(text));
        let mut untried = Vec::new();
        for rule in rules.iter().filter(|rule| limits_a_value(rule)) {
            let mut changed = self
                .changed
                .iter()
                .filter(|(name, _)| rule.names_parameter(name))
                .map(|(_, accepted)| *accepted)
                .peekable();
            // A limit on nothing but parameters that need a reload is a load's alone.
            if changed.peek().is_none()
                && self.reloaded.iter().any(|name| rule.names_parameter(name))
            {
                continue;
            }
            if !changed.any(|accepted| accepted) {
                untried.push(format!("{class}: {rule:?} accepts nothing"));
            }
            let unbroken = texts_of(class, rule)
                .into_iter()
                .filter(|text| !found(text));
            untried.extend(unbroken.map(|text| format!("{class}: {text}")));
        }
        let unjudged = left_out
            .iter()
            .map(|name| format!("`{name}` is left out, so it is"))
            .filter(|text| !found(text));
        untried.extend(unjudged.map(|text| format!("{class}: {text}")));
        untried
    }
}

#[derive(Default)]
struct Tally {
    agreed: usize,
    refused: usize,
    warned: usize,
    reload: usize,
}

#[test]
fn a_parameter_change_gets_the_findings_a_load_of_the_same_values_gets() {
    let mut tally = Tally::default();
    let mut classes: BTreeMap<&str, Swept> = BTreeMap::new();
    // The parameters whose value needs a reload although no `Structural` rule names them.
    let mut reshaping = BTreeSet::new();
    for entry in catalog().iter().filter(|entry| !entry.reserved) {
        let class = entry.class_path;
        let rules = lookup(class).expect("registered").param_rules();
        let swept = classes.entry(class).or_default();
        for given in variants(class) {
            let base = model(class, table(class, given));
            let mut engine = Engine::with_execution_mode(crate::ExecutionMode::Reference);
            engine
                .build_model_in_memory(base.clone(), Some("urn:sweep"))
                .unwrap_or_else(|error| panic!("{class}: {error}"));
            engine.halt().unwrap();
            for (slot, (name, held)) in base.blocks[0].params.values.iter().enumerate() {
                let path = format!("urn:test:{class}:block.{name}");
                let reload = rules
                    .iter()
                    .any(|rule| is_structural(rule) && rule.names_parameter(name));
                if reload {
                    swept.reloaded.insert(name.clone());
                }
                let other_kind = match held {
                    Value::Boolean(_) => Value::Real(1.0),
                    _ => Value::Boolean(true),
                };
                let change = engine.set_param(&path, other_kind);
                assert!(
                    matches!(change, Err(OcError::ParamType { .. })),
                    "{path}: {change:?}"
                );
                for candidate in grid(held) {
                    let label = format!("{class}.{name} = {candidate:?}");
                    let mut edited = base.clone();
                    edited.blocks[0].params.values[slot].1 = candidate.clone();
                    let listed = engine.set_params(&[(&path, candidate.clone())]);
                    if listed.is_ok() {
                        engine.stage_unchecked(&path, held.clone());
                    }
                    let change = engine.set_param(&path, candidate.clone());
                    assert_one_change_is_alike(&label, &engine, listed, &change);
                    if reload {
                        assert!(
                            matches!(change, Err(OcError::ParamStructural { .. })),
                            "{label}: {change:?}"
                        );
                        tally.reload += 1;
                        continue;
                    }
                    let accepted = swept.changed.entry(name.clone()).or_default();
                    match oce_validate::validate(&edited) {
                        Err(load) => {
                            let Err(error @ OcError::ParamRange { .. }) = change else {
                                panic!("{label}: a load refuses it, set_param gave {change:?}");
                            };
                            assert_eq!(error.diagnostics(), load.diagnostics, "{label}");
                            assert!(engine.get_param(&path).unwrap().bit_eq(held), "{label}");
                            let texts = load.diagnostics.into_iter().map(|found| found.message);
                            swept.findings.extend(texts);
                            tally.refused += 1;
                        }
                        Ok(_) if matches!(change, Err(OcError::ParamStructural { .. })) => {
                            reshaping.insert(format!("{class}.{name}"));
                            tally.reload += 1;
                        }
                        Ok(report) => {
                            let load = report.warnings;
                            change.unwrap_or_else(|error| panic!("{label}: {error:?}"));
                            assert_eq!(engine.param_findings(), load, "{label}");
                            if load.is_empty() {
                                *accepted = true;
                                tally.agreed += 1;
                            } else {
                                assert_eq!(engine.resume().unwrap().warnings, load, "{label}");
                                let texts = load.into_iter().map(|found| found.message);
                                swept.findings.extend(texts);
                                tally.warned += 1;
                            }
                            engine.stage_unchecked(&path, held.clone());
                        }
                    }
                }
            }
        }
    }
    assert_eq!(
        reshaping,
        BTreeSet::from(["CDL.Reals.PIDWithReset.controllerType".to_owned()])
    );
    let mut untried: Vec<String> = Vec::new();
    for (class, swept) in &classes {
        let own = lookup(class).expect("registered").param_rules();
        untried.extend(swept.untried(class, own, &[]));
    }
    let beside = |rows: &[ParamLimits]| -> Vec<String> {
        rows.iter()
            .flat_map(|row| {
                classes[row.class_path].untried(row.class_path, row.rules, row.judged_when_left_out)
            })
            .collect()
    };
    untried.extend(beside(PARAM_LIMITS));
    assert_eq!(untried, Vec::<String>::new());
    // A row that the grid does not reach is seen. The class limits `raisingSlewRate` itself, so
    // changes of it are accepted and refused, but none is refused for being above 1e305. None is
    // refused for the falling rate that it gives either, which is inside its limit with it.
    const RAMP: &str = "CDL.Reals.Ramp";
    const PLANTED: &[ParamLimits] = &[ParamLimits::new(
        RAMP,
        &[ParamRule::RealLessOrEqualConstant {
            name: "raisingSlewRate",
            max: 1e305,
        }],
        &["fallingSlewRate"],
    )];
    assert_eq!(
        beside(PLANTED),
        [
            format!("{RAMP}: `raisingSlewRate` on block `{RAMP}` must be <= 1e305; got"),
            format!("{RAMP}: `fallingSlewRate` is left out, so it is"),
        ]
    );
    assert!(
        tally.agreed > 3000 && tally.refused > 1000 && tally.warned > 50 && tally.reload > 500,
        "{} accepted, {} refused, {} warned about, {} need a reload",
        tally.agreed,
        tally.refused,
        tally.warned,
        tally.reload
    );
}

/// A list of one change gives the result of the single change, and its error in every detail.
fn assert_one_change_is_alike(
    label: &str,
    engine: &Engine,
    listed: Result<SetParamsReport, OcError>,
    single: &Result<(), OcError>,
) {
    match (listed, single) {
        (Ok(report), Ok(())) => assert_eq!(report.findings, engine.param_findings(), "{label}"),
        (Err(listed), Err(single)) => {
            assert_eq!(format!("{listed:?}"), format!("{single:?}"), "{label}");
        }
        (listed, single) => panic!("{label}: {listed:?}, but {single:?} for the single change"),
    }
}

/// Findings about several blocks come in the order a load gives them, which is not the order of
/// the changes, and count the pending changes of every block.
#[test]
fn the_findings_of_several_blocks_are_those_of_a_load_in_its_order() {
    use super::common::{Mb, rp};
    let mut builder = Mb::new();
    let (_, pulse_in, _) = builder.block(
        "CDL.Logical.VariablePulse",
        &[ValueType::Real],
        &[ValueType::Boolean],
        vec![rp("period", 4.0), rp("minTruFalHol", 0.04)],
    );
    let limiter = vec![rp("uMin", 0.0), rp("uMax", 1.0)];
    let ports = [ValueType::Real];
    let (_, first_in, first) = builder.block("CDL.Reals.Limiter", &ports, &ports, limiter.clone());
    let (_, second_in, second) = builder.block("CDL.Reals.Limiter", &ports, &ports, limiter);
    builder.connect(second[0], pulse_in[0]);
    builder.connect(first[0], second_in[0]);
    let mut model = builder.finish();
    model.external_inputs.push(first_in[0]);
    let model = super::common::identified(model);
    let mut engine = Engine::new();
    engine
        .build_model_in_memory(model.clone(), Some("urn:several"))
        .unwrap();
    engine.halt().unwrap();
    let mut edited = model;
    let mut found = Vec::new();
    for (block, name, value) in [
        (2, "uMax", 0.0),
        (0, "minTruFalHol", 40.0),
        (1, "uMin", 1.0),
    ] {
        let instance = edited.blocks[block].instance_iri.clone();
        let path = format!("{}.{name}", instance.expect("identified"));
        engine.set_param(&path, Value::Real(value)).unwrap();
        let values = &mut edited.blocks[block].params.values;
        values
            .iter_mut()
            .find(|(held, _)| &**held == name)
            .unwrap()
            .1 = Value::Real(value);
        found.push(engine.param_findings());
        assert_eq!(
            found.last().unwrap(),
            &oce_validate::validate(&edited).unwrap().warnings,
            "after {name} of block {block}"
        );
    }
    assert_eq!(found.iter().map(Vec::len).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(engine.resume().unwrap().warnings, found[2]);
}
