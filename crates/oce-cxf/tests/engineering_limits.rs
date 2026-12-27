//! Engineering exchange boundaries across the DTO and resolved writers.
use super::*;

#[test]
fn canonical_aggregate_budget_is_checked_again_on_emission() {
    const TOTAL: usize = 1 << 20;
    const PORT: &str =
        r#"{"physical":"sensor","hardwired":true,"trend":{"interval":4294967295,"enable":false}}"#;
    let written = serde_json::to_string(PORT).unwrap().len() - 2;
    let count = TOTAL / written;
    // Changing true to false adds exactly one written byte, with no padding
    // to disappear when the writers normalize the profile.
    let extra = TOTAL % written;
    let longer = PORT.replace("true", "false");
    let mut doc = graph();
    for i in 0..count {
        let id = format!("urn:extra:{i}");
        let text = if i < extra { longer.as_str() } else { PORT };
        doc["@graph"][0]["S231:hasInput"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":id}));
        doc["@graph"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":id,"@type":"S231:RealInput","urn:oce:io":text}));
    }
    let raw = serde_json::to_vec(&doc).unwrap();
    let mut model = load(&raw);
    let mut dto = parse_document(&raw).unwrap();
    for emitted in [
        write_document(&dto).unwrap(),
        export(&model).unwrap(),
        export_with_report(&model).unwrap().bytes,
    ] {
        let parsed: Value = serde_json::from_slice(&emitted).unwrap();
        let total: usize = parsed["@graph"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n.get("urn:oce:io"))
            .map(|v| v.to_string().len() - 2)
            .sum();
        assert_eq!(total, TOTAL);
    }
    let last = doc["@graph"].as_array_mut().unwrap().last_mut().unwrap();
    last["urn:oce:io"] = json!(longer);
    let id = last["@id"].as_str().unwrap();
    let source = std::sync::Arc::make_mut(model.interface.as_mut().unwrap());
    let port = source
        .declarations
        .iter_mut()
        .find(|d| d.iri.as_ref() == id)
        .unwrap();
    port.io.as_mut().unwrap().hardwired = Some(false);
    dto.graph
        .last_mut()
        .unwrap()
        .other
        .insert("urn:oce:io", oce_cxf::JsonText::string(&longer));
    for err in [
        import_cxf(
            &serde_json::to_vec(&doc).unwrap(),
            &ResolveOptions::default(),
        )
        .unwrap_err(),
        write_document(&dto).unwrap_err(),
        export(&model).unwrap_err(),
        export_with_report(&model).unwrap_err(),
    ] {
        assert!(
            matches!(err,CxfError::Validation { diagnostics: ref d, .. } if d[0].code==DiagCode::IoLimit),
            "{err:?}"
        );
    }
}

#[test]
fn only_direct_decoded_node_keys_are_engineering_duplicates() {
    let repeated = r#""urn:oce:io":"x","urn:oce:\u0069o":"y""#;
    for (raw, code) in [
        (
            format!(r#"{{"@context":{{}},"@graph":[{{"@id":"urn:n",{repeated}}}]}}"#),
            DiagCode::IoDuplicate,
        ),
        (
            format!(r#"{{"@context":{{}},"@graph":[{{"@id":"urn:n","other":{{{repeated}}}}}]}}"#),
            DiagCode::MalformedDocument,
        ),
        (
            format!(r#"{{"@context":{{{repeated}}},"@graph":[]}}"#),
            DiagCode::MalformedDocument,
        ),
        (
            format!(r#"{{{repeated},"@context":{{}},"@graph":[]}}"#),
            DiagCode::MalformedDocument,
        ),
    ] {
        for err in [
            parse_document(raw.as_bytes()).unwrap_err(),
            import_cxf(raw.as_bytes(), &ResolveOptions::default()).unwrap_err(),
        ] {
            let CxfError::Validation { diagnostics: d, .. } = err else {
                panic!("{err:?}")
            };
            assert_eq!(d[0].code, code, "{raw}: {d:?}");
        }
    }
}

#[test]
fn exact_engineering_limits_survive_import_and_each_writer() {
    const IO: &str = "urn:oce:io";
    let mut doc = graph();
    let label = "é".repeat(128);
    doc["@graph"][0][IO] = json!(json!({"controlledDevice":label}).to_string());
    doc["@graph"][5][IO] = json!(format!(
        r#"{{"trend":{{"interval":1.{} }}}}"#,
        "0".repeat(30)
    ));
    let raw = serde_json::to_vec(&doc).unwrap();
    let mut model = load(&raw);
    for bytes in [
        write_document(&parse_document(&raw).unwrap()).unwrap(),
        export(&model).unwrap(),
        export_with_report(&model).unwrap().bytes,
    ] {
        let m = load(&bytes);
        let source = m.interface.unwrap();
        assert_eq!(
            source.io.as_ref().unwrap().controlled_device.as_deref(),
            Some(label.as_str())
        );
        assert_eq!(
            source.declarations[0].io.unwrap().trend.unwrap().interval,
            1.
        );
    }
    let mut long_number = doc.clone();
    long_number["@graph"][5][IO] = json!(format!(
        r#"{{"trend":{{"interval":1.{} }}}}"#,
        "0".repeat(31)
    ));
    refusal(&long_number, DiagCode::IoLimit);
    doc["@graph"][0][IO] = json!(json!({"controlledDevice":format!("{label}x")}).to_string());
    refusal(&doc, DiagCode::IoLimit);
    let source = std::sync::Arc::make_mut(model.interface.as_mut().unwrap());
    source
        .io
        .as_mut()
        .unwrap()
        .controlled_device
        .as_mut()
        .unwrap()
        .push('x');
    for err in [
        export(&model).unwrap_err(),
        export_with_report(&model).unwrap_err(),
    ] {
        assert!(
            matches!(err,CxfError::Validation { diagnostics: d, .. } if d[0].code==DiagCode::IoLimit)
        );
    }
}

#[test]
fn engineering_counts_original_outer_escapes_and_aggregate_before_decoding() {
    let base = r#"{"hardwired":false}"#;
    let mut doc = graph();
    let n = 4096 - base.len() - 2;
    doc["@graph"][5]["urn:oce:io"] = json!(format!("{base}{}", " ".repeat(n)));
    let bytes = serde_json::to_vec(&doc).unwrap();
    let model = load(&bytes);
    for emitted in [
        write_document(&parse_document(&bytes).unwrap()).unwrap(),
        export(&model).unwrap(),
        export_with_report(&model).unwrap().bytes,
    ] {
        assert_eq!(
            load(&emitted).interface.unwrap().declarations[0]
                .io
                .unwrap()
                .hardwired,
            Some(false)
        );
    }
    let too_large = String::from_utf8(bytes)
        .unwrap()
        .replace(&" ".repeat(n), &format!("{}\\u0020", " ".repeat(n - 1)));
    let check = |bytes: &[u8]| matches!(parse_document(bytes),Err(CxfError::Validation { diagnostics: d, .. }) if d[0].code==DiagCode::IoLimit);
    assert!(check(too_large.as_bytes()));
    doc["@graph"][5]["urn:oce:io"] = json!(format!("{base}{}", " ".repeat(n + 1)));
    refusal(&doc, DiagCode::IoLimit);
    // 256 distinct, valid scalar inputs exactly fill the original-spelling budget.
    let text = format!("{base}{}", " ".repeat(n));
    let mut doc = graph();
    for i in 0..256 {
        let id = format!("urn:extra:{i}");
        doc["@graph"][0]["S231:hasInput"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":id}));
        doc["@graph"]
            .as_array_mut()
            .unwrap()
            .push(json!({"@id":id,"@type":"S231:RealInput","urn:oce:io":text}));
    }
    let bytes = serde_json::to_vec(&doc).unwrap();
    let model = load(&bytes);
    for emitted in [
        write_document(&parse_document(&bytes).unwrap()).unwrap(),
        export(&model).unwrap(),
        export_with_report(&model).unwrap().bytes,
    ] {
        assert_eq!(
            load(&emitted)
                .interface
                .unwrap()
                .declarations
                .iter()
                .filter(|d| d.io.is_some())
                .count(),
            256
        );
    }
    doc["@graph"][5]["urn:oce:io"] = json!(base);
    refusal(&doc, DiagCode::IoLimit);
}
