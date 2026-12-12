//! Generated CXF for load-bound and run-seed heap tests.

const XSD_INTEGER: &str = "http://www.w3.org/2001/XMLSchema#integer";

pub(super) fn document(nodes: &[String]) -> Vec<u8> {
    format!(
        r#"{{ "@context": {{ "S231": "http://data.ashrae.org/S231#" }}, "@graph": [ {} ] }}"#,
        nodes.join(",\n")
    )
    .into_bytes()
}

/// One `CDL.Discrete.TriggeredMovingMean` leaf `id` with window `n` (inputs left as boundary
/// points; outputs unconnected).
fn moving_mean(id: &str, n: i64) -> Vec<String> {
    vec![
        format!(
            r#"{{ "@id": "{id}",
                 "@type": "http://example.org#Buildings.Controls.OBC.CDL.Discrete.TriggeredMovingMean",
                 "S231:hasParameter": {{ "@id": "{id}.n" }},
                 "S231:hasInput": [ {{ "@id": "{id}.u" }}, {{ "@id": "{id}.trigger" }} ],
                 "S231:hasOutput": {{ "@id": "{id}.y" }} }}"#
        ),
        format!(
            r#"{{ "@id": "{id}.n", "@type": "S231:Parameter",
                 "S231:isOfDataType": {{ "@id": "S231:Integer" }},
                 "S231:value": {{ "@value": "{n}", "@type": "{XSD_INTEGER}" }} }}"#
        ),
        format!(
            r#"{{ "@id": "{id}.u", "@type": "S231:RealInput",
                 "S231:isOfDataType": {{ "@id": "S231:Real" }} }}"#
        ),
        format!(
            r#"{{ "@id": "{id}.trigger", "@type": "S231:BooleanInput",
                 "S231:isOfDataType": {{ "@id": "S231:Boolean" }} }}"#
        ),
        format!(
            r#"{{ "@id": "{id}.y", "@type": "S231:RealOutput",
                 "S231:isOfDataType": {{ "@id": "S231:Real" }} }}"#
        ),
    ]
}

/// Moving-mean leaves with the given windows, every `u`/`trigger` driven by the root's boundary
/// inputs `M.u` / `M.trigger`.
pub(super) fn moving_mean_document(windows: &[i64]) -> Vec<u8> {
    let ids: Vec<String> = (0..windows.len())
        .map(|i| format!("http://example.org#M.mean{i}"))
        .collect();
    let targets = |port: &str| {
        ids.iter()
            .map(|id| format!(r#"{{ "@id": "{id}.{port}" }}"#))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut nodes = vec![
        format!(
            r#"{{ "@id": "http://example.org#M", "@type": "S231:Block",
                  "S231:containsBlock": [ {} ],
                  "S231:hasInput": [ {{ "@id": "http://example.org#M.u" }},
                                     {{ "@id": "http://example.org#M.trigger" }} ] }}"#,
            ids.iter()
                .map(|id| format!(r#"{{ "@id": "{id}" }}"#))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        format!(
            r#"{{ "@id": "http://example.org#M.u", "@type": "S231:RealInput",
                 "S231:isOfDataType": {{ "@id": "S231:Real" }},
                 "S231:isConnectedTo": [ {} ] }}"#,
            targets("u")
        ),
        format!(
            r#"{{ "@id": "http://example.org#M.trigger", "@type": "S231:BooleanInput",
                 "S231:isOfDataType": {{ "@id": "S231:Boolean" }},
                 "S231:isConnectedTo": [ {} ] }}"#,
            targets("trigger")
        ),
    ];
    for (id, &n) in ids.iter().zip(windows) {
        nodes.extend(moving_mean(id, n));
    }
    document(&nodes)
}
