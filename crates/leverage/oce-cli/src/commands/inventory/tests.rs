//! Refusal and byte boundary controls at the staging seam.
use super::*;

fn envelope() -> Report {
    let mut r = Report::new("doc", Some("wide.jsonld".into()));
    r.set("form", json!("cxf"));
    r
}

#[test]
fn refusals_have_only_diagnostics_even_when_rendered() {
    let failure = Failure::Ports(
        "scalar-ports-exceeded",
        "resolved scalar ports: attempted 65537, limit 65536; inspect with oce points --all <file>"
            .into(),
    );
    let out = refusal(envelope(), failure, true).unwrap();
    assert_eq!(out.exit, Exit::Error);
    let json: Value = serde_json::from_slice(&out.document.unwrap()).unwrap();
    assert_eq!(
        json,
        json!({
            "command":"doc","errors":[{"at":"input","cause":"scalar-ports-exceeded","code":"class-ports-refused",
            "detail":"resolved scalar ports: attempted 65537, limit 65536; inspect with oce points --all <file>","span":null}],
            "findings":[],"form":"cxf","input":"wide.jsonld","ok":false,"schema":"oce-report/1","tool":"oce"
        })
    );
    assert!(out.rendering.unwrap().contains("class-ports-refused"));
    let out = refusal(envelope(), Failure::Inconsistent, false).unwrap();
    let json: Value = serde_json::from_slice(&out.document.unwrap()).unwrap();
    assert_eq!(json["errors"][0]["code"], "inventory-inconsistent");
    assert!(json.get("declarations").is_none());
}

#[test]
fn diagnostic_escapes_and_the_last_lf_are_charged_even_in_default_mode() {
    for finding in [true, false] {
        let run = |limit| {
            let mut report = envelope();
            let hostile = "\u{1b}😃\u{202e}\"\n".repeat(55);
            if finding {
                report.finding_raw("invalid", "x", &hostile, "author");
            } else {
                report.error("invalid", hostile, None);
            }
            product(report, None, false, true, limit)
        };
        let out = run(LIMIT).unwrap();
        let bytes = out.document.unwrap();
        assert!(bytes.ends_with(b"}\n"));
        assert!(out.rendering.unwrap().contains(r"\u{001B}"));
        assert_eq!(out.exit, if finding { Exit::No } else { Exit::Error });
        assert_eq!(run(bytes.len()).unwrap().document.unwrap(), bytes);
        assert!(matches!(run(bytes.len() - 1), Err(Failure::Size)));
    }
}

#[test]
fn expanded_human_controls_can_exceed_a_fitting_machine_spelling() {
    let raw = "\n".repeat(1000);
    let mut json = Writer::new(false, 2003);
    json.string(&raw).unwrap();
    assert_eq!(json.finish().unwrap().len(), 2003);
    let mut human = Writer::new(true, 2003);
    assert!(matches!(human.string(&raw), Err(Failure::Size)));
}

#[test]
fn nested_arrays_stop_at_the_first_overflow_not_the_end_of_the_row() {
    let mut w = Writer::new(false, 1024);
    let nested = || -> Result<()> {
        let mut visited = 0;
        w.begin('[')?;
        for _ in 0..100_000 {
            visited += 1;
            assert!(visited < 16);
            w.item()?;
            w.begin('{')?;
            w.text("owner", Some(&"x".repeat(100)))?;
            w.end('}')?;
        }
        w.end(']')
    };
    let mut nested = nested;
    assert!(matches!(nested(), Err(Failure::Size)));
}

#[test]
fn points_all_needs_no_class_resolution_but_doc_refuses_an_unknown_class() {
    let mut e = Engine::new();
    let (_, edition) = e
        .load_cxf(include_bytes!(
            "../../../../../oce-api/tests/fixtures/content_id/pass_through.jsonld"
        ))
        .unwrap();
    let interface = e.semantic_interface().unwrap();
    let durable = edition.model.inventory.unwrap();
    let mut topology = e.topology();
    topology.blocks[0].class_iri = "unknown.CDL.Reals.MultiplyByParameter".into();
    assert!(Links::new(topology.clone(), interface, &durable, View::All).is_ok());
    assert!(matches!(
        Links::new(topology, interface, &durable, View::Doc),
        Err(Failure::Ports("unknown-class", _))
    ));
    let mut missing = e.topology();
    missing.blocks.clear();
    assert!(matches!(
        Links::new(missing, interface, &durable, View::Doc),
        Err(Failure::Inconsistent)
    ));
}
