//! Block checks: class lookup, parameter lookup, unit suffixes against declared units, kinds,
//! references and the catalog rules, then the block's resolved ports for the connection checks.
//!
//! The catalog rules are not re-implemented: the assignments that pass the author-side checks
//! are handed to [`ClassPortsBudget::resolve`], which runs the load gate's own parameter checks.
//! Only the two sequence budget refusals report `resource-limit-exceeded` and end the pass.
//! A truncated parameter diagnostic list is a block-local refusal (see [`engine_finding`]).
//! Unknown classes map to `class-not-found`, naming collisions to `duplicate-name` and other
//! unnameable tables to `parameter-out-of-range`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use oce_api::{ClassPorts, ClassPortsBudget, ClassPortsError, Diagnostic, Value, ValueType};

use crate::counted::Counted;
use crate::json::wire_string_len;
use crate::model::{Assignment, Block, Literal, ParamValue, ParameterType, Sequence};
use crate::wire::MAX_WIRE_STRING_BYTES;

use super::catalog::{ClassView, enum_type, lookup_class, lookup_parameter};
use super::index::Declared;
use super::members::{constant_member, enum_ordinal, parameter_enum, parameter_problem};
use super::names::{exact_as_real, inexact_detail};
use super::suffixes;
use super::{
    Anchor, CLASS_NOT_AUTHORABLE, CLASS_NOT_FOUND, DUPLICATE_NAME, DUPLICATE_PARAMETER, Findings,
    NON_FINITE_PARAMETER, PARAMETER_KIND_MISMATCH, PARAMETER_NOT_SETTABLE, PARAMETER_OUT_OF_RANGE,
    STAGE_ONE_CODES, UNIT_SUFFIX_MISMATCH, UNKNOWN_ENUM_LITERAL, UNKNOWN_PARAMETER,
    UNKNOWN_PARAMETER_REFERENCE,
};

/// Check every block; return each block's resolved ports, or `None` where they are unknown (an
/// unknown class, a refused parameter table, or an assignment withheld by an author-side
/// finding, which could change the port widths). Stop the pass on exhaustion.
pub(super) fn check(
    sequence: &Sequence,
    declared: &Declared<'_>,
    findings: &mut Findings,
) -> Result<Vec<Option<ClassPorts>>, Exhausted> {
    let mut budget = ClassPortsBudget::default();
    sequence
        .blocks
        .iter()
        .enumerate()
        .map(|(index, block)| check_block(sequence, declared, index, block, findings, &mut budget))
        .collect()
}

/// The crossing block already recorded its finding; no partial index may be used.
pub(super) struct Exhausted;

/// Why an assignment was withheld from the class-rule check.
struct Refusal {
    code: &'static str,
    detail: String,
}

fn refuse(code: &'static str, detail: String) -> Refusal {
    Refusal { code, detail }
}

fn check_block(
    sequence: &Sequence,
    declared: &Declared<'_>,
    index: usize,
    block: &Block,
    findings: &mut Findings,
    budget: &mut ClassPortsBudget,
) -> Result<Option<ClassPorts>, Exhausted> {
    let block_position = Anchor::Block(index, None);
    let Some(class) = lookup_class(&block.class_path) else {
        findings.error(
            block_position,
            CLASS_NOT_FOUND,
            block.name.as_str(),
            format!(
                "block `{}` names class `{}`, which the catalog does not register",
                block.name, block.class_path
            ),
        );
        return Ok(None);
    };
    if class.entry.reserved {
        findings.error(
            block_position,
            CLASS_NOT_AUTHORABLE,
            block.name.as_str(),
            format!(
                "block `{}` names `{}`, an engine-reserved lowering identity no author may use",
                block.name, block.class_path
            ),
        );
    }

    let mut seen = BTreeSet::new();
    let mut withheld = BTreeSet::new();
    let mut table: Vec<(&str, Value)> = Vec::new();
    for (j, assignment) in block.assignments.iter().enumerate() {
        let name = assignment.name.as_str();
        let outcome = if seen.insert(Counted(name)) {
            judge(sequence, declared, &class, block, assignment)
        } else {
            Err(refuse(
                DUPLICATE_PARAMETER,
                format!("block `{}` assigns `{name}` more than once", block.name),
            ))
        };
        match outcome {
            Ok(Some(value)) => table.push((name, value)),
            Ok(None) => {
                withheld.insert(Counted(name));
            }
            Err(refusal) => {
                withheld.insert(Counted(name));
                findings.error(
                    Anchor::Block(index, Some(j)),
                    refusal.code,
                    format!("{}.{name}", block.name),
                    refusal.detail,
                );
            }
        }
    }

    let probe = budget.resolve(class.entry.class_path, &table);
    map_probe(block, index, &withheld, probe, findings)
}

fn map_probe(
    block: &Block,
    index: usize,
    withheld: &BTreeSet<Counted<&str>>,
    probe: Result<ClassPorts, ClassPortsError>,
    findings: &mut Findings,
) -> Result<Option<ClassPorts>, Exhausted> {
    let block_position = Anchor::Block(index, None);
    Ok(match probe {
        Ok(ports) => withheld.is_empty().then_some(ports),
        Err(
            error @ (ClassPortsError::ConstructedWordsExceeded { .. }
            | ClassPortsError::ScalarPortsExceeded { .. }),
        ) => {
            findings.error(
                block_position,
                super::RESOURCE_LIMIT_EXCEEDED,
                block.name.as_str(),
                format!("block `{}`: {error}", block.name),
            );
            return Err(Exhausted);
        }
        Err(ClassPortsError::InvalidParameters { diagnostics, .. }) => {
            let mut assigned: BTreeMap<Counted<&str>, usize> = BTreeMap::new();
            for (j, assignment) in block.assignments.iter().enumerate() {
                assigned
                    .entry(Counted(assignment.name.as_str()))
                    .or_insert(j);
            }
            for diagnostic in &diagnostics {
                if let Some(mapped) = engine_finding(block, index, &assigned, withheld, diagnostic)
                {
                    findings.error(mapped.anchor, mapped.code, mapped.subject, mapped.detail);
                }
            }
            None
        }
        Err(ClassPortsError::UnknownClass { class_path, .. }) => {
            findings.error(
                block_position,
                CLASS_NOT_FOUND,
                block.name.as_str(),
                format!(
                    "block `{}` names class `{class_path}`, which the catalog does not register",
                    block.name
                ),
            );
            None
        }
        Err(collision @ ClassPortsError::NameCollision { .. }) => {
            let owner = oce_api::quoted_identifier(block.name.as_str());
            findings.error(
                block_position,
                DUPLICATE_NAME,
                block.name.as_str(),
                format!("block `{owner}` of class {collision}"),
            );
            None
        }
        // `Unresolvable`, and any refusal a later facade adds: the table cannot be built into
        // nameable ports, which is a parameter defect of this block.
        Err(other) => {
            findings.error(
                block_position,
                PARAMETER_OUT_OF_RANGE,
                block.name.as_str(),
                format!(
                    "block `{}`: its parameters cannot be built into ports: {other}",
                    block.name
                ),
            );
            None
        }
    })
}

/// One engine diagnostic mapped onto the model.
pub(super) struct EngineFinding {
    pub(super) anchor: Anchor,
    pub(super) code: &'static str,
    pub(super) subject: String,
    pub(super) detail: String,
}

/// Map one parameter diagnostic to the first assignment the message backticks (`block.param`),
/// else the block. Keep stage-1 codes except `resource-limit-exceeded`: here it closes a
/// truncated parameter list, not the sequence pass. Like codes outside the stage-1 list it
/// maps to `parameter-out-of-range` naming the engine code. `None` when the message names
/// an assignment the author side already reported or withheld.
pub(super) fn engine_finding(
    block: &Block,
    index: usize,
    assigned: &BTreeMap<Counted<&str>, usize>,
    withheld: &BTreeSet<Counted<&str>>,
    diagnostic: &Diagnostic,
) -> Option<EngineFinding> {
    let named = backticked(&diagnostic.message);
    if named
        .iter()
        .any(|token| withheld.contains(&Counted(*token)))
    {
        return None;
    }
    let engine_code = diagnostic.code.as_str();
    let (code, prefix) = if diagnostic.code != oce_api::DiagCode::ResourceLimitExceeded
        && STAGE_ONE_CODES.contains(&engine_code)
    {
        (engine_code, String::new())
    } else {
        (
            PARAMETER_OUT_OF_RANGE,
            format!("engine code `{engine_code}`: "),
        )
    };
    let (anchor, subject) = match named
        .iter()
        .find_map(|token| assigned.get(&Counted(*token)))
    {
        Some(&j) => (
            Anchor::Block(index, Some(j)),
            format!("{}.{}", block.name, block.assignments[j].name),
        ),
        None => (Anchor::Block(index, None), block.name.as_str().to_owned()),
    };
    Some(EngineFinding {
        anchor,
        code,
        subject,
        detail: format!("block `{}`: {prefix}{}", block.name, diagnostic.message),
    })
}

/// The backticked tokens of an engine message, in order.
fn backticked(message: &str) -> Vec<&str> {
    message.split('`').skip(1).step_by(2).collect()
}

/// Judge one assignment. `Ok(Some(value))` passes it to the class rules; `Ok(None)` withholds it
/// silently because a finding elsewhere already covers it (a broken sequence parameter it
/// references); `Err` is a finding on the assignment. The text form's unit suffix on the value,
/// and the written number a scaled one keeps, are judged against the value and the parameter's
/// declared unit before the value is.
fn judge(
    sequence: &Sequence,
    declared: &Declared<'_>,
    class: &ClassView,
    block: &Block,
    assignment: &Assignment,
) -> Result<Option<Value>, Refusal> {
    let name = assignment.name.as_str();
    let value = &assignment.value;
    // A reserved lowering identity takes no authored parameter at all (#440: `settable` is false
    // only there), so every assignment on one is unsettable, whether or not the name exists.
    if class.entry.reserved {
        return Err(refuse(
            PARAMETER_NOT_SETTABLE,
            format!(
                "`{}` is an engine-reserved lowering identity; no author may assign its parameter `{name}`",
                block.class_path
            ),
        ));
    }
    let Some(parameter) = lookup_parameter(class.metadata, name) else {
        return Err(refuse(
            UNKNOWN_PARAMETER,
            format!(
                "`{}` has no parameter `{name}`; array parameters are assigned per element (`k_1`)",
                block.class_path
            ),
        ));
    };
    if !parameter.settable {
        return Err(refuse(
            PARAMETER_NOT_SETTABLE,
            format!(
                "parameter `{name}` of `{}` cannot be assigned by an author",
                block.class_path
            ),
        ));
    }
    if (assignment.suffix.is_some() || assignment.scaled_from.is_some())
        && let Some(detail) = suffixes::problem(
            &format!("parameter `{name}` of `{}`", block.class_path),
            suffixes::declared_unit(&block.class_path, parameter),
            value,
            assignment.suffix.as_deref(),
            assignment.scaled_from.as_ref(),
        )
    {
        return Err(refuse(UNIT_SUFFIX_MISMATCH, detail));
    }
    let expected = parameter.value_type;
    let mismatch = |found: &str| {
        refuse(
            PARAMETER_KIND_MISMATCH,
            format!(
                "parameter `{name}` of `{}` takes {}; the value is {found}",
                block.class_path,
                kind_name(expected)
            ),
        )
    };
    let literal = match value {
        ParamValue::Literal(literal) => literal,
        ParamValue::Ref(target) => {
            let Some(param) = declared
                .params
                .get(target.as_str())
                .map(|i| &sequence.params[i])
            else {
                return Err(refuse(
                    UNKNOWN_PARAMETER_REFERENCE,
                    format!("`{name}` references `{target}`, which is not a sequence parameter"),
                ));
            };
            if parameter_problem(param).is_some() {
                // The sequence parameter carries its own finding; withhold this assignment.
                return Ok(None);
            }
            return match (expected, &param.value_type, &param.value) {
                (ValueType::Real, ParameterType::Real, Literal::Real(v)) => {
                    Ok(Some(Value::Real(*v)))
                }
                // A Real sequence parameter widens its Integer literal, as CDL does (exactly: its
                // own check refused an Integer above 2^53).
                (ValueType::Real, ParameterType::Real, Literal::Integer(v)) => {
                    Ok(Some(Value::Real(*v as f64)))
                }
                (ValueType::Real, ParameterType::Integer, Literal::Integer(v))
                    if !exact_as_real(*v) =>
                {
                    Err(refuse(
                        PARAMETER_OUT_OF_RANGE,
                        inexact_detail(&format!("parameter `{name}` (via `{target}`)"), *v),
                    ))
                }
                (
                    ValueType::Real | ValueType::Integer,
                    ParameterType::Integer,
                    Literal::Integer(v),
                ) => Ok(Some(Value::Integer(*v))),
                // An Integer sequence parameter holding a constant-package member grounds to its
                // Integer, which the parameter's own check resolved.
                (ValueType::Integer, ParameterType::Integer, Literal::Member(member)) => {
                    Ok(constant_member(member, name).ok().map(Value::Integer))
                }
                (ValueType::Boolean, ParameterType::Boolean, Literal::Boolean(v)) => {
                    Ok(Some(Value::Boolean(*v)))
                }
                // An enumeration reference type-checks by class identity (importer note,
                // decision 2), then grounds to the member's ordinal.
                (ValueType::Enum(class), ParameterType::Enum(_), Literal::Member(member))
                    if parameter_enum(&param.value_type)
                        .ok()
                        .flatten()
                        .and_then(|row| row.id)
                        == Some(class) =>
                {
                    Ok(enum_type(expected)
                        .and_then(|row| enum_ordinal(member, row).ok())
                        .map(|ordinal| Value::Enum { class, ordinal }))
                }
                (_, declared, _) => Err(mismatch(&format!(
                    "a reference to the {} sequence parameter `{target}`",
                    declared.as_str()
                ))),
            };
        }
    };
    match (expected, literal) {
        (ValueType::Real, Literal::Real(v)) if !v.is_finite() => Err(refuse(
            NON_FINITE_PARAMETER,
            format!("parameter `{name}` must be finite; the value is {v}"),
        )),
        (ValueType::Real, Literal::Real(v)) => Ok(Some(Value::Real(*v))),
        (ValueType::Real, Literal::Integer(v)) if !exact_as_real(*v) => Err(refuse(
            PARAMETER_OUT_OF_RANGE,
            inexact_detail(&format!("parameter `{name}`"), *v),
        )),
        (ValueType::Real | ValueType::Integer, Literal::Integer(v)) => Ok(Some(Value::Integer(*v))),
        (ValueType::Boolean, Literal::Boolean(v)) => Ok(Some(Value::Boolean(*v))),
        (ValueType::String, Literal::Text(v)) => match text_problem(v) {
            Some(problem) => Err(refuse(
                PARAMETER_OUT_OF_RANGE,
                format!("parameter `{name}`: the string {problem}"),
            )),
            None => Ok(Some(Value::String(Arc::from(v.as_str())))),
        },
        (ValueType::Enum(class_id), Literal::Member(member)) => {
            let Some(enum_type) = enum_type(expected) else {
                return Err(refuse(
                    UNKNOWN_ENUM_LITERAL,
                    format!("parameter `{name}` takes an enumeration whose members are not known"),
                ));
            };
            match enum_ordinal(member, enum_type) {
                Ok(ordinal) => Ok(Some(Value::Enum {
                    class: class_id,
                    ordinal,
                })),
                Err(detail) => Err(refuse(UNKNOWN_ENUM_LITERAL, detail)),
            }
        }
        // A constant-package member on an Integer parameter grounds to its Integer (importer
        // note, decision 10); an enumeration member there is a kind mismatch.
        (ValueType::Integer, Literal::Member(member)) => {
            match constant_member(
                member,
                &format!("parameter `{name}` of `{}`", block.class_path),
            ) {
                Ok(value) => Ok(Some(Value::Integer(value))),
                Err((code, detail)) => Err(refuse(code, detail)),
            }
        }
        (_, found) => Err(mismatch(found.kind_name())),
    }
}

/// Why a String value cannot be carried by the wire form or the text form, if it cannot: a
/// control character other than line feed, a bidirectional override or isolate (the text form
/// refuses them, issue #482), or more than [`MAX_WIRE_STRING_BYTES`] bytes as written (escapes
/// counted). A validate-clean model therefore always reads back from its own wire bytes and text.
fn text_problem(text: &str) -> Option<String> {
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Some("carries a control character other than a line feed".to_owned());
    }
    if text.chars().any(crate::text::is_bidi_control) {
        return Some("carries a bidirectional override or isolate".to_owned());
    }
    let written = wire_string_len(text);
    (written > MAX_WIRE_STRING_BYTES).then(|| {
        format!(
            "is {written} bytes as written; the wire form carries at most {MAX_WIRE_STRING_BYTES}"
        )
    })
}

fn kind_name(value_type: ValueType) -> &'static str {
    match value_type {
        ValueType::Real => "a Real (or an Integer literal)",
        ValueType::Integer => "an Integer",
        ValueType::Boolean => "a Boolean",
        ValueType::String => "a String",
        ValueType::Enum(_) => "an enumeration member",
    }
}

#[cfg(test)]
#[path = "blocks_tests.rs"]
mod tests;
