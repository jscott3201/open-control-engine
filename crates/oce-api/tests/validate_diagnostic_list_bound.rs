//! What a host sees when one validator pass's diagnostics pass the budget of text (issue #726),
//! through `Engine::load_cxf`.
//!
//! Each validator pass lists its diagnostics while their messages and subjects fit 8 MiB, a
//! subject counted for every diagnostic that carries it, as the reader does (GitHub #713). The
//! first that does not fit ends the list, and one `resource-limit-exceeded` error closes it after
//! the pass's sorted diagnostics: last in `OcError::diagnostics()`. The reader's own list is
//! measured in `cxf_diagnostic_list_bound.rs`; nothing here reaches it.

use oce_api::{Engine, OcError};
use oce_diag::{DiagCode, Severity};

const ROOT: &str = "http://example.org#M";

const BUDGET: usize = 8 * 1024 * 1024;
const SUBJECT: usize = 512;
const CLASS: &str = "CDL.Reals.Sources.TimeTable";

fn cell_message(row: usize) -> String {
    format!("parameter `table_{row}_2` on block `{CLASS}` must be numeric")
}

fn missing_message(rows: usize) -> String {
    format!(
        "table `table` on block `{CLASS}` is missing {rows} required cells of its {rows}x2 shape: table_1_1, table_2_1, table_3_1, table_4_1 and {} more",
        rows - 4
    )
}

/// Every Boolean cell raises one finding, in addition to the missing time-column finding.
/// Each charge is its actual message bytes plus exactly 512 displayed bytes of block IRI.
fn fitting_rows() -> usize {
    let mut cells = 0;
    for row in 1.. {
        cells += SUBJECT + cell_message(row).len();
        if row > 4 && cells + SUBJECT + missing_message(row).len() > BUDGET {
            return row - 1;
        }
    }
    unreachable!()
}

/// The block's `@id` occurs twice. Its parameters use short independent node IDs.
fn document(rows: usize, id_bytes: usize) -> (String, Vec<u8>) {
    let stem = format!("{ROOT}.t");
    let id = format!("{stem}{}", "x".repeat(id_bytes - stem.len()));
    let cells: Vec<String> = (1..=rows)
        .map(|row| format!("urn:p{row}.table_{row}_2"))
        .collect();
    let references = cells
        .iter()
        .map(|cell| format!(r#"{{"@id":"{cell}"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let mut nodes = vec![
        format!(
            r#"{{"@id":"{ROOT}","@type":"S231:Block","S231:containsBlock":[{{"@id":"{id}"}}]}}"#
        ),
        format!(
            r#"{{"@id":"{id}","@type":"http://example.org#Buildings.Controls.OBC.CDL.Reals.Sources.TimeTable","S231:hasParameter":[{references}],"S231:hasOutput":{{"@id":"urn:y.y_1"}}}}"#
        ),
        r#"{"@id":"urn:y.y_1","@type":"S231:RealOutput","S231:isOfDataType":{"@id":"S231:Real"}}"#
            .to_owned(),
    ];
    nodes.extend(cells.iter().map(|cell| {
        format!(
            r#"{{"@id":"{cell}","@type":"S231:Parameter","S231:isOfDataType":{{"@id":"S231:Boolean"}},"S231:value":true}}"#
        )
    }));
    let bytes = format!(
        r#"{{"@context":{{"S231":"http://data.ashrae.org/S231#"}},"@graph":[{}]}}"#,
        nodes.join(",")
    )
    .into_bytes();
    (id, bytes)
}

fn refusal(bytes: &[u8]) -> OcError {
    Engine::new()
        .load_cxf(bytes)
        .expect_err("a table of Boolean cells is refused")
}

#[test]
fn validator_findings_within_the_budget_are_listed_whole_with_no_closing_error() {
    let rows = fitting_rows();
    let (id, bytes) = document(rows, SUBJECT + 1);
    let shown = format!("{}…", &id[..509]);
    let error = refusal(&bytes);
    assert!(matches!(error, OcError::Validate { .. }), "{error:.200}");
    let diagnostics = error.diagnostics();
    assert_eq!(diagnostics.len(), rows + 1);
    assert!(
        diagnostics
            .iter()
            .all(|d| d.code == DiagCode::ParameterOutOfRange
                && d.subject.as_deref() == Some(shown.as_str()))
    );
}

#[test]
fn validator_findings_past_the_budget_close_with_a_count_last_in_the_refusal() {
    let rows = fitting_rows() + 1;
    let (id, bytes) = document(rows, SUBJECT + 1);
    assert!(bytes.len() < oce_api::MAX_CXF_BYTES);
    let shown = format!("{}…", &id[..509]);
    let error = refusal(&bytes);
    assert!(matches!(error, OcError::Validate { .. }), "{error:.200}");
    let (closing, listed) = error.diagnostics().split_last().expect("diagnostics");
    assert_eq!(listed.len(), rows);
    assert!(
        listed
            .iter()
            .all(|d| d.subject.as_deref() == Some(shown.as_str())
                && d.code == DiagCode::ParameterOutOfRange)
    );
    assert_eq!(closing.code, DiagCode::ResourceLimitExceeded);
    assert_eq!(closing.severity, Severity::Error);
    assert_eq!(closing.subject, None);
    assert_eq!(
        closing.message,
        format!(
            "1 more diagnostic(s) are not listed, the first of them `parameter-out-of-range` on `{shown}`: a diagnostic list holds at most 8388608 bytes of message and subject text"
        )
    );
    // First raised, then sorted: missing column and all cells except the last one.
    let mut expected: Vec<_> = (1..rows).map(cell_message).collect();
    expected.push(missing_message(rows));
    expected.sort();
    assert!(listed.iter().map(|d| &d.message).eq(&expected));
}

#[test]
fn listings_past_the_instance_path_budget_never_reach_the_validator() {
    // 20 listings under the 512 KiB `@id` take 10 MiB of paths: the reader admits the first 15
    // and refuses the other five (issue #807), so the load ends at the import stage and no
    // validator finding is raised.
    let (_, bytes) = document(20, 512 * 1024);
    let error = refusal(&bytes);
    assert!(matches!(error, OcError::Cxf { .. }), "{error:.200}");
    let refused: Vec<&str> = error
        .diagnostics()
        .iter()
        .filter(|d| d.code == DiagCode::ResourceLimitExceeded)
        .map(|d| d.subject.as_deref().expect("a listing"))
        .collect();
    assert_eq!(
        refused,
        (16..=20)
            .map(|row| format!("urn:p{row}.table_{row}_2"))
            .collect::<Vec<_>>()
    );
}
