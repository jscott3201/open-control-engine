//! Export excerpts bound diagnostic fields only. The emitted identities remain complete.

use super::*;
use oce_model::EnumClassId;

fn model() -> ModelGraph {
    let bytes = include_bytes!("../tests/fixtures/minimal_loop.jsonld");
    crate::import_cxf(bytes, &crate::ResolveOptions::default())
        .unwrap()
        .0
}

#[test]
fn names_and_iris_are_bounded_before_escaping_in_rejections_and_deferrals() {
    // 508 bytes including a tab. The three-byte scalar crosses offset 509.
    for (tail, shown_tail) in [("界", "界"), ("界x", "界x"), ("界xy", "…")] {
        let subject = format!("\t{}{tail}", "s".repeat(507));
        let shown = format!("\\u{{0009}}{}{shown_tail}", "s".repeat(507));
        for (start, value, slot) in [
            ("p.", Value::Boolean(false), "parameter name"),
            ("p_", Value::Real(f64::NAN), "parameter"),
            (
                "p_",
                Value::Enum {
                    class: EnumClassId(1),
                    ordinal: 1,
                },
                "parameter",
            ),
        ] {
            let name = format!("{start}\t{}{tail}", "n".repeat(505));
            let displayed = format!("{start}\\u{{0009}}{}{shown_tail}", "n".repeat(505));
            let mut graph = model();
            graph.blocks[0].instance_iri = Some(subject.as_str().into());
            graph.blocks[0]
                .params
                .values
                .push((name.as_str().into(), value.clone()));
            if matches!(value, Value::Enum { .. }) {
                // Imported loss names the endpoint; the flat warning names the block.
                let endpoint = graph.blocks[0].outputs[0].0 as usize;
                let source = std::sync::Arc::make_mut(graph.interface.as_mut().unwrap());
                let port = format!("\t{}{tail}", "e".repeat(507));
                let shown_port = format!("\\u{{0009}}{}{shown_tail}", "e".repeat(507));
                source.endpoints[endpoint].as_mut().unwrap().iri = port.into();
                let Err(CxfError::Validation {
                    diagnostics: errors,
                }) = crate::export_with_report(&graph)
                else {
                    panic!("a captured endpoint cannot be dropped");
                };
                assert_eq!(errors.len(), 1);
                assert_eq!(errors[0].code, DiagCode::IoIdentityLoss);
                assert_eq!(errors[0].subject.as_deref(), Some(shown_port.as_str()));
                graph.interface = None;
            }
            let findings = match crate::export_with_report(&graph) {
                Err(CxfError::Validation { diagnostics: list }) => list,
                Ok(report) => report.warnings,
                Err(other) => panic!("{other:?}"),
            };
            let expected = if matches!(value, Value::Enum { .. }) {
                DiagCode::ExportDeferred
            } else {
                DiagCode::ExportUnsupported
            };
            assert!(
                findings.iter().any(|d| d.code == expected
                    && d.subject.as_deref() == Some(shown.as_str())
                    && d.message.contains(&format!("{slot} `{displayed}`"))
                    && (expected != DiagCode::ExportDeferred
                        || d.message.contains(&format!("block `{shown}`")))),
                "{tail:?} {value:?}: {findings:?}"
            );

            // The defensive Enum rejection is unreachable after the deferral pre-pass.
            if matches!(value, Value::Enum { .. }) {
                let mut list = DiagnosticList::with_displayed_subjects();
                assert!(!bindable(&name, &value, &subject, &mut list));
                assert_eq!(list[0].subject.as_deref(), Some(shown.as_str()));
                assert!(
                    list[0]
                        .message
                        .contains(&format!("parameter `{displayed}`"))
                );
            }
        }
    }
}

#[test]
fn distinct_parameter_ids_with_the_same_display_still_export() {
    let mut graph = model();
    let prefix = "p".repeat(512);
    for tail in ["left", "right"] {
        graph.blocks[0]
            .params
            .values
            .push((format!("{prefix}{tail}").into(), Value::Real(1.0)));
    }
    let bytes = crate::export(&graph).expect("two different emitted member IDs");
    let document = std::str::from_utf8(&bytes).unwrap();
    for tail in ["left", "right"] {
        assert!(document.contains(&format!(".{prefix}{tail}\"")));
    }
}
