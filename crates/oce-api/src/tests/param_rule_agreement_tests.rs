//! Every rule of every registered class through both paths (issue #1354): a value given to a load
//! and the same value given to `set_param` get the same verdict and the same findings.
//!
//! Each class is swept from one or two tables that load (every scalar parameter at its default,
//! and the arrays and worked-out parameters of `variants` given), one changed value at a time,
//! over a grid that brackets every limit in the registry. `oce_validate::validate` on the edited
//! model is the load; its whole answer is compared, subject and text included. Two things are not
//! `set_param`'s to change, so no load answer is compared for them: a parameter that needs a reload,
//! and the kind of a value. It refuses every try, so the rules about them hold after any change.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use oce_blocks::{DefaultSource, ParamNameTemplate, ParamRule, catalog, class_parameters, lookup};
use oce_diag::DiagCode;
use oce_model::{ParamTable, Value, ValueType, enum_descriptor};

use super::params_schedule_shape_tests::{filler, literal};
use super::state_family_tests::model;
use crate::{Engine, OcError};

type Rows = Vec<(Arc<str>, Value)>;

fn real(name: &str, value: f64) -> (Arc<str>, Value) {
    (Arc::from(name), Value::Real(value))
}

fn integer(name: &str, value: i64) -> (Arc<str>, Value) {
    (Arc::from(name), Value::Integer(value))
}

fn reals(values: &[(&str, f64)]) -> Rows {
    values.iter().map(|(name, v)| real(name, *v)).collect()
}

/// What each swept table of `class` gives beside, or in place of, its scalar defaults.
fn variants(class: &str) -> Vec<Rows> {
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
        "CDL.Reals.PIDWithReset" => vec![vec![], reals(&[("y_reset", 0.0)])],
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
fn grid(value: &Value) -> Vec<Value> {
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
fn table(class: &str, given: Rows) -> ParamTable {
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

fn is_structural(rule: &ParamRule) -> bool {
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
    // `class: rule` for every limit that the sweep did not try on both sides, and the parameters
    // whose value needs a reload although no `Structural` rule names them.
    let mut untried = BTreeSet::new();
    let mut reshaping = BTreeSet::new();
    for entry in catalog().iter().filter(|entry| !entry.reserved) {
        let class = entry.class_path;
        let rules = lookup(class).expect("registered").param_rules();
        // Parameter name to whether a change of it alone was accepted, and found fault with for
        // another reason than that it is not finite.
        let mut seen: BTreeMap<Arc<str>, (bool, bool)> = BTreeMap::new();
        let mut reloaded: BTreeSet<Arc<str>> = BTreeSet::new();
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
                    reloaded.insert(name.clone());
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
                    let change = engine.set_param(&path, candidate.clone());
                    if reload {
                        assert!(
                            matches!(change, Err(OcError::ParamStructural { .. })),
                            "{label}: {change:?}"
                        );
                        tally.reload += 1;
                        continue;
                    }
                    let seen = seen.entry(name.clone()).or_default();
                    match oce_validate::validate(&edited) {
                        Err(load) => {
                            let Err(error @ OcError::ParamRange { .. }) = change else {
                                panic!("{label}: a load refuses it, set_param gave {change:?}");
                            };
                            assert_eq!(error.diagnostics(), load.diagnostics, "{label}");
                            assert!(engine.get_param(&path).unwrap().bit_eq(held), "{label}");
                            seen.1 |= load
                                .diagnostics
                                .iter()
                                .any(|finding| finding.code != DiagCode::NonFiniteParameter);
                            tally.refused += 1;
                        }
                        Ok(_) if matches!(change, Err(OcError::ParamStructural { .. })) => {
                            reshaping.insert(format!("{class}.{name}"));
                            tally.reload += 1;
                        }
                        Ok(load) => {
                            change.unwrap_or_else(|error| panic!("{label}: {error:?}"));
                            assert_eq!(engine.param_findings(), load, "{label}");
                            if load.is_empty() {
                                seen.0 = true;
                                tally.agreed += 1;
                            } else {
                                assert_eq!(engine.resume().unwrap().findings, load, "{label}");
                                seen.1 = true;
                                tally.warned += 1;
                            }
                            engine.stage_unchecked(&path, held.clone());
                        }
                    }
                }
            }
        }
        for rule in rules.iter().filter(|rule| limits_a_value(rule)) {
            let tried = seen
                .iter()
                .any(|(name, sides)| *sides == (true, true) && rule.names_parameter(name));
            // A limit on nothing but parameters that need a reload is a load's alone.
            let a_load_s = reloaded.iter().any(|name| rule.names_parameter(name))
                && !seen.keys().any(|name| rule.names_parameter(name));
            if !tried && !a_load_s {
                untried.insert(format!("{class}: {rule:?}"));
            }
        }
    }
    assert_eq!(
        reshaping,
        BTreeSet::from(["CDL.Reals.PIDWithReset.controllerType".to_owned()])
    );
    assert_eq!(untried, BTreeSet::new());
    assert!(
        tally.agreed > 3000 && tally.refused > 1000 && tally.warned > 50 && tally.reload > 500,
        "{} accepted, {} refused, {} warned about, {} need a reload",
        tally.agreed,
        tally.refused,
        tally.warned,
        tally.reload
    );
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
            &oce_validate::validate(&edited).unwrap(),
            "after {name} of block {block}"
        );
    }
    assert_eq!(found.iter().map(Vec::len).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(engine.resume().unwrap().findings, found[2]);
}
