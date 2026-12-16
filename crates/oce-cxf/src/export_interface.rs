//! Check the survivor plan against imported identities and restore unlinked declarations.
use super::*;
use oce_model::interface::Declaration;
use std::collections::BTreeMap;

/// Both passes use the resolver's refusal order, even after a host reorders rows.
pub(super) fn ordered(g: &ModelGraph) -> Vec<&Declaration> {
    let mut rows: Vec<_> = g.interface.iter().flat_map(|i| &i.declarations).collect();
    rows.sort_unstable_by_key(|d| (d.direction == Dir::Out, &d.iri));
    rows
}

fn loss(iri: &str) -> Vec<Diagnostic> {
    vec![
        Diagnostic::error(
            DiagCode::IoIdentityLoss,
            "the export plan cannot preserve the imported interface",
        )
        .with_subject(oce_diag::quoted_identifier(iri)),
    ]
}

pub(super) fn settings<'g>(
    g: &'g ModelGraph,
    declarations: &[&'g Declaration],
) -> Result<BTreeMap<&'g str, String>, Vec<Diagnostic>> {
    let mut out = BTreeMap::new();
    let mut budget = oce_semantics::engineering::IoBudget::default();
    if let Some(source) = &g.interface
        && let Some(root) = &source.io
    {
        out.insert(
            source.root.as_ref(),
            budget
                .encode_root(root)
                .map_err(|e| vec![crate::engineering::diagnostic(&source.root, e)])?,
        );
    }
    for &d in declarations {
        if let Some(port) = d.io {
            let text = budget
                .encode_port(port, d.direction)
                .map_err(|e| vec![crate::engineering::diagnostic(&d.iri, e)])?;
            if out.insert(&d.iri, text).is_some() {
                return Err(loss(&d.iri));
            }
        }
    }
    Ok(out)
}

pub(super) fn complete<'g>(
    g: &'g ModelGraph,
    declarations: &[&'g Declaration],
    deferred: &BTreeSet<usize>,
    seen: &mut BTreeSet<EmittedId<'g>>,
    boundaries: &mut Vec<PlannedBoundary<'g>>,
    boundary_outputs: &mut Vec<PlannedBoundaryOutput<'g>>,
    diags: &mut DiagnosticList,
) -> Result<BTreeMap<&'g str, String>, Vec<Diagnostic>> {
    let mut records = std::collections::BTreeMap::new();
    if !declarations.is_empty() {
        let mut budget = oce_semantics::records::RecordBudget::default();
        let erased: HashMap<_, _> = g
            .signals
            .iter()
            .flatten()
            .filter_map(|e| e.erased.as_ref().map(|a| (&e.iri, a)))
            .collect();
        for &d in declarations {
            let iri = &*d.iri;
            if d.links.is_empty() {
                let datatype = match d.value_type {
                    ValueType::Real => "S231:Real",
                    ValueType::Boolean => "S231:Boolean",
                    ValueType::Integer => "S231:Integer",
                    _ => {
                        return Err(loss(iri));
                    }
                };
                claim_emitted_id(seen, EmittedId::Whole(Cow::Borrowed(iri)), iri, diags);
                let attrs = erased
                    .get(&d.iri)
                    .map_or(PortAttrs::None, |a| classify_attrs(a, iri, diags));
                match d.direction {
                    Dir::In => boundaries.push(PlannedBoundary {
                        iri,
                        datatype,
                        attrs,
                        targets: Vec::new(),
                    }),
                    Dir::Out => boundary_outputs.push(PlannedBoundaryOutput {
                        iri,
                        datatype,
                        attrs,
                    }),
                }
            }
            let Some(encoded) = budget
                .encode(&d.records)
                .map_err(|e| vec![crate::semantic::diagnostic(iri, e)])?
            else {
                continue;
            };
            if d.links.iter().any(|id| {
                g.connectors
                    .get(id.0 as usize)
                    .is_none_or(|c| deferred.contains(&(c.block.0 as usize)))
            }) || records.insert(iri, encoded).is_some()
            {
                return Err(loss(iri));
            }
        }
    }
    Ok(records)
}

/// Check before the total-deferral gate can mask a lost imported endpoint.
/// The ordered set preserves block order even when the cascade found blocks out of order.
pub(super) fn check_deferred_endpoints(
    g: &ModelGraph,
    deferred: &BTreeSet<usize>,
) -> Result<(), Vec<Diagnostic>> {
    if let Some(source) = &g.interface {
        for &index in deferred {
            let Some(block) = g.blocks.get(index) else {
                continue;
            };
            if let Some(endpoint) = block
                .inputs
                .iter()
                .chain(&block.outputs)
                .find_map(|id| source.endpoints.get(id.0 as usize).and_then(Option::as_ref))
            {
                return Err(loss(&endpoint.iri));
            }
        }
    }
    Ok(())
}

/// Compare actual names, direction, position and edges of the surviving blocks.
/// Never infer a subject from the last path segment.
pub(super) fn verify(
    g: &ModelGraph,
    declarations: &[&Declaration],
    plan: &Plan<'_>,
    deferred: &BTreeSet<usize>,
) -> Result<(), Vec<Diagnostic>> {
    let Some(source) = &g.interface else {
        return Ok(());
    };
    if plan.root != source.root.as_ref() {
        return Err(loss(plan.root));
    }
    let mut planned = plan.blocks.iter();
    for (bi, block) in g.blocks.iter().enumerate() {
        if deferred.contains(&bi) || is_pass_through_class(&block.class_iri) {
            continue;
        }
        let b = planned.next().ok_or_else(|| loss(plan.root))?;
        for (direction, ids, names) in [
            (Dir::In, &block.inputs, &b.input_ports),
            (Dir::Out, &block.outputs, &b.output_ports),
        ] {
            for (port, id) in ids.iter().enumerate() {
                let endpoint = source
                    .endpoints
                    .get(id.0 as usize)
                    .and_then(Option::as_ref)
                    .ok_or_else(|| loss(&b.iri))?;
                if endpoint.direction != direction
                    || endpoint.port != port
                    || (!std::ptr::eq(endpoint.owner.as_ref(), b.iri.as_ref())
                        && endpoint.owner.as_ref() != b.iri.as_ref())
                    || !matches!(names.get(port),Some(PortId::Authored(id)) if *id==endpoint.iri.as_ref())
                {
                    return Err(loss(&endpoint.iri));
                }
            }
        }
    }
    let inputs: BTreeMap<_, _> = plan.boundaries.iter().map(|b| (b.iri, b)).collect();
    let outputs: BTreeSet<_> = plan.boundary_outputs.iter().map(|b| b.iri).collect();
    let mut drivers = BTreeMap::new();
    for p in &plan.ports {
        for t in &p.targets {
            if let PortId::Authored(target) = t
                && outputs.contains(target)
            {
                drivers.insert(*target, &p.iri);
            }
        }
    }
    for &d in declarations {
        let iri = d.iri.as_ref();
        if d.links.iter().any(|id| {
            g.connectors
                .get(id.0 as usize)
                .is_some_and(|c| deferred.contains(&(c.block.0 as usize)))
        }) {
            return Err(loss(iri));
        }
        match d.direction {
            Dir::In => {
                let Some(input) = inputs.get(iri) else {
                    return Err(loss(iri));
                };
                let targets: BTreeSet<_> = input
                    .targets
                    .iter()
                    .filter_map(|t| match t {
                        PortId::Authored(id) => Some(*id),
                        _ => None,
                    })
                    .collect();
                if targets.len() != d.links.len() || targets.len() != input.targets.len() {
                    return Err(loss(iri));
                }
                for id in &d.links {
                    let i = id.0 as usize;
                    let expected = source
                        .endpoints
                        .get(i)
                        .and_then(Option::as_ref)
                        .map(|e| &*e.iri)
                        .or_else(|| {
                            g.connectors
                                .get(i.checked_add(1)?)
                                .and_then(|c| c.iri.as_deref())
                        });
                    if expected.is_none_or(|id| !targets.contains(id)) {
                        return Err(loss(iri));
                    }
                }
            }
            Dir::Out => {
                if !outputs.contains(iri) {
                    return Err(loss(iri));
                }
                for id in &d.links {
                    if let Some(Some(e)) = source.endpoints.get(id.0 as usize) {
                        if !matches!(drivers.get(iri),Some(PortId::Authored(driver)) if *driver==e.iri.as_ref())
                        {
                            return Err(loss(iri));
                        }
                    } else if g
                        .connectors
                        .get(id.0 as usize)
                        .and_then(|c| c.iri.as_deref())
                        != Some(iri)
                    {
                        return Err(loss(iri));
                    }
                }
            }
        }
    }
    Ok(())
}
