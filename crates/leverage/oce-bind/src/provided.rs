//! An input that the host computes. Its row rests on the host's declaration: no point is
//! sought and no site fact is tested.
use super::{site::*, wire::Provided, *};
use oce_api::semantic::{Claim, Projection};

/// Decide a row whose claims and requirements have no gap. Every reason of a step is reported,
/// and a step that gives one is the last. The answer is never `determinate`, because the row
/// proves nothing about how the host computes the value.
pub fn decide(
    site: &mut Site,
    p: &Projection,
    d: &Provided,
    row: &mut Row,
    w: &mut Witness,
) -> Result<()> {
    let mut wrong = vec![];
    let class: S = local::text(p, "class").ok_or(invalid("mismatch"))?.into();
    if !site.equipment.declarable(&class, &mut w.facts)? {
        wrong.push("wrong-class");
    } else {
        let stated = matches!(local::effective(p, "derivation"),
            Some(Claim::Computation(text, inputs)) if inputs.is_empty() && **text == *d.operation.1);
        if !stated {
            wrong.push("wrong-derivation");
        }
        // A role in any record, even a tentative one beside a confirmed selector.
        let claims = p.get("selector").into_iter().flat_map(|e| &e.sources);
        if claims
            .into_iter()
            .any(|s| matches!(s.claim, Claim::Role(..)))
        {
            wrong.push("has-role");
        }
    }
    if wrong.is_empty() {
        row.reasons.insert(("host-declared", None));
        row.decision = "provided";
        row.selected = Some(json!({"provided": d.id}));
    } else {
        row.reasons
            .extend(wrong.into_iter().map(|code| (code, None)));
        row.decision = "incompatible";
    }
    Ok(())
}
