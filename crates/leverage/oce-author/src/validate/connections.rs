//! Connection checks: endpoint syntax, what each endpoint names, and port names against the
//! ports the catalog resolves for each block as configured (#440).

use std::collections::BTreeMap;

use crate::counted::Counted;
use crate::identifier::check_identifier_syntax;
use crate::model::{Endpoint, Sequence};

use super::index::{Declared, Ports};

use super::{
    Anchor, Findings, MALFORMED_CONNECTION, SINGLE_ASSIGNMENT, UNKNOWN_PORT, UNKNOWN_SOURCE,
    UNKNOWN_TARGET,
};

/// Which end of a connection.
#[derive(Clone, Copy)]
enum End {
    Source,
    Target,
}

impl End {
    fn word(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Target => "target",
        }
    }
}

pub(super) fn check(
    sequence: &Sequence,
    declared: &Declared<'_>,
    ports: &[Option<Ports<'_>>],
    findings: &mut Findings,
) {
    // The first certain driver of each certain target. The engine counts all other
    // drivers after it specializes the graph.
    let mut driven: BTreeMap<(Counted<&str>, Counted<&str>), usize> = BTreeMap::new();
    for (index, connection) in sequence.connections.iter().enumerate() {
        let position = Anchor::Connection(index);
        let subject = format!("connection[{index}]");
        let spelled = connection.spelling();
        let mut well_formed = true;
        for (end, endpoint) in [
            (End::Source, &connection.source),
            (End::Target, &connection.target),
        ] {
            if let Some(problem) = syntax_problem(endpoint) {
                well_formed = false;
                findings.error(
                    position,
                    MALFORMED_CONNECTION,
                    subject.as_str(),
                    format!("`{spelled}`: the {} {problem}", end.word()),
                );
            }
        }
        if !well_formed {
            continue;
        }
        if connection.source == connection.target {
            findings.error(
                position,
                MALFORMED_CONNECTION,
                subject.as_str(),
                format!("`{spelled}` connects an endpoint to itself"),
            );
            continue;
        }
        let mut certain = true;
        for (end, endpoint) in [
            (End::Source, &connection.source),
            (End::Target, &connection.target),
        ] {
            match resolve(sequence, declared, ports, end, endpoint) {
                Ok(unconditional) => certain &= unconditional,
                Err((code, detail)) => {
                    certain = false;
                    findings.error(
                        position,
                        code,
                        subject.as_str(),
                        format!("`{spelled}`: {detail}"),
                    );
                }
            }
        }
        if certain {
            let target = match &connection.target {
                Endpoint::Boundary(name) => (Counted(name.as_str()), Counted("")),
                Endpoint::Port { block, port } => (Counted(block.as_str()), Counted(port.as_str())),
            };
            if let Some(&first) = driven.get(&target) {
                findings.error(
                    position,
                    SINGLE_ASSIGNMENT,
                    subject.as_str(),
                    format!(
                        "`{spelled}`: `{}` is already driven by connection[{first}]; an input has \
                         exactly one driver (CDL single assignment)",
                        connection.target.spelling()
                    ),
                );
            } else {
                driven.insert(target, index);
            }
        }
    }
}

/// The syntax problem of an endpoint, if any: every part must be an identifier.
fn syntax_problem(endpoint: &Endpoint) -> Option<String> {
    let parts: &[(&str, &str)] = match endpoint {
        Endpoint::Boundary(name) => &[("name", name.as_str())],
        Endpoint::Port { block, port } => &[("block", block.as_str()), ("port", port.as_str())],
    };
    parts.iter().find_map(|(what, part)| {
        check_identifier_syntax(part)
            .err()
            .map(|error| format!("{what} `{part}` is malformed: {error}"))
    })
}

/// The longest port list an `unknown-port` detail spells out.
const PORT_HINT_LIMIT: usize = 16;

/// Resolve one well-formed endpoint. `Ok(true)` means that this port survives every
/// binding; `Ok(false)` means it is guarded or its owner's interface is already in error.
fn resolve(
    sequence: &Sequence,
    declared: &Declared<'_>,
    ports: &[Option<Ports<'_>>],
    end: End,
    endpoint: &Endpoint,
) -> Result<bool, (&'static str, String)> {
    let unknown = match end {
        End::Source => UNKNOWN_SOURCE,
        End::Target => UNKNOWN_TARGET,
    };
    match endpoint {
        Endpoint::Boundary(name) => {
            let name = name.as_str();
            let (wanted, other, boundaries) = match end {
                End::Source => (&declared.inputs, &declared.outputs, &sequence.inputs),
                End::Target => (&declared.outputs, &declared.inputs, &sequence.outputs),
            };
            if let Some(index) = wanted.get(name) {
                return Ok(boundaries[index].guard.is_none());
            }
            let what = if other.contains(name) {
                match end {
                    End::Source => "a boundary output, which cannot drive a connection",
                    End::Target => "a boundary input, which cannot be driven",
                }
            } else if declared.params.contains(name) {
                "a sequence parameter, not a connector"
            } else if declared.blocks.contains(name) {
                "a block; name one of its ports as `block.port`"
            } else {
                "not declared"
            };
            Err((unknown, format!("the {} `{name}` is {what}", end.word())))
        }
        Endpoint::Port { block, port } => {
            let Some(index) = declared.blocks.get(block.as_str()) else {
                return Err((
                    unknown,
                    format!("the {} block `{block}` is not declared", end.word()),
                ));
            };
            // Ports are unknown when the block's class or parameters were refused; that
            // finding is the one to fix first.
            let Some(ports) = &ports[index] else {
                return Ok(false);
            };
            let (wanted, other, listed, side, other_side) = match end {
                End::Source => (
                    &ports.outputs,
                    &ports.inputs,
                    &ports.resolved.outputs,
                    "output",
                    "input",
                ),
                End::Target => (
                    &ports.inputs,
                    &ports.outputs,
                    &ports.resolved.inputs,
                    "input",
                    "output",
                ),
            };
            if wanted.contains(port.as_str()) {
                return Ok(sequence.blocks[index].guard.is_none());
            }
            let hint = if other.contains(port.as_str()) {
                format!("`{port}` is an {other_side}")
            } else if listed.is_empty() {
                format!("it has no {side}s")
            } else {
                let mut names: Vec<&str> = listed
                    .iter()
                    .take(PORT_HINT_LIMIT)
                    .map(|p| p.name.as_str())
                    .collect();
                if listed.len() > PORT_HINT_LIMIT {
                    names.push("…");
                }
                format!("its {side}s are: {}", names.join(", "))
            };
            Err((
                UNKNOWN_PORT,
                format!(
                    "block `{block}` (`{}`) has no {side} port `{port}`; {hint}",
                    ports.resolved.class_path
                ),
            ))
        }
    }
}
