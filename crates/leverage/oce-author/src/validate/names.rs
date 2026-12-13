//! Sequence-level checks: the sequence shape, declared names and their uniqueness,
//! `derived_from`, sequence parameter types and values, and boundary semantic slots and bounds.

use std::collections::BTreeMap;

use crate::counted::Counted;
use crate::model::Sequence;

use super::bounds::boundary_bound_problems;
use super::members::parameter_problem;
use super::semantic::boundary_problems;
use super::{
    Anchor, DUPLICATE_NAME, EMPTY_SEQUENCE, Findings, INVALID_NAME, INVALID_PROVENANCE_ID,
    INVALID_SEMANTIC_POINT,
};

/// The largest magnitude up to which every Integer has an exact Real: 2^53. Above it some do not
/// (2^53 + 1 rounds to 2^53), so an Integer literal on a Real parameter may load as a value the
/// author never wrote; stage 1 refuses every one above the bound
/// (`parameter-out-of-range`).
pub const MAX_EXACT_INTEGER: i64 = 1 << 53;

/// Whether an Integer literal converts to a Real without rounding (|v| <= 2^53).
pub(crate) fn exact_as_real(value: i64) -> bool {
    value.unsigned_abs() <= MAX_EXACT_INTEGER.unsigned_abs()
}

/// The detail of an inexact Integer-to-Real conversion.
pub(crate) fn inexact_detail(what: &str, value: i64) -> String {
    format!(
        "{what}: the Integer {value} on a Real exceeds 2^53 ({MAX_EXACT_INTEGER}) in magnitude, \
         so its Real may round; write the Real you mean"
    )
}

/// Mirrors `oce_diag::IDENTIFIER_BYTES`, which the facade does not re-export. The CXF
/// reader shortens longer subjects before stage 2 can recover their declaration and span.
const MAX_IDENTITY_BYTES: usize = 512;

/// Check the emitter's flat IRI shapes after resolving all names. Every connection refers to
/// one of these declarations or ports. An array's emitted base is shorter than its flattened
/// assignments; check the elements too, since the reader can name them individually.
pub(super) fn check_identities(
    sequence: &Sequence,
    namespace: &str,
    ports: &[Option<oce_api::ClassPorts>],
    findings: &mut Findings,
) {
    let root = namespace.len() + sequence.qualified_name().len();
    let mut check = |anchor, subject: &str, bytes| {
        if bytes > MAX_IDENTITY_BYTES {
            findings.error(
                anchor,
                INVALID_NAME,
                subject,
                format!(
                    "the qualified identity is {bytes} bytes long; at most {MAX_IDENTITY_BYTES} \
                     are allowed including the namespace and root prefix"
                ),
            );
        }
    };
    check(Anchor::Sequence, "sequence", root);
    if root > MAX_IDENTITY_BYTES {
        return;
    }
    for (anchor, _, name) in declarations(sequence) {
        check(anchor, name.as_str(), root + 1 + name.as_str().len());
    }
    for (i, (block, resolved)) in sequence.blocks.iter().zip(ports).enumerate() {
        let base = root + 1 + block.name.as_str().len();
        if base > MAX_IDENTITY_BYTES {
            continue; // Already reported on the block.
        }
        for (j, assignment) in block.assignments.iter().enumerate() {
            let member = assignment.name.as_str();
            let bytes = base + 1 + member.len();
            if bytes > MAX_IDENTITY_BYTES {
                check(
                    Anchor::Block(i, Some(j)),
                    &format!("{}.{member}", block.name),
                    bytes,
                );
            }
        }
        // A width-driven interface may have a million ports. One longest port proves
        // the bound for both sides without producing a finding per generated port.
        if let Some(ports) = resolved
            && let Some(port) = ports
                .inputs
                .iter()
                .chain(&ports.outputs)
                .max_by_key(|p| p.name.len())
        {
            let bytes = base + 1 + port.name.len();
            if bytes > MAX_IDENTITY_BYTES {
                let declared = block
                    .ports
                    .iter()
                    .position(|p| p.name.as_str() == port.name);
                if let Some(j) = declared {
                    check(
                        Anchor::Port(i, j),
                        &format!("{}.{}", block.name, port.name),
                        bytes,
                    );
                } else {
                    // Generated ports have no declaration of their own in the source map.
                    check(Anchor::Block(i, None), block.name.as_str(), bytes);
                }
            }
        }
    }
}

pub(super) fn check(sequence: &Sequence, findings: &mut Findings) {
    if let Err(error) = sequence.name.check() {
        findings.error(
            Anchor::Sequence,
            INVALID_NAME,
            "sequence",
            format!("sequence name `{}`: {error}", sequence.name),
        );
    }
    if sequence.blocks.is_empty() {
        findings.error(
            Anchor::Sequence,
            EMPTY_SEQUENCE,
            "sequence",
            "the sequence has no blocks; it must contain at least one",
        );
    }
    if let Some(id) = &sequence.derived_from
        && let Err(error) = id.check()
    {
        findings.error(
            Anchor::DerivedFrom,
            INVALID_PROVENANCE_ID,
            "derived_from",
            format!("`{id}`: {error}"),
        );
    }

    check_declarations(sequence, findings);
    check_values(sequence, findings);
}

fn declarations(
    sequence: &Sequence,
) -> impl Iterator<Item = (Anchor, &'static str, &crate::Identifier)> {
    sequence
        .params
        .iter()
        .enumerate()
        .map(|(i, p)| (Anchor::Param(i), "parameter", &p.name))
        .chain(
            sequence
                .inputs
                .iter()
                .enumerate()
                .map(|(i, b)| (Anchor::Input(i), "input", &b.name)),
        )
        .chain(
            sequence
                .outputs
                .iter()
                .enumerate()
                .map(|(i, b)| (Anchor::Output(i), "output", &b.name)),
        )
        .chain(
            sequence
                .blocks
                .iter()
                .enumerate()
                .map(|(i, b)| (Anchor::Block(i, None), "block", &b.name)),
        )
}

fn check_declarations(sequence: &Sequence, findings: &mut Findings) {
    let mut first_seen: BTreeMap<Counted<&str>, &str> = BTreeMap::new();
    for (position, kind, name) in declarations(sequence) {
        if let Err(error) = name.check() {
            findings.error(
                position,
                INVALID_NAME,
                name.as_str(),
                format!("{kind} name `{name}`: {error}"),
            );
        }
        if let Some(earlier) = first_seen.get(&Counted(name.as_str())) {
            findings.error(
                position,
                DUPLICATE_NAME,
                name.as_str(),
                format!(
                    "{kind} `{name}` repeats the name of an earlier {earlier}; names are unique across parameters, inputs, outputs and blocks"
                ),
            );
        } else {
            first_seen.insert(Counted(name.as_str()), kind);
        }
    }
}

fn check_values(sequence: &Sequence, findings: &mut Findings) {
    for (index, param) in sequence.params.iter().enumerate() {
        if let Some((code, detail)) = parameter_problem(param) {
            findings.error(Anchor::Param(index), code, param.name.as_str(), detail);
        }
    }

    let boundaries = sequence
        .inputs
        .iter()
        .enumerate()
        .map(|(i, b)| (Anchor::Input(i), b))
        .chain(
            sequence
                .outputs
                .iter()
                .enumerate()
                .map(|(i, b)| (Anchor::Output(i), b)),
        );
    for (position, boundary) in boundaries {
        for problem in boundary_problems(boundary) {
            findings.error(
                position,
                INVALID_SEMANTIC_POINT,
                boundary.name.as_str(),
                problem,
            );
        }
        for (code, detail) in boundary_bound_problems(boundary) {
            findings.error(position, code, boundary.name.as_str(), detail);
        }
    }
}
