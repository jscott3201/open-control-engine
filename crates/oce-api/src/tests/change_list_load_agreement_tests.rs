//! Lists of changes on random models of every registered class (issue #1370): an accepted list
//! gives the engine that a load of the final values gives, a refused one leaves everything as it
//! was and names every cause, and the order of the list never counts.
//!
//! The load is the measure: `oce_validate::validate` judges the model with the final values, and
//! an engine loaded with it is compared with the changed one by its snapshot and manifest bytes,
//! its findings and the outputs of the frames that follow.

use std::collections::BTreeSet;
use std::sync::Arc;

use oce_blocks::{catalog, lookup};
use oce_model::{BlockId, ConnectorId, ModelGraph, ParamTable, Value};

use super::common::{advance_synthetic, output_image};
use super::param_rule_agreement_tests::{Rows, grid, is_structural, table, variants};
use super::params_schedule_shape_tests::shape;
use super::state_family_tests::model;
use crate::{Engine, ExecutionMode, OcError, ParamRefusalCause, RunMode};

pub(super) const MODEL: &str = "urn:lists";

/// The name of the block at `index`.
pub(super) fn name(index: usize) -> String {
    format!("urn:block:{index}")
}

/// One model of blocks that are not connected, with every input at the boundary.
pub(super) fn unconnected(parts: &[(&str, ParamTable)]) -> ModelGraph {
    let mut all = ModelGraph::new();
    for (index, (class, params)) in parts.iter().enumerate() {
        let part = model(class, params.clone());
        let id = BlockId(u32::try_from(index).expect("small"));
        let shift = u32::try_from(all.connectors.len()).expect("small");
        let moved = |ids: &[ConnectorId]| -> Vec<ConnectorId> {
            ids.iter().map(|held| ConnectorId(held.0 + shift)).collect()
        };
        for mut connector in part.connectors {
            connector.iri = Some(Arc::from(format!("{}:c{}", name(index), connector.id.0)));
            connector.id = ConnectorId(connector.id.0 + shift);
            connector.block = id;
            connector.decl_order += shift;
            all.connectors.push(connector);
        }
        all.external_inputs.extend(moved(&part.external_inputs));
        for mut block in part.blocks {
            block.id = id;
            block.decl_order = id.0;
            block.inputs = moved(&block.inputs);
            block.outputs = moved(&block.outputs);
            block.instance_iri = Some(Arc::from(name(index)));
            all.blocks.push(block);
        }
    }
    all
}

/// An engine that has loaded `model`.
pub(super) fn loaded(model: &ModelGraph, mode: ExecutionMode) -> Result<Engine, OcError> {
    let mut engine = Engine::with_execution_mode(mode);
    engine.build_model_in_memory(model.clone(), Some(MODEL))?;
    Ok(engine)
}

/// The changes as [`Engine::set_params`] takes them.
pub(super) fn list(changes: &[(String, Value)]) -> Vec<(&str, Value)> {
    changes
        .iter()
        .map(|(path, value)| (path.as_str(), value.clone()))
        .collect()
}

/// What a host can see of a stopped engine, its pending changes included.
pub(super) fn image(engine: &Engine) -> String {
    format!(
        "{:?} {} {:?} {:?} {:?} {:?}",
        engine.params(),
        engine.params_dirty,
        engine.mode(),
        engine.param_findings(),
        engine.prev_t,
        engine.model.blocks,
    )
}

/// `engine`, resumed, is the engine that a load of `values` gives, or both refuse them alike.
/// Whether the two then ran every frame that they were compared over.
pub(super) fn assert_resumes_like_a_load(
    mut engine: Engine,
    values: &ModelGraph,
    label: &str,
) -> bool {
    let mode = engine.execution_mode();
    let mut fresh = match (engine.resume(), loaded(values, mode)) {
        (Ok(report), Ok(fresh)) => {
            assert_eq!(report.findings, fresh.param_findings(), "{label}");
            fresh
        }
        (Err(resumed), Err(load)) => {
            assert_eq!(resumed.to_string(), load.to_string(), "{label}");
            return false;
        }
        (resumed, load) => panic!("{label}: {resumed:?}, but {:?} from a load", load.err()),
    };
    assert_run_alike(&mut engine, &mut fresh, label)
}

/// Two running engines have the same state, and keep it over the same frames. Whether they ran all
/// of them: a frame that both refuse alike is the last.
fn assert_run_alike(engine: &mut Engine, fresh: &mut Engine, label: &str) -> bool {
    assert_eq!(engine.mode(), RunMode::Running, "{label}");
    let bytes = |engine: &Engine| engine.state_snapshot().unwrap().into_bytes();
    assert_eq!(bytes(engine), bytes(fresh), "{label}");
    assert_eq!(
        engine.program_manifest().unwrap().as_bytes(),
        fresh.program_manifest().unwrap().as_bytes(),
        "{label}"
    );
    for time in [0.0, 0.5, 1.0, 2.75, 9.0] {
        let (changed, load) = (
            advance_synthetic(engine, time),
            advance_synthetic(fresh, time),
        );
        if let (Err(changed), Err(load)) = (&changed, &load) {
            assert_eq!(changed.to_string(), load.to_string(), "{label} at {time}");
            return false;
        }
        assert!(
            changed.is_ok() && load.is_ok(),
            "{label}: {changed:?}, {load:?}"
        );
        assert!(
            output_image(engine)
                .iter()
                .zip(output_image(fresh))
                .all(|((_, value), (_, expected))| value.bit_eq(&expected)),
            "{label} at {time}"
        );
        assert_eq!(bytes(engine), bytes(fresh), "{label} at {time}");
    }
    true
}

struct XorShift(u64);

impl XorShift {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % bound as u64).expect("small")
    }

    fn of<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.below(last + 1));
        }
    }
}

/// One to four blocks of random classes, each with the values its class loads with.
fn random_model(rng: &mut XorShift, classes: &[&str]) -> ModelGraph {
    let mut parts = Vec::new();
    for _ in 0..1 + rng.below(4) {
        let class = *rng.of(classes);
        let given: Rows = rng.of(&variants(class)).clone();
        parts.push((class, table(class, given)));
    }
    unconnected(&parts)
}

/// Up to eight changes of `held`, most of them to one block. A structural parameter is among them
/// in some lists only.
fn random_changes(rng: &mut XorShift, held: &ModelGraph) -> Vec<(String, Value)> {
    let main = rng.below(held.blocks.len());
    let with_structural = rng.below(8) == 0;
    let mut rows = BTreeSet::new();
    let mut changes = Vec::new();
    for _ in 0..1 + rng.below(8) {
        let block = if rng.below(4) == 0 {
            rng.below(held.blocks.len())
        } else {
            main
        };
        let values = &held.blocks[block].params.values;
        if values.is_empty() {
            continue;
        }
        let row = rng.below(values.len());
        let (parameter, value) = &values[row];
        let rules = lookup(&held.blocks[block].class_iri)
            .expect("registered")
            .param_rules();
        let structural = rules
            .iter()
            .any(|rule| is_structural(rule) && rule.names_parameter(parameter));
        if (structural && !with_structural) || !rows.insert((block, row)) {
            continue;
        }
        let value = rng.of(&grid(value)).clone();
        changes.push((format!("{}.{parameter}", name(block)), value));
    }
    changes
}

/// `held` with `changes`, which are parameters of it.
fn changed(held: &ModelGraph, changes: &[(String, Value)]) -> ModelGraph {
    let mut target = held.clone();
    for (path, value) in changes {
        let (block, parameter) = path.rsplit_once('.').expect("a path");
        let block = target
            .blocks
            .iter_mut()
            .find(|candidate| candidate.instance_iri.as_deref() == Some(block));
        let slot = block.and_then(|block| {
            let values = block.params.values.iter_mut();
            values.into_iter().find(|(held, _)| **held == *parameter)
        });
        if let Some((_, held)) = slot {
            *held = value.clone();
        }
    }
    target
}

/// Every cause that has to refuse `changes` on an engine that runs `live` and holds `held`, by the
/// block or, for a cause about one change, by its path.
fn expected_causes(
    live: &ModelGraph,
    held: &ModelGraph,
    changes: &[(String, Value)],
) -> Vec<(ParamRefusalCause, String)> {
    let mut causes = Vec::new();
    let of_block = |path: &str, block: &str| path.rsplit_once('.').is_some_and(|(b, _)| b == block);
    let known = |path: &str| {
        held.blocks.iter().any(|block| {
            let block_name = block.instance_iri.as_deref().expect("named");
            block
                .params
                .values
                .iter()
                .any(|(parameter, _)| path == format!("{block_name}.{parameter}"))
        })
    };
    for (path, _) in changes.iter().filter(|(path, _)| !known(path)) {
        causes.push((ParamRefusalCause::UnknownPath, path.clone()));
    }
    let target = changed(held, changes);
    let load = oce_validate::validate(&target).err();
    for (index, block) in held.blocks.iter().enumerate() {
        let block_name = name(index);
        let class = lookup(&block.class_iri).expect("registered");
        let own: Vec<_> = changes
            .iter()
            .filter(|(path, _)| of_block(path, &block_name) && known(path))
            .collect();
        let mut judged = !own.is_empty();
        let mut seen = BTreeSet::new();
        for (path, _) in &own {
            if !seen.insert(path) {
                continue;
            }
            let parameter = path.rsplit_once('.').expect("a path").1;
            let values = &block.params.values;
            let (_, value) = values.iter().find(|(p, _)| **p == *parameter).unwrap();
            let given: Vec<_> = own.iter().filter(|(other, _)| other == path).collect();
            if given
                .iter()
                .any(|(_, new)| new.value_type() != value.value_type())
            {
                causes.push((ParamRefusalCause::Type, (*path).clone()));
                judged = false;
            } else if class
                .param_rules()
                .iter()
                .any(|rule| is_structural(rule) && rule.names_parameter(parameter))
            {
                causes.push((ParamRefusalCause::Structural, (*path).clone()));
                judged = false;
            }
            if given.len() > 1 {
                causes.push((ParamRefusalCause::Repeated, (*path).clone()));
                judged = false;
            }
        }
        if !judged {
            continue;
        }
        let refused_by_load = load.as_ref().is_some_and(|refused| {
            let mut findings = refused.diagnostics.iter();
            findings.any(|finding| finding.subject.as_deref() == Some(&block_name))
        });
        let built = |model: &ModelGraph| (class.make)(&model.blocks[index].params);
        if refused_by_load {
            causes.push((ParamRefusalCause::Range, block_name));
        } else if shape(built(live).as_ref()) != shape(built(&target).as_ref()) {
            causes.push((ParamRefusalCause::Structural, block_name));
        }
    }
    causes
}

/// The error of a refused list of two or more names what `expected` holds, each with parameters of
/// the list, and has the findings of a load of `target` about the blocks it names.
fn assert_names_every_cause(
    error: &OcError,
    expected: &[(ParamRefusalCause, String)],
    changes: &[(String, Value)],
    target: &ModelGraph,
    label: &str,
) {
    let OcError::ParamsRefused(refused) = error else {
        panic!("{label}: {error:?}");
    };
    assert_eq!(refused.omitted(), 0, "{label}");
    let load = oce_validate::validate(target).err();
    let load = load.map(|refused| refused.diagnostics).unwrap_or_default();
    let mut named = Vec::new();
    for refusal in refused.refusals() {
        assert!(!refusal.paths.is_empty(), "{label}");
        for path in refusal.paths {
            assert!(changes.iter().any(|(given, _)| given == path), "{label}");
        }
        let block = refusal.paths[0].rsplit_once('.').map(|(block, _)| block);
        let block = block.unwrap_or_default().to_owned();
        let findings: Vec<_> = load
            .iter()
            .filter(|finding| finding.subject.as_deref() == Some(&*block))
            .cloned()
            .collect();
        match refusal.cause {
            ParamRefusalCause::Range => {
                assert_eq!(refusal.findings, findings, "{label}");
                named.push((refusal.cause, block));
            }
            cause => {
                assert_eq!(refusal.findings, [], "{label}");
                // The shape of a block is a matter of all its changes; the others are of one.
                let about_block = expected.contains(&(cause, block.clone()));
                assert!(about_block || refusal.paths.len() == 1, "{label}");
                let path = refusal.paths[0].clone();
                named.push((cause, if about_block { block } else { path }));
            }
        }
    }
    let key = |causes: &[(ParamRefusalCause, String)]| -> BTreeSet<String> {
        causes.iter().map(|cause| format!("{cause:?}")).collect()
    };
    assert_eq!(key(&named), key(expected), "{label}");
    assert_eq!(named.len(), expected.len(), "{label}");
}

/// What the random lists were.
#[derive(Default, Debug)]
struct Tally {
    accepted: usize,
    refused: usize,
    single: usize,
    several_blocks: usize,
    /// Rounds whose two engines ran every frame.
    ran_on: usize,
    /// Accepted lists of which some change alone, as the first, is refused.
    not_one_by_one: usize,
    causes: BTreeSet<String>,
}

#[test]
fn a_list_of_changes_gives_the_engine_a_load_of_the_final_values_gives() {
    let classes: Vec<&str> = catalog()
        .iter()
        .filter(|entry| !entry.reserved)
        .map(|entry| entry.class_path)
        .filter(|class| !table(class, Rows::new()).values.is_empty())
        .collect();
    let compared = [
        "CDL.Reals.Limiter",
        "CDL.Reals.Hysteresis",
        "CDL.Integers.Stage",
        "CDL.Logical.VariablePulse",
        "CDL.Logical.Proof",
        "CDL.Reals.PIDWithReset",
        "CDL.Reals.Sources.TimeTable",
        "CDL.Logical.Sources.TimeTable",
        "CDL.Integers.Sources.TimeTable",
    ];
    let mut rng = XorShift(0x0CEB_1370_0000_0001);
    let mut tally = Tally::default();
    for round in 0..1500 {
        let mode = if round % 2 == 0 {
            ExecutionMode::Reference
        } else {
            ExecutionMode::Checked
        };
        // Classes whose rules compare parameters get three quarters of the rounds.
        let pool = if round % 8 < 6 {
            &compared[..]
        } else {
            &classes
        };
        let live = random_model(&mut rng, pool);
        // Some classes give an empty extremum or overflow, which checked execution refuses.
        let stopped = || {
            let mut engine = loaded(&live, mode).ok()?;
            advance_synthetic(&mut engine, 0.0).ok()?;
            engine.halt().unwrap();
            Some(engine)
        };
        // The second engine never gets a list that has to be refused.
        let (Some(mut engine), Some(mut untouched)) = (stopped(), stopped()) else {
            continue;
        };

        // Changes that stay pending under the list.
        let mut held = live.clone();
        if rng.below(3) == 0 {
            let pending = random_changes(&mut rng, &live);
            if engine.set_params(&list(&pending)).is_ok() {
                drop(untouched.set_params(&list(&pending)).unwrap());
                held = changed(&live, &pending);
            }
        }

        // Half of the rounds look for a list that is accepted.
        let mut changes = random_changes(&mut rng, &held);
        if round % 8 < 4 {
            for _ in 0..60 {
                if changes.len() > 1 && expected_causes(&live, &held, &changes).is_empty() {
                    break;
                }
                changes = random_changes(&mut rng, &held);
            }
        } else if !changes.is_empty() {
            match rng.below(6) {
                0 => changes.push((format!("{}.missing", name(0)), Value::Real(1.0))),
                1 => {
                    let again = rng.of(&changes).clone();
                    changes.push(again);
                }
                2 => {
                    let at = rng.below(changes.len());
                    changes[at].1 = match changes[at].1 {
                        Value::Boolean(_) => Value::Real(1.0),
                        _ => Value::Boolean(true),
                    };
                }
                _ => {}
            }
        }
        if changes.is_empty() {
            continue;
        }
        rng.shuffle(&mut changes);
        let label = format!("round {round}: {changes:?} on {:?}", held.blocks);
        let expected = expected_causes(&live, &held, &changes);
        let target = changed(&held, &changes);
        let before = image(&engine);

        if changes.len() == 1 {
            tally.single += 1;
        }
        let result = engine.set_params(&list(&changes));
        if expected.is_empty() {
            let report = result.unwrap_or_else(|error| panic!("{label}: {error:?}"));
            let load = oce_validate::validate(&target).unwrap();
            assert_eq!(report.findings, load, "{label}");
            for (path, value) in &changes {
                assert!(engine.get_param(path).unwrap().bit_eq(value), "{label}");
            }
            tally.ran_on += usize::from(assert_resumes_like_a_load(engine, &target, &label));
            tally.accepted += 1;
            let blocks: BTreeSet<_> = changes.iter().map(|(p, _)| p.rsplit_once('.')).collect();
            let blocks: BTreeSet<_> = blocks.into_iter().flatten().map(|(b, _)| b).collect();
            tally.several_blocks += usize::from(blocks.len() > 1);
            let alone = |change: &(String, Value)| {
                expected_causes(&live, &held, std::slice::from_ref(change)).is_empty()
            };
            tally.not_one_by_one += usize::from(!changes.iter().all(alone));
        } else {
            let error = result.expect_err(&label);
            assert_eq!(image(&engine), before, "{label}");
            if changes.len() > 1 {
                assert_names_every_cause(&error, &expected, &changes, &target, &label);
            }
            // The order of the list changes nothing about the answer.
            let mut other_order = changes.clone();
            rng.shuffle(&mut other_order);
            let again = engine.set_params(&list(&other_order)).unwrap_err();
            assert_eq!(image(&engine), before, "{label}");
            if changes.len() > 1 {
                assert_names_every_cause(&again, &expected, &other_order, &target, &label);
            }
            // What was pending is still pending and nothing else is. With nothing pending, the run
            // goes on where it stopped.
            match (engine.resume(), untouched.resume()) {
                (Ok(report), Ok(expected)) => {
                    assert_eq!(report.findings, expected.findings, "{label}");
                    let ran = assert_run_alike(&mut engine, &mut untouched, &label);
                    tally.ran_on += usize::from(ran);
                }
                (Err(resumed), Err(expected)) => {
                    assert_eq!(resumed.to_string(), expected.to_string(), "{label}");
                }
                (resumed, expected) => panic!("{label}: {resumed:?}, {expected:?}"),
            }
            tally.refused += 1;
            let causes = expected.iter().map(|(cause, _)| format!("{cause:?}"));
            tally.causes.extend(causes);
        }
    }
    assert!(
        tally.accepted > 300
            && tally.refused > 300
            && tally.single > 30
            && tally.several_blocks > 50
            && tally.ran_on > 600
            && tally.not_one_by_one > 30
            && tally.causes.len() == 5,
        "{tally:?}"
    );
}
