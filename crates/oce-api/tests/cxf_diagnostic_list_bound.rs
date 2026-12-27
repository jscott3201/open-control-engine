//! What a host sees when a CXF read's diagnostics pass the reader's budget of text (GitHub issue
//! #695), through `Engine::load_cxf` and `Engine::load_cxf_with_receipt`.
//!
//! The reader lists diagnostics while their messages and subjects fit 8 MiB, a subject counted
//! for every diagnostic that carries it. The first diagnostic that does not fit ends the list,
//! and one `resource-limit-exceeded` error closes it: it counts what is not listed and names the
//! first of those by its code and an excerpt of its subject. These tests pin the three things a
//! host can observe beyond a long refusal list:
//!
//! - **Warnings alone can refuse a load.** A document whose warnings fit the budget loads with
//!   every one of them; one more warning is a refusal, never a load with a warning left out.
//!   This one is pinned on the reader, `oce_cxf::import_cxf`: 8 MiB of warnings about distinct
//!   inputs takes 16 MiB of `@id`s, each written on its node and in a reference, which is over
//!   the facade's admission limit written out and over what `@context` expansion may add to a
//!   document written through a prefix (issue #709).
//! - **One diagnostic larger than the whole budget** leaves the closing error alone, which still
//!   says what was refused and where.
//! - **Where the closing error is.** It is the last diagnostic of the error's list, and the first
//!   import-stage record of a receipt, whose records are sorted by key and where a record with
//!   no subject sorts before every record with one.
//!
//! What the bound costs is measured in `cxf_diagnostic_list_cost.rs`.

use oce_api::{DiagnosticSeverity, DiagnosticStage, DiagnosticSubject, Engine};
use oce_diag::{DiagCode, Diagnostic, Severity};

const MODEL: &str = include_str!("../../oce-cxf/tests/fixtures/minimal_loop.jsonld");

/// The reader's budget of message and subject text (`oce_diag::MAX_DIAGNOSTIC_TEXT_BYTES`),
/// restated so this test fails if the budget moves without review.
const BUDGET: usize = 8 * 1024 * 1024;

/// [`MODEL`] with `terms` added to its `@context` and `nodes` appended to its `@graph`.
fn with_nodes(model: &str, terms: &str, nodes: &str) -> Vec<u8> {
    let context = "\"base\": \"http://example.org#\"";
    let last = "\"S231:isOfDataType\": { \"@id\": \"S231:Boolean\" } }\n  ]";
    assert_eq!(model.matches(context).count(), 1);
    assert_eq!(model.matches(last).count(), 1);
    model
        .replacen(context, &format!("{context}{terms}"), 1)
        .replacen(
            last,
            &format!("\"S231:isOfDataType\": {{ \"@id\": \"S231:Boolean\" }} }}{nodes}\n  ]"),
            1,
        )
        .into_bytes()
}

/// The closing error of a list that left `unlisted` diagnostics out, the first of them described
/// as `first`, stated by hand.
fn closing(unlisted: usize, first: &str) -> Diagnostic {
    Diagnostic::error(
        DiagCode::ResourceLimitExceeded,
        format!(
            "{unlisted} more diagnostic(s) are not listed, the first of them {first}: a \
             diagnostic list holds at most 8388608 bytes of message and subject text"
        ),
    )
}

/// The message and subject text of `diagnostics`, a subject for every diagnostic that carries it.
fn text(diagnostics: &[Diagnostic]) -> usize {
    diagnostics
        .iter()
        .map(|diagnostic| {
            diagnostic.message.len() + diagnostic.subject.as_deref().map_or(0, str::len)
        })
        .sum()
}

/// The namespace IRI the unused inputs are declared under: 64 KiB.
fn long_namespace() -> String {
    let stem = "urn:long:";
    format!("{stem}{}#", "x".repeat(64 * 1024 - stem.len() - 1))
}

/// [`MODEL`] with `count` more root boundary inputs `<prefix>u<i>` that no connection reads: each
/// one raises an `unused-boundary-input` warning on its `@id`. With `prefix` the
/// [`long_namespace`] itself the `@id`s are written out, 64 KiB and four characters long; with
/// `p:` they are read through `p`, which is bound to it.
fn unused_inputs(prefix: &str, count: usize, digits: usize) -> Vec<u8> {
    let root = "\"S231:hasInput\": { \"@id\": \"http://example.org#MinLoop.uSet\" },";
    assert_eq!(MODEL.matches(root).count(), 1);
    let references: String = (0..count)
        .map(|i| format!(", {{ \"@id\": \"{prefix}u{i:0digits$}\" }}"))
        .collect();
    let nodes: String = (0..count)
        .map(|i| {
            format!(
                ",\n    {{ \"@id\": \"{prefix}u{i:0digits$}\", \"@type\": \"S231:RealInput\", \
                 \"S231:isOfDataType\": {{ \"@id\": \"S231:Real\" }} }}"
            )
        })
        .collect();
    let model = MODEL.replacen(
        root,
        &format!(
            "\"S231:hasInput\": [ {{ \"@id\": \"http://example.org#MinLoop.uSet\" }}{references} ],"
        ),
        1,
    );
    with_nodes(
        &model,
        &format!(", \"p\": \"{}\"", long_namespace()),
        &nodes,
    )
}

/// The warning an unused boundary input `p:u<index>` raises, stated by hand.
fn unused_input_warning(subject: String) -> Diagnostic {
    Diagnostic::warning(
        DiagCode::UnusedBoundaryInput,
        "declared boundary input is read by no connection",
    )
    .with_subject(subject)
}

#[test]
fn formerly_overflowing_warnings_load_when_their_displayed_text_fits() {
    let document = unused_inputs(&long_namespace(), 128, 3);
    assert_eq!(document.len(), 16_862_758);
    let (_, report) = oce_cxf::import_cxf(&document, &oce_cxf::ResolveOptions::default())
        .expect("all 128 warnings fit; list closure was the only error");
    let subject = format!("urn:long:{}…", "x".repeat(509 - "urn:long:".len()));
    assert_eq!(report.diagnostics, vec![unused_input_warning(subject); 128]);
    assert_eq!(text(&report.diagnostics), 71_680);
}

#[test]
fn the_truncation_marker_does_not_push_fitting_warnings_over_budget() {
    let namespace = format!("urn:{}#", "x".repeat(502));
    let document = unused_inputs(&namespace, 14_900, 5);
    assert_eq!(document.len(), 16_937_750);
    let (_, report) = oce_cxf::import_cxf(&document, &oce_cxf::ResolveOptions::default())
        .expect("shortening a 513-byte ASCII subject cannot increase the warning's cost");
    let warnings: Vec<_> = (0..14_900)
        .map(|i| {
            let id = format!("{namespace}u{i:05}");
            assert_eq!(id.len(), 513);
            let shown = format!("{}…", &id[..509]);
            assert_eq!(shown.len(), 512);
            unused_input_warning(shown)
        })
        .collect();
    assert_eq!(report.diagnostics, warnings);
    assert_eq!(text(&report.diagnostics), 8_344_000);
}

#[test]
fn escaping_controls_in_otherwise_fitting_warnings_can_close_the_list() {
    let options = oce_cxf::ResolveOptions::default();
    let prefix = format!("urn:{}", "x".repeat(498));
    let namespace = format!("{prefix}xxx#");
    let (_, control) = oce_cxf::import_cxf(&unused_inputs(&namespace, 14_900, 5), &options)
        .expect("all control warnings fit");
    let expected = |ns: &str, count| {
        (0..count)
            .map(|i| unused_input_warning(format!("{ns}u{i:05}")))
            .collect::<Vec<_>>()
    };
    assert_eq!(control.diagnostics, expected(&namespace, 14_900));
    assert_eq!(text(&control.diagnostics), 8_344_000);

    let namespace = format!("{prefix}\u{202E}#");
    assert_eq!(format!("{namespace}u00000").len(), 512);
    let document = unused_inputs(&namespace, 14_900, 5);
    assert_eq!(document.len(), 16_907_950);
    let Err(oce_cxf::CxfError::Validation {
        diagnostics: diags, ..
    }) = oce_cxf::import_cxf(&document, &options)
    else {
        panic!("escaping U+202E raises the charge from 560 to 565 bytes per warning")
    };
    let shown = format!("{prefix}\\u{{202E}}#");
    let (last, listed) = diags.split_last().unwrap();
    assert_eq!(listed, expected(&shown, 14_847));
    assert_eq!(text(listed), 8_388_555);
    assert_eq!(
        last,
        &closing(53, &format!("`unused-boundary-input` on `{shown}u14847`"))
    );
}

#[test]
fn warnings_that_fill_the_budget_load_whole_and_one_more_warning_refuses_the_load() {
    // Six bytes of suffix distinguish the inputs; each identifier is exactly 512 bytes.
    let namespace = format!("urn:{}#", "x".repeat(501));
    let warning = |i: usize| unused_input_warning(format!("{namespace}u{i:05}"));
    let each = text(&[warning(0)]);
    let fit = BUDGET / each;
    assert_eq!(each, 560);
    let every_warning = |count: usize| (0..count).map(warning).collect::<Vec<_>>();
    let options = oce_cxf::ResolveOptions::default();
    let (_, report) = oce_cxf::import_cxf(&unused_inputs(&namespace, fit, 5), &options)
        .expect("warnings within the budget do not refuse a load");
    assert_eq!(report.diagnostics, every_warning(fit));

    // One more unused input: the load is refused. The warnings that fit are listed as they
    // are for the document that loads, and the closing error counts the one left out.
    let error = oce_cxf::import_cxf(&unused_inputs(&namespace, fit + 1, 5), &options)
        .expect_err("a load never succeeds with a warning left out");
    let oce_cxf::CxfError::Validation { diagnostics, .. } = error else {
        panic!("a refusal list: {error}");
    };
    assert_eq!(diagnostics.len(), fit + 1);
    assert_eq!(&diagnostics[..fit], &every_warning(fit)[..]);
    let subject = format!("{namespace}u{fit:05}");
    let last = &diagnostics[fit];
    assert_eq!(
        last,
        &closing(1, &format!("`unused-boundary-input` on `{subject}`"))
    );
    assert_eq!(last.severity, Severity::Error);
}

#[test]
fn the_same_inputs_through_a_prefix_are_refused_for_what_expansion_adds() {
    // Each input's `@id` is written twice, on its node and in the root's reference, and each
    // spelling `p:u<i>` adds 64 KiB less two bytes, so the 254 of them add 16 MiB. The first
    // that does not fit is refused, before any input is found unused. Until issue #709 this
    // document loaded with 127 warnings.
    let error = Engine::new()
        .load_cxf(&unused_inputs("p:", 127, 3))
        .expect_err("expansion adds 16 MiB to this document");
    let diagnostics = error.diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, DiagCode::ResourceLimitExceeded);
    assert!(
        diagnostics[0]
            .message
            .ends_with("and may add at most 8388608 to one document"),
        "{}",
        diagnostics[0].message
    );
}

/// [`MODEL`] with the value of the constant's parameter `k` replaced by a typed literal whose
/// lexical form is `lexical`.
fn with_literal(lexical: &str) -> Vec<u8> {
    let value = "\"S231:value\": { \"@value\": \"2.0\",";
    assert_eq!(MODEL.matches(value).count(), 1);
    MODEL
        .replacen(
            value,
            &format!("\"S231:value\": {{ \"@value\": \"{lexical}\","),
            1,
        )
        .into_bytes()
}

#[test]
fn one_diagnostic_larger_than_the_budget_is_refused_with_a_closing_error_that_names_it() {
    // A root-count refusal names every candidate. Each expanded name is exactly 512 bytes;
    // together they fill 8 MiB before the separators, the first root, and the explanation.
    let prefix = format!("urn:{}", "p".repeat(503));
    let roots: String = (0..16_384)
        .map(|i| {
            format!(",\n{{\"@id\":\"p:{i:05}\",\"S231:containsBlock\":{{\"@id\":\"urn:leaf\"}}}}")
        })
        .collect();
    let document = with_nodes(MODEL, &format!(", \"p\": \"{prefix}\""), &roots);
    assert!(document.len() < BUDGET);
    let error = Engine::new()
        .load_cxf(&document)
        .expect_err("the document has more than one candidate root");
    assert_eq!(
        error.diagnostics(),
        [closing(
            1,
            "`malformed-document` on `http://example.org#MinLoop`"
        )]
    );
}

#[test]
fn a_long_invalid_typed_literal_reports_the_grounding_failure_on_its_parameter() {
    let document = with_literal(&"\u{7f}".repeat(1_500_000));
    let error = Engine::new()
        .load_cxf(&document)
        .expect_err("a literal that is no number is refused");
    assert_eq!(
        error.diagnostics(),
        [Diagnostic::error(
            DiagCode::GroundingFailed,
            format!(
                "typed literal \"{}…\" (datatype http://www.w3.org/2001/XMLSchema#double) is not a valid Real",
                "\\u{7f}".repeat(61)
            )
        )
        .with_subject("http://example.org#MinLoop.con.k")]
    );
}

#[test]
fn a_long_relative_id_fits_in_one_refusal() {
    let id = "r".repeat(4_300_000);
    let document = with_nodes(MODEL, "", &format!(",\n    {{ \"@id\": \"{id}\" }}"));
    let error = Engine::new()
        .load_cxf(&document)
        .expect_err("a relative @id is refused");
    let shown = format!("{}…", "r".repeat(509));
    let [d] = error.diagnostics() else {
        panic!("expected one refusal")
    };
    assert_eq!(d.code, DiagCode::RelativeIri);
    assert_eq!(d.subject.as_deref(), Some(shown.as_str()));
    assert!(d.message.contains(&shown) && d.message.len() < 700);
}

#[test]
fn the_closing_error_is_last_in_the_errors_list_and_the_first_import_record_of_a_receipt() {
    // A 512-byte displayed owner appears in the subject and the message: 1,228 bytes a finding.
    let id = format!("urn:long:{}", "x".repeat(64 * 1024));
    let references: Vec<&str> = vec!["{ \"@id\": \"urn:r\", \"x\": 0 }"; 7_000];
    let node = format!(
        ",\n    {{ \"@id\": \"{id}\", \"S231:hasInput\": [ {} ] }}",
        references.join(", ")
    );
    let document = with_nodes(MODEL, "", &node);

    let failure = Engine::new()
        .load_cxf_with_receipt(&document)
        .expect_err("embedded references are refused");
    let records = failure.diagnostics().records();
    let diagnostics = failure.error().diagnostics();
    let listed = diagnostics.len() - 1;
    assert_eq!(listed, BUDGET / 1228);
    let shown = format!("{}…", &id[..509]);
    assert_eq!(
        diagnostics[listed],
        closing(
            7_000 - listed,
            &format!("`non-subset-construct` on `{shown}`")
        )
    );

    // In the error's own list the closing error is last.
    let last = &diagnostics[listed];
    assert_eq!(last.code, DiagCode::ResourceLimitExceeded);
    assert!(
        diagnostics[..listed]
            .iter()
            .all(|diagnostic| diagnostic.code == DiagCode::NonSubsetConstruct)
    );

    // A receipt sorts its records by stage, subject, code and severity, and a record with no
    // subject sorts before every record with one: the closing error is record 0.
    assert_eq!(records.len(), diagnostics.len());
    let first = records[0].key();
    assert_eq!(first.stage(), DiagnosticStage::Import);
    assert_eq!(first.subject(), &DiagnosticSubject::Absent);
    assert_eq!(first.code(), "resource-limit-exceeded");
    assert_eq!(first.severity(), DiagnosticSeverity::Error);
    assert_eq!(records[0].message(), last.message);
    let owner = DiagnosticSubject::Opaque(format!("{}…", &id[..509]));
    assert!(records[1..].iter().all(|record| {
        record.key().code() == "non-subset-construct" && record.key().subject() == &owner
    }));
}
