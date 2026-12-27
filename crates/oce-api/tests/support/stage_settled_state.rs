//! Shared scenario inputs and frame drivers.

use oce_api::{Engine, Value};
/// One `Stage` (`n = 2`, `holdDuration = 1 s`) from `u` to `y`, as CXF JSON-LD.
pub(crate) const DOCUMENT: &str = r#"{
  "@context": {
    "S231": "http://data.ashrae.org/S231#",
    "base": "http://example.org#"
  },
  "@graph": [
    {
      "@id": "http://example.org#stage_settled",
      "@type": "S231:Block",
      "S231:label": "stage_settled",
      "S231:containsBlock": [{"@id": "http://example.org#stage_settled.sta"}],
      "S231:hasInput": [{"@id": "http://example.org#stage_settled.u"}],
      "S231:hasOutput": [{"@id": "http://example.org#stage_settled.y"}]
    },
    {
      "@id": "http://example.org#stage_settled.sta",
      "@type": "http://example.org#Buildings.Controls.OBC.CDL.Integers.Stage",
      "S231:label": "sta",
      "S231:hasParameter": [
        {"@id": "http://example.org#stage_settled.sta.n"},
        {"@id": "http://example.org#stage_settled.sta.holdDuration"}
      ],
      "S231:hasInput": [{"@id": "http://example.org#stage_settled.sta.u"}],
      "S231:hasOutput": [{"@id": "http://example.org#stage_settled.sta.y"}]
    },
    {
      "@id": "http://example.org#stage_settled.sta.n",
      "S231:value": {"@value": "2", "@type": "http://www.w3.org/2001/XMLSchema#integer"}
    },
    {
      "@id": "http://example.org#stage_settled.sta.holdDuration",
      "S231:value": {"@value": "1.0", "@type": "http://www.w3.org/2001/XMLSchema#double"}
    },
    {
      "@id": "http://example.org#stage_settled.sta.u",
      "@type": "S231:RealInput",
      "S231:isOfDataType": {"@id": "S231:Real"}
    },
    {
      "@id": "http://example.org#stage_settled.sta.y",
      "@type": "S231:IntegerOutput",
      "S231:isOfDataType": {"@id": "S231:Integer"},
      "S231:isConnectedTo": [{"@id": "http://example.org#stage_settled.y"}]
    },
    {
      "@id": "http://example.org#stage_settled.u",
      "@type": "S231:RealInput",
      "S231:isOfDataType": {"@id": "S231:Real"},
      "S231:label": "stage_settled.u",
      "S231:isConnectedTo": [{"@id": "http://example.org#stage_settled.sta.u"}]
    },
    {
      "@id": "http://example.org#stage_settled.y",
      "@type": "S231:IntegerOutput",
      "S231:isOfDataType": {"@id": "S231:Integer"}
    }
  ]
}
"#;

pub(crate) const ROOT: &str = "http://example.org#stage_settled.";

/// The model, loaded.
pub(crate) fn loaded() -> Engine {
    let mut engine = Engine::with_execution_mode(oce_api::ExecutionMode::Reference);
    let _ = engine.load_cxf(DOCUMENT.as_bytes()).expect("loads");
    engine
}

/// One frame at `t` with input `u`: the stage `y`.
pub(crate) fn frame(engine: &mut Engine, t: f64, u: f64) -> i64 {
    let input = format!("{ROOT}u");
    let prepared = engine
        .prepare_frame(t, &[(input.as_str(), Value::Real(u))])
        .expect("prepares");
    let done = engine.execute_frame(prepared).expect("executes");
    match done
        .outputs()
        .iter()
        .find(|(path, _)| *path == format!("{ROOT}y"))
        .map(|(_, value)| value.clone())
    {
        Some(Value::Integer(y)) => y,
        other => panic!("{other:?}"),
    }
}
