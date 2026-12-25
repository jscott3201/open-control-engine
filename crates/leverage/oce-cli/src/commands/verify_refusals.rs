//! What `oce verify` says of the scenarios Checked execution refused (issue #1279): a line each
//! for a person, and with `--out` the report's `checked_refusals`. The receipt holds the same
//! facts at each scenario's `checked.refusal`; these are for a reader who has only the terminal
//! or the report.

use oce_verify::{CheckedRefusal, ScenarioReceipt, VectorBody, engine_refusal_class};
use serde_json::{Map, Value};

/// The scenarios of `body` that Checked execution refused a frame of, in file order.
fn refused(body: &VectorBody) -> impl Iterator<Item = (&ScenarioReceipt, &CheckedRefusal)> {
    body.scenarios
        .iter()
        .filter_map(|scenario| Some((scenario, scenario.checked.refusal.as_ref()?)))
}

/// One line for each refused scenario: its name, the frame, the block and the site, then what
/// the comparison said, so a refusal is not read as a wrong result.
pub(crate) fn lines(body: &VectorBody) -> Vec<String> {
    refused(body)
        .map(|(scenario, refusal)| {
            format!(
                "scenario `{}` is refused in Checked execution, as a host runs it: {refusal}; its comparison in Reference execution: {}",
                scenario.name,
                scenario.reference_status.as_str()
            )
        })
        .collect()
}

/// The report's `checked_refusals`: one closed object for each refused scenario, with the
/// receipt's keys. A fact the engine did not give is left out.
pub(crate) fn json(body: &VectorBody) -> Value {
    Value::Array(
        refused(body)
            .map(|(scenario, refusal)| {
                let mut entry = Map::new();
                let mut set = |key: &str, value: Option<Value>| {
                    if let Some(value) = value {
                        entry.insert(key.to_owned(), value);
                    }
                };
                set("scenario", Some(scenario.name.as_str().into()));
                set(
                    "reference_status",
                    Some(scenario.reference_status.as_str().into()),
                );
                set("t", Some(refusal.t.into()));
                set("tick", Some(refusal.tick.into()));
                set(
                    "refusal",
                    Some(engine_refusal_class(refusal.refusal).into()),
                );
                set("subject", refusal.subject().map(Value::from));
                set("block", refusal.block().map(Value::from));
                set("block_index", refusal.block_index().map(Value::from));
                set("value", refusal.value().map(Value::from));
                set("pass", refusal.pass().map(Value::from));
                set("site", refusal.site().map(Value::from));
                Value::Object(entry)
            })
            .collect(),
    )
}
