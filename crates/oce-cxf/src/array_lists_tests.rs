//! Cross-check the comparison used by the dual interface against the unmodified DTO.

use super::{ArrayLists, CxfValue, Node, PAGE};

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
