//! A receipt copies the displayed owner of each reader refusal, even when many share one node.

use super::*;

#[test]
fn a_receipt_copies_no_more_text_than_the_list_it_is_taken_from_holds() {
    let id = long_id(64 * 1024);
    let references = list(1_024, |i| {
        format!(
            "{{ \"@id\": \"local:r{i}\", \"@context\": {{ \"local\": \"http://scoped.example#\" }} }}"
        )
    });
    let document = with_long_node("", &id, &format!("\"S231:hasInput\": [ {references} ]"));
    Engine::new()
        .load_cxf(MODEL.as_bytes())
        .expect("the model loads");
    let mut plain = Engine::new();
    let mut receipted = Engine::new();
    let (mut without, mut with) = (None, None);
    let plain_info = measure(|| without = Some(plain.load_cxf(&document)));
    let receipt_info = measure(|| with = Some(receipted.load_cxf_with_receipt(&document)));
    let error = without.expect("ran").expect_err("refused");
    let failure = with.expect("ran").expect_err("refused");

    let diagnostics = error.diagnostics();
    assert_eq!(diagnostics.len(), 1_024);
    let shown = excerpt(&id);
    assert!(diagnostics.iter().all(|d| {
        d.code == DiagCode::NonSubsetConstruct && d.subject.as_deref() == Some(&shown)
    }));
    assert!(text(diagnostics) <= BUDGET);
    assert_eq!(failure.diagnostics().records().len(), diagnostics.len());
    // Copying the original 64 KiB ID into each record would exceed both bounds.
    assert!(
        plain_info.bytes_max <= 48 * bytes(document.len()),
        "{} bytes held without a receipt",
        plain_info.bytes_max
    );
    assert!(
        receipt_info.bytes_max <= bytes(BUDGET) + 48 * bytes(document.len()),
        "{} bytes held with a receipt",
        receipt_info.bytes_max
    );
}
