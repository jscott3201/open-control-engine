//! Check authored declarations before specialization, including those the current binding disables.

use std::collections::BTreeSet;

use super::index::{Declared, Ports};
use super::{
    Anchor, DUPLICATE_NAME, Findings, INVALID_BOUND, INVALID_GUARD, INVALID_NAME, UNKNOWN_PORT,
    bounds,
};
use crate::counted::Counted;
use crate::guard::{Spelling, translate};
use crate::model::{Sequence, SignalType};

pub(super) fn check(
    sequence: &Sequence,
    declared: &Declared<'_>,
    ports: &[Option<Ports<'_>>],
    findings: &mut Findings,
) {
    if !crate::identifier::valid_root_prefix(&sequence.root_prefix) {
        findings.error(
            Anchor::Sequence,
            INVALID_NAME,
            "sequence",
            "invalid dot-separated root qualifier",
        );
    }
    let lookup = |name: &str| {
        declared
            .params
            .get(name)
            .map(|i| Some(&sequence.params[i].value_type))
            .ok_or("unknown guard parameter")
    };
    let declarations = sequence
        .inputs
        .iter()
        .enumerate()
        .map(|(i, b)| (Anchor::Input(i), &b.name, &b.guard))
        .chain(
            sequence
                .outputs
                .iter()
                .enumerate()
                .map(|(i, b)| (Anchor::Output(i), &b.name, &b.guard)),
        )
        .chain(
            sequence
                .blocks
                .iter()
                .enumerate()
                .map(|(i, b)| (Anchor::Block(i, None), &b.name, &b.guard)),
        );
    for (at, name, guard) in declarations {
        if let Some(expression) = guard
            && let Err(detail) = translate(expression, Spelling::Author, &lookup)
        {
            findings.error(at, INVALID_GUARD, name.as_str(), detail);
        }
    }
    for (i, block) in sequence.blocks.iter().enumerate() {
        let mut seen = BTreeSet::new();
        for (j, port) in block.ports.iter().enumerate() {
            let at = Anchor::Port(i, j);
            let name = port.name.as_str();
            let subject = format!("{}.{}", block.name, name);
            if !seen.insert(Counted(name)) {
                findings.error(at, DUPLICATE_NAME, &subject, "port bounds declared twice");
            }
            if port.min.is_none() && port.max.is_none() {
                findings.error(
                    at,
                    INVALID_BOUND,
                    &subject,
                    "a port override requires a minimum or maximum",
                );
            }
            let Some(resolved) = ports.get(i).and_then(Option::as_ref) else {
                continue;
            };
            let Some(configured) = resolved
                .inputs
                .get(name)
                .or_else(|| resolved.outputs.get(name))
            else {
                findings.error(
                    at,
                    UNKNOWN_PORT,
                    &subject,
                    "port is absent from the configured block",
                );
                continue;
            };
            for (code, detail) in bounds::problems(
                &subject,
                "port",
                SignalType::from_port(configured.kind),
                port.min,
                port.max,
            ) {
                findings.error(at, code, &subject, detail);
            }
        }
    }
}
