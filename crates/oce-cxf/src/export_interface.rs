//! Check the survivor plan against imported identities and restore unlinked declarations.
use super::*;
use std::collections::BTreeMap;

pub(super) fn complete<'g>(
    g: &'g ModelGraph,
    deferred: &BTreeSet<usize>,
    seen: &mut BTreeSet<EmittedId<'g>>,
    boundaries: &mut Vec<PlannedBoundary<'g>>,
    boundary_outputs: &mut Vec<PlannedBoundaryOutput<'g>>,
    diags: &mut DiagnosticList,
) -> Result<BTreeMap<&'g str, String>, Vec<Diagnostic>> {
    let mut records = std::collections::BTreeMap::new();
    if let Some(interface) = &g.interface {
        let mut budget = oce_semantics::records::RecordBudget::default();
        let erased: HashMap<_, _> = g
            .signals
            .iter()
            .flatten()
            .filter_map(|e| e.erased.as_ref().map(|a| (&e.iri, a)))
            .collect();
        for d in &interface.declarations {
            let iri = &*d.iri;
            if d.links.is_empty() {
                let datatype = match d.value_type {
                    ValueType::Real => "S231:Real",
                    ValueType::Boolean => "S231:Boolean",
                    ValueType::Integer => "S231:Integer",
                    _ => {
                        return Err(vec![reject(
                            "io-identity-loss: cannot represent unused port type",
                            iri,
                        )]);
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
            if let Some(encoded) = budget
                .encode(&d.records)
                .map_err(|e| vec![crate::semantic::diagnostic(iri, e)])?
            {
                if d.links.iter().any(|id| {
                    g.connectors
                        .get(id.0 as usize)
                        .is_none_or(|c| deferred.contains(&(c.block.0 as usize)))
                }) || records.insert(iri, encoded).is_some()
                {
                    return Err(vec![reject(
                        "io-identity-loss: deferred or duplicate annotated subject",
                        iri,
                    )]);
                }
            }
        }
    }
    Ok(records)
}
