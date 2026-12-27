//! Cross-check the comparison used by the dual interface against the unmodified DTO.

use super::{ArrayLists, CxfValue, Node, PAGE};

#[test]
fn a_string_refusal_drops_the_unvisited_tail_only_when_no_repeat_can_fit() {
    use crate::parameter_reads::{MAX_DOCUMENT_STRING_PARAMETER_BYTES, StringParameterBudget};
    use oce_model::Value;
    let text = Value::String("x".repeat(1024).into());
    let mut strings = StringParameterBudget::per_document();
    for _ in 0..MAX_DOCUMENT_STRING_PARAMETER_BYTES / 1024 {
        strings.take(&text).unwrap();
    }
    let len = 2 * PAGE + 1;
    for capacity in [len - 1, len] {
        let mut node: Node = serde_json::from_str(r#"{"@id":"urn:test"}"#).unwrap();
        node.is_array = Some(true);
        node.value = Some(Box::new(CxfValue::List(vec![
            CxfValue::Expr("0".into());
            len
        ])));
        let mut lists = ArrayLists::take(std::slice::from_mut(&mut node));
        lists.prepare([&node, &node].into_iter());
        let first = lists.listing(&node).unwrap();
        let mut visited = 0;
        first
            .visit(capacity, |_, slot| {
                assert_eq!(slot.is_some(), capacity == len);
                visited += 1;
                if visited == PAGE + 1 {
                    strings.take(&text)
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
        first.finish();
        assert_eq!(visited, PAGE + 1);
        assert_eq!(first.len, len);
        assert_eq!(first.pages.is_empty(), capacity < len);
        if capacity == len {
            let last = lists.listing(&node).unwrap();
            let mut read = 0;
            last.visit(0, |_, _| {
                read += 1;
                Ok::<_, ()>(())
            })
            .unwrap();
            assert_eq!(read, len);
            assert!(last.pages.is_empty());
        }
    }
}

#[test]
fn authored_equality_survives_paging_and_an_inline_comparison_operand() {
    let mut nodes = Vec::new();
    for marked in [true, false] {
        for (len, last) in [
            (0, 0),
            (1, 0),
            (PAGE, 0),
            (PAGE + 1, 0),
            (PAGE + 1, 1),
            (PAGE + 1, 0),
        ] {
            let mut node: Node = serde_json::from_str(r#"{"@id":"urn:test"}"#).unwrap();
            node.is_array = Some(marked);
            let mut values = vec![CxfValue::Int(0); len];
            if let Some(v) = values.last_mut() {
                *v = CxfValue::Int(last);
            }
            node.value = Some(Box::new(CxfValue::List(values)));
            nodes.push(node);
        }
    }
    let mut scalar = nodes[0].clone();
    scalar.value = Some(Box::new(CxfValue::Int(0)));
    nodes.push(scalar);
    let original = nodes.clone();
    let lists = ArrayLists::take(&mut nodes);
    for (i, a) in nodes.iter().enumerate() {
        for (j, b) in nodes.iter().enumerate() {
            assert_eq!(
                lists.equal(a, b),
                original[i].value == original[j].value,
                "{i}, {j}"
            );
        }
    }
}

#[test]
fn dual_declarations_compare_the_last_paged_element_before_grounding() {
    use crate::{CxfError, ResolveOptions, import_cxf};
    let model = include_str!("../tests/fixtures/minimal_loop.jsonld");
    let declaration = |id: &str, last: usize| {
        format!(
            r#"{{"@id":"{id}","S231:isArray":true,"S231:numberDimensions":1,
        "S231:sizeOfDimensions":"({})","S231:value":[{}{last}]}}"#,
            PAGE + 1,
            "0,".repeat(PAGE)
        )
    };
    let own = "http://example.org#MinLoop.con.k";
    let start = model.find(&format!("{{ \"@id\": \"{own}\",")).unwrap();
    let end = model[start..].find(" },").unwrap() + start + 2;
    for last in [0, 1] {
        let mut doc = model.to_owned();
        doc.replace_range(
            start..end,
            &format!(
                "{},{}",
                declaration(own, 0),
                declaration("urn:alternate.k", last)
            ),
        );
        let doc = doc.replacen(
            r#""S231:hasParameter":"#,
            r#""S231:hasInstance":{"@id":"urn:alternate.k"},"S231:hasParameter":"#,
            1,
        );
        let result = import_cxf(doc.as_bytes(), &ResolveOptions::default());
        if last == 0 {
            let (model, _) = result.expect("identical paged declarations");
            assert_eq!(model.blocks[0].params.values.len(), PAGE + 1);
        } else {
            let Err(CxfError::Validation { diagnostics: diags }) = result else {
                panic!("expected a declaration conflict")
            };
            assert_eq!(diags.len(), 1, "{diags:?}");
            assert_eq!(
                diags[0].code,
                oce_diag::DiagCode::ConflictingInterfaceDeclaration
            );
            assert_eq!(
                diags[0].subject.as_deref(),
                Some("http://example.org#MinLoop.con")
            );
            assert_eq!(
                diags[0].message,
                "parameter `k` is declared with different values by hasParameter and hasInstance"
            );
        }
    }
}
