//! Agreement between a document's declared block interface and the resolved class signature:
//! arity, and then port identity.
//!
//! # Why identity is not the same question as order
//!
//! Port position comes from `hasInput`/`hasOutput` array order, so whoever wrote the document
//! decided which connector lands at which index. Two guards sit downstream and neither can see a
//! wrong decision: [`check_and_bind`] compares counts, and `oce-validate`'s `check_ports_dir` compares
//! each position's kind. A transposition between two ports of the **same kind** passes both and
//! computes a different answer — `CDL.Reals.PID` with `u_s` and `u_m` exchanged inverts the control
//! action, and `CDL.Logical.Latch` with `u` and `clr` exchanged inverts the latch.
//!
//! That is not a hypothetical about malformed input. The reference CDL toolchain, `modelica-json`,
//! renders a class's connectors sorted **alphabetically by label** rather than in declaration
//! order. Its `S231:hasInput` array for `CDL.Reals.PID` — the very key this resolver reads — lists
//! `u_m` before `u_s`, while `Reals/PID.mo` declares `u_s` first. That sort is case-insensitive,
//! measured from the reference output rather than assumed. Twelve registered class sides reorder
//! under it without changing their kind sequence, so the kind guard is blind to exactly the
//! documents a conforming generator produces: eleven input sides, and `Integers.Change` on the
//! output side, whose `y, up, down` are all `Boolean` and render as `down, up, y` — a rising edge
//! reported on the falling-edge wire. `oce_blocks::port_names` names all twelve, and its
//! `every_silently_exposed_side_carries_names` test recomputes the set rather than listing it.
//!
//! So the answer is to **bind**, not to reject. Ordering is a renderer's choice; identity is not.
//! When a document names its ports the way the class does, the ports are permuted into signature
//! order and the model is wired correctly. Rejecting instead would refuse valid input.
//!
//! Both fixed ports and parameter-shaped ports bind by their resolved name. The only positional
//! spellings are the exporter's own markers, on their declared side and at their own index.
//!
//! The `hasInstance` dialect never binds positionally: its derived port vectors are already
//! signature-ordered and every identity — a member IRI or a padded `<owner>.<name>` — carries
//! the declared port name as its local segment, so [`match_names`] answers
//! [`Binding::Permuted`] (the identity permutation) and a scalar-only refusal upstream keeps
//! the no-port-name classes off this path entirely (`_spec/19` R19-1/R19-13).
//!
//! The exporter may mix authored names with its unambiguous positional markers (`in0`, `out1`)
//! when boundary elision has replaced one child port's own IRI. Those markers bind only to their
//! matching signature position. Any other partial match still earns [`DiagCode::PortNameMismatch`]
//! rather than a guess.

use crate::resolve::ResolverDiagnostics;
use oce_blocks::{PortSide, ResolvedBlockSignature};
use oce_diag::{DiagCode, Diagnostic, quoted_identifier};
use oce_model::{BlockInstance, ConnectorId};
use std::collections::HashMap;

use super::local_name;

/// How a document's port array corresponds to its class's declared ports.
pub(super) enum Binding {
    /// Nothing to permute (empty, or arity disagreement diagnosed by the caller).
    Positional,
    /// `order[i]` is the document-array index of the port belonging at signature position `i`.
    /// Identity when the document already listed ports in declaration order.
    Permuted(Vec<usize>),
    /// Some ports name declared ports and some do not, so neither reading is safe.
    Partial {
        /// How many document ports named a declared port.
        matched: usize,
        /// How many ports the class declares on this side.
        total: usize,
        /// First signature position left unbound.
        missing: usize,
    },
}

/// Match one side's port IRIs against the class's declared port names for that side.
///
/// Identity comes from the IRI's local name — the segment after the last `.`, the same rule
/// `docs/cxf-composite-subset.md` already uses for parameter binding references.
///
/// Returns [`Binding::Positional`] when the two sides disagree on count: arity is
/// [`check_and_bind`]'s diagnostic to emit, and a second one for the same defect would be noise.
pub(super) fn match_names(side: PortSide, port_iris: &[&str], names: &[&str]) -> Binding {
    if port_iris.len() != names.len() || names.is_empty() {
        return Binding::Positional;
    }
    let positions: HashMap<_, _> = names
        .iter()
        .copied()
        .enumerate()
        .map(|(i, name)| (name, i))
        .collect();
    let prefix = match side {
        PortSide::Input => "in",
        PortSide::Output => "out",
    };
    let mut order = vec![usize::MAX; names.len()];
    let mut matched = 0usize;
    for (k, iri) in port_iris.iter().enumerate() {
        let leaf = local_name(iri);
        let position = positions
            .get(leaf)
            .copied()
            .or_else(|| (leaf.strip_prefix(prefix)? == k.to_string()).then_some(k));
        if let Some(i) = position
            && order[i] == usize::MAX
        {
            order[i] = k;
            matched += 1;
        }
    }
    match matched {
        n if n == names.len() => Binding::Permuted(order),
        n => Binding::Partial {
            matched: n,
            total: names.len(),
            missing: order
                .iter()
                .position(|&i| i == usize::MAX)
                .expect("incomplete permutation"),
        },
    }
}

/// Reorder `ports` so position `i` holds the connector named by signature position `i`.
///
/// `order` must be a total permutation of `ports`' indices — [`Binding::Permuted`] is the only
/// thing that produces one, and it does so only when every signature name matched a distinct port.
pub(super) fn apply(order: &[usize], ports: &mut [ConnectorId]) {
    let source: Vec<ConnectorId> = ports.to_vec();
    for (i, &k) in order.iter().enumerate() {
        ports[i] = source[k];
    }
}

/// Check one instance's declared interface against its resolved class signature, then bind its
/// ports.
///
/// Arity is checked first and a disagreement stops there: the engine emits by port index, so a
/// document declaring fewer ports than the class resolves to would later index past
/// `inputs`/`outputs` and **panic** on the tick, and binding a known-wrong interface by name would
/// only add noise. Connector `value_type` against `PortKind` is the deeper §7.10 check and belongs
/// to `oce-validate`.
pub(super) fn check_and_bind(
    block: &mut BlockInstance,
    signature: &ResolvedBlockSignature<'_>,
    subject: &str,
    port_iris: (&[&str], &[&str]),
    diags: &mut ResolverDiagnostics,
) {
    let class_path = signature.class_path;
    let want = (signature.inputs.len(), signature.outputs.len());
    let got = (block.inputs.len(), block.outputs.len());
    if got != want {
        let ((got_in, got_out), (want_in, want_out)) = (got, want);
        diags.raise_on(subject, || {
            Diagnostic::error(
                DiagCode::MalformedDocument,
                format!(
                    "block interface mismatch for `{class_path}`: declared {got_in} \
                     input(s)/{got_out} output(s), class requires {want_in}/{want_out}",
                    class_path = quoted_identifier(class_path)
                ),
            )
        });
        return;
    }
    let resolved;
    let (input_names, output_names);
    let mut refuse = |error: oce_blocks::ResolvedPortsError| {
        diags.raise_on(subject, || match error {
            oce_blocks::ResolvedPortsError::NameCollision { owner, name, .. } => Diagnostic::error(
                DiagCode::ArrayFlattenCollision,
                format!(
                    "`{}`: colliding local name `{}`",
                    quoted_identifier(owner),
                    quoted_identifier(&name)
                ),
            ),
            other => Diagnostic::error(DiagCode::PortNameMismatch, other.to_string()),
        });
    };
    let fixed = oce_blocks::port_names::port_names(class_path);
    let (inputs, outputs) = if let Some(named) = fixed {
        if let Err(error) = named.check_namespace(&block.params) {
            refuse(error);
            return;
        }
        (named.inputs, named.outputs)
    } else {
        resolved = match oce_blocks::ports_for_signature(signature, &block.params) {
            Ok(ports) => ports,
            Err(error) => {
                refuse(error);
                return;
            }
        };
        input_names = resolved
            .inputs
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>();
        output_names = resolved
            .outputs
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>();
        (input_names.as_slice(), output_names.as_slice())
    };
    for (iris, names, ports, side, direction) in [
        (
            port_iris.0,
            inputs,
            &mut block.inputs,
            "input",
            PortSide::Input,
        ),
        (
            port_iris.1,
            outputs,
            &mut block.outputs,
            "output",
            PortSide::Output,
        ),
    ] {
        match match_names(direction, iris, names) {
            Binding::Positional => {}
            Binding::Permuted(order) => apply(&order, ports),
            Binding::Partial {
                matched,
                total,
                missing,
            } => diags.raise_on(subject, || {
                let hint = if fixed.is_none() {
                    format!("; expected `{}`", quoted_identifier(names[missing]))
                } else {
                    String::new()
                };
                Diagnostic::error(
                    DiagCode::PortNameMismatch,
                    format!(
                        "block `{class_path}`: {matched} of {total} {side} port(s) name a declared \
                         port of the class and the rest do not, so the port list can be read \
                          neither by name nor by position{hint}",
                        class_path = quoted_identifier(class_path)
                    ),
                )
            }),
        }
    }
}
