//! Binding a vector set to its subject, once, before any scenario runs (vectors note, "Binding
//! and running"; decisions 6, 7, 14 and 20).
//!
//! The subject's bytes are loaded once, and then, in this order, the first
//! refusal winning:
//!
//! 1. **Load.** `Engine::load_cxf`; a refusal is `subject-load-failed` with the engine's
//!    `DiagCode` spellings. Load warnings never refuse: their codes go to the receipt.
//! 2. **The boundary.** Every boundary input in slot order, then every output: an Enum port is
//!    `enum-port-unsupported`, a String port `unsupported-port-type`. These are properties of the
//!    subject alone, so they are judged before any name.
//! 3. **The set's `params`**, then **each scenario** in file order: its inputs in name order, then
//!    the inputs it does not supply, then its expectations in file order (a window as
//!    [`crate::bind_window`] binds it: its output, what it checks, then its `when` names), then
//!    its `params`.
//!    Every name resolves by replay's one rule ([`oce_replay::resolve_path`]: the exact canonical
//!    path, or the one path the name ends at a `.` boundary): inputs against
//!    `Engine::input_definitions()`, outputs against `FrameSlots::outputs()`, parameter keys
//!    against `Engine::params()` sorted by path. Each of the three lists is indexed once
//!    ([`oce_replay::PathIndex`], issue #571), so a name costs a binary search, not a scan of the
//!    list, and every answer is `resolve_path`'s. Every value is typed by what it lands on
//!    ([`crate::typing`]): an input by `InputDefinition::value_type`, an `equals` literal and an
//!    `of` value by `FrameSlots::output_types()`, a parameter by its declared type. The set's own `params` are
//!    held once and every scenario keeps only its own map ([`crate::edit_lists`]).
//! 4. **The work budgets** ([`crate::budget`]): frames, compared instants, each tolerance
//!    window's points against [`crate::CompareLimits`], bytes loaded and byte-frames, in that
//!    order, each an upper bound on what the run may ask for. They are
//!    arithmetic on what steps 1 to 3 found, so they are checked before every load but the
//!    subject's first (the work-budget note, ruling 6): an over-budget set is refused even when
//!    its edits would be.
//! 5. **The Checked load** ([`crate::checked_run`]): the subject's bytes a second time, in the
//!    execution mode a host runs, for every scenario's Checked run. A subject that only Checked
//!    refuses is `subject-load-failed` too, and the detail names the mode.
//! 6. **The parameter edits.** Each distinct effective edit list (decision 14: a scenario's map
//!    overrides the set's by resolved path; [`crate::edit_lists`]) is tried once, in the order of
//!    the first scenario that has it, on a fresh engine of each execution mode by the passes of
//!    [`crate::parameters`], so an edit no pass admits is `param-refused` here, at the first
//!    scenario holding it, before any frame of any scenario runs (owner rulings of 2026-11-10,
//!    and of 2026-11-11 for trying a list once). The run applies the same edits to its own fresh
//!    engine again, by the same deterministic passes.
//! 7. **The mutants** ([`crate::mutants`]): the bytes supplied against the set's listing and the
//!    byte bound, then each listed mutant in file order loaded, held to the subject's boundary and
//!    content id, and given every distinct edit list.
//!
//! Every refusal is a [`VerifyError`], never a failed scenario.

use std::collections::BTreeMap;

use oce_api::{
    ENGINE_VERSION, Engine, EngineVersion, ExecutionMode, InputDefinition, LoadReport, OcError,
    Value, ValueType,
};
use oce_replay::PathIndex;

use crate::bind_window::{Signal, Signals, bind_window};
use crate::edit_lists::{Edit, Edits};
use crate::limits::{MAX_LOAD_WARNINGS, VerifyLimits};
use crate::model::{Expectation, Parameter, Scenario};
use crate::mutants::{BoundMutant, SubjectBoundary};
use crate::number::Literal;
use crate::receipt::ReceiptValue;
use crate::typing::{Untyped, literal_name, type_name, typed};
use crate::vector_set::VectorSet;
use crate::verify_error::{VerifyError, VerifyErrorKind as Kind};

/// What binding learned: the subject's identity and boundary, every scenario resolved and typed,
/// and every listed mutant validated.
pub(crate) struct Bound<'a> {
    /// Pristine subject, shared only until subject replay completes.
    pub(crate) seed: Document,
    /// The same subject loaded in Checked execution, shared as `seed` is.
    pub(crate) checked: Document,
    /// The subject's content id as loaded, before any parameter edit.
    pub(crate) content_id: String,
    /// The engine version every blob and snapshot of this build records, as [`engine_version`]
    /// spells it.
    pub(crate) engine_version: String,
    /// Load-warning codes in load order, at most [`MAX_LOAD_WARNINGS`].
    pub(crate) load_warnings: Vec<String>,
    /// The number of load warnings before the cap.
    pub(crate) load_warnings_total: u64,
    /// The boundary inputs in slot order.
    pub(crate) inputs: Vec<InputDefinition>,
    /// The boundary outputs in output-slot order.
    pub(crate) outputs: Vec<String>,
    /// The parameter paths and the set's own edits, which every scenario shares.
    pub(crate) edits: Edits,
    /// One per scenario, in file order.
    pub(crate) scenarios: Vec<BoundScenario>,
    /// One per listed mutant, in file order.
    pub(crate) mutants: Vec<BoundMutant<'a>>,
}

/// One scenario, resolved and typed.
pub(crate) struct BoundScenario {
    /// Whether a `when` of the scenario names an input, so its trace must keep the inputs
    /// (decision 46).
    pub(crate) needs_inputs: bool,
    /// Per input slot, the typed steps in time order.
    pub(crate) steps: Vec<Vec<(f64, Value)>>,
    /// The scenario's own parameter edits, by row of the parameter table in ascending order; its
    /// effective list is these over the set's ([`Edits::effective`]).
    pub(crate) edits: Vec<Edit>,
    /// The expectations, in file order.
    pub(crate) expectations: Vec<BoundExpectation>,
}

pub(crate) use crate::bind_window::{BoundCheck, BoundWindow};

/// One expectation, resolved and typed.
pub(crate) enum BoundExpectation {
    /// An output equals a value, or lies inside an envelope, over a window of ticks.
    Window(BoundWindow),
    /// A warning is emitted at one tick.
    Diagnostic(BoundDiagnostic),
}

/// A diagnostic expectation at one tick.
pub(crate) struct BoundDiagnostic {
    /// The required warning cause.
    pub(crate) code: oce_api::RuntimeWarningCode,
    /// Exact authored IRI, when requested.
    pub(crate) instance_path: Option<String>,
    /// The tick.
    pub(crate) tick: u64,
    /// The class path to match.
    pub(crate) block: String,
    /// The message to match byte for byte, when given.
    pub(crate) message: Option<String>,
}

/// Load `subject` into a fresh engine that executes in `mode`.
///
/// # Errors
/// `subject-load-failed`, carrying the `DiagCode` spellings of every diagnostic the refusal has.
pub(crate) fn load(
    subject: &[u8],
    mode: ExecutionMode,
) -> Result<(Engine, LoadReport), VerifyError> {
    load_at(subject, "subject", mode)
}

/// [`load`], with a refusal at `place` (`subject`, or a commissioning reference's `cxf`).
///
/// # Errors
/// `subject-load-failed`, as [`load`] gives it.
pub(crate) fn load_at(
    subject: &[u8],
    place: &str,
    mode: ExecutionMode,
) -> Result<(Engine, LoadReport), VerifyError> {
    let mut engine = Engine::with_execution_mode(mode);
    #[cfg(test)]
    crate::reuse_tests::loaded(subject);
    match engine.load_cxf(subject) {
        Ok((report, _)) => Ok((engine, report)),
        Err(error) => Err(VerifyError::new(
            Kind::SubjectLoadFailed,
            place,
            format!("the engine refused to load the subject: {error}"),
        )
        .with_diagnostic_codes(error.all_diagnostics().map(|d| d.code.as_str()).collect())),
    }
}

/// A facade call that sets a run up refused: `replay-failed` with the cause `engine-setup`.
pub(crate) fn setup_failed(subject: impl Into<String>, call: &str, error: &OcError) -> VerifyError {
    VerifyError::new(
        Kind::ReplayFailed,
        subject,
        format!("the engine refused {call}: {error}"),
    )
    .with_cause("engine-setup")
}

/// Independent starts from one validated load, in the mode it was loaded in. Tests can substitute the
/// pre-reuse path without exposing a strategy flag to callers.
#[cfg_attr(
    test,
    allow(
        clippy::large_enum_variant,
        reason = "only the test oracle adds a second variant; keep the production seed inline"
    )
)]
pub(crate) enum Document {
    Seed(oce_api::RunSeed, #[cfg(test)] crate::reuse_tests::LiveSeed),
    #[cfg(test)]
    Reload(Vec<u8>, ExecutionMode),
}

impl Document {
    pub(crate) fn new(
        engine: Engine,
        place: &str,
        #[cfg(test)] bytes: &[u8],
    ) -> Result<Self, VerifyError> {
        #[cfg(test)]
        if crate::reuse_tests::reloading() {
            return Ok(Self::Reload(bytes.to_vec(), engine.execution_mode()));
        }
        let seed = engine
            .into_run_seed()
            .map_err(|(_, error)| setup_failed(place, "forming a run seed", &error))?;
        Ok(Self::Seed(
            seed,
            #[cfg(test)]
            crate::reuse_tests::LiveSeed::new(),
        ))
    }

    pub(crate) fn fresh(&self, place: &str) -> Result<Engine, VerifyError> {
        match self {
            Self::Seed(seed, ..) => seed
                .fresh_engine()
                .map_err(|error| setup_failed(place, "starting a fresh engine", &error)),
            #[cfg(test)]
            Self::Reload(bytes, mode) => load(bytes, *mode).map(|(engine, _)| engine),
        }
    }
}

/// Bind `set` to the subject in `subject` under `limits` (already effective).
///
/// # Errors
/// The first refusal in the order the module documentation gives.
pub(crate) fn bind<'a>(
    set: &VectorSet,
    subject: &[u8],
    supplied: &[(&'a str, &'a [u8])],
    limits: &VerifyLimits,
) -> Result<Bound<'a>, VerifyError> {
    let (engine, report) = load(subject, ExecutionMode::Reference)?;
    let content_id = engine
        .content_id()
        .map_err(|error| setup_failed("subject", "its content id", &error))?
        .to_string();
    let inputs = engine
        .input_definitions()
        .map_err(|error| setup_failed("subject", "its input definitions", &error))?;
    let slots = engine
        .frame_slots()
        .map_err(|error| setup_failed("subject", "its slot map", &error))?;
    let outputs = slots.outputs().to_vec();
    let output_types = slots.output_types().to_vec();
    drop(slots);
    boundary(&inputs, &outputs, &output_types)?;
    let params = parameter_types(&engine);
    let signals = Signals::of(&inputs, &outputs, &output_types);
    let (set_edits, scenarios) = {
        // Each list of names is indexed once, so a name costs a binary search, not a scan
        // (issue #571).
        let input_paths: Vec<&str> = inputs.iter().map(|d| d.path.as_str()).collect();
        let param_paths: Vec<&str> = params.iter().map(|(path, _)| path.as_str()).collect();
        let boundary = Boundary {
            inputs: &inputs,
            input_index: PathIndex::new(&input_paths),
            output_index: PathIndex::new(&outputs),
            outputs: &outputs,
            output_types: &output_types,
            params: &params,
            param_index: PathIndex::new(&param_paths),
            signals: &signals,
            signal_index: signals.index(),
        };
        let set_edits = match set.params() {
            Some(written) => edits(written, "params", &boundary)?,
            None => Vec::new(),
        };
        let mut scenarios = Vec::with_capacity(set.scenarios().len());
        for (index, scenario) in set.scenarios().iter().enumerate() {
            scenarios.push(bind_scenario(index, scenario, &boundary)?);
        }
        (set_edits, scenarios)
    };
    let edits = Edits {
        paths: params.into_iter().map(|(path, _)| path).collect(),
        set: set_edits,
    };
    let edit_lists = crate::edit_lists::distinct(&edits, &scenarios);
    let work = crate::budget::Work::of(set, &scenarios, edit_lists.len(), subject, supplied);
    crate::budget::check(&work, &scenarios, set.envelope(), limits)?;
    let seed = Document::new(
        engine,
        "subject",
        #[cfg(test)]
        subject,
    )?;
    let checked = crate::checked_run::document(subject)?;
    for (first, list) in edit_lists.resolved() {
        let place = format!("scenarios[{first}]");
        try_edits(&seed, &list, &place)?;
        try_edits(&checked, &list, &place).map_err(VerifyError::in_checked_execution)?;
    }
    let mutants = crate::mutants::validate(
        set.mutants().unwrap_or_default(),
        supplied,
        &SubjectBoundary {
            inputs: &inputs,
            outputs: &outputs,
            output_types: &output_types,
            content_id: &content_id,
        },
        set,
        &edit_lists,
        limits,
    )?;
    Ok(Bound {
        seed,
        checked,
        content_id,
        engine_version: engine_version(ENGINE_VERSION),
        load_warnings: report
            .warnings
            .iter()
            .take(MAX_LOAD_WARNINGS)
            .map(|warning| warning.code.as_str().to_owned())
            .collect(),
        load_warnings_total: u64::try_from(report.warnings.len()).unwrap_or(u64::MAX),
        inputs,
        outputs,
        edits,
        scenarios,
        mutants,
    })
}

/// The receipt's spelling of an engine version, `major.minor.patch` in decimal with no padding,
/// prefix or suffix. [`bind`] passes [`ENGINE_VERSION`], the version this build stamps in every
/// blob and snapshot header (decision 33, amended 2026-11-12), so the Cargo version's pre-release
/// suffix is not part of the receipt's.
pub(crate) fn engine_version(version: EngineVersion) -> String {
    let EngineVersion {
        major,
        minor,
        patch,
    } = version;
    format!("{major}.{minor}.{patch}")
}

/// Try `edits` on a fresh engine by the passes the run applies them with, so a refusal
/// is found at bind (step 6). Nothing is loaded for an empty list.
///
/// # Errors
/// `param-refused`, or `replay-failed` with the cause `engine-setup` for a facade refusal that is
/// not about an edit's value ([`crate::parameters::apply`]).
fn try_edits(
    seed: &Document,
    edits: &[(&str, ReceiptValue)],
    place: &str,
) -> Result<(), VerifyError> {
    if edits.is_empty() {
        return Ok(());
    }
    let mut engine = seed.fresh(place)?;
    crate::parameters::apply(&mut engine, edits, place)?;
    #[cfg(test)]
    crate::reuse_tests::parameters(&engine, place);
    Ok(())
}

/// Refuse a boundary a vector cannot drive or check: an Enum port (until #465) or a String
/// port, every input in slot order before every output.
///
/// # Errors
/// `enum-port-unsupported` or `unsupported-port-type` for the first such port.
pub(crate) fn boundary(
    inputs: &[InputDefinition],
    outputs: &[String],
    output_types: &[ValueType],
) -> Result<(), VerifyError> {
    let ports = inputs
        .iter()
        .map(|definition| ("input", definition.path.as_str(), definition.value_type))
        .chain(
            outputs
                .iter()
                .zip(output_types)
                .map(|(path, value_type)| ("output", path.as_str(), *value_type)),
        );
    for (direction, path, value_type) in ports {
        let kind = match value_type {
            ValueType::Real | ValueType::Integer | ValueType::Boolean => continue,
            ValueType::Enum(_) => Kind::EnumPortUnsupported,
            ValueType::String => Kind::UnsupportedPortType,
        };
        return Err(VerifyError::new(
            kind,
            "subject",
            format!(
                "boundary {direction} {path} is {}; a vector set drives and checks Real, Integer and Boolean ports only",
                type_name(value_type)
            ),
        )
        .with_path(path));
    }
    Ok(())
}

/// Every parameter's canonical path and declared type, sorted by path bytes, one row per path
/// (the first, as `set_param` addresses it, where a table repeats one).
pub(crate) fn parameter_types(engine: &Engine) -> Vec<(String, ValueType)> {
    let mut params: Vec<(String, ValueType)> = engine
        .params()
        .iter()
        .map(|(path, _, declared)| (path, declared.value_type))
        .collect();
    // A stable sort keeps a repeated path's first row first, and `dedup_by` keeps that one.
    params.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
    params.dedup_by(|later, earlier| later.0 == earlier.0);
    params
}

/// The subject's boundary and parameters, as every scenario binds against them, each list of
/// names indexed once for the one name rule.
pub(crate) struct Boundary<'a> {
    inputs: &'a [InputDefinition],
    input_index: PathIndex<'a>,
    pub(crate) outputs: &'a [String],
    pub(crate) output_index: PathIndex<'a>,
    pub(crate) output_types: &'a [ValueType],
    params: &'a [(String, ValueType)],
    param_index: PathIndex<'a>,
    /// The inputs and outputs together, for a `when` name.
    signals: &'a Signals,
    signal_index: PathIndex<'a>,
}

/// The names of one kind of target, for the three refusals of the name rule.
pub(crate) struct Names {
    pub(crate) what: &'static str,
    pub(crate) unknown: Kind,
    pub(crate) ambiguous: Kind,
}

const INPUTS: Names = Names {
    what: "boundary input",
    unknown: Kind::UnknownInput,
    ambiguous: Kind::AmbiguousInput,
};

pub(crate) const OUTPUTS: Names = Names {
    what: "boundary output",
    unknown: Kind::UnknownOutput,
    ambiguous: Kind::AmbiguousOutput,
};

const PARAMETERS: Names = Names {
    what: "parameter",
    unknown: Kind::ParamPathUnknown,
    ambiguous: Kind::ParamPathAmbiguous,
};

/// Resolve `name` against an indexed list by the one name rule, refusing at `subject`.
pub(crate) fn resolve(
    index: &PathIndex<'_>,
    name: &str,
    names: &Names,
    subject: &str,
) -> Result<usize, VerifyError> {
    index.resolve(name).map_err(|candidates| {
        if candidates.is_empty() {
            VerifyError::new(
                names.unknown,
                subject,
                format!(
                    "`{name}` matches no {}, by exact path or by suffix",
                    names.what
                ),
            )
        } else {
            VerifyError::new(
                names.ambiguous,
                subject,
                format!(
                    "`{name}` matches {} {}s: {}",
                    candidates.len(),
                    names.what,
                    candidates.join(", ")
                ),
            )
            .with_candidates(candidates)
        }
    })
}

/// Type `literal` by `value_type`, refusing at `subject` about `path`.
pub(crate) fn typed_at(
    literal: Literal,
    value_type: ValueType,
    subject: &str,
    path: &str,
) -> Result<ReceiptValue, VerifyError> {
    typed(literal, value_type).map_err(|untyped| {
        let (kind, why) = match untyped {
            Untyped::Mismatch => (Kind::ValueTypeMismatch, "does not take"),
            Untyped::NotRepresentable => (
                Kind::ValueNotRepresentable,
                "requires magnitude at most 2^53 for",
            ),
        };
        VerifyError::new(
            kind,
            subject,
            format!(
                "{path} is {}, which {why} {}",
                type_name(value_type),
                literal_name(literal)
            ),
        )
        .with_path(path)
    })
}

/// One `params` map resolved to rows of the parameter table and typed, at `place` (`params` or
/// `scenarios[i].params`), by row in ascending order, which is path order.
fn edits(
    written: &[Parameter],
    place: &str,
    boundary: &Boundary<'_>,
) -> Result<Vec<Edit>, VerifyError> {
    let mut resolved: BTreeMap<usize, (ReceiptValue, &str)> = BTreeMap::new();
    for param in written {
        let subject = format!("{place}.{}", param.path());
        let row = resolve(&boundary.param_index, param.path(), &PARAMETERS, &subject)?;
        let (path, value_type) = &boundary.params[row];
        if let Some((_, first)) = resolved.get(&row) {
            return Err(VerifyError::new(
                Kind::ParamPathDuplicate,
                subject,
                format!(
                    "`{}` and `{first}` both name parameter {path}",
                    param.path()
                ),
            )
            .with_path(path.clone()));
        }
        let value = typed_at(param.value(), *value_type, &subject, path)?;
        resolved.insert(row, (value, param.path()));
    }
    Ok(resolved
        .into_iter()
        .map(|(row, (value, _))| (row, value))
        .collect())
}

fn bind_scenario(
    index: usize,
    scenario: &Scenario,
    boundary: &Boundary<'_>,
) -> Result<BoundScenario, VerifyError> {
    let steps = bind_inputs(index, scenario, boundary)?;
    let mut expectations = Vec::with_capacity(scenario.expectations().len());
    for (position, expectation) in scenario.expectations().iter().enumerate() {
        let place = format!("scenarios[{index}].expect[{position}]");
        expectations.push(match expectation {
            Expectation::Window(window) => BoundExpectation::Window(bind_window(
                window,
                &place,
                boundary,
                boundary.signals,
                &boundary.signal_index,
            )?),
            Expectation::Diagnostic(instant) => BoundExpectation::Diagnostic(BoundDiagnostic {
                code: instant.code(),
                instance_path: instant.instance_path().map(str::to_owned),
                tick: instant.tick(),
                block: instant.block().to_owned(),
                message: instant.message().map(str::to_owned),
            }),
        });
    }
    let own = match scenario.params() {
        Some(written) => edits(written, &format!("scenarios[{index}].params"), boundary)?,
        None => Vec::new(),
    };
    let needs_inputs = expectations.iter().any(|expectation| {
        matches!(expectation, BoundExpectation::Window(window)
            if window.when.iter().any(|signal| matches!(signal, Signal::Input(_))))
    });
    Ok(BoundScenario {
        needs_inputs,
        steps,
        edits: own,
        expectations,
    })
}

/// The name that supplied an input slot, and the slot's typed steps.
type Supplied<'a> = (&'a str, Vec<(f64, Value)>);

/// A scenario's inputs, one typed step list per input slot.
fn bind_inputs(
    index: usize,
    scenario: &Scenario,
    boundary: &Boundary<'_>,
) -> Result<Vec<Vec<(f64, Value)>>, VerifyError> {
    let inputs = boundary.inputs;
    // Per slot: the name that supplied it, and its typed steps.
    let mut by_slot: Vec<Option<Supplied<'_>>> = vec![None; inputs.len()];
    for input in scenario.inputs() {
        let place = format!("scenarios[{index}].inputs.{}", input.name());
        let slot = resolve(&boundary.input_index, input.name(), &INPUTS, &place)?;
        let definition = &inputs[slot];
        if let Some((first, _)) = &by_slot[slot] {
            return Err(VerifyError::new(
                Kind::DuplicateInput,
                place,
                format!(
                    "`{}` and `{first}` both name boundary input {}",
                    input.name(),
                    definition.path
                ),
            )
            .with_path(definition.path.clone()));
        }
        let mut steps = Vec::with_capacity(input.steps().len());
        for (position, step) in input.steps().iter().enumerate() {
            let subject = if input.is_constant() {
                place.clone()
            } else {
                format!("{place}[{position}].value")
            };
            let value = typed_at(
                step.value(),
                definition.value_type,
                &subject,
                &definition.path,
            )?;
            steps.push((step.time_s(), value.engine_value()));
        }
        by_slot[slot] = Some((input.name(), steps));
    }
    let mut lists = Vec::with_capacity(inputs.len());
    for (definition, supplied) in inputs.iter().zip(by_slot) {
        let Some((_, steps)) = supplied else {
            return Err(VerifyError::new(
                Kind::InputNotSupplied,
                format!("scenarios[{index}].inputs"),
                format!(
                    "no input of the scenario supplies boundary input {}",
                    definition.path
                ),
            )
            .with_path(definition.path.clone()));
        };
        lists.push(steps);
    }
    Ok(lists)
}

#[cfg(test)]
#[path = "bind_tests.rs"]
mod tests;
