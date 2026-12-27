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
    let _ = Engine::new()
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
    let shown = displayed_id(&id);
    assert!(diagnostics.iter().all(|d| {
        d.code == DiagCode::NonSubsetConstruct && d.subject.as_deref() == Some(shown.as_str())
    }));
    assert!(text(diagnostics) <= BUDGET);
    let records = failure.diagnostics().records();
    assert_eq!(records.len(), diagnostics.len());
    let copied: usize = records
        .iter()
        .map(|record| {
            let oce_api::DiagnosticSubject::Opaque(subject) = record.key().subject() else {
                panic!("expected an import subject");
            };
            assert_eq!(subject, &shown);
            subject.len() + record.message().len()
        })
        .sum();
    assert_eq!(copied, text(diagnostics));
    // In addition to the failure itself, the returned receipt owns the displayed text,
    // record storage and a copy of the machine code per record.
    let overhead =
        records.len() * (size_of::<oce_api::DiagnosticRecord>() + "non-subset-construct".len());
    assert!(
        receipt_info.bytes_current - plain_info.bytes_current <= (copied + overhead + 4096) as i64,
        "{} extra bytes held for {copied} bytes of text and {overhead} bytes of records/codes",
        receipt_info.bytes_current - plain_info.bytes_current
    );
}
